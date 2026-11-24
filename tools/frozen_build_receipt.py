"""Locate and normalize frozen trainer build receipts without mutating source builds."""
from __future__ import annotations

import copy
import hashlib
from pathlib import Path

RECEIPT_ARTIFACT = 'ach-train.exe'
FROZEN_SOURCE = 'frozen-source'
_FNV_OFFSET = 0xcbf29ce484222325
_FNV_PRIME = 0x100000001b3
_FNV_MASK = (1 << 64) - 1
_SOURCE_SUFFIXES = ('.rs', '.html', '.js', '.css')
_SOURCE_NAMES = ('Cargo.toml', 'Cargo.lock')


def source_identity(source_root: Path) -> dict[str, str]:
    """Compute the fnv1a64-path-and-content-v1 identity over frozen ach and minibar trees."""
    root = Path(source_root)
    result = {'algorithm': 'fnv1a64-path-and-content-v1'}
    for label in ('ach', 'minibar'):
        base = root / label
        if not base.is_dir():
            raise ValueError(f'frozen source tree is missing {label!r}: {base}')
        rows = []
        for child in ('src', 'crates', 'Cargo.toml', 'Cargo.lock'):
            item = base / child
            if not item.exists():
                continue
            candidates = item.rglob('*') if item.is_dir() else (item,)
            for path in candidates:
                if path.is_file() and (path.suffix in _SOURCE_SUFFIXES or path.name in _SOURCE_NAMES):
                    rows.append((path.relative_to(base).as_posix(), path.read_bytes()))
        if not rows:
            raise ValueError(f'frozen source tree has no source files for {label!r}: {base}')
        value = _FNV_OFFSET
        for rel_path, data in sorted(rows):
            for byte in rel_path.encode('utf-8') + b'\0' + data + b'\0':
                value = ((value ^ byte) * _FNV_PRIME) & _FNV_MASK
        result[label] = f'{value:016x}'
    return result


def locate_receipt(trainer: Path, explicit: Path | None = None) -> Path:
    """Resolve explicit receipt, standard build-receipt.json, or frozen-board receipt.json."""
    if explicit is not None:
        return Path(explicit)
    build_dir = Path(trainer).resolve().parent.parent
    standard = build_dir / 'build-receipt.json'
    if standard.is_file():
        return standard
    frozen_board = build_dir / 'receipt.json'
    if frozen_board.is_file():
        return frozen_board
    return standard


def _resolve_frozen_source_root(receipt: dict, receipt_path: Path, rows: list, source_root: Path | None) -> Path:
    if source_root is not None:
        return Path(source_root).resolve()
    closure_root = receipt.get('source_closure_root')
    if isinstance(closure_root, str) and closure_root:
        return Path(closure_root).resolve()
    for row in rows:
        parts = Path(row['path']).parts
        if FROZEN_SOURCE in parts:
            idx = parts.index(FROZEN_SOURCE)
            return Path(*parts[:idx + 1]).resolve()
    return (Path(receipt_path).resolve().parent / FROZEN_SOURCE).resolve()


def normalize_receipt(
    receipt,
    receipt_path: Path,
    trainer_sha: str,
    *,
    source_root: Path | None = None,
    strict_artifacts: bool = False,
) -> tuple[dict, str]:
    """Validate and normalize standard build-receipt.json or frozen-board receipt.json."""
    if isinstance(receipt, dict) and 'artifacts' not in receipt and isinstance(receipt.get('executables'), dict):
        exe = receipt['executables'].get('ach-train')
        if not isinstance(exe, dict) or exe.get('sha256') != trainer_sha:
            raise ValueError('trainer differs from its build receipt')
        rows = receipt.get('sources')
        if not isinstance(rows, list) or not rows:
            raise ValueError('build receipt lists no sources')
        for row in rows:
            if not isinstance(row, dict) or not isinstance(row.get('path'), str) or not isinstance(row.get('sha256'), str):
                raise ValueError('build receipt source row is malformed')
        raw_identity = receipt.get('build_identity')
        if isinstance(raw_identity, dict) and raw_identity:
            identity = copy.deepcopy(raw_identity)
        else:
            frozen_root = _resolve_frozen_source_root(receipt, receipt_path, rows, source_root)
            if not (frozen_root / 'ach').is_dir() or not (frozen_root / 'minibar').is_dir():
                if source_root is None:
                    raise ValueError(
                        'build source is missing (moved or deleted?): '
                        + str(frozen_root)
                        + '; supply --source-root if the frozen-source tree was relocated'
                    )
            identity = source_identity(frozen_root)
        normalized = dict(
            format='ach-normalized-frozen-board-receipt-v1',
            source_receipt_path=str(Path(receipt_path).resolve()),
            source_receipt_status=receipt.get('status'),
            build_identity=identity,
            artifacts={
                RECEIPT_ARTIFACT: dict(
                    path=str(exe.get('path', '')),
                    sha256=trainer_sha,
                )
            },
            sources=[dict(path=row['path'], sha256=row['sha256']) for row in rows],
            compiler_receipt=receipt.get('compiler_receipt'),
            scope='normalized from immutable frozen-board receipt.json without mutating source build',
        )
        return normalized, 'frozen-board-receipt'

    artifacts = receipt.get('artifacts') if isinstance(receipt, dict) else None
    if strict_artifacts:
        if not isinstance(artifacts, dict) or set(artifacts) != {RECEIPT_ARTIFACT}:
            raise ValueError('build receipt must declare exactly the ' + RECEIPT_ARTIFACT + ' artifact')
    else:
        if not isinstance(artifacts, dict) or RECEIPT_ARTIFACT not in artifacts:
            raise ValueError('build receipt must declare the ' + RECEIPT_ARTIFACT + ' artifact')
    artifact_entry = artifacts[RECEIPT_ARTIFACT]
    if not isinstance(artifact_entry, dict) or artifact_entry.get('sha256') != trainer_sha:
        raise ValueError('trainer differs from its build receipt')
    return receipt, 'build-receipt'
