#!/usr/bin/env python3
"""ACH-1210: separate mechanical opening failures from normal decisions (pure offline consumer).

Reads the retained World results of a finished qualification and classifies MECHANICAL facts into typed findings:
proposal deferral/reposition, legal threat avoidance, submitted native rejection, full-work product still unreleased,
exact release/completion witnesses, later loss after a real release, censored or absent evidence and malformed input.

What it never does: run anything native, edit an input or result, read economy/temporal/combat/referee/score values
(the reader copies a whitelist of mechanical fields first; a test mutates every other field and requires identical
output), rank or select layouts, or issue a qualification. The original frozen disposition is copied unchanged beside the
new diagnostic classification. Every finding says whether it is a RECORDED FACT or a SOURCE-BACKED INFERENCE; a missing
native rejection reason stays ``unknown``.
"""
from __future__ import annotations

import argparse
import hashlib
import json
from pathlib import Path, PureWindowsPath
import sys

FORMAT = "opening-mechanical-evidence"
FACT, INFERENCE, UNKNOWN = "recorded_fact", "source_backed_inference", "unknown"
ADMITTED = ("site admission: HomeClear", "site admission: EscortedClear")
DEFERRALS = {"NeedsReposition": "bounded legal recovery; guarded move, no Build submitted",
             "NoRoute": "current bounded route/workstation search failure, not proof that no route exists",
             "UnsafeThreat": "legal threat/uncertainty refusal to dispatch, a safety-policy decision"}
# Only these fields are ever copied out of a result. Everything else (economy, temporal, referee, objectives,
# health, shots, ...) is dropped before any classification code runs.
SIDE_KEYS = ("side", "jobs", "rejected", "unresolved", "economic_decisions", "factory_egress", "units")
JOB_KEYS = ("job", "builder", "definition", "project", "frame", "state", "progress", "activated", "completed_tick",
            "censored", "requested_position", "requested_facing")
UNIT_KEYS = ("unit", "definition", "role", "position", "active")
DECISION_KEYS = ("tick", "job", "builder", "definition", "position", "decision")
CORRIDOR_KEYS = ("factory", "factory_position", "facing", "release_prefix", "release_radius")
SIDE_JOB_OFFSET = 1_000_000


class Malformed(ValueError):
    pass


def sha256_file(path):
    digest = hashlib.sha256()
    with Path(path).open("rb") as stream:
        for block in iter(lambda: stream.read(1 << 20), b""):
            digest.update(block)
    return digest.hexdigest()


def canonical(value):
    return json.dumps(value, sort_keys=True, indent=2, allow_nan=False) + chr(10)


def _is_int(value):
    return type(value) is int


def _is_point(value):
    return isinstance(value, dict) and all(type(value.get(k)) in (int, float) for k in ("x", "z"))


def _pick(row, keys, label):
    if not isinstance(row, dict):
        raise Malformed(f"{label} is not an object")
    return {k: row[k] for k in keys if k in row}


def mechanical_view(result):
    """Copy ONLY the mechanical whitelist, validating its shape. Raises Malformed with every reason it can find."""
    reasons = []
    if not isinstance(result, dict):
        raise Malformed("result is not an object")
    for key in ("ticks", "rejected_actions"):
        if not _is_int(result.get(key)):
            reasons.append(f"{key} missing or not an integer")
    events = result.get("events")
    sides = result.get("sides")
    if not isinstance(sides, list) or sorted(s.get("side") for s in sides if isinstance(s, dict)) != [0, 1]:
        reasons.append("result needs exactly sides 0 and 1")
    if not isinstance(events, list):
        reasons.append("events missing")
    if reasons:
        raise Malformed("; ".join(reasons))
    view = {"ticks": result["ticks"], "rejected_actions": result["rejected_actions"], "events": [], "sides": []}
    for index, entry in enumerate(events):
        event = entry.get("event") if isinstance(entry, dict) else None
        if not (isinstance(event, dict) and _is_int(entry.get("side")) and _is_int(event.get("job"))
                and _is_int(event.get("tick")) and isinstance(event.get("kind"), (str, dict))):
            raise Malformed(f"event {index} is malformed")
        view["events"].append({"side": entry["side"], "job": event["job"], "tick": event["tick"], "kind": event["kind"]})
    for side in sides:
        row = _pick(side, SIDE_KEYS, "side")
        for key, kind in (("jobs", list), ("economic_decisions", list), ("units", list)):
            if key in row and not isinstance(row[key], kind):
                raise Malformed(f"side {row.get('side')} {key} is not a list")
        row["jobs"] = [_pick(j, JOB_KEYS, "job") for j in row.get("jobs", [])] if "jobs" in row else None
        row["units"] = [_pick(u, UNIT_KEYS, "unit") for u in row.get("units", [])]
        row["economic_decisions"] = [_pick(d, DECISION_KEYS, "decision") for d in row.get("economic_decisions", [])]
        egress = row.get("factory_egress")
        if isinstance(egress, dict):
            corridors = egress.get("corridors")
            row["factory_egress"] = {"allowed": egress.get("allowed"),
                                     "corridors": [_pick(c, CORRIDOR_KEYS, "corridor") for c in corridors]
                                     if isinstance(corridors, list) else None}
        else:
            row["factory_egress"] = None
        view["sides"].append(row)
    return view


