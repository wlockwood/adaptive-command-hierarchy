"""Pre-learning arm table and headroom analysis for terrain route choices (ACH-1054).

Read-only over existing native result rows (for example ``runs/ach-1080``). It runs
no native code and trains nothing. For each case it tabulates one outcome per
deterministic arm (``off``, ``shortest``, ``safer``) and answers, before any
gradient, whether a context-dependent selector could beat the best constant arm.

Declared scoring (fixed here, not tuned afterwards):

* ``loss_fraction`` = side-0 lost source value / side-0 initial mobile source
  value, where value = metal + energy / 60 (the ``resource_value_v1`` combat unit
  value), capped at 1.
* ``score`` = 1 if the requested goal succeeded else 0, minus ``loss_fraction``.
  It is a diagnostic proxy for the referee's ``resource_value_v1`` score, not the
  training reward.
* An arm difference is *effective* only if the goal result differs or ``score``
  differs by at least ``MIN_EFFECT``. Smaller differences are ``within_noise``
  and listed, never dropped. One native run per arm exists, so run-to-run
  determinism of an individual arm is *unknown* here and says nothing about
  chaotic divergence between arms.
* Timed-out arms have no outcome. A case with a missing arm is excluded from
  oracle statistics and reported as incomplete.
"""
from __future__ import annotations

import argparse
import json
import random
from pathlib import Path

ARMS = ("off", "shortest", "safer")
CANDIDATE_ARMS = ("shortest", "safer")
MIN_EFFECT = 0.10
BOOTSTRAP_RESAMPLES = 4000
BOOTSTRAP_SEED = 1054


def unit_value(unit):
    """Source combat value: metal + energy / 60."""
    return float(unit["metal_cost"]) + float(unit["energy_cost"]) / 60.0


def initial_mobile_value(scenario, catalog_units, side=0):
    prefix = f"mobile-{side}-"
    total = 0.0
    for spawn in scenario["spawns"]:
        if spawn["name"].startswith(prefix):
            total += unit_value(catalog_units[spawn["definition"]])
    return total


def lost_value(lost):
    return float(lost.get("metal", 0.0)) + float(lost.get("energy", 0.0)) / 60.0


def outcome_from_row(row, initial_value):
    """Convert one result row to an outcome, or None for an incomplete arm."""
    if row.get("status") != "exited":
        return None
    lost = lost_value(row["lost"])
    fraction = 1.0 if initial_value <= 0 else min(1.0, lost / initial_value)
    success = bool(row["success"])
    return {
        "success": success,
        "losses": int(row["losses"]),
        "lost_value": lost,
        "loss_fraction": fraction,
        "ticks": int(row["ticks"]),
        "rejected": int(row.get("rejected", 0)),
        "final_state_hash": row.get("final_state_hash"),
        "score": (1.0 if success else 0.0) - fraction,
    }


def effective_difference(a, b, minimum=MIN_EFFECT):
    """Signed effect of arm ``a`` over ``b`` (positive favors ``a``), or 0.0 if within noise."""
    if a["success"] != b["success"]:
        return a["score"] - b["score"]
    delta = a["score"] - b["score"]
    return delta if abs(delta) >= minimum else 0.0


def build_table(rows, initial_values):
    """Group rows by case. ``initial_values`` maps case id to initial side-0 value."""
    cases = {}
    for row in rows:
        entry = cases.setdefault(
            row["case"],
            {
                "case": row["case"],
                "family": row["family"],
                "partition": row["partition"],
                "units": row["units"],
                "band": row["band"],
                "initial_value": initial_values[row["case"]],
                "arms": {},
            },
        )
        entry["arms"][row["mode"]] = outcome_from_row(row, initial_values[row["case"]])
    for entry in cases.values():
        for arm in ARMS:
            entry["arms"].setdefault(arm, None)
    return [cases[key] for key in sorted(cases)]


def _classify(entry):
    """Case-level label from the two candidate arms (and Off as a reference)."""
    s, f = entry["arms"]["shortest"], entry["arms"]["safer"]
    if s is None or f is None:
        return "incomplete"
    effect = effective_difference(f, s)
    if effect > 0:
        return "safer_better"
    if effect < 0:
        return "shortest_better"
    return "within_noise"


