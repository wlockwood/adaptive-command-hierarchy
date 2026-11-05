"""Archive exact opening capture bytes and export a sparse decision history.

Never runs a simulation or changes the source directory. Retained decision
records and all non-decision JSON values remain unchanged. Raw originals are
preserved in verified streaming gzip archives, including the original HTML.
"""
import argparse
import gzip
import hashlib
import json
import math
from pathlib import Path
import shutil
import struct
import tempfile

ROUTINE_EVENTS = frozenset(("mission_report", "formation_execution", "command_proposals"))
REQUIRED = ("replay.json", "replay.html", "result.json", "manifest.json", "scenario.json")
RAW = ("replay.json", "replay.html", "result.json")
CHUNK = 1024 * 1024
STRING_IDS = frozenset(("job", "builder", "project", "frame", "unit"))
POINT_FIELDS = frozenset(("center", "rally", "anchor", "position", "pre_step_position", "destination"))
REGION_FIELDS = frozenset(("region", "objective_region", "assembly_region"))
REPORT_FIELDS = ("status", "terminal_reason", "reason", "kind", "blocker", "recommended", "feasibility", "basis")


def canonical(value):
    return json.dumps(value, sort_keys=True, separators=(",", ":"), allow_nan=False)


def report_object(value):
    return (isinstance(value, dict) and
            {"mission", "status", "kind", "feasibility", "basis"}.issubset(value) and
            mission_key(value["mission"]) is not None)


def float32(value):
    if type(value) not in (int, float):
        raise ValueError("schema f32 field requires a numeric value")
    try:
        result = struct.unpack("!f", struct.pack("!f", value))[0]
    except (OverflowError, struct.error) as error:
        raise ValueError("schema f32 field is out of range") from error
    if not math.isfinite(result):
        raise ValueError("schema f32 field must be finite")
    return result


def normalize_capture_semantics(value, path=()):
    # Only known core schema f32 fields are quantized. In particular ResourceAmount
    # and feedback.production progress remain exact f64. This is not an epsilon
    # comparison or rounding of arbitrary replay numbers.
    if isinstance(value, dict):
        point = bool(path) and path[-1] in POINT_FIELDS and set(value) == {"x", "z"}
        region = (bool(path) and path[-1] in REGION_FIELDS and set(value) == {"center", "radius"}
                  and isinstance(value["center"], dict) and set(value["center"]) == {"x", "z"})
        report = report_object(value)
        squad = {"squad", "assignment"}.issubset(value) and mission_key(value["assignment"]) is not None
        normalized = {}
        for key, child in value.items():
            if key in STRING_IDS and type(child) is int and child >= 0:
                normalized[key] = str(child)
            elif ((point and key in ("x", "z")) or (region and key == "radius")
                  or (report and key == "progress") or (squad and key == "quality")):
                normalized[key] = float32(child)
            else:
                normalized[key] = normalize_capture_semantics(child, path + (key,))
        return normalized
    if isinstance(value, list):
        return [normalize_capture_semantics(child, path + (index,)) for index, child in enumerate(value)]
    return value


def trace_identity(records):
    if not isinstance(records, list):
        raise ValueError("decisions must be an array")
    digest = hashlib.sha256()
    for record in records:
        digest.update(canonical(normalize_capture_semantics(record)).encode("utf-8"))
        digest.update(b"\n")
    return digest.hexdigest()


def walk(value, path=()):
    if isinstance(value, dict):
        yield path, value
        for key, child in value.items():
            yield from walk(child, path + (key,))
    elif isinstance(value, list):
        for index, child in enumerate(value):
            yield from walk(child, path + (index,))


def mission_key(mission):
    if not isinstance(mission, dict) or "id" not in mission or "revision" not in mission:
        return None
    return str(mission["id"]), str(mission["revision"])


def report_event_signature(event):
    detail = event.get("detail")
    if isinstance(detail, str):
        try:
            detail = json.loads(detail, parse_constant=reject_constant, parse_float=finite_float,
                                object_pairs_hook=unique_object)
        except (ValueError, TypeError):
            detail = None
    if report_object(detail) and mission_key(detail["mission"]) == mission_key(event.get("mission")):
        return canonical({"parsed_report": {key: detail.get(key) for key in REPORT_FIELDS}})
    # Unknown or non-report detail stays conservative: every actual detail
    # change retains its record, rather than assuming it is only progress.
    return canonical({key: event.get(key) for key in ("detail", "status", "reason", "terminal_reason")})


