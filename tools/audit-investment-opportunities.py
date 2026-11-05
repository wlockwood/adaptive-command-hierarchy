"""Read-only ACH-1240 census/mask audit. No World, optimization or relabeling."""
import argparse
from collections import Counter
from itertools import combinations
import json
from pathlib import Path

OPPORTUNITIES = ("energy-deficit", "local-pressure", "builders-vacancy")
FAMILIES = OPPORTUNITIES + ("normal-baseline",)
CLASSES = ("defer", "mex", "power", "llt")


def evaluate(episodes):
    failures, summaries, pairs = [], {}, set()
    for family in FAMILIES:
        if family not in episodes:
            failures.append([family, "missing_episode"])
            continue
        episode = episodes[family]
        required = ("rows", "native_rejections", "rejected_jobs", "unresolved_jobs", "census_truncated", "census_dropped_rows")
        if any(key not in episode for key in required):
            raise ValueError(f"{family}: missing mandatory failure accounting")
        rows = episode["rows"]
        for key in required[1:]:
            if episode[key]:
                failures.append([family, key])
        sets = []
        for row in rows:
            mask = row["mask"]
            if len(mask) != 4 or any(type(value) is not bool for value in mask) or not mask[0]:
                raise ValueError("invalid actor mask")
            if type(row["action"]) is not int or not 0 <= row["action"] < 4 or not mask[row["action"]]:
                raise ValueError("action outside actor mask")
            sets.append(tuple(CLASSES[i] for i in range(1, 4) if mask[i]))
        summary = dict(decisions=len(rows), timing_opportunities=sum(bool(s) for s in sets),
                       class_opportunities=sum(len(s) >= 2 for s in sets), forced_defer=sum(not s for s in sets),
                       legal_set_counts=dict(Counter("+".join(s) or "none" for s in sets)),
                       deferred_while_legal=sum(bool(s) and r["action"] == 0 for r, s in zip(rows, sets)))
        summaries[family] = summary
        if not rows:
            failures.append([family, "no_decision_rows"])
        if family in OPPORTUNITIES:
            for key, minimum in (("decisions", 20), ("timing_opportunities", 6), ("class_opportunities", 3)):
                if summary[key] < minimum:
                    failures.append([family, f"too_few_{key}"])
            if rows and summary["forced_defer"] / len(rows) > 0.85:
                failures.append([family, "forced_defer_fraction"])
            for legal in sets:
                pairs.update(combinations(legal, 2))
    if len(pairs) < 2:
        failures.append(["matrix", "too_few_distinct_class_pairs"])
    return dict(verdict="FAIL" if failures else "PASS", failures=failures, summaries=summaries,
                distinct_pairs=sorted(pairs), conversion_eligible=not failures,
                optimizer_updates=0, promotion=False)


def verify_mask_census(decisions, census_rows):
    evaluated = [row for row in census_rows if row["host_status"] == "offer_pass_evaluated"]
    if len(evaluated) != len(decisions):
        raise ValueError("actual policy decisions/evaluated census passes differ")
    for decision, census in zip(decisions, evaluated):
        stages = census["stages"]
        expected = [True, bool(stages.get("armmex/host_egress_allowed", 0)),
                    bool(stages.get("armwin/host_egress_allowed", 0) + stages.get("armsolar/host_egress_allowed", 0)),
                    bool(stages.get("armllt/host_egress_allowed", 0))]
        if decision["tick"] != census["tick"] or decision["mask"] != expected:
            raise ValueError("actual mask differs from final census offer pass")


def completed_jobs(jobs):
    result = []
    for job in jobs:
        realized = (job["progress"] == 1 and job["activated"]
                    and job["completed_tick"] is not None and job["frame"] is not None)
        if job["state"] == "completed" and not realized:
            raise ValueError("claimed completion lacks progress/frame/activation")
        if realized:
            result.append(dict(job=job["job"], definition=job["definition"], tick=job["completed_tick"],
                               frame=job["frame"], progress=job["progress"], activated=job["activated"],
                               final_state=job["state"], first_income_tick=job["first_income_tick"], generated=job["generated"]))
    return result


def audit_result(path):
    raw = json.loads(Path(path).read_text())
    side = raw["sides"][0]
    other = raw["sides"][1]
    if raw["ticks"] != 9000 or side["side"] != 0 or other.get("investment_decisions"):
        raise ValueError("horizon/candidate scope mismatch")
    rows = side.get("investment_decisions", [])
    census = side.get("investment_offer_census")
    if not census or "rows" not in census or "dropped_rows" not in census:
        raise ValueError("missing census")
    statuses, stages = Counter(), Counter()
    for row in census["rows"]:
        statuses[row["host_status"]] += 1
        stages.update(row["stages"])
        if row["host_status"] != "offer_pass_evaluated" and row["stages"]:
            raise ValueError("early host skip fabricated evaluated stages")
    verify_mask_census(rows, census["rows"])
    jobs = side["jobs"]
    completions = completed_jobs(jobs)
    return dict(rows=rows, native_rejections=raw["rejected_actions"],
                rejected_jobs=sum(s["rejected"] for s in raw["sides"]),
                unresolved_jobs=sum(s["unresolved"] for s in raw["sides"]),
                census_truncated=census["truncated"], census_dropped_rows=census["dropped_rows"],
                host_statuses=dict(statuses), stage_counts=dict(stages), completions=completions,
                censored_jobs=[j for j in jobs if j["censored"]],
                initial_resources=side["initial_resources"], enemy_initial_resources=other["initial_resources"],
                economy=side["economy"], generation=side["generation"],
                per_second={k: side["economy"][k] / 300 for k in ("metal_generated", "energy_generated")},
                units=side["units"], objectives=side["objectives"], temporal=side["temporal"],
                referee_outcomes=raw["referee"],
                builder_utilization=side["builder_utilization"], commander_travel=side["commander_travel"])


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path, help="registered run containing family/result/result.json")
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    episodes = {}
    for family in FAMILIES:
        path = args.directory / family / "result/result.json"
        if path.is_file():
            episodes[family] = audit_result(path)
    output = dict(coverage=evaluate(episodes), episodes=episodes)
    with args.out.open("x", encoding="utf-8") as stream:
        json.dump(output, stream, indent=2)
        stream.write("\n")
    print(json.dumps(output["coverage"]))