def summarize(table, minimum=MIN_EFFECT, rng_seed=BOOTSTRAP_SEED):
    """Headroom of a per-case oracle over each constant arm, with a paired bootstrap."""
    complete = [e for e in table if e["arms"]["shortest"] and e["arms"]["safer"]]
    labels = {e["case"]: _classify(e) for e in table}
    counts = {}
    for label in labels.values():
        counts[label] = counts.get(label, 0) + 1

    def mean(values):
        values = list(values)
        return sum(values) / len(values) if values else None

    def score(entry, arm):
        return entry["arms"][arm]["score"]

    stats = {
        "cases": len(table),
        "complete_candidate_pairs": len(complete),
        "incomplete_cases": [e["case"] for e in table if labels[e["case"]] == "incomplete"],
        "labels": counts,
        "minimum_effect": minimum,
        "mean_score": {
            "shortest": mean(score(e, "shortest") for e in complete),
            "safer": mean(score(e, "safer") for e in complete),
            "oracle": mean(max(score(e, "shortest"), score(e, "safer")) for e in complete),
        },
    }
    shortest = stats["mean_score"]["shortest"]
    safer = stats["mean_score"]["safer"]
    oracle = stats["mean_score"]["oracle"]
    stats["headroom_over_shortest"] = None if oracle is None else oracle - shortest
    stats["headroom_over_safer"] = None if oracle is None else oracle - safer
    stats["headroom_over_best_constant"] = None if oracle is None else oracle - max(shortest, safer)
    # Effective oracle: a switch only counts when the difference is effective.
    gain_cases = [c for c, l in labels.items() if l in ("safer_better", "shortest_better")]
    stats["effective_cases"] = {
        "safer_better": sorted(c for c in gain_cases if labels[c] == "safer_better"),
        "shortest_better": sorted(c for c in gain_cases if labels[c] == "shortest_better"),
    }
    stats["context_dependent"] = bool(
        stats["effective_cases"]["safer_better"] and stats["effective_cases"]["shortest_better"]
    )
    rng = random.Random(rng_seed)
    if complete:
        paired = [(score(e, "shortest"), score(e, "safer")) for e in complete]
        resampled = []
        for _ in range(BOOTSTRAP_RESAMPLES):
            sample = [paired[rng.randrange(len(paired))] for _ in paired]
            o = sum(max(a, b) for a, b in sample) / len(sample)
            best_constant = max(sum(a for a, _ in sample), sum(b for _, b in sample)) / len(sample)
            resampled.append(o - best_constant)
        resampled.sort()
        stats["headroom_over_best_constant_bootstrap_95"] = [
            resampled[int(0.025 * len(resampled))],
            resampled[int(0.975 * len(resampled)) - 1],
        ]
    stats["labels_by_case"] = {str(k): v for k, v in sorted(labels.items())}
    return stats


def summarize_with_off(table, minimum=MIN_EFFECT):
    """Three-arm view: the realistic baseline is Off, so Off is a selectable arm here.

    Uses only cases where all three arms completed. ``best_arm`` is the arm with
    the highest score; ties inside ``minimum`` of the top score keep Off first,
    then Shortest, so a candidate must earn a switch.
    """
    triples = [e for e in table if all(e["arms"][a] for a in ARMS)]
    best = {}
    for entry in triples:
        top = max(ARMS, key=lambda arm: entry["arms"][arm]["score"])
        chosen = next(
            arm for arm in ARMS
            if entry["arms"][top]["score"] - entry["arms"][arm]["score"] < minimum
            and entry["arms"][arm]["success"] == entry["arms"][top]["success"]
        )
        best[entry["case"]] = chosen
    means = {arm: sum(e["arms"][arm]["score"] for e in triples) / len(triples) for arm in ARMS} if triples else {}
    oracle = (sum(max(e["arms"][a]["score"] for a in ARMS) for e in triples) / len(triples)) if triples else None
    counts = {arm: sum(1 for v in best.values() if v == arm) for arm in ARMS}
    return {
        "complete_triples": len(triples),
        "excluded_cases": [e["case"] for e in table if e not in triples],
        "mean_score": means,
        "oracle": oracle,
        "headroom_over_off": None if oracle is None else oracle - means["off"],
        "headroom_over_best_constant": None if oracle is None else oracle - max(means.values()),
        "preferred_arm_counts": counts,
        "preferred_arm_by_case": {str(k): v for k, v in sorted(best.items())},
    }


def goal_only(table):
    """Requested-goal view that ignores loss fractions (a passive arm that never
    engages keeps its force; that is not mission success). Complete triples only."""
    triples = [e for e in table if all(e["arms"][a] for a in ARMS)]
    wins = {arm: sorted(e["case"] for e in triples if e["arms"][arm]["success"]) for arm in ARMS}
    union = sorted({c for arm in CANDIDATE_ARMS for c in wins[arm]})
    return {
        "complete_triples": len(triples),
        "successes": {arm: len(v) for arm, v in wins.items()},
        "success_cases": wins,
        "union_of_candidate_successes": len(union),
        "only_candidates_succeed": sorted(set(union) - set(wins["off"])),
        "only_off_succeeds": sorted(set(wins["off"]) - set(union)),
        "all_arms_fail": sorted(e["case"] for e in triples if not any(e["arms"][a]["success"] for a in ARMS)),
        "all_arms_succeed": sorted(e["case"] for e in triples if all(e["arms"][a]["success"] for a in ARMS)),
    }


def breakdown(table, key):
    groups = {}
    for entry in table:
        groups.setdefault(str(entry[key]), []).append(entry)
    result = {}
    for name, entries in sorted(groups.items()):
        s = summarize(entries)
        result[name] = {
            "cases": s["cases"],
            "complete": s["complete_candidate_pairs"],
            "labels": s["labels"],
            "headroom_over_best_constant": s["headroom_over_best_constant"],
        }
    return result


