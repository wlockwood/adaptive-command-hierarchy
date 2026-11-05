#!/usr/bin/env python3
"""Read-only ACH-1226 evidence summary. Never launches, filters or tunes cases."""
import argparse
from collections import Counter
import hashlib
import json
from pathlib import Path

CASES = ("normal-economy", "normal-military", "resource-stress-economy", "resource-stress-military", "normal-disabled", "recovery-military")
TERMINAL = {"completed", "failed", "canceled"}


def read(path):
    return json.loads(Path(path).read_text(encoding="utf-8-sig"))


def pin(path):
    return dict(path=str(Path(path).resolve()), sha256=hashlib.sha256(Path(path).read_bytes()).hexdigest())


def ident(value):
    return str(value)


def key(mission):
    return (ident(mission["id"]), int(mission["revision"]))


def resource_sum(rows, field):
    return {currency: sum(float(r.get(field, {}).get(currency, 0)) for r in rows) for currency in ("metal", "energy")}


def concurrency(replay, catalog, scouts=("armflea",)):
    if replay is None:
        return dict(status="unknown", reason="no captured TeamDecision plus same-tick own snapshot", witnesses=[])
    # Only owned actor-side facts are used for participation. No referee unit
    # existence, final membership or mission count substitutes for a live member.
    actors, contacts = {}, {}
    for frame in replay.get("frames", []):
        actor = next((a for a in frame.get("actors", []) if a.get("side") == 0), None)
        if actor:
            actors[int(frame["tick"])] = {ident(u["id"]): u for u in actor["units"]}
            contacts[int(frame["tick"])] = actor.get("contacts", [])
    witnesses, metadata, previous = [], [], {}
    examined = 0
    for record in replay.get("decisions", []):
        if record.get("side") != 0 or not isinstance(record.get("team"), dict):
            continue
        tick = int(record["tick"])
        units = actors.get(tick)
        if units is None:
            continue
        examined += 1
        team = record["team"]
        members = {}
        for a in team.get("assignments", []):
            if a.get("state") == "assigned" and a.get("platoon") is not None:
                members.setdefault(ident(a["platoon"]), []).append(ident(a["unit"]))
        live = []
        for platoon in team.get("platoons", []):
            child = platoon["decision"]
            mission = child.get("mission")
            if not mission:
                continue
            platoon_id = ident(platoon["platoon"])
            mission_key = key(mission)
            reports = [r for r in child.get("reports", []) if key(r["mission"]) == mission_key]
            if reports and reports[-1]["status"] in TERMINAL:
                continue
            if not (int(mission["issued"]) <= tick < int(mission["expires"])):
                continue
            assigned = sorted(members.get(platoon_id, []))
            ownership = sorted((ident(o["unit"]), ident(o["owner"]), int(o["epoch"])) for o in child.get("ownership", []) if ident(o["unit"]) in assigned)
            state = dict(tick=tick, key=list(mission_key), priority=mission["priority"], members=assigned, ownership=ownership)
            old = previous.get(platoon_id)
            if old and old["priority"] != state["priority"]:
                metadata.append(dict(platoon=platoon_id, before=old, after=state,
                    same_key=old["key"] == state["key"], same_members=old["members"] == state["members"],
                    same_ownership_epochs=old["ownership"] == state["ownership"],
                    limitation="Adjacent retained observations; intervening changes are not excluded."))
            previous[platoon_id] = state
            damaging = []
            for unit_id in assigned:
                unit = units.get(unit_id)
                if not unit or not unit.get("active") or unit.get("health", 0) <= 0 or unit["definition"] in scouts:
                    continue
                definition = catalog.get(unit["definition"], {})
                weapons = definition.get("simulation", {}).get("weapons", [])
                if any(w.get("damage", 0) > 0 for w in weapons):
                    damaging.append(dict(unit=unit_id, definition=unit["definition"], position=unit["position"]))
            if damaging and mission["kind"] in ("defend", "raid"):
                target = mission.get("target")
                observed = any(ident(c["id"]) == ident(target) and c.get("age_seconds", 0) == 0 and c.get("identity") is not None
                    for c in contacts.get(tick, []))
                # Legal-target creation is proved by source/current-contact
                # records separately; the membership witness does not infer it.
                live.append(dict(platoon=platoon_id, kind=mission["kind"], key=list(mission_key),
                    target=target, target_currently_identified=observed, members=damaging, priority=mission["priority"]))
        if {m["kind"] for m in live} >= {"defend", "raid"}:
            if len(witnesses) < 32:
                witnesses.append(dict(tick=tick, missions=live))
    return dict(status="observed_members" if witnesses else "not_observed", same_tick_records_examined=examined,
        witnesses=witnesses, metadata_changes=metadata[:64],
        limitation="Living damaging assigned members prove participation only. No claim of arrival, damage, useful support or unchanged keys between unretained observations.")