def release_witness(view, side, job):
    """Exact retained history for one job: ticks of Placed/Completed/Activated, or None. Never inferred from
    progress, loading, income, survival or a generic retirement message."""
    frame, project, completed = job.get("frame"), job.get("project"), job.get("completed_tick")
    if frame is None or project is None or not _is_int(completed) or not 0 <= completed <= view["ticks"]:
        return None
    placed = done = active = None
    for event in view["events"]:
        if event["side"] != side or event["job"] != job.get("job") or not isinstance(event["kind"], dict):
            continue
        kind, tick = event["kind"], event["tick"]
        if kind.get("placed") == {"project": project, "frame": frame} and tick <= completed:
            placed = tick
        if kind.get("completed") == {"project": project, "frame": frame} and tick == completed:
            done = tick
        if kind.get("activated") == {"frame": frame} and completed <= tick <= view["ticks"]:
            active = tick
    if placed is None or done is None or active is None or job.get("activated") is not True:
        return None
    return {"placed_tick": placed, "completed_tick": done, "activated_tick": active}


def _ticks(view, side, job, name):
    return [e["tick"] for e in view["events"] if e["side"] == side and e["job"] == job and e["kind"] == name]


def _kinds(view, side, job):
    return {k for e in view["events"] if e["side"] == side and e["job"] == job
            for k in ([e["kind"]] if isinstance(e["kind"], str) else list(e["kind"]))}


def _radius(catalog, definition):
    try:
        value = catalog["unit_catalog"][definition]["simulation"]["radius"]
    except (KeyError, TypeError):
        return None
    return float(value) if type(value) in (int, float) and value > 0 else None


def _distance(a, b):
    return ((a["x"] - b["x"]) ** 2 + (a["z"] - b["z"]) ** 2) ** 0.5


def _blocker_inference(side_row, job, catalog):
    """Source-backed inference only: own bodies tangent to or inside the product's footprint circle. Not a recorded
    collision reason; unavailable (not guessed) when the catalog radius or the product pose is missing."""
    product = next((u for u in side_row["units"] if u.get("unit") == job.get("frame")), None)
    if product is None or not _is_point(product.get("position")) or product.get("active") is not False:
        return {"basis": UNKNOWN, "available": False, "reason": "no inactive product pose retained"}
    radius = _radius(catalog, product.get("definition"))
    if radius is None:
        return {"basis": UNKNOWN, "available": False, "reason": "catalog radius unavailable"}
    blockers = []
    for unit in side_row["units"]:
        if unit is product or unit.get("unit") == job.get("builder") or unit.get("active") is not True                 or not _is_point(unit.get("position")):
            continue  # the producing factory is the source of the product, not a blocker of it
        other = _radius(catalog, unit.get("definition"))
        if other is None:
            continue
        gap = _distance(product["position"], unit["position"]) - (radius + other)
        if gap <= 1e-3:
            blockers.append({"unit": unit["unit"], "definition": unit["definition"], "position": unit["position"],
                             "separation_minus_contact_distance": round(gap, 4)})
    return {"basis": INFERENCE, "available": True, "product_position": product["position"], "product_radius": radius,
            "own_active_bodies_at_or_inside_contact_distance": blockers,
            "note": "final-state geometry from the pinned catalog radii; a sufficient observed blockage candidate, not a "
                    "recorded collision reason and not a claim about earlier ticks"}


