#!/usr/bin/env python3
"""Shared safe destination boundary for offline report CLIs (ACH-1305).

Offline analyzers read evidence packages and then write derived reports. A
user-chosen report path must never be able to replace that evidence. This module
validates *every* destination before anything is written, then publishes with
bounded temporary files and create-only links. Validation and planning are
strictly nonmutating: they read metadata/bytes and never create directories.

A destination is refused when it
* resolves (through symlinks, junctions, ``..`` or case differences) inside a
  protected source root, or equals a protected source file;
* is itself a link, or is a hard link / alias of a protected source file;
* collides with another destination of the same call (JSON versus Markdown);
* already exists and replacement was not explicitly requested, is not a regular
  file, or is larger than the report bound (so a large evidence file cannot be
  mistaken for a stale report);
* has a name or ancestor that cannot be a plain file location, or its data
  exceeds the bound.

Publication requires Windows handles pinning every non-reparse destination
ancestor. Payloads are fsynced, verified through exclusion handles, then linked
create-only. Replacement retains a durable original before verified same-handle
deletion; a concurrent creator wins the resulting vacancy. Rollback removes only
unchanged files published by this call and restores originals create-only. If a
concurrent writer prevents rollback, its bytes and the original backup are kept
and the error names the backup. This is not a multi-file atomic transaction.
Unsupported platforms, inaccessible ancestors, reparse ancestors and filesystems
without hardlinks fail closed; check_destinations remains nonmutating/portable.
"""
from __future__ import annotations

import json
import hashlib
import contextlib
import os
import stat
import tempfile
from dataclasses import dataclass
from pathlib import Path
from typing import Iterable, Sequence

MAX_REPORT_BYTES = 16 * 1024 * 1024
MAX_PROTECTED_WALK_ENTRIES = 250_000
_REPARSE_POINT = 0x400  # FILE_ATTRIBUTE_REPARSE_POINT (symlinks and junctions on Windows)


class ReportOutputError(ValueError):
    """Raised on unsafe destinations or publication/rollback failure."""

    def __init__(self, reasons: Sequence[str]):
        self.reasons = list(reasons)
        super().__init__("; ".join(self.reasons))


@dataclass(frozen=True)
class PlannedOutput:
    label: str
    requested: Path
    resolved: Path
    data: bytes
    exists: bool
    identity: tuple[int, int] | None = None
    digest: str | None = None


def _norm(path: os.PathLike | str) -> str:
    return os.path.normcase(os.path.realpath(os.path.abspath(os.fspath(path))))


def _lexical(path: os.PathLike | str) -> str:
    return os.path.normcase(os.path.abspath(os.fspath(path)))


def _within(child: str, parent: str) -> bool:
    try:
        return os.path.commonpath([child, parent]) == parent
    except ValueError:  # different drives
        return False


def _is_reparse(st: os.stat_result) -> bool:
    return bool(getattr(st, "st_file_attributes", 0) & _REPARSE_POINT)


def _same_file(a: os.PathLike | str, b: os.PathLike | str) -> bool:
    try:
        return os.path.samefile(a, b)
    except OSError:
        return False


def _aliased_inodes(roots: Iterable[Path], limit: int) -> set[tuple[int, int]]:
    """Identities of multiply-linked regular files under ``roots`` (no link following)."""
    found: set[tuple[int, int]] = set()
    seen = 0
    pending = []
    for root in roots:
        try:
            st = os.stat(root)
        except FileNotFoundError:
            continue
        except OSError as exc:
            raise ReportOutputError([f"cannot inspect protected root: {root}: {exc}"]) from exc
        if stat.S_ISDIR(st.st_mode):
            pending.append(os.fspath(root))
    while pending:
        folder = pending.pop()
        try:
            entries = list(os.scandir(folder))
        except OSError as exc:
            raise ReportOutputError([f"cannot enumerate protected tree: {folder}: {exc}"]) from exc
        for entry in entries:
            seen += 1
            if seen > limit:
                raise ReportOutputError(["protected_tree_too_large_to_prove_hardlink_safety"])
            try:
                st = os.lstat(entry.path)
            except OSError as exc:
                raise ReportOutputError([f"cannot inspect protected entry: {entry.path}: {exc}"]) from exc
            if stat.S_ISLNK(st.st_mode) or _is_reparse(st):
                raise ReportOutputError([f"protected reparse entry prevents hardlink safety proof: {entry.path}"])
            if stat.S_ISDIR(st.st_mode):
                pending.append(entry.path)
            elif stat.S_ISREG(st.st_mode) and st.st_nlink > 1:
                found.add((st.st_dev, st.st_ino))
    return found