def summarize(result, preview, catalog, replay=None):
    side = next(s for s in result["sides"] if s["side"] == 0)
    jobs = {ident(j["job"]): j for j in side["jobs"]}
    macro = side.get("macro_strategy")
    products = {ident(p["key"]["job"]): p for p in (result.get("release_trace") or {}).get("products", []) if p["key"]["side"] == 0}
    dispatch = [r for r in (macro or {}).get("admissions", []) if r["phase"] == "dispatched"]
    actual = []
    for row in dispatch:
        job = jobs.get(ident(row["job"]))
        actual.append(dict(tick=row["tick"], job=row["job"], definition=row["definition"], category=row["category"],
            matches_bridge_job=bool(job and job["definition"] == row["definition"]),
            command="build" if catalog[row["definition"]]["is_building"] else "queue_production",
            state=job.get("state") if job else None, progress=job.get("progress") if job else None,
            actual_spent=job.get("spent") if job else None, completed_tick=job.get("completed_tick") if job else None,
            activated=job.get("activated") if job else None,
            engine_factory_released_tick=products.get(ident(row["job"]), {}).get("engine_factory_released_tick")))
    decisions = (macro or {}).get("decisions", [])
    activated = [r for r in decisions if r["input"]["bootstrap_ready"]]
    changes, old_intent = [], None
    for row in decisions:
        intent = row.get("intent")
        signature = (intent.get("revision"), intent.get("posture")) if intent else None
        if signature != old_intent or row["outcome"] == "decided":
            changes.append(dict(tick=row["tick"], outcome=row["outcome"], reason=row["reason"], intent=intent,
                input=row["input"], charges=row["charges"]))
        old_intent = signature
    conservation = []
    charge_caps = []
    for row in decisions:
        inp, intent = row["input"], row.get("intent")
        if not intent or inp.get("baseline_charge") is None:
            continue
        over = {currency: inp["baseline_charge"][currency] + sum(intent["caps"][c][currency] for c in ("economy", "military")) - inp["lifetime_limit"][currency] for currency in ("metal", "energy")}
        if any(value > 1e-5 for value in over.values()):
            conservation.append(dict(tick=row["tick"], excess=over))
        for category in ("economy", "military"):
            if any(row["charges"][category][currency] > intent["caps"][category][currency] + 1e-5 for currency in ("metal", "energy")):
                charge_caps.append(dict(tick=row["tick"], category=category, charges=row["charges"][category], cap=intent["caps"][category]))
    n = preview["sides"][0]["required_initial_jobs"]
    prefix = [dict(index=i, definition=step["definition"], kind=step["kind"],
        bridge_job=jobs.get(str(i + 1)), release=products.get(str(i + 1)))
        for i, step in enumerate(preview["sides"][0]["host_jobs"][:n])]
    return dict(ticks=result["ticks"], rejected_actions=result.get("rejected_actions"),
        macro_enabled=macro is not None, bootstrap_ready=(macro or {}).get("bootstrap_ready"),
        bootstrap_blocker=(macro or {}).get("bootstrap_blocker"), required_initial_jobs=n,
        first_recorded_bootstrap_ready_tick=activated[0]["tick"] if activated else None,
        prefix_jobs=prefix, decision_count=len(decisions), decision_outcomes=dict(Counter(r["outcome"] for r in decisions)),
        postures=dict(Counter((r.get("intent") or {}).get("posture", "none") for r in decisions)),
        reasons=dict(Counter(r["reason"] for r in decisions)), intent_transitions=changes,
        discretionary_dispatched_rows=len(dispatch), distinct_dispatched_jobs=len({ident(r["job"]) for r in dispatch}),
        dispatch_rows=actual, unmatched_dispatches=sum(not r["matches_bridge_job"] for r in actual),
        final_category_charges=(macro or {}).get("category_charges"), admission_outcomes=dict(Counter(json.dumps(r["outcome"], sort_keys=True) for r in (macro or {}).get("admissions", []))),
        cap_conservation_violations=conservation, recorded_charge_cap_violations=charge_caps,
        bridge_jobs=len(jobs), job_states=dict(Counter(j["state"] for j in jobs.values())),
        bridge_spent=resource_sum(jobs.values(), "spent"), native_economy=side["economy"],
        discretionary_spent_by_category={category: {currency: sum((row["actual_spent"] or {}).get(currency, 0) for row in actual if row["category"] == category)
            for currency in ("metal", "energy")} for category in ("economy", "military")},
        native_cash_minus_bridge_spent={currency: side["economy"][currency + "_spent"] - resource_sum(jobs.values(), "spent")[currency] for currency in ("metal", "energy")},
        generated_by_bridge_assets=resource_sum(jobs.values(), "generated"),
        completed_jobs=sum(j.get("completed_tick") is not None for j in jobs.values()),
        activated_jobs=sum(j.get("activated") is True for j in jobs.values()),
        engine_factory_released_products=sum(p.get("engine_factory_released_tick") is not None for p in products.values()),
        productive_jobs=sum(j.get("productive") is True for j in jobs.values()),
        released_products=list(products.values()),
        macro_records_truncated=(macro or {}).get("records_truncated"),
        release_trace_truncated=(result.get("release_trace") or {}).get("truncated"),
        concurrency=concurrency(replay, catalog))