def classify_world(result, catalog=None):
    """Typed findings for one World result. Returns {'findings', 'counts', 'admitted_decisions'}."""
    try:
        view = mechanical_view(result)
    except Malformed as error:
        return {"findings": [{"class": "malformed_input", "basis": FACT, "reason": str(error), "engine_failure": None}],
                "counts": {"malformed_input": 1}, "admitted_decisions": 0}
    findings, admitted = [], 0

    def add(kind, side, **fields):
        findings.append({"class": kind, "side": side, **fields})
    for side_row in view["sides"]:
        side = side_row["side"]
        jobs = side_row["jobs"]
        factories = {c["factory"] for c in ((side_row["factory_egress"] or {}).get("corridors") or []) if "factory" in c}
        if jobs is None:
            add("censored_or_absent", side, basis=FACT, what="construction job evidence missing", engine_failure=None)
            jobs = []
        if side_row.get("unresolved") not in (0, None):
            add("censored_or_absent", side, basis=FACT, what="unresolved construction evidence", count=side_row["unresolved"],
                engine_failure=None, note="mechanical cause unproved")
        if side_row["factory_egress"] is None:
            add("censored_or_absent", side, basis=FACT, what="factory egress proof absent", engine_failure=None)
        grouped = {}
        for decision in side_row["economic_decisions"]:
            text = decision.get("decision")
            if not isinstance(text, str):
                continue
            if text in ADMITTED:
                admitted += 1
                continue
            subtype = None
            if text.startswith("site admission: "):
                name = text[len("site admission: "):]
                subtype = name if name in DEFERRALS else "other:" + name
            elif text.startswith("factory egress deferred:"):
                subtype = "factory_egress_deferred"
            if subtype is None:
                continue
            grouped.setdefault((decision.get("job"), subtype), []).append(decision.get("tick"))
        for (job_id, subtype), ticks in sorted(grouped.items(), key=lambda kv: (str(kv[0][0]), kv[0][1])):
            ticks = [t for t in ticks if _is_int(t)]
            add("predispatch_deferral", side, basis=FACT, job=job_id, subtype=subtype, observations=len(ticks),
                first_tick=min(ticks) if ticks else None, last_tick=max(ticks) if ticks else None,
                meaning=DEFERRALS.get(subtype, "recorded predispatch decision text"), engine_failure=False,
                note="a decision before dispatch; not by itself a failed construction, load or egress")
        for job in jobs:
            job_id, state = job.get("job"), job.get("state")
            kinds = _kinds(view, side, job_id)
            witness = release_witness(view, side, job)
            base = {"job": job_id, "builder": job.get("builder"), "definition": job.get("definition")}
            if state == "rejected" or "rejected" in kinds:
                add("submitted_native_rejection", side, basis=FACT, **base,
                    dispatched_ticks=_ticks(view, side, job_id, "dispatched"), rejected_ticks=_ticks(view, side, job_id, "rejected"),
                    accepted=("accepted" in kinds), requested_position=job.get("requested_position"),
                    requested_facing=job.get("requested_facing"), native_reason="unknown", engine_failure=True,
                    candidate_explanation=_occupied_candidate(view, side, job, jobs, side_row, view["sides"]),
                    note="the recorded event carries no native reason or discriminant; none is manufactured")
            elif witness is not None:
                kind = "factory_release" if job.get("builder") in factories else "construction_completion"
                add("exact_history_witness", side, basis=FACT, **base, witness_kind=kind, **witness, final_state=state,
                    engine_failure=False)
                if state == "lost":
                    add("later_loss_after_release", side, basis=FACT, **base, release_stands=True,
                        note="a later loss does not erase the earlier exact release/completion history", engine_failure=False)
            elif state == "lost":
                add("censored_pre_release_loss", side, basis=FACT, **base, cause="unknown", engine_failure=None)
            elif state == "completed" or job.get("activated") is True:
                add("completion_without_exact_history", side, basis=FACT, **base, state=state,
                    note="a completed/activated flag without exact side/job/project/frame/tick Placed, Completed and Activated "
                         "history is not counted as a completion", engine_failure=None)
            elif state == "progressing" and type(job.get("progress")) in (int, float) and job["progress"] >= 1:
                add("full_work_unreleased_product", side, basis=FACT, **base, project=job.get("project"), frame=job.get("frame"),
                    progress=job["progress"], placed_ticks=_ticks_of_kind(view, side, job_id, "placed"),
                    completed_tick=job.get("completed_tick"), activated=job.get("activated"), censored=job.get("censored"),
                    engine_failure=True, blocker_inference=_blocker_inference(side_row, job, catalog),
                    note="progress 1 is not release or activation; no Completed/Activated history exists by the horizon")
            elif state == "progressing":
                add("censored_or_absent", side, basis=FACT, **base, what="construction still in progress at the horizon",
                    progress=job.get("progress"), engine_failure=None)
        if not any(release_witness(view, side, j) for j in jobs):
            add("censored_or_absent", side, basis=FACT, what="no job has exact Placed/Completed/Activated history",
                engine_failure=None)
    counts = {}
    for finding in findings:
        counts[finding["class"]] = counts.get(finding["class"], 0) + 1
    return {"findings": findings, "counts": dict(sorted(counts.items())), "admitted_decisions": admitted}