def _missing_ancestors(path: Path) -> list[Path]:
    missing = []
    probe = path.parent
    while not os.path.lexists(probe):
        missing.append(probe)
        if probe.parent == probe:
            break
        probe = probe.parent
    return missing


def check_destinations(
    outputs: Sequence[tuple[str, os.PathLike | str | None, str | bytes | None]],
    *,
    protected_roots: Iterable[os.PathLike | str] = (),
    protected_files: Iterable[os.PathLike | str] = (),
    replace_existing: bool = False,
    max_bytes: int = MAX_REPORT_BYTES,
    _hash_existing: bool = True,
) -> list[PlannedOutput]:
    """Validate all destinations without touching the filesystem.

    ``outputs`` holds ``(label, path, payload)``; entries with ``path`` of
    ``None`` are skipped. ``payload`` may be ``None`` to validate paths before
    the report exists (the size bound is then enforced at publication).
    Raises :class:`ReportOutputError` listing every problem found.
    """
    roots = [Path(r) for r in protected_roots]
    files = [Path(f) for f in protected_files]
    root_keys = [(_norm(r), _lexical(r)) for r in roots]
    file_keys = [(_norm(f), _lexical(f)) for f in files]
    problems: list[str] = []
    planned: list[PlannedOutput] = []
    hardlink_needed = False

    for label, raw, payload in outputs:
        if raw is None:
            continue
        text = os.fspath(raw)
        if not text or "\0" in text:
            problems.append(f"{label}: empty or invalid output path")
            continue
        requested = Path(text)
        name = requested.name
        if not name or text.endswith(("/", "\\")):
            problems.append(f"{label}: output path must name a file: {text}")
            continue
        if ":" in name or name in (".", "..") or name.rstrip(" .") != name:
            problems.append(f"{label}: output file name is not a plain file name: {name}")
            continue
        data = payload.encode("utf-8") if isinstance(payload, str) else payload
        if data is not None and len(data) > max_bytes:
            problems.append(f"{label}: report of {len(data)} bytes exceeds the {max_bytes} byte bound")
            continue

        real, lex = _norm(requested), _lexical(requested)
        for (root_real, root_lex) in root_keys:
            if _within(real, root_real) or _within(lex, root_lex) or _within(lex, root_real):
                problems.append(f"{label}: output is inside the source package {root_real}: {text}")
                break
        for (file_real, file_lex), source in zip(file_keys, files):
            if real == file_real or lex == file_lex or (os.path.exists(text) and _same_file(text, source)):
                problems.append(f"{label}: output is, or aliases, source file {source}: {text}")
                break

        exists = False
        try:
            st = os.lstat(text)
        except FileNotFoundError:
            st = None
        except OSError as exc:
            problems.append(f"{label}: cannot inspect output path ({exc.__class__.__name__}): {text}")
            continue
        if st is not None:
            exists = True
            if stat.S_ISLNK(st.st_mode) or _is_reparse(st):
                problems.append(f"{label}: output path is a link; links are never followed or replaced: {text}")
            elif not stat.S_ISREG(st.st_mode):
                problems.append(f"{label}: output path exists and is not a regular file: {text}")
            else:
                if st.st_nlink > 1:
                    hardlink_needed = True
                if not replace_existing:
                    problems.append(
                        f"{label}: output already exists; pass explicit replacement to overwrite a report: {text}"
                    )
                elif st.st_size > max_bytes:
                    problems.append(
                        f"{label}: existing file is {st.st_size} bytes, larger than a report may be; "
                        f"refusing to replace it: {text}"
                    )
        else:
            parent = requested.parent
            ancestor = parent
            while not os.path.lexists(ancestor) and ancestor.parent != ancestor:
                ancestor = ancestor.parent
            if os.path.lexists(ancestor) and not os.path.isdir(ancestor):
                problems.append(f"{label}: an ancestor of the output is not a directory: {ancestor}")
        identity, digest = None, None
        if _hash_existing and st is not None and stat.S_ISREG(st.st_mode) and st.st_size <= max_bytes:
            try:
                with open(requested, "rb") as original:
                    original_data = original.read(max_bytes + 1)
                    after = os.fstat(original.fileno())
                if (after.st_dev, after.st_ino, after.st_size, after.st_mtime_ns) != (
                    st.st_dev, st.st_ino, st.st_size, st.st_mtime_ns
                ) or len(original_data) > max_bytes:
                    problems.append(f"{label}: existing output changed during validation")
                identity = (after.st_dev, after.st_ino)
                digest = hashlib.sha256(original_data).hexdigest()
            except OSError as exc:
                problems.append(f"{label}: cannot read existing output: {exc}")
        planned.append(PlannedOutput(label, requested, Path(real), data if data is not None else b"",
                                     exists, identity, digest))

    # Hard-link aliases of source evidence (only multiply-linked files can alias).
    if hardlink_needed:
        try:
            aliased = _aliased_inodes(roots, MAX_PROTECTED_WALK_ENTRIES)
        except ReportOutputError as exc:
            problems.extend(exc.reasons)
            aliased = set()
        for item in planned:
            if not item.exists:
                continue
            try:
                st = os.lstat(item.requested)
            except OSError:
                continue
            if (st.st_dev, st.st_ino) in aliased or any(
                _same_file(item.requested, source) for source in files if os.path.exists(source)
            ):
                problems.append(f"{item.label}: output is a hard-link alias of source evidence: {item.requested}")

    # Destinations must be distinct from one another.
    for i, first in enumerate(planned):
        for second in planned[i + 1:]:
            same = _norm(first.requested) == _norm(second.requested) or (
                first.exists and second.exists and _same_file(first.requested, second.requested)
            )
            nested = _within(_norm(second.requested), _norm(first.requested)) or _within(
                _norm(first.requested), _norm(second.requested)
            )
            if same or nested:
                problems.append(
                    f"{first.label} and {second.label} resolve to the same destination: {first.requested}"
                )

    if problems:
        raise ReportOutputError(problems)
    return planned