def off_reference(table):
    """How each candidate arm compares with Off on complete triples (effective rescues/regressions)."""
    result = {}
    for arm in CANDIDATE_ARMS:
        rescues, regressions, neutral, incomplete = [], [], [], []
        for entry in table:
            a, off = entry["arms"][arm], entry["arms"]["off"]
            if a is None or off is None:
                incomplete.append(entry["case"])
                continue
            effect = effective_difference(a, off)
            (rescues if effect > 0 else regressions if effect < 0 else neutral).append(entry["case"])
        result[arm] = {
            "rescues": rescues,
            "regressions": regressions,
            "within_noise": neutral,
            "incomplete": incomplete,
        }
    return result


def load_table(results_path, scenario_dir, catalog_path):
    data = json.loads(Path(results_path).read_text(encoding="utf-8"))
    units = json.loads(Path(catalog_path).read_text(encoding="utf-8"))["unit_catalog"]
    initial = {}
    for row in data["rows"]:
        if row["case"] in initial:
            continue
        scenario = json.loads((Path(scenario_dir) / f"{row['label']}.json").read_text(encoding="utf-8"))
        initial[row["case"]] = initial_mobile_value(scenario, units)
    return build_table(data["rows"], initial)


def v7_overlay(table, v7_results_path):
    """Replace shortest/safer outcomes with the later v7 build for its 16 matched arms.

    Off is retained from the v6 build; v7 did not rerun it. The mixed-build
    comparison is therefore reported separately and never replaces the v6 table.
    """
    data = json.loads(Path(v7_results_path).read_text(encoding="utf-8"))
    overlay = [json.loads(json.dumps(e)) for e in table]
    by_case = {e["case"]: e for e in overlay}
    replaced = []
    for item in data["matched"]:
        case_text, _, rest = item["label"].partition("-")
        arm = rest.rsplit("-", 1)[1]
        entry = by_case[int(case_text)]
        v7 = item["v7"]
        lost = lost_value(v7["lost"])
        fraction = 1.0 if entry["initial_value"] <= 0 else min(1.0, lost / entry["initial_value"])
        entry["arms"][arm] = {
            "success": bool(v7["success"]),
            "losses": int(v7["losses"]),
            "lost_value": lost,
            "loss_fraction": fraction,
            "ticks": int(v7["ticks"]),
            "rejected": int(v7["rejected"]),
            "final_state_hash": None,
            "score": (1.0 if v7["success"] else 0.0) - fraction,
        }
        replaced.append(item["label"])
    # Only cases whose both candidate arms were replaced form a clean v7 pair set.
    both = [e for e in overlay if f"{e['case']:02d}-{e['partition']}-{e['family']}-shortest" in replaced
            and f"{e['case']:02d}-{e['partition']}-{e['family']}-safer" in replaced]
    return both


def analyze(results_path, scenario_dir, catalog_path, v7_path=None):
    table = load_table(results_path, scenario_dir, catalog_path)
    report = {
        "schema": "ach-1054-arm-table-v1",
        "scoring": __doc__.split("Declared scoring")[1].split("\n\n")[0] if __doc__ else "",
        "table": table,
        "summary": summarize(table),
        "three_arm": summarize_with_off(table),
        "goal_only": goal_only(table),
        "by_partition": breakdown(table, "partition"),
        "by_family": breakdown(table, "family"),
        "by_band": breakdown(table, "band"),
        "against_off": off_reference(table),
        "determinism": "unknown: one native run per arm; no repeated-seed twin in these rows",
    }
    if v7_path:
        overlay = v7_overlay(table, v7_path)
        report["v7_overlay"] = {
            "note": "mixed build: shortest/safer from v7, off from v6; 8 cases",
            "cases": [e["case"] for e in overlay],
            "summary": summarize(overlay),
            "three_arm": summarize_with_off(overlay),
            "goal_only": goal_only(overlay),
            "table": overlay,
        }
    return report


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--results", required=True)
    parser.add_argument("--scenarios", required=True, help="directory holding <label>.json scenarios")
    parser.add_argument("--catalog", required=True)
    parser.add_argument("--v7-results")
    parser.add_argument("--out", required=True, help="unused JSON output path")
    args = parser.parse_args(argv)
    out = Path(args.out)
    if out.exists():
        parser.error(f"{out} exists; refusing to overwrite")
    out.parent.mkdir(parents=True, exist_ok=True)
    report = analyze(args.results, args.scenarios, args.catalog, args.v7_results)
    out.write_text(json.dumps(report, indent=1, sort_keys=True), encoding="utf-8")
    summary = report["summary"]
    print(json.dumps({k: summary[k] for k in (
        "cases", "complete_candidate_pairs", "labels", "mean_score", "headroom_over_best_constant",
        "headroom_over_best_constant_bootstrap_95", "context_dependent")}, indent=1))


if __name__ == "__main__":
    main()