def compact_decisions(records):
    if not isinstance(records, list):
        raise ValueError("decisions must be an array")
    kept, seen_sides, ownership, reports = [], set(), {}, {}
    for record in records:
        if not isinstance(record, dict):
            raise ValueError("each decision must be an object")
        tick, side = record.get("tick"), record.get("side")
        if type(tick) is not int or tick < 0 or type(side) is not int or side not in (0, 1):
            raise ValueError("decision requires a nonnegative integer tick and side 0 or 1")
        retain = side not in seen_sides or tick % 30 == 0
        seen_sides.add(side)
        # Inspect nested team/platoon decisions too; retaining a parent record
        # preserves every byte-equivalent JSON value inside that decision.
        for path, node in walk(record):
            if any(isinstance(node.get(key), list) and node[key] for key in ("issued", "deferred", "order_acks", "closures", "transfers")):
                retain = True
            feedback = node.get("feedback")
            if isinstance(feedback, dict) and any(feedback.values()):
                retain = True
            if "ownership" in node:
                key = (side, path)
                value = canonical(node["ownership"])
                if ownership.get(key) != value:
                    retain = True
                ownership[key] = value
            current_reports = {}
            for report in node.get("reports", []) if isinstance(node.get("reports"), list) else []:
                key = mission_key(report.get("mission")) if isinstance(report, dict) else None
                if key is None:
                    retain = True
                    continue
                key = (side, path, "report", key)
                value = canonical({k: report.get(k) for k in REPORT_FIELDS})
                current_reports.setdefault(key, set()).add(value)
            for key, values in current_reports.items():
                if reports.get(key) != values:
                    retain = True
                reports[key] = values
            for field in ("events", "operations"):
                events = node.get(field)
                if not isinstance(events, list):
                    continue
                for event in events:
                    if not isinstance(event, dict) or event.get("event") not in ROUTINE_EVENTS:
                        retain = True
                    elif event["event"] == "mission_report":
                        key = mission_key(event.get("mission"))
                        if key is None:
                            retain = True
                            continue
                        key = (side, "event", key)
                        value = report_event_signature(event)
                        if reports.get(key) != value:
                            retain = True
                        reports[key] = value
        if retain:
            kept.append(record)
    return kept


def reject_constant(value):
    raise ValueError("nonfinite JSON number: " + value)


def finite_float(value):
    parsed = float(value)
    if not math.isfinite(parsed):
        raise ValueError("nonfinite JSON number: " + value)
    return parsed


def unique_object(pairs):
    result = {}
    for key, value in pairs:
        if key in result:
            raise ValueError("duplicate JSON key: " + key)
        result[key] = value
    return result


def load_json(path):
    with path.open("r", encoding="utf-8-sig") as stream:
        value = json.load(stream, parse_constant=reject_constant, parse_float=finite_float,
                          object_pairs_hook=unique_object)
    if not isinstance(value, dict):
        raise ValueError(path.name + " must contain an object")
    return value


def identity(path):
    digest, size = hashlib.sha256(), 0
    with path.open("rb") as source:
        for chunk in iter(lambda: source.read(CHUNK), b""):
            digest.update(chunk)
            size += len(chunk)
    return dict(sha256=digest.hexdigest(), bytes=size)


def archive_verified(source, destination, expected):
    digest, size = hashlib.sha256(), 0
    with source.open("rb") as raw, destination.open("xb") as output:
        with gzip.GzipFile(filename="", fileobj=output, mode="wb", compresslevel=6, mtime=0) as compressed:
            for chunk in iter(lambda: raw.read(CHUNK), b""):
                compressed.write(chunk)
                digest.update(chunk)
                size += len(chunk)
    actual = dict(sha256=digest.hexdigest(), bytes=size)
    if actual != expected:
        raise ValueError("source changed during archival: " + source.name)
    verified, restored = hashlib.sha256(), 0
    with gzip.open(destination, "rb") as decompressed:
        for chunk in iter(lambda: decompressed.read(CHUNK), b""):
            verified.update(chunk)
            restored += len(chunk)
    if verified.hexdigest() != actual["sha256"] or restored != size:
        raise ValueError("archive round-trip verification failed: " + source.name)
    return dict(actual, archive="archive/" + destination.name,
                compressed_bytes=destination.stat().st_size, archive_sha256=identity(destination)["sha256"], verified=True)


def write_json(path, value):
    with path.open("x", encoding="utf-8", newline="\n") as stream:
        json.dump(value, stream, allow_nan=False, ensure_ascii=False, separators=(",", ":"))
        stream.write("\n")