def _load_json_object(path: Path) -> dict | None:
    try:
        if not path.is_file() or path.stat().st_size > MAX_REPORT_BYTES:
            return None
        value = json.loads(path.read_text(encoding="utf-8-sig"))
    except (OSError, UnicodeDecodeError, ValueError):
        return None
    return value if isinstance(value, dict) else None


def _manifest_files(manifest: dict) -> list[str]:
    found: list[str] = []
    for key in ("trainer", "config", "initial_policy"):
        if isinstance(manifest.get(key), str):
            found.append(manifest[key])
    if isinstance(manifest.get("pins"), dict):
        found.extend(k for k in manifest["pins"] if isinstance(k, str))
    panels = manifest.get("panels")
    if isinstance(panels, dict):
        for rows in panels.values():
            for row in rows if isinstance(rows, list) else []:
                if isinstance(row, dict) and isinstance(row.get("path"), str):
                    found.append(row["path"])
    return found


def discover_package_sources(target: os.PathLike | str) -> tuple[list[Path], list[Path]]:
    """Best-effort ``(protected_roots, protected_files)`` for a training package.

    The package directory itself is always protected. Lane roots, continuation
    source roots and absolute files that the manifests pin (trainer, config,
    initial policy, scenario panels) are added when a manifest can be read, so a
    report cannot land on evidence that lives beside rather than inside the
    package. Reads are nonmutating; unreadable manifests simply add nothing.
    """
    base = Path(target)
    roots, files = [base], []
    for name in ("resilient-manifest.json", "manifest.json"):
        manifest = _load_json_object(base / name)
        if manifest is None:
            continue
        files.extend(Path(p) for p in _manifest_files(manifest))
        continuation = manifest.get("continuation")
        if isinstance(continuation, dict) and isinstance(continuation.get("source_root"), str):
            roots.append(Path(continuation["source_root"]))
        for lane in manifest.get("lanes") if isinstance(manifest.get("lanes"), list) else []:
            if not isinstance(lane, dict) or not isinstance(lane.get("root"), str):
                continue
            roots.append(Path(lane["root"]))
            lane_manifest = _load_json_object(Path(lane["root"]) / "manifest.json")
            if lane_manifest is not None:
                files.extend(Path(p) for p in _manifest_files(lane_manifest))
    return roots, files


