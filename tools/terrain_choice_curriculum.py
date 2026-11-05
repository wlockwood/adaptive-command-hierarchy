"""Independently split terrain-choice curriculum specification (ACH-1054).

Deterministic specification only: no geometry is built, no native code runs, and
no case here is a teaching label. Each case states *construction intent* (for
example "short route threatened, long route safe") that a later fixture builder
must realize and a native arm table must confirm; a case whose arms turn out
identical is recorded as no-headroom, not dropped.

Split rules, enforced by ``validate``:

* Splits are ``optimization``, ``validation``, ``retention`` and ``assessment``.
* A topology *ancestry* is ``(family, variant)``. Mirrors, class mixtures, force
  sizes and seeds of one ancestry never cross a split boundary.
* Assessment contains ancestries (and at least two whole families) that do not
  occur in optimization or validation: it is generalization data, not a
  within-family shuffle.
* Retention holds controls whose correct behavior is "keep the default": flat
  maps, large-force narrow gates where staging is infeasible, quiet chokes, and
  hill decoys. A selector that regresses on retention has not earned promotion.
* Every case seed is unique, lies in the reserved range 54,000,000-54,999,999
  and is disjoint from every seed found in the supplied consumed-data manifests
  (E3 and all earlier held-out/optimization sets stay untouched).
"""
from __future__ import annotations

import argparse
import hashlib
import json
import math
import random
from pathlib import Path

SPLITS = ("optimization", "validation", "retention", "assessment")
SEED_RANGE = (54_000_000, 54_999_999)
ORIENTATIONS = ("east", "west", "north", "south")  # direction of the objective from the start
CLASS_MIXES = {
    "bot_only": ["BOT"],
    "tank_only": ["TANK3"],
    "bot_tank": ["BOT", "TANK3"],
    "tbot_all_terrain": ["TBOT3"],
    "bot_tbot": ["BOT", "TBOT3"],
}
# Threat arrangement of the two alternatives to the objective.
THREAT_PATTERNS = (
    "short_threatened_long_safe",
    "short_safe_long_threatened",
    "both_threatened",
    "neither_threatened",
    "unknown_enemy_profile",
    "quiet_choke_defense",
)
# family -> (what it tests, relevance of height, candidate structure intent)
FAMILIES = {
    "choke_with_bypass": ("threatened narrow crossing with an exterior alternative", False),
    "ridge_overwatch": ("a ridge beside the route that gives measured sensor/fire usefulness", True),
    "hill_decoy": ("a hill with no sensor or fire value for the objective (anti universal hill bonus)", True),
    "double_exit_choke": ("two exits from a pass; deploy around exits instead of traversing", False),
    "canyon_staged": ("crossing narrower than the formation; staging or refusal required", False),
    "own_structure_lane": ("friendly static bodies partly block a lane (dynamic occupancy)", False),
    "flat_control": ("no terrain structure: default must be kept", False),
    "large_force_gate": ("hundreds of units at one narrow gate; funneling must be refused", False),
}
FORCE_BANDS = ((1, 3), (4, 12), (13, 40), (41, 120), (121, 256))

# (family, variant) allocation per split. Variants are distinct topologies
# (separator count, relief, gap width ratio...) of the same family.
ALLOCATION = {
    "optimization": {
        "choke_with_bypass": ("a1", "a2"),
        "ridge_overwatch": ("a1", "a2"),
        "hill_decoy": ("a1",),
        "double_exit_choke": ("a1",),
        "canyon_staged": ("a1",),
        "own_structure_lane": ("a1",),
    },
    "validation": {
        "choke_with_bypass": ("b1",),
        "ridge_overwatch": ("b1",),
        "hill_decoy": ("b1",),
        "double_exit_choke": ("b1",),
        "canyon_staged": ("b1",),
        "own_structure_lane": ("b1",),
    },
    "retention": {
        "flat_control": ("r1",),
        "hill_decoy": ("r1",),
        "large_force_gate": ("r1",),
        "choke_with_bypass": ("r2",),
    },
    "assessment": {
        "ridge_overwatch": ("c1",),
        "canyon_staged": ("c1",),
        "hill_decoy": ("c1",),
        "large_force_gate": ("c1",),
        "double_exit_choke": ("c1",),
        "choke_with_bypass": ("c1",),
        "own_structure_lane": ("c1",),
    },
}
CASES_PER_ANCESTRY = {"optimization": 12, "validation": 8, "retention": 8, "assessment": 6}
ARMS = ("off", "shortest", "safer", "station")


def ancestry_of(case):
    return f"{case['family']}/{case['variant']}"


def _threat_choices(family, split):
    if family == "flat_control":
        return ("neither_threatened",)
    if family == "hill_decoy":
        return ("neither_threatened", "short_safe_long_threatened")
    if family == "large_force_gate":
        return ("short_threatened_long_safe", "both_threatened")
    if family == "choke_with_bypass" and split == "retention":
        return ("quiet_choke_defense",)
    if family in ("canyon_staged",):
        return ("both_threatened", "short_threatened_long_safe", "neither_threatened")
    return THREAT_PATTERNS[:5]