def analyze(run_dir, preview_dir, catalog_path):
    run_dir, preview_dir = Path(run_dir), Path(preview_dir)
    catalog = read(catalog_path)["unit_catalog"]
    summaries = []
    for case in CASES:
        attempt = run_dir / "attempts" / case
        outcome = read(attempt / "outcome.json") if (attempt / "outcome.json").exists() else None
        out = attempt / "out"
        row = dict(case=case, controller_outcome=outcome, status="not_available")
        if (out / "result.json").exists():
            try:
                result = read(out / "result.json")
                preview = read(preview_dir / case / "preview.json")
                replay_path = out / "replay.json"
                replay = read(replay_path) if replay_path.exists() else None
                row.update(status="analyzed", evidence=dict(result=pin(out / "result.json"), preview=pin(preview_dir / case / "preview.json")),
                    summary=summarize(result, preview, catalog, replay))
                del replay
            except (OSError, KeyError, TypeError, ValueError) as error:
                row.update(status="analysis_failed", reason=str(error))
        summaries.append(row)
    comparisons = []
    for a, b in ((0, 1), (2, 3)):
        left, right = summaries[a], summaries[b]
        fields = ("ticks", "first_recorded_bootstrap_ready_tick", "postures", "discretionary_dispatched_rows", "bridge_spent", "native_economy", "completed_jobs", "activated_jobs", "engine_factory_released_products")
        comparisons.append(dict(economy_case=left["case"], military_case=right["case"],
            observed={field: dict(economy=left.get("summary", {}).get(field), military=right.get("summary", {}).get(field)) for field in fields}))
    return dict(format="ach-strategic-v1-offline-analysis", cases=summaries, comparisons=comparisons,
        limitations=["Read-only evaluation; no execution, case filtering, tuning, teaching or policy promotion.",
            "Initial macro caps are authorization admission limits, not realized spending shares or cash paid up front.",
            "Category charges are host-reported ledger claims; raw ledger reservations are not exported for independent reconstruction.",
            "Feedback input net_energy_flow is the source scheduler's nominal current committed-work forecast, not measured realized native drain.",
            "Assigned-member concurrency does not establish useful physical support, objective success or tactical benefit."])


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--run-dir", type=Path, required=True)
    parser.add_argument("--preview-dir", type=Path, required=True)
    parser.add_argument("--catalog", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    result = analyze(args.run_dir, args.preview_dir, args.catalog)
    with args.out.open("x", encoding="utf-8") as stream:
        json.dump(result, stream, indent=2, allow_nan=False)
        stream.write("\n")
    print(json.dumps([dict(case=r["case"], status=r["status"], bootstrap=r.get("summary", {}).get("bootstrap_ready"),
        dispatched=r.get("summary", {}).get("discretionary_dispatched_rows"), concurrency=r.get("summary", {}).get("concurrency", {}).get("status")) for r in result["cases"]], indent=2))