def _stage(path: Path, data: bytes) -> Path:
    handle, temp_name = tempfile.mkstemp(dir=os.fspath(path.parent), prefix=f".{path.name}.", suffix=".part")
    try:
        with os.fdopen(handle, "wb") as stream:
            stream.write(data)
            stream.flush()
            os.fsync(stream.fileno())
        if os.name != "nt":
            os.chmod(temp_name, 0o644)
    except BaseException:
        try:
            os.unlink(temp_name)
        except OSError:
            pass
        raise
    return Path(temp_name)


def _discard(path: Path | None) -> None:
    if path is not None:
        try:
            os.unlink(path)
        except OSError:
            pass


@contextlib.contextmanager
def _parent_handles(plan, created_dirs):
    """Pin Windows path components against rename/junction replacement throughout writes."""
    if os.name != "nt":
        raise ReportOutputError(["safe report publication requires Windows parent exclusion handles"])
    import ctypes
    from ctypes import wintypes as w
    kernel = ctypes.WinDLL("kernel32", use_last_error=True)
    kernel.CreateFileW.argtypes = [w.LPCWSTR,w.DWORD,w.DWORD,ctypes.c_void_p,w.DWORD,w.DWORD,w.HANDLE]
    kernel.CreateFileW.restype = w.HANDLE
    kernel.CloseHandle.argtypes = [w.HANDLE]
    kernel.GetFileInformationByHandleEx.argtypes = [w.HANDLE,ctypes.c_int,ctypes.c_void_p,w.DWORD]
    handles, held = [], set()
    try:
        for item in plan:
            parent = Path(os.path.abspath(item.requested)).parent
            for folder in [*reversed(parent.parents), parent]:
                key = _lexical(folder)
                if key in held:
                    continue
                if not os.path.lexists(folder):
                    try:
                        os.mkdir(folder)
                        created_dirs.append(folder)
                    except FileExistsError:
                        pass
                handle = kernel.CreateFileW(str(folder), 0x80000000, 3, None, 3, 0x02200000, None)
                if handle == ctypes.c_void_p(-1).value:
                    raise OSError(ctypes.get_last_error(), f"cannot pin directory: {folder}")
                handles.append(handle)
                class Attributes(ctypes.Structure):
                    _fields_ = [("attributes",w.DWORD),("tag",w.DWORD)]
                attrs = Attributes()
                if not kernel.GetFileInformationByHandleEx(handle,9,ctypes.byref(attrs),ctypes.sizeof(attrs)):
                    raise ctypes.WinError(ctypes.get_last_error())
                if attrs.attributes & _REPARSE_POINT or not attrs.attributes & 0x10:
                    raise ReportOutputError([f"output ancestor must be a non-reparse directory: {folder}"])
                held.add(key)
        yield
    finally:
        for handle in reversed(handles):
            kernel.CloseHandle(handle)


def _remove_owned(path, identity, digest, max_bytes, validate=None):
    """Delete only the exact, unchanged file while denying concurrent writers/renames."""
    from board_archives import locked_file, mark_delete
    with locked_file(path, delete=True) as (stream, kernel, handle):
        st = os.fstat(stream.fileno())
        data = stream.read(max_bytes + 1)
        if (st.st_dev, st.st_ino) != identity or hashlib.sha256(data).hexdigest() != digest:
            raise ReportOutputError([f"output changed; concurrent bytes retained: {path}"])
        if validate is not None:
            validate()
        mark_delete(kernel, handle)
    return data


def _publish_new(temp, target, expected_digest):
    """Link verified, write/rename-excluded bytes into a vacant destination."""
    from board_archives import locked_file
    with locked_file(temp) as (stream, _, _):
        data = stream.read(MAX_REPORT_BYTES + 1)
        if len(data) > MAX_REPORT_BYTES or hashlib.sha256(data).hexdigest() != expected_digest:
            raise ReportOutputError([f"staged report changed before publication: {target}"])
        st = os.fstat(stream.fileno())
        identity = (st.st_dev, st.st_ino)
        try:
            os.link(temp, target)
        except FileExistsError as exc:
            raise ReportOutputError([f"output appeared during publication: {target}"]) from exc
        except OSError as exc:
            raise ReportOutputError([f"create-only publication unavailable: {target}: {exc}"]) from exc
    return identity