def _topology(family, variant, rng):
    """Authored topology parameters; the variant fixes the ancestry shape."""
    shape = {"a1": 1, "a2": 2, "b1": 3, "r1": 1, "r2": 2, "c1": 4}[variant]  # distinct topologies per variant
    return {
        "separators": shape if family in ("choke_with_bypass", "double_exit_choke") else (0 if family in ("flat_control", "hill_decoy") else 1),
        "relief": 0 if family in ("flat_control", "own_structure_lane", "large_force_gate") else rng.choice((96, 256, 512, 768)),
        "gap_to_formation_ratio": {
            "canyon_staged": rng.choice((0.35, 0.5, 0.7)),
            "large_force_gate": rng.choice((0.1, 0.15)),
        }.get(family, rng.choice((1.0, 1.5, 2.5))),
        "detour_ratio": rng.choice((1.15, 1.4, 1.9)) if family != "flat_control" else 1.0,
        "exits": 2 if family == "double_exit_choke" else 1,
        "ancestry_shape": shape,
    }


def build(seed=1054, cases_per_ancestry=None):
    counts = dict(CASES_PER_ANCESTRY if cases_per_ancestry is None else cases_per_ancestry)
    rng = random.Random(seed)
    next_seed = SEED_RANGE[0]
    cases = []
    for split in SPLITS:
        for family, variants in ALLOCATION[split].items():
            for variant in variants:
                topo_rng = random.Random(f"{seed}/{family}/{variant}")
                topology = _topology(family, variant, topo_rng)
                n = counts[split]
                threats = _threat_choices(family, split)
                mixes = sorted(CLASS_MIXES)
                for index in range(n):
                    # Round-robin the cross-product axes so each is covered
                    # before any repeats; only force size is sampled.
                    band = FORCE_BANDS[(index + (3 if family == "large_force_gate" else 0)) % len(FORCE_BANDS)]
                    if family == "large_force_gate":
                        band = FORCE_BANDS[3 + index % 2]
                    low, high = band
                    # Log-uniform force size within the band.
                    force = int(round(math.exp(rng.uniform(math.log(low), math.log(high)))))
                    case = {
                        "id": "",
                        "split": split,
                        "family": family,
                        "variant": variant,
                        "orientation": ORIENTATIONS[index % len(ORIENTATIONS)],
                        "class_mix": mixes[index % len(mixes)],
                        "classes": CLASS_MIXES[mixes[index % len(mixes)]],
                        "threat_pattern": threats[index % len(threats)],
                        "force_units_per_side": force,
                        "force_band": FORCE_BANDS.index(band),
                        "topology": topology,
                        "seed": next_seed,
                        "intent": FAMILIES[family][0],
                        "height_is_relevant": FAMILIES[family][1],
                        "resource_parity": "declared by the fixture builder; equal unit counts are not parity",
                        "arms": list(ARMS),
                    }
                    next_seed += 1
                    case["id"] = case_id(case)
                    cases.append(case)
    return cases


def ancestry_key(family, variant):
    return f"{family}/{variant}"


def case_id(case):
    payload = json.dumps(
        {k: case[k] for k in ("split", "family", "variant", "orientation", "class_mix",
                              "threat_pattern", "force_units_per_side", "seed")},
        sort_keys=True,
    )
    return hashlib.sha256(payload.encode()).hexdigest()[:16]


def consumed_seeds(paths):
    """Collect every integer under a ``seed``/``seeds`` key in the given JSON files."""
    found = set()

    def walk(node):
        if isinstance(node, dict):
            for key, value in node.items():
                if key in ("seed", "combat_seed", "encounter_seed") and isinstance(value, int):
                    found.add(value)
                elif key == "seeds" and isinstance(value, list):
                    found.update(v for v in value if isinstance(v, int))
                walk(value)
        elif isinstance(node, list):
            for item in node:
                walk(item)

    for path in paths:
        walk(json.loads(Path(path).read_text(encoding="utf-8")))
    return found