def _ticks_of_kind(view, side, job, name):
    return [e["tick"] for e in view["events"] if e["side"] == side and e["job"] == job and isinstance(e["kind"], dict)
            and name in e["kind"]]


def _occupied_candidate(view, side, job, jobs, side_row, all_sides):
    """Inference: another job (either side) already completed a structure at the same requested position."""
    position = job.get("requested_position")
    rejected = _ticks(view, side, job.get("job"), "rejected")
    if not _is_point(position) or not rejected:
        return {"basis": UNKNOWN, "available": False}
    for other_side in all_sides:
        for other in other_side["jobs"] or []:
            if (other_side["side"], other.get("job")) == (side, job.get("job")) or other.get("requested_position") != position:
                continue
            witness = release_witness(view, other_side["side"], other)
            if witness and witness["placed_tick"] < rejected[0]:
                return {"basis": INFERENCE, "available": True, "kind": "site_already_occupied_candidate",
                        "other_side": other_side["side"], "other_job": other.get("job"), "other_placed_tick": witness["placed_tick"],
                        "other_completed_tick": witness["completed_tick"],
                        "note": "physical-overlap inference from retained history; it is NOT the native rejection reason and "
                                "does not decide whether the actor could legally have known the site was occupied"}
    return {"basis": UNKNOWN, "available": False}


# ------------------------------------------------------------------------------------------ the report

def _evidence_path(qualification, text):
    """Map a recorded (possibly foreign, absolute) evidence path to the same file under `qualification`."""
    parts = PureWindowsPath(text).parts
    if qualification.name in parts:
        tail = parts[parts.index(qualification.name) + 1:]
        return qualification.joinpath(*tail)
    return None


def identity_problems(qualification, review, row):
    problems, hashes = [], {}
    for text, recorded in sorted((row.get("evidence") or {}).items()):
        path = _evidence_path(qualification, text)
        if path is None or not path.is_file():
            problems.append(f"evidence file for {text} is not under the qualification directory")
        elif sha256_file(path) != recorded:
            problems.append(f"{path.name} differs from the hash recorded in the frozen review")
        else:
            hashes[path.relative_to(qualification).as_posix()] = recorded
    # A matching subset (or empty map) cannot certify the result being read.
    # Both facts and their consumed-input manifest need frozen-review pins.
    case = row.get("case_id")
    for filename in ("result.json", "manifest.json"):
        required = f"results/{case}-world/{filename}"
        if required not in hashes:
            problems.append(f"required consumed evidence has no verified pin: {required}")
    return problems, hashes