def compact_run(run, out):
    run, out = Path(run).resolve(), Path(out).absolute()
    resolved_out = out.resolve()
    if out.exists() or out.is_symlink():
        raise FileExistsError("output must be a new absent directory")
    if resolved_out == run or run in resolved_out.parents or resolved_out in run.parents:
        raise ValueError("output must be separate from the source run")
    if not run.is_dir() or not out.parent.is_dir():
        raise ValueError("source and output parent directories must exist")
    for name in REQUIRED:
        if not (run / name).is_file():
            raise ValueError("incomplete capture; missing " + name)
    source_identity = {name: identity(run / name) for name in REQUIRED}
    # Result duplicates the full trace. Drop that parsed copy before loading
    # replay so both large decision arrays need not stay resident together.
    result = load_json(run / "result.json")
    if not isinstance(result.get("decisions"), list):
        raise ValueError("result.json requires its original decisions array")
    duplicate = result.pop("decisions")
    result_decisions, result_trace_identity = len(duplicate), trace_identity(duplicate)
    del duplicate
    manifest = load_json(run / "manifest.json")
    scenario = load_json(run / "scenario.json")
    del manifest, scenario  # Their exact original bytes are copied below.
    replay = load_json(run / "replay.json")
    opening = replay.get("opening")
    if (replay.get("schema_version") != 1 or replay.get("capture_mode") != "live_native_pass"
            or not isinstance(replay.get("frames"), list) or not isinstance(opening, dict)
            or not isinstance(opening.get("samples"), list) or not isinstance(opening.get("events"), list)):
        raise ValueError("not a complete supported opening replay")
    decisions = replay.get("decisions")
    if not isinstance(decisions, list):
        raise ValueError("replay.json requires its original decisions array")
    original_count = len(decisions)
    if original_count != result_decisions or trace_identity(decisions) != result_trace_identity:
        raise ValueError("replay and result decision histories differ beyond native ID/schema f32 formatting")
    replay["decisions"] = compact_decisions(decisions)
    del decisions
    with tempfile.TemporaryDirectory(prefix="." + out.name + ".pending-", dir=out.parent) as temporary:
        stage = Path(temporary) / "export"
        stage.mkdir()
        (stage / "archive").mkdir()
        archives = {name: archive_verified(run / name, stage / "archive" / (name + ".gz"), source_identity[name])
                    for name in RAW}
        write_json(stage / "replay.json", replay)
        write_json(stage / "result.json", result)
        for name in ("manifest.json", "scenario.json"):
            shutil.copyfile(run / name, stage / name)
            if identity(stage / name) != source_identity[name]:
                raise ValueError("source metadata changed during copy: " + name)
        for name in REQUIRED:
            if identity(run / name) != source_identity[name]:
                raise ValueError("source changed during export: " + name)
        receipt = dict(schema_version=1, kind="derived_opening_capture", source=str(run), native_calls=0,
                       original_files_unchanged=True, archives=archives, source_files=source_identity,
                       derived_files={name: identity(stage / name) for name in ("replay.json", "result.json")},
                       decisions=dict(original=original_count, retained=len(replay["decisions"]),
                                      result_original=result_decisions, result_decisions_removed=True,
                                      original_normalized_trace_sha256=result_trace_identity,
                                      equivalence="Exact values after known native ID string formatting and core-schema f32 quantization only; all money and native production progress stay f64-exact.",
                                      trace_owner="replay.json", quiet_interval_ticks=30),
                       preserved="All non-decision JSON values unchanged; exact original replay JSON/HTML/result bytes archived. Native failures and outcomes are not reclassified.",
                       presentation="No new HTML created; rebuild presentation from derived replay.json with ach-opening --inspect.",
                       policy="Keep whole records for commands/feedback/acks/closures/transfers/ownership/nonroutine events and mission report transitions. Parsed typed mission-report detail ignores progress-only changes; unknown detail remains conservative. Retain quiet 30-tick samples independently per side.")
        write_json(stage / "derived-provenance.json", receipt)
        if out.exists() or out.is_symlink():
            raise FileExistsError("output appeared during export; refusing overwrite")
        stage.rename(out)
    return receipt


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--run", required=True, type=Path)
    parser.add_argument("--out", required=True, type=Path)
    args = parser.parse_args()
    try:
        receipt = compact_run(args.run, args.out)
    except (OSError, ValueError) as error:
        parser.exit(1, "Compaction refused: " + str(error) + "\n")
    counts = receipt["decisions"]
    print(f"Retained {counts['retained']}/{counts['original']} decisions; verified 3 exact-byte archives. Native calls: 0.")


if __name__ == "__main__":
    main()
