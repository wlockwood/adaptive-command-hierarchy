#!/usr/bin/env python3
"""ACH-1199: offline preparation of a diverse opening curriculum (6 train, 2 selection, 2 held-out whole layouts).

Pure generation through the existing `tools/opening_layouts.py` (its real `generate_layouts` / `verify_manifest`; no
independent generator, no edit to it). ``check`` computes the plan in memory and writes nothing; ``prepare`` writes a NEW
directory only after the plan, the resolved input closure and the reproduction check all agree. It emits a native
qualification REQUEST list covering every orientation, and it never writes, templates or implies a qualification
receipt: only root can produce one from real native results. Nothing here runs Cargo, a World, a native process, a
preview or an optimizer, and held-out layouts are never given a score.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import sys
import tempfile

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import opening_layouts as layouts  # noqa: E402

SPEC_FORMAT = "opening-curriculum-spec"
REQUESTS_FORMAT = "opening-curriculum-qualification-requests"
COUNT_KEYS = ("train", "selection", "held_out", "seeds_per_layout")
CAP_KEYS = ("max_wall_seconds", "per_call_timeout_seconds", "max_output_bytes", "min_free_bytes")
NATIVE_KEYS = ("opening_executable", "paths_executable", "caps", "source_hashes")
# The wind regimes every accepted curriculum must cover (the ACH-1194 plan); a spec may require more, never fewer.
MANDATORY_WIND_REGIMES = ("high-wind", "no-wind", "variable-wind")
# The generator's hard seed bound (opening_layouts._check_inputs), so an oversized seed is refused here, not mid-plan.
MAX_SEED = 2**31 - 1
# Fields stripped before comparing a generated manifest with the planned one (added only when files are written).
WRITE_TIME_KEYS = ("files", "manifest_body_sha256")


class CurriculumRefused(ValueError):
    def __init__(self, problems):
        self.problems = list(problems)
        super().__init__("; ".join(self.problems))


def sha256_file(path):
    digest = hashlib.sha256()
    with Path(path).open("rb") as stream:
        for block in iter(lambda: stream.read(1 << 20), b""):
            digest.update(block)
    return digest.hexdigest()


def canonical(value):
    return json.dumps(value, sort_keys=True, indent=2, allow_nan=False) + chr(10)


def read_snapshot(path):
    """Read a JSON file ONCE: the parsed value and the sha256 of exactly the bytes that were parsed."""
    data = Path(path).read_bytes()

    def refuse(token):
        raise ValueError(f"non-finite JSON constant {token} in {path}")
    return json.loads(data.decode("utf-8-sig"), parse_constant=refuse), hashlib.sha256(data).hexdigest()


def _hex64(value):
    return isinstance(value, str) and len(value) == 64 and all(c in "0123456789abcdef" for c in value)


def _pin(entry, label, problems, *, executable=False):
    if not (isinstance(entry, dict) and set(entry) == {"path", "sha256"}):
        problems.append(f"{label} needs {{path, sha256}}")
        return None
    path = Path(entry["path"]) if isinstance(entry["path"], str) and entry["path"] else None
    if not (path and path.is_absolute() and _hex64(entry["sha256"])):
        problems.append(f"{label}: absolute path and pinned 64-hex sha256 required")
    elif not path.is_file():
        problems.append(f"{label}: {path} does not exist")
    elif sha256_file(path) != entry["sha256"]:
        problems.append(f"{label}: bytes differ from the pinned sha256")
    elif executable and any(part.lower() == "target" for part in (*path.parts, *path.resolve().parts)):
        problems.append(f"{label}: a mutable Cargo target executable is refused; freeze a copy")
    else:
        return {"path": str(path.resolve()), "sha256": entry["sha256"]}
    return None


def referenced_paths(document):
    """The path fields the generator's source schema actually reads from a scenario/arm JSON document.

    Bounded to that schema on purpose: catalog_path and map_path at the top level, and the wind contract where the
    real scenarios put it, adaptive_energy.wind_contract_path (opening_layouts.py reads exactly these)."""
    if not isinstance(document, dict):
        return []
    found = [document.get(key) for key in ("catalog_path", "map_path")]
    energy = document.get("adaptive_energy")
    found.append(energy.get("wind_contract_path") if isinstance(energy, dict) else None)
    return [value for value in found if isinstance(value, str)]


def input_closure(cfg, root=None):
    """Every repository file the normalized source config reads, transitively through the scenario/arm JSON paths.

    Identities are the resolved repository-relative posix path, so an alias cannot bypass equality. Anything outside
    the repository, missing or unreadable refuses: general recursion over arbitrary external sources is NOT supported."""
    root = Path(root or layouts.ROOT).resolve()
    pending = [regime["scenario"] for regime in cfg["wind_regimes"]]
    pending.append(cfg["reference_scenario"])
    pending.extend(cfg["arm_sources"].values())
    closure, seen, problems = {}, set(), []

    def identity(text, base):
        path = Path(text)
        return ((path if path.is_absolute() else Path(base) / path).resolve())

    def add(path):
        try:
            relative = path.relative_to(root).as_posix()
        except ValueError:
            problems.append(f"{path} is outside the repository; the closure supports repository inputs only")
            return None
        if not path.is_file():
            problems.append(f"{relative} is missing")
            return None
        closure[relative] = sha256_file(path)
        return relative

    while pending:
        path = identity(pending.pop(), root)
        if path in seen:
            continue
        seen.add(path)
        if add(path) is None or path.suffix != ".json":
            continue
        try:
            document = read_snapshot(path)[0]
        except (ValueError, OSError) as error:
            problems.append(f"{path.name} is unreadable JSON: {error}")
            continue
        pending.extend(str(identity(target, path.parent)) for target in referenced_paths(document))
    add(identity(cfg["movement_profiles"], root))
    if problems:
        raise CurriculumRefused([f"resolved input closure: {item}" for item in problems])
    return dict(sorted(closure.items()))


def validate_spec(spec):
    problems = []
    allowed = {"format", "schema_version", "label", "seed", "counts", "source_config", "pinned_inputs",
               "required_wind_regimes", "native"}
    if not isinstance(spec, dict) or spec.get("format") != SPEC_FORMAT or spec.get("schema_version") != 1:
        return None, [f"spec must be a {SPEC_FORMAT} schema 1 object"]
    problems += [f"unknown spec field {k}" for k in sorted(set(spec) - allowed)]
    if not (isinstance(spec.get("label"), str) and spec["label"].strip()):
        problems.append("label is required")
    if type(spec.get("seed")) is not int or not 0 <= spec["seed"] <= MAX_SEED:
        problems.append(f"seed must be an integer in [0, {MAX_SEED + 1}) (the generator's bound)")
    counts = spec.get("counts")
    if not (isinstance(counts, dict) and set(counts) == set(COUNT_KEYS)
            and all(type(counts[k]) is int and counts[k] >= 1 for k in COUNT_KEYS)):
        problems.append(f"counts must define positive integers for exactly {list(COUNT_KEYS)}")
    regimes = spec.get("required_wind_regimes")
    if not (isinstance(regimes, list) and regimes and all(isinstance(r, str) for r in regimes)):
        problems.append("required_wind_regimes must list the wind regimes every curriculum must cover")
    elif not set(MANDATORY_WIND_REGIMES) <= set(regimes):
        problems.append(f"required_wind_regimes must include {list(MANDATORY_WIND_REGIMES)}; a spec may add regimes, not drop them")
    pins = spec.get("pinned_inputs")
    if pins is not None and not (isinstance(pins, dict) and all(isinstance(k, str) and _hex64(v) for k, v in pins.items())):
        problems.append("pinned_inputs must map repository-relative paths to 64-hex sha256 digests")
    native = spec.get("native") if isinstance(spec.get("native"), dict) else {}
    problems += [f"unknown native field {k}" for k in sorted(set(native) - set(NATIVE_KEYS))]
    resolved_native = {"opening_executable": _pin(native.get("opening_executable"), "native.opening_executable", problems, executable=True),
                       "paths_executable": _pin(native.get("paths_executable"), "native.paths_executable", problems, executable=True)}
    caps = native.get("caps")
    if not (isinstance(caps, dict) and set(caps) == set(CAP_KEYS) and all(type(caps[k]) is int and caps[k] >= 0 for k in CAP_KEYS)
            and caps["max_wall_seconds"] >= 1 and caps["per_call_timeout_seconds"] >= 1):
        problems.append(f"native.caps must define exactly {list(CAP_KEYS)} as non-negative integers (timeouts >= 1)")
    sources = native.get("source_hashes")
    if not (isinstance(sources, list) and sources):
        problems.append("native.source_hashes must list the pinned source files of the frozen build")
    else:
        for index, entry in enumerate(sources):
            _pin(entry, f"native.source_hashes[{index}]", problems)
    source_config = None
    if spec.get("source_config") is not None:
        entry = _pin(spec["source_config"], "source_config", problems)
        if entry:
            source_config = Path(entry["path"])
    return {"native": resolved_native, "caps": caps, "source_config": source_config}, problems


class Snapshot:
    """Everything decided at planning time. Preparation publishes ONLY a bundle that equals this."""

    def __init__(self, **fields):
        self.__dict__.update(fields)


def load_spec(path):
    """The spec is read once; every later use (including its recorded hash) refers to these exact bytes."""
    document, digest = read_snapshot(path)
    return document, digest


def plan(spec, spec_sha256=None, *, layout_output=None):
    """Compute an in-memory snapshot at its actual future layout path.

    Config bytes contain generator-authored paths relative to this output. A
    check with no target uses a nonwritten diagnostic path; prepare supplies its
    exact stage/layouts path so different Windows drives cannot change the plan.
    """
    resolved, problems = validate_spec(spec)
    if problems:
        raise CurriculumRefused(problems)
    source_sha = None
    try:
        if resolved["source_config"] is not None:
            # One read: the pin is compared with the SAME bytes that are parsed and normalized.
            raw, source_sha = read_snapshot(resolved["source_config"])
            if source_sha != spec["source_config"]["sha256"]:
                raise CurriculumRefused(["source_config bytes changed after validation"])
            cfg = layouts._normalize_source(raw, resolved["source_config"].resolve().parent)
        else:
            cfg = layouts._normalize_source(None)
        closure = input_closure(cfg)
    except CurriculumRefused:
        raise
    except (ValueError, KeyError, TypeError, AttributeError, OSError) as error:
        raise CurriculumRefused([f"source configuration does not resolve: {error!r}"]) from error
    pins = spec.get("pinned_inputs")
    if pins is not None:
        drift = sorted(p for p in set(pins) | set(closure) if pins.get(p) != closure.get(p))
        if drift:
            raise CurriculumRefused([f"resolved input closure differs from pinned_inputs: {drift}"])
    counts = dict(spec["counts"])
    bounds = cfg["bounds"]
    capacity = []
    for split in ("train", "selection", "held_out"):
        if counts[split] > bounds["max_per_split"]:
            capacity.append(f"{split}={counts[split]} exceeds max_per_split {bounds['max_per_split']}")
    total = counts["train"] + counts["selection"] + counts["held_out"]
    if total > bounds["max_layouts_total"]:
        capacity.append(f"{total} whole layouts exceed max_layouts_total {bounds['max_layouts_total']}")
    if counts["seeds_per_layout"] > bounds["max_seeds_per_layout"]:
        capacity.append(f"seeds_per_layout {counts['seeds_per_layout']} exceeds {bounds['max_seeds_per_layout']}")
    if capacity:
        raise CurriculumRefused([f"pool capacity: {item}; counts are never silently reduced" for item in capacity])
    try:
        manifest, files = layouts._plan(cfg, spec["seed"], counts,
            Path(layout_output) if layout_output is not None else Path(tempfile.gettempdir()) / "ach-1199-not-written")
    except (ValueError, KeyError) as error:
        raise CurriculumRefused([f"pool capacity or geometry: the generator cannot produce these counts ({error})"]) from error
    problems = check_composition(manifest, counts, spec["required_wind_regimes"])
    consumed = {item["path"]: item["sha256"] for item in manifest["inputs"]}
    for path, digest in sorted(consumed.items()):
        if path not in closure:
            problems.append(f"the generator read {path}, which the preparer's closure did not resolve")
        elif closure[path] != digest:
            problems.append(f"{path}: the generator consumed different bytes than the closure hashed")
    if problems:
        raise CurriculumRefused(problems)
    return Snapshot(cfg=cfg, manifest=manifest, files=files, closure=closure, consumed=consumed, resolved=resolved,
                    spec_sha256=spec_sha256, source_config_sha256=source_sha, counts=counts)


def check_composition(manifest, counts, required_regimes):
    problems = []
    whole = manifest["whole_layouts"]
    for split in ("train", "selection", "held_out"):
        got = sum(1 for w in whole if w["split"] == split)
        if got != counts[split]:
            problems.append(f"{split}: {got} whole layouts produced, {counts[split]} requested")
    if len(manifest["layouts"]) != 2 * len(whole):
        problems.append("every whole layout must have exactly two orientations")
    for w in whole:
        if len(w["orientations"]) != 2:
            problems.append(f"{w['layout_id']} lacks both mates")
    present = {w["wind"]["regime"] for w in whole}
    missing = sorted(set(required_regimes) - present)
    if missing:
        problems.append(f"wind regimes not covered: {missing}")
    problems += [f"split leakage: {p}" for p in layouts.check_split_leakage(manifest)]
    return problems


def qualification_requests(manifest, spec, resolved, manifest_sha256):
    """One static-path request and one World request for EVERY orientation, held-out included.

    The executor's preflight demands the AR-04/AR-05/AR-06 receipt for the learning, selection and held-out splits
    alike (`opening_pilot_executor.SPLIT_MAP`). Held-out requests are geometry/egress VALIDITY checks only: nothing
    about a held-out layout's economy, combat or temporal behaviour may be read, selected on or optimized against."""
    by_id = {o["id"]: o for o in manifest["layouts"]}
    requests = []
    for w in manifest["whole_layouts"]:
        for oid in w["orientations"]:
            record = by_id[oid]
            base = {"orientation_id": oid, "layout_id": w["layout_id"], "split": w["split"],
                    "config": record["configs"]["rolling"]["path"], "arm": "rolling", "seed": w["episode_seeds"][0],
                    "purpose": "layout_qualification_validity"}
            if w["split"] == "held_out":
                base["fitness_access"] = "forbidden"
            requests.append(dict(base, kind="static_path", executable="paths_executable",
                                 checks=["AR-05 pure reachability versus native pathing to every metal node"]))
            requests.append(dict(base, kind="world_run", executable="opening_executable",
                                 checks=["AR-04 load", "AR-06 no rejected orders, site-admission failures or egress stalls"]))
    world = sum(1 for r in requests if r["kind"] == "world_run")
    static = sum(1 for r in requests if r["kind"] == "static_path")
    return {
        "format": REQUESTS_FORMAT, "schema_version": 1, "label": spec["label"],
        "layout_manifest": {"path": "layouts/manifest.json", "sha256": manifest_sha256},
        "native": {"opening_executable": resolved["native"]["opening_executable"],
                   "paths_executable": resolved["native"]["paths_executable"], "caps": resolved["caps"],
                   "source_hashes": spec["native"]["source_hashes"]},
        "caps": {"static_path_checks": static, "world_runs": world, "captures": 0, "concurrent_native_children": 1,
                 "retries": 0},
        "held_out_policy": "held-out layouts are qualified for geometry and egress validity only (static path and one "
                           "World run each); no economy, combat or temporal score is read and a held-out layout is "
                           "never used for selection, fitness or optimization",
        "requests": requests,
        "qualification_receipt": "NONE. This list is a request. Only root produces a layout qualification receipt from real "
                                 "native results; this tool never writes, templates or implies one."}