def publish_reports(
    outputs: Sequence[tuple[str, os.PathLike | str | None, str | bytes]],
    *,
    protected_roots: Iterable[os.PathLike | str] = (),
    protected_files: Iterable[os.PathLike | str] = (),
    replace_existing: bool = False,
    max_bytes: int = MAX_REPORT_BYTES,
) -> list[Path]:
    """Validate, pin parents, stage bounded bytes, and publish without clobber races.

    Existing reports are removed through verified exclusion handles before
    create-only publication. A concurrent creator wins that gap. Ordinary failures
    restore originals only into vacant names; changed concurrent outputs are
    preserved with an explicit incomplete-rollback error. POSIX fails closed.
    """
    roots, files = list(protected_roots), list(protected_files)
    options = dict(protected_roots=roots, protected_files=files, replace_existing=replace_existing,
                   max_bytes=max_bytes)
    plan = check_destinations(outputs, **options)
    if not plan:
        return []
    created_dirs, staged, published, originals = [], [], [], []
    try:
        with _parent_handles(plan, created_dirs), contextlib.ExitStack() as backup_locks:
            backup_cleanup = []
            try:
                # Ancestors are now pinned; compare the planned physical paths again.
                fresh = check_destinations(outputs, **options)
                if [(p.resolved,p.identity,p.digest) for p in fresh] != [
                    (p.resolved,p.identity,p.digest) for p in plan
                ]:
                    raise ReportOutputError(["output changed while acquiring parent handles"])
                for item in plan:
                    staged.append((item, _stage(item.requested, item.data)))
                check_destinations(outputs, **options)
                for item, temp in staged:
                    if item.exists:
                        # Keep a durable backup before disposition-marking the original.
                        with open(item.requested, "rb") as stream:
                            backup_data = stream.read(max_bytes + 1)
                        if hashlib.sha256(backup_data).hexdigest() != item.digest:
                            raise ReportOutputError([f"output changed before replacement: {item.requested}"])
                        backup = _stage(item.requested, backup_data)
                        try:
                            from board_archives import locked_file
                            original, _, _ = backup_locks.enter_context(locked_file(backup))
                            if hashlib.sha256(original.read(max_bytes + 1)).hexdigest() != item.digest:
                                raise ReportOutputError([f"original backup changed: {backup}"])
                            _remove_owned(item.requested, item.identity, item.digest, max_bytes,
                                          validate=lambda: check_destinations(outputs, **options, _hash_existing=False))
                        except BaseException:
                            backup_cleanup.append(backup)
                            raise
                        originals.append((item, backup))
                    digest = hashlib.sha256(item.data).hexdigest()
                    identity = _publish_new(temp, item.requested, digest)
                    published.append((item, identity, digest))
            except BaseException as exc:
                errors = []
                for item, identity, digest in reversed(published):
                    try:
                        _remove_owned(item.requested, identity, digest, max_bytes)
                    except (OSError, ValueError) as rollback:
                        errors.append(str(rollback))
                for item, backup in reversed(originals):
                    try:
                        _publish_new(backup, item.requested, item.digest)
                    except (OSError, ValueError) as rollback:
                        errors.append(f"{rollback}; original retained at {backup}")
                    else:
                        backup_cleanup.append(backup)
                if errors:
                    raise ReportOutputError([f"publication failed: {exc}",
                                             "rollback incomplete; concurrent bytes retained: " + "; ".join(errors)]) from exc
                if isinstance(exc, ReportOutputError):
                    raise
                if isinstance(exc, OSError):
                    raise ReportOutputError([f"report publication failed and was rolled back: {exc}"]) from exc
                raise
            else:
                backup_cleanup.extend(backup for _, backup in originals)
            finally:
                backup_locks.close()
                for backup in backup_cleanup:
                    _discard(backup)
                for _, temp in staged:
                    _discard(temp)
    except OSError as exc:
        raise ReportOutputError([f"cannot protect output parents: {exc}"]) from exc
    finally:
        for folder in reversed(created_dirs):
            try:
                os.rmdir(folder)
            except OSError:
                pass
    return [item.requested for item in plan]