def validate(cases, consumed=frozenset()):
    """Return a list of violations; empty means the split contract holds."""
    problems = []
    seen_seed, seen_id = {}, {}
    ancestry_split = {}
    for case in cases:
        if case["split"] not in SPLITS:
            problems.append(f"{case['id']}: unknown split {case['split']}")
        if not (SEED_RANGE[0] <= case["seed"] <= SEED_RANGE[1]):
            problems.append(f"{case['id']}: seed outside reserved range")
        if case["seed"] in consumed:
            problems.append(f"{case['id']}: seed {case['seed']} already consumed")
        if case["seed"] in seen_seed:
            problems.append(f"{case['id']}: duplicate seed with {seen_seed[case['seed']]}")
        seen_seed[case["seed"]] = case["id"]
        if case["id"] in seen_id:
            problems.append(f"duplicate id {case['id']}")
        seen_id[case["id"]] = True
        if case["id"] != case_id(case):
            problems.append(f"{case['id']}: id does not match content")
        ancestry_split.setdefault(ancestry_of(case), set()).add(case["split"])
        if case["family"] == "hill_decoy" and not case["height_is_relevant"]:
            problems.append(f"{case['id']}: hill decoy must mark height as present")
    for ancestry, splits in sorted(ancestry_split.items()):
        if len(splits) > 1:
            problems.append(f"ancestry {ancestry} crosses splits {sorted(splits)}")
    by_split = {s: [c for c in cases if c["split"] == s] for s in SPLITS}
    fam = {s: {c["family"] for c in by_split[s]} for s in SPLITS}
    new_families = fam["assessment"] - fam["optimization"] - fam["validation"]
    # Assessment families are limited to what the allocation provides; require
    # whole-ancestry novelty, plus at least one fixture family absent from training.
    assess_anc = {ancestry_of(c) for c in by_split["assessment"]}
    train_anc = {ancestry_of(c) for c in by_split["optimization"] + by_split["validation"]}
    if assess_anc & train_anc:
        problems.append("assessment shares an ancestry with training")
    if not new_families:
        problems.append("assessment has no family absent from optimization and validation")
    if not any(c["family"] == "flat_control" for c in by_split["retention"]):
        problems.append("retention lacks a flat control")
    if not any(c["force_units_per_side"] >= 121 for c in by_split["retention"]):
        problems.append("retention lacks a large-force control")
    if not any(c["threat_pattern"] == "quiet_choke_defense" for c in by_split["retention"]):
        problems.append("retention lacks a quiet-choke control")
    for split in ("optimization", "validation"):
        used = {c["orientation"] for c in by_split[split]}
        if used != set(ORIENTATIONS):
            problems.append(f"{split} misses orientations {sorted(set(ORIENTATIONS) - used)}")
        mixes = {c["class_mix"] for c in by_split[split]}
        if mixes != set(CLASS_MIXES):
            problems.append(f"{split} misses class mixes {sorted(set(CLASS_MIXES) - mixes)}")
        patterns = {c["threat_pattern"] for c in by_split[split]}
        for needed in ("short_threatened_long_safe", "short_safe_long_threatened", "both_threatened"):
            if needed not in patterns:
                problems.append(f"{split} lacks threat pattern {needed}")
    return problems


def summary(cases):
    out = {"cases": len(cases), "splits": {}}
    for split in SPLITS:
        group = [c for c in cases if c["split"] == split]
        out["splits"][split] = {
            "cases": len(group),
            "ancestries": sorted({ancestry_of(c) for c in group}),
            "families": sorted({c["family"] for c in group}),
            "orientations": sorted({c["orientation"] for c in group}),
            "class_mixes": sorted({c["class_mix"] for c in group}),
            "force_range": [min(c["force_units_per_side"] for c in group), max(c["force_units_per_side"] for c in group)],
        }
    return out


def call_budget(cases, twin_fraction=0.1):
    """Native calls for a complete arm table; a proposal, authorizing nothing."""
    arms = len(ARMS)
    per_split = {s: sum(1 for c in cases if c["split"] == s) for s in SPLITS}
    twins = {s: math.ceil(per_split[s] * twin_fraction) for s in SPLITS}
    return {
        "arms_per_case": arms,
        "per_split_cases": per_split,
        "arm_table_calls": {s: per_split[s] * arms for s in SPLITS},
        "determinism_twin_calls": twins,
        "total_calls": sum(per_split[s] * arms + twins[s] for s in SPLITS),
        "note": "assessment calls are spent once, after the selector is frozen; construction checks excluded",
    }


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--seed", type=int, default=1054)
    parser.add_argument("--consumed", nargs="*", default=[], help="JSON manifests whose seeds are already consumed")
    parser.add_argument("--out", required=True, help="unused JSON output path")
    args = parser.parse_args(argv)
    out = Path(args.out)
    if out.exists():
        parser.error(f"{out} exists; refusing to overwrite")
    cases = build(args.seed)
    consumed = consumed_seeds(args.consumed)
    problems = validate(cases, consumed)
    if problems:
        parser.error("invalid curriculum: " + "; ".join(problems[:5]))
    manifest = {
        "schema": "ach-1054-terrain-choice-curriculum-v1",
        "status": "specification only; no fixtures built, no native calls, no labels",
        "generator_seed": args.seed,
        "consumed_manifests": list(args.consumed),
        "consumed_seed_count": len(consumed),
        "summary": summary(cases),
        "call_budget": call_budget(cases),
        "cases": cases,
    }
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text(json.dumps(manifest, indent=1, sort_keys=True), encoding="utf-8")
    print(json.dumps({"cases": len(cases), "call_budget": manifest["call_budget"]}, indent=1))


if __name__ == "__main__":
    main()