def check(spec_path):
    """Read-only: computes the whole plan in memory. Returns a report; never writes."""
    try:
        spec, spec_sha = load_spec(spec_path)
        snap = plan(spec, spec_sha)
    except CurriculumRefused as error:
        return {"ready": False, "missing": error.problems}
    except (OSError, ValueError, AttributeError, TypeError) as error:
        return {"ready": False, "missing": [f"spec unreadable or malformed: {error!r}"]}
    manifest = snap.manifest
    requests = qualification_requests(manifest, spec, snap.resolved, "0" * 64)
    return {"ready": True, "missing": [], "whole_layouts": len(manifest["whole_layouts"]),
            "orientations": len(manifest["layouts"]), "caps": requests["caps"], "input_closure_files": len(snap.closure),
            "families_by_split": {s: sorted({w["family_id"] for w in manifest["whole_layouts"] if w["split"] == s})
                                  for s in ("train", "selection", "held_out")}}


def _body(manifest):
    return {k: v for k, v in manifest.items() if k not in WRITE_TIME_KEYS}


def prepare(spec_path, out_dir):
    out = Path(out_dir).resolve()
    if out.exists():
        raise FileExistsError(f"{out} already exists; preparation writes a NEW directory")
    stage = out.with_name(out.name + ".partial")
    if stage.exists():
        raise FileExistsError(f"{stage} is left over from an interrupted preparation; remove it deliberately")
    spec, spec_sha = load_spec(spec_path)
    snap = plan(spec, spec_sha, layout_output=stage / "layouts")
    try:
        stage.mkdir(parents=True)
        # The planned in-memory normalized config is passed as a dict: the generator cannot reopen a mutable path.
        manifest = layouts.generate_layouts(snap.cfg, stage / "layouts", spec["seed"], dict(spec["counts"]))
        problems = layouts.verify_manifest(stage / "layouts" / "manifest.json")
        if problems:
            raise CurriculumRefused([f"generated bundle does not reproduce: {p}" for p in problems])
        # What was generated must be exactly what was planned, composition and consumed inputs included.
        first_file_difference = next((relative for relative, expected_bytes in sorted(snap.files.items())
            if not (stage / "layouts" / relative).is_file()
            or (stage / "layouts" / relative).read_bytes() != expected_bytes), None)
        if first_file_difference is not None:
            raise CurriculumRefused([f"the generated bundle differs from the planned snapshot: file bytes changed at "
                                     f"{first_file_difference}; nothing kept"])
        if _body(manifest) != _body(snap.manifest):
            raise CurriculumRefused(["the generated bundle differs from the planned snapshot (config, inputs or "
                                     "composition changed between planning and generation); nothing kept"])
        problems = check_composition(manifest, snap.counts, spec["required_wind_regimes"])
        if problems:
            raise CurriculumRefused(problems)
        if input_closure(snap.cfg) != snap.closure:
            raise CurriculumRefused(["an input changed between planning and generation (snapshot drift); nothing kept"])
        # Identities the generator cannot see: the spec, the source-config file and the pinned native artifacts.
        if sha256_file(spec_path) != spec_sha:
            raise CurriculumRefused(["the spec file changed during preparation; nothing kept"])
        if spec.get("source_config") is not None and sha256_file(spec["source_config"]["path"]) != snap.source_config_sha256:
            raise CurriculumRefused(["the source_config file changed during preparation; nothing kept"])
        _, late = validate_spec(spec)
        if late:
            raise CurriculumRefused([f"a pinned artifact changed during preparation: {item}" for item in late])
        manifest_sha = sha256_file(stage / "layouts" / "manifest.json")
        requests = qualification_requests(manifest, spec, snap.resolved, manifest_sha)
        (stage / "qualification-requests.json").write_bytes(canonical(requests).encode("utf-8"))
        summary = {"format": "opening-curriculum-manifest", "schema_version": 1, "label": spec["label"],
                   "spec_sha256": spec_sha, "source_config_sha256": snap.source_config_sha256,
                   "layout_manifest_sha256": manifest_sha, "seed": spec["seed"], "counts": spec["counts"],
                   "input_closure_sha256": snap.closure, "consumed_inputs_sha256": snap.consumed,
                   "requests_sha256": sha256_file(stage / "qualification-requests.json"), "caps": requests["caps"],
                   "not_claimed": "unqualified proposal; no native check has run; no outcome or score exists"}
        (stage / "curriculum-manifest.json").write_bytes(canonical(summary).encode("utf-8"))
    except BaseException:
        shutil.rmtree(stage, ignore_errors=True)
        raise
    os.replace(stage, out)
    return summary


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest="verb", required=True)
    p = sub.add_parser("check")
    p.add_argument("--spec", type=Path, required=True)
    p = sub.add_parser("prepare")
    p.add_argument("--spec", type=Path, required=True)
    p.add_argument("--out", type=Path, required=True)
    args = parser.parse_args(argv)
    try:
        if args.verb == "check":
            report = check(args.spec)
            print(json.dumps(report, indent=2))
            return 0 if report["ready"] else 2
        print(json.dumps(prepare(args.spec, args.out), indent=2))
        return 0
    except CurriculumRefused as error:
        print("refused:" + chr(10) + "  " + (chr(10) + "  ").join(error.problems), file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.exit(main())