def classify_orientation(qualification, review, row):
    case = row.get("case_id")
    entry = {"case_id": case, "orientation_id": row.get("orientation_id"), "split": row.get("split"),
             "original_frozen_disposition": {k: row.get(k) for k in ("status", "checks", "reasons")},
             "fitness_access": "none", "qualification_receipt": None}
    problems, hashes = identity_problems(qualification, review, row)
    entry["evidence_sha256"] = hashes
    world = qualification / "results" / f"{case}-world"
    static = qualification / "results" / f"{case}-static"
    receipts = {}
    try:
        manifest = json.loads((world / "manifest.json").read_text(encoding="utf-8"))
        raw = json.loads((static / "result.json").read_text(encoding="utf-8"))
        plan = manifest.get("effective_plan", {})
        receipts = {"world_inputs": plan.get("inputs"), "static_inputs": raw.get("inputs"),
                    "world_plan_sha256": plan.get("plan_sha256"), "static_plan_sha256": raw.get("prepared_plan_sha256"),
                    "static_executable_sha256": raw.get("executable_sha256"), "contract_sha256": raw.get("contract_sha256")}
        if receipts["world_inputs"] != receipts["static_inputs"] or receipts["world_plan_sha256"] != receipts["static_plan_sha256"]:
            problems.append("World and static input/plan identities differ")
        case_dir = qualification / "cases" / str(case)
        if receipts["contract_sha256"] != sha256_file(case_dir / "static-contract.json"):
            problems.append("static result is not bound to this case's static contract")
        world_contract = json.loads((case_dir / "world-contract.json").read_text(encoding="utf-8"))
        scenario = sha256_file(case_dir / "scenario.json")
        chain = {"case_scenario": scenario, "world_contract_scenario": world_contract.get("scenario_sha256"),
                 "static_source_scenario": raw.get("source_scenario_sha256"),
                 "consumed_world_scenario": sha256_file(world / "scenario.json")}
        receipts["scenario_chain"] = chain
        if len(set(chain.values())) != 1:
            problems.append("scenario identity differs across the case, contracts and consumed World copy")
        registration = json.loads((qualification / "registration.json").read_text(encoding="utf-8"))
        receipts["registered_contract_sha256"] = registration.get("contract_sha256")
        if registration.get("contract_sha256") != review.get("contract_sha256"):
            problems.append("registration contract differs from the frozen review's contract")
        executable = Path(str(manifest.get("executable", "")))
        receipts["world_executable"] = {"path": str(executable), "recorded_identity": manifest.get("executable_identity")}
        # The World binary and the static path tool are different executables, so their hashes are recorded, never
        # compared. The bytes found NOW are not proof of the bytes that ran; that needs root's frozen build receipt.
        receipts["world_executable"]["sha256_now"] = sha256_file(executable) if executable.is_file() else None
        receipts["world_executable"]["verification"] = "recorded identity only; not compared with a receipt here"
    except (OSError, ValueError, AttributeError) as error:
        problems.append(f"identity documents unreadable: {error}")
    entry["identity"] = {"verified": not problems, "receipts": receipts, "problems": problems}
    if problems:
        entry["diagnostic"] = {"findings": [{"class": "identity_mismatch", "basis": FACT, "problems": problems,
                                             "engine_failure": None}], "counts": {"identity_mismatch": 1},
                               "note": "mechanical findings are withheld when the consumed identities are not verified"}
        return entry
    catalog = None
    try:
        catalog_path = world / "inputs" / "catalog.json"
        if sha256_file(catalog_path) == (receipts["world_inputs"] or {}).get("catalog_sha256"):
            catalog = json.loads(catalog_path.read_text(encoding="utf-8"))
    except (OSError, ValueError):
        catalog = None
    try:
        result = json.loads((world / "result.json").read_text(encoding="utf-8"))
    except (OSError, ValueError) as error:
        result = {"unreadable": str(error)}
    entry["diagnostic"] = classify_world(result, catalog)
    return entry


def build_report(qualification):
    qualification = Path(qualification)
    review_path = qualification / "review-readonly.json"
    review = json.loads(review_path.read_text(encoding="utf-8"))
    rows = review.get("orientations")
    if not isinstance(rows, list):
        raise Malformed("review has no orientations list")
    entries = [classify_orientation(qualification, review, row) for row in rows]  # review order; nothing is ranked
    totals = {}
    for entry in entries:
        for name, count in entry["diagnostic"]["counts"].items():
            totals[name] = totals.get(name, 0) + count
    return {"format": FORMAT, "schema_version": 1, "contract_sha256": review.get("contract_sha256"),
            "source_review": {"path": "review-readonly.json", "sha256": sha256_file(review_path)},
            "tool_sha256": sha256_file(Path(__file__).resolve()),
            "frozen_disposition_unchanged": {k: review.get(k) for k in ("qualified", "refused", "unknown", "policy_promotion")},
            "labels": {FACT: "copied from retained mechanical records", INFERENCE: "derived from pinned source geometry or "
                       "cross-job history; not a recorded reason", UNKNOWN: "not recorded; not guessed"},
            "scope": "mechanical fields only; no economy, temporal, combat, referee or score field was read; no layout is "
                     "ranked, selected or promoted; this is not a qualification receipt",
            "orientations": entries, "class_totals": dict(sorted(totals.items()))}


def write_report(qualification, out):
    out = Path(out)
    if out.exists():
        raise FileExistsError(f"{out} already exists; the report writes a NEW directory")
    report = build_report(qualification)
    out.mkdir(parents=True)
    (out / "mechanical-evidence.json").write_bytes(canonical(report).encode("utf-8"))
    return report


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--qualification", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args(argv)
    try:
        report = write_report(args.qualification, args.out)
    except (Malformed, FileExistsError, OSError, ValueError) as error:
        print(f"refused: {error}", file=sys.stderr)
        return 2
    print(json.dumps({"written": str(args.out), "orientations": len(report["orientations"]),
                      "class_totals": report["class_totals"]}, indent=2))
    return 0


if __name__ == "__main__":
    sys.exit(main())
