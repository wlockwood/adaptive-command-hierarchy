#!/usr/bin/env python3
"""Read-only audit of development selection versus final generalization (ACH-1304).

For each completed lane of a resilient overnight campaign this reads only the
recorded files (frozen panels and manifests, ``training.jsonl``, the initial
state, raw final results) and reports:

* panel integrity, ancestry and content-level disjointness (the trainer's own
  guard compares canonical scenario *paths*, not content);
* mission/terrain/faction/force-value/size composition of train, development
  and final panels with seeded permutation tests (descriptive, n is small);
* initial-policy headroom per panel and a composition-adjusted difficulty check;
* what the development history can and cannot show about selection optimism;
* training-signal statistics (sampled train score, credit signs, eligible
  decisions, reward components) and which fields were never recorded;
* the paired final comparison as a *diagnostic only*, and a pre-declared,
  final-outcome-blind candidate list for a later fresh-panel re-score.

It never runs a native episode, never writes beside the campaign, and never
derives a threshold or a selection from final outcomes.  Output is stdout only.
Sampled-training versus greedy-evaluation semantics are reported as recorded:
training scores are sampled rollouts, development and final scores are greedy.

Campaign locations follow ``tools/ach_data_paths.py``.
"""
from __future__ import annotations

import argparse
import bisect
import hashlib
import json
import math
from collections import Counter
from pathlib import Path
import random
import statistics
import sys
from typing import Any

TOOLS_DIR = Path(__file__).resolve().parent
if str(TOOLS_DIR) not in sys.path:
    sys.path.insert(0, str(TOOLS_DIR))

import ach_data_paths

SCHEMA = "ach-development-generalization-analysis-v1"
PANELS = ("train", "development", "final")
# Qualified success scores about 1000; the best unqualified score is below 50.
SUCCESS_SCORE_FLOOR = 500.0
KIND_BY_POLICY_NAME = {"initial-actor.json": "initial", "winner.json": "selected"}
CATEGORICAL = ("mission", "terrain", "regime", "faction_own", "faction_enemy", "size_bucket", "squad_bucket")
NUMERIC = ("own_value", "enemy_value", "value_ratio", "own_count", "enemy_count", "horizon", "recon_own")
STRATUM_KEYS = ("mission", "terrain", "size_bucket")


class AnalysisError(ValueError):
    """Recorded evidence cannot be read; no partial analysis is made."""


# ----------------------------------------------------------------------------
# reading
# ----------------------------------------------------------------------------

def sha256_file(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        for chunk in iter(lambda: stream.read(1 << 20), b""):
            digest.update(chunk)
    return digest.hexdigest()


def read_json(path: Path) -> Any:
    try:
        with path.open("r", encoding="utf-8-sig") as stream:
            return json.load(stream)
    except (OSError, ValueError) as error:
        raise AnalysisError("cannot read JSON " + str(path) + ": " + str(error)) from error


def campaign_path(argument: str, repo: Path | None = None) -> Path:
    candidate = Path(argument)
    if candidate.is_absolute():
        return candidate
    return ach_data_paths.runs_root(repo) / argument


def rebase(campaign: Path, recorded: str) -> Path:
    """Map a recorded absolute path onto this campaign through its ``lanes`` part."""
    text = recorded[4:] if recorded.startswith("\\\\?\\") else recorded
    parts = [part for part in text.replace("\\", "/").split("/") if part]
    if "lanes" in parts:
        index = len(parts) - 1 - parts[::-1].index("lanes")
        return campaign.joinpath(*parts[index:])
    return Path(text)


def lane_dir(campaign: Path, lane: int) -> Path:
    return campaign / "lanes" / ("lane-%02d" % lane)


def available_lanes(campaign: Path) -> list[int]:
    found = []
    for path in sorted((campaign / "lanes").glob("lane-*")):
        if (path / "learning-000" / "training.jsonl").is_file():
            try:
                found.append(int(path.name.split("-")[1]))
            except ValueError:
                continue
    return found


def read_history(path: Path) -> list[dict]:
    records = []
    with path.open("r", encoding="utf-8") as stream:
        for number, line in enumerate(stream, 1):
            if not line.strip():
                continue
            try:
                records.append(json.loads(line))
            except ValueError as error:
                raise AnalysisError("training.jsonl line " + str(number) + ": " + str(error)) from error
    return records


# ----------------------------------------------------------------------------
# small statistics (pure Python; no numpy/scipy dependency)
# ----------------------------------------------------------------------------

def mean(values: list[float]) -> float:
    return sum(values) / len(values) if values else float("nan")


def sd(values: list[float]) -> float:
    return statistics.stdev(values) if len(values) > 1 else float("nan")


def ols(values: list[float]) -> dict:
    """Slope per index step of values against 0..n-1 with its standard error."""
    n = len(values)
    if n < 3:
        return {"slope": None, "stderr": None}
    xs = list(range(n))
    mx, my = mean(xs), mean(values)
    sxx = sum((x - mx) ** 2 for x in xs)
    slope = sum((x - mx) * (y - my) for x, y in zip(xs, values)) / sxx
    residuals = [y - (my + slope * (x - mx)) for x, y in zip(xs, values)]
    s2 = sum(r * r for r in residuals) / (n - 2)
    return {"slope": slope, "stderr": math.sqrt(s2 / sxx)}


def pearson(a: list[float], b: list[float]) -> float | None:
    if len(a) != len(b) or len(a) < 3:
        return None
    ma, mb = mean(a), mean(b)
    va = sum((x - ma) ** 2 for x in a)
    vb = sum((y - mb) ** 2 for y in b)
    if va == 0 or vb == 0:
        return None
    return sum((x - ma) * (y - mb) for x, y in zip(a, b)) / math.sqrt(va * vb)


def lag1(values: list[float]) -> float | None:
    if len(values) < 3:
        return None
    m = mean(values)
    denominator = sum((v - m) ** 2 for v in values)
    if denominator == 0:
        return None
    return sum((values[i] - m) * (values[i + 1] - m) for i in range(len(values) - 1)) / denominator


def percentile(sorted_values: list[float], fraction: float) -> float:
    return sorted_values[min(len(sorted_values) - 1, int(fraction * len(sorted_values)))]


def chi2_statistic(first: Counter, second: Counter) -> float:
    n1, n2 = sum(first.values()), sum(second.values())
    total = n1 + n2
    statistic = 0.0
    for key in set(first) | set(second):
        both = first.get(key, 0) + second.get(key, 0)
        for count, size in ((first.get(key, 0), n1), (second.get(key, 0), n2)):
            expected = both * size / total
            statistic += (count - expected) ** 2 / expected
    return statistic


def ks_statistic(first: list[float], second: list[float]) -> float:
    a, b = sorted(first), sorted(second)
    best = 0.0
    for value in sorted(set(a) | set(b)):
        best = max(best, abs(bisect.bisect_right(a, value) / len(a) - bisect.bisect_right(b, value) / len(b)))
    return best


def permutation_p(first: list, second: list, statistic, rng: random.Random, permutations: int) -> float | None:
    """Two-sided permutation p with the add-one correction; None when skipped."""
    if permutations <= 0 or not first or not second:
        return None
    observed = statistic(first, second)
    pool = list(first) + list(second)
    size = len(first)
    at_least = 1
    for _ in range(permutations):
        rng.shuffle(pool)
        if statistic(pool[:size], pool[size:]) >= observed - 1e-12:
            at_least += 1
    return at_least / (permutations + 1)


def chi2_for_lists(first: list, second: list) -> float:
    return chi2_statistic(Counter(first), Counter(second))


# ----------------------------------------------------------------------------
# panel loading
# ----------------------------------------------------------------------------

def size_bucket(count: int | None) -> str | None:
    if count is None:
        return None
    for limit, label in ((1, "1"), (4, "2-4"), (9, "5-9"), (19, "10-19")):
        if count <= limit:
            return label
    return "20+"


def squad_bucket(count: int | None) -> str | None:
    if count is None:
        return None
    return "1" if count <= 1 else "2-3" if count <= 3 else "4+"


def case_features(path: Path, panel: str, index: int, manifest_rows: dict, side: int, problems: list[str]) -> dict:
    scenario = read_json(path)
    file_key = path.parent.name + "/" + path.name
    row = manifest_rows.get(file_key)
    bots = scenario.get("bots", [])
    mission = bots[side].get("mission") if len(bots) > side else None
    enemy_mission = bots[1 - side].get("mission") if len(bots) > 1 - side else None
    map_hash = map_sha = None
    map_path = scenario.get("map_path")
    if map_path:
        candidate = (path.parent / map_path)
        if candidate.is_file():
            map_sha = sha256_file(candidate)
            try:
                map_hash = read_json(candidate).get("content_hash")
            except AnalysisError:
                map_hash = None
    features = {
        "panel": panel, "index": index, "file": file_key, "sha256": sha256_file(path),
        "seed": scenario.get("seed"), "name": scenario.get("name"), "map_sha256": map_sha,
        "map_content_hash": map_hash, "mission": mission, "enemy_mission": enemy_mission,
        "horizon": scenario.get("max_ticks"), "spawn_count": len(scenario.get("spawns", [])),
        "terrain": None, "regime": None, "faction_own": None, "faction_enemy": None,
        "own_value": None, "enemy_value": None, "value_ratio": None, "own_count": None,
        "enemy_count": None, "recon_own": None, "squad_count_own": None, "squad_bucket": None,
        "size_bucket": None, "fingerprint": None, "generation_seed": None,
    }
    if row is None:
        problems.append(panel + " " + file_key + ": no manifest row")
        return features
    forces = row.get("mobile_forces") or []
    counts = row.get("mobile_counts") or [None, None]
    squads = row.get("initial_squad_counts") or [None, None]
    recon = row.get("reconnaissance_counts") or [None, None]
    factions = row.get("factions") or [None, None]
    own = forces[side] if len(forces) > side else {}
    enemy = forces[1 - side] if len(forces) > 1 - side else {}
    features.update({
        "terrain": row.get("terrain"), "regime": row.get("regime"),
        "faction_own": factions[side], "faction_enemy": factions[1 - side],
        "own_value": own.get("value"), "enemy_value": enemy.get("value"),
        "value_ratio": row.get("enemy_own_value_ratio"),
        "own_count": counts[side], "enemy_count": counts[1 - side], "recon_own": recon[side],
        "squad_count_own": squads[side], "squad_bucket": squad_bucket(squads[side]),
        "size_bucket": size_bucket(counts[side]), "generation_seed": row.get("generation_seed"),
        "fingerprint": json.dumps(
            [mission, row.get("terrain"), sorted((own.get("definitions") or {}).items()),
             sorted((enemy.get("definitions") or {}).items())], sort_keys=True),
    })
    return features


def load_lane(campaign: Path, lane: int) -> dict:
    root = lane_dir(campaign, lane)
    problems: list[str] = []
    config = read_json(root / "frozen" / "training-config.json")
    side = int(config.get("side", 0))
    paths = {
        "train": [rebase(campaign, p) for p in config["train"]],
        "development": [rebase(campaign, p) for p in config["development"]],
    }
    finals = sorted({rebase(campaign, read_json(p)["scenario"]) for p in (root / "final").glob("a*-request.json")})
    paths["final"] = finals
    manifests, cases, manifest_info = {}, {}, {}
    for panel in PANELS:
        panel_dir = root / "frozen" / "panels" / panel
        manifest = read_json(panel_dir / "manifest.json")
        manifests[panel] = manifest
        rows = {row["file"]: row for row in manifest.get("cases", [])}
        panel_cases = [case_features(path, panel, i, rows, side, problems) for i, path in enumerate(paths[panel])]
        cases[panel] = panel_cases
        outputs = manifest.get("outputs", {})
        mismatched = [c["file"] for c in panel_cases if c["file"] in outputs and outputs[c["file"]] != c["sha256"]]
        unlisted = [c["file"] for c in panel_cases if c["file"] not in outputs]
        used = [c["file"] for c in panel_cases]
        leading = ["train/%04d.json" % i for i in range(len(used))]
        manifest_info[panel] = {
            "generator_sha256": manifest.get("generator_sha256"),
            "settings_seed": (manifest.get("settings") or {}).get("seed"),
            "manifest_rows": len(rows),
            "panel_cases": len(panel_cases),
            "used_rows_are_leading_rows": used == leading,
            "unused_rows": len(rows) - len(used),
            "output_hash_mismatch": mismatched,
            "output_hash_unlisted": unlisted,
            "all_row_generation_seeds": [r.get("generation_seed") for r in manifest.get("cases", [])],
            "partition_labels": dict(Counter(r.get("partition") for r in manifest.get("cases", []))),
        }
    history = read_history(root / "learning-000" / "training.jsonl")
    state = read_json(root / "learning-000" / "initial-state.json")
    reference = json.loads(state["initial_reference_rows_json"]) if state.get("initial_reference_rows_json") else []
    return {
        "lane": lane, "root": root, "side": side, "config": config, "cases": cases,
        "manifest_info": manifest_info, "history": history, "initial_state": state,
        "reference_rows": reference, "problems": problems,
    }


def load_final_pairs(campaign: Path, lane: int) -> tuple[list[dict], list[str]]:
    root = lane_dir(campaign, lane) / "final"
    problems: list[str] = []
    grouped: dict[str, dict] = {}
    for request_path in sorted(root.glob("a*-request.json")):
        attempt = request_path.name.split("-")[0]
        result_path = root / (attempt + "-result") / "result.json"
        if not result_path.is_file():
            problems.append(attempt + ": result missing")
            continue
        request, result = read_json(request_path), read_json(result_path)
        kind = KIND_BY_POLICY_NAME.get(Path(request["policy"].replace("\\", "/")).name)
        if kind is None:
            problems.append(attempt + ": unrecognized policy file")
            continue
        if result.get("seed") != request.get("seed") or result.get("side") != request.get("side"):
            problems.append(attempt + ": result seed or side differs from the request")
        scenario_path = rebase(campaign, request['scenario'])
        scenario_sha256 = sha256_file(scenario_path)
        policy_path = rebase(campaign, request['policy'])
        if result.get('policy_sha256') != sha256_file(policy_path):
            problems.append(attempt + ': result policy hash differs from the frozen policy')
        recorded = [item.get('sha256') for item in result.get('bundle_inputs', [])
                    if item.get('role') == 'pipeline_scenario']
        if recorded != [scenario_sha256]:
            problems.append(attempt + ': result scenario hash differs from the frozen scenario')
        key = Path(request["scenario"].replace("\\", "/")).name
        slot = grouped.setdefault(key, {})
        if kind in slot:
            problems.append(attempt + ": duplicate " + kind + " for " + key)
            continue
        outcome = result.get("outcome") or {}
        slot[kind] = {
            "score": float(result["score"]), "success": float(result["score"]) >= SUCCESS_SCORE_FLOOR,
            "ticks": result.get("native_ticks"), "losses": outcome.get("losses"),
            "seed": request["seed"],
            'side': request['side'], 'scenario_sha256': scenario_sha256,
        }
    pairs = []
    for key in sorted(grouped):
        if set(grouped[key]) != {"initial", "selected"}:
            problems.append(key + ": incomplete pair")
            continue
        if (grouped[key]['initial']['seed'], grouped[key]['initial']['side']) != (
                grouped[key]['selected']['seed'], grouped[key]['selected']['side']):
            problems.append(key + ': pair does not share seed and side')
            continue
        if grouped[key]['initial']['scenario_sha256'] != grouped[key]['selected']['scenario_sha256']:
            problems.append(key + ': pair does not share scenario content')
            continue
        pairs.append({"file": key, "index": int(key.split(".")[0]), **grouped[key]})
    return pairs, problems


# ----------------------------------------------------------------------------
# audits
# ----------------------------------------------------------------------------

def overlap_matrix(labelled: dict[str, list[dict]]) -> dict:
    """Pairwise count of shared content keys between labelled case lists."""
    keys = ("sha256", "seed", "name", "map_sha256", "map_content_hash", "generation_seed", "fingerprint")
    result: dict[str, dict] = {key: {} for key in keys}
    within: dict[str, dict] = {}
    sets = {label: {key: [c[key] for c in cases if c[key] is not None] for key in keys} for label, cases in labelled.items()}
    for label, by_key in sets.items():
        within[label] = {key: len(values) - len(set(values)) for key, values in by_key.items()}
    # Identical maps are expected for the deterministic flat terrain; report which
    # terrains the cross-panel map overlaps belong to.
    owners: dict[str, list[tuple[str, str | None]]] = {}
    for label, cases in labelled.items():
        for case in cases:
            if case["map_sha256"] is not None:
                owners.setdefault(case["map_sha256"], []).append((label, case["terrain"]))
    shared_terrains: Counter = Counter()
    for entries in owners.values():
        if len({label for label, _ in entries}) > 1:
            shared_terrains.update({terrain for _, terrain in entries})
    terrains = dict(shared_terrains)
    labels = sorted(labelled)
    for i, a in enumerate(labels):
        for b in labels[i + 1:]:
            for key in keys:
                shared = set(sets[a][key]) & set(sets[b][key])
                if shared:
                    result[key][a + " | " + b] = len(shared)
    return {"cross_panel_shared": result, "within_panel_duplicates": within, "shared_map_terrains": terrains}


def ancestry(lanes: list[dict]) -> dict:
    seeds = {}
    generators = set()
    row_seed_owner: dict[Any, list[str]] = {}
    for lane in lanes:
        for panel in PANELS:
            info = lane["manifest_info"][panel]
            label = "lane%d:%s" % (lane["lane"], panel)
            seeds[label] = info["settings_seed"]
            generators.add(info["generator_sha256"])
            for seed in info["all_row_generation_seeds"]:
                row_seed_owner.setdefault(seed, []).append(label)
    ordered = sorted((v, k) for k, v in seeds.items() if isinstance(v, int))
    return {
        "panel_settings_seeds": seeds,
        "consecutive_seed_differences": [b[0] - a[0] for a, b in zip(ordered, ordered[1:])],
        "generator_sha256_values": sorted(g for g in generators if g),
        "row_seed_shared_between_manifests": sum(1 for owners in row_seed_owner.values() if len(set(owners)) > 1),
        "row_seed_repeated_inside_a_manifest": sum(1 for owners in row_seed_owner.values() if len(owners) != len(set(owners))),
        "interpretation": "panel seeds are produced by the same generator and are arithmetically adjacent; "
                          "content disjointness is audited below, but neither disjointness nor seed arithmetic proves statistical independence",
    }


def composition(cases: dict[str, list[dict]], permutations: int, seed: int) -> dict:
    rng = random.Random(seed)
    counts = {panel: {var: dict(Counter(c[var] for c in cases[panel])) for var in CATEGORICAL} for panel in cases}
    quantiles = {}
    for panel in cases:
        quantiles[panel] = {}
        for var in NUMERIC:
            values = sorted(float(c[var]) for c in cases[panel] if c[var] is not None)
            if values:
                quantiles[panel][var] = {"n": len(values), "min": values[0], "q25": percentile(values, 0.25),
                                         "median": percentile(values, 0.5), "q75": percentile(values, 0.75), "max": values[-1]}
    tests = []
    pairs = (("train", "development"), ("train", "final"), ("development", "final"))
    for a, b in pairs:
        for var in CATEGORICAL:
            x, y = [c[var] for c in cases[a] if c[var] is not None], [c[var] for c in cases[b] if c[var] is not None]
            if x and y:
                tests.append({"pair": a + " vs " + b, "variable": var, "kind": "chi2",
                              "statistic": chi2_for_lists(x, y), "p": permutation_p(x, y, chi2_for_lists, rng, permutations)})
        for var in NUMERIC:
            x, y = [float(c[var]) for c in cases[a] if c[var] is not None], [float(c[var]) for c in cases[b] if c[var] is not None]
            if x and y:
                tests.append({"pair": a + " vs " + b, "variable": var, "kind": "ks",
                              "statistic": ks_statistic(x, y), "p": permutation_p(x, y, ks_statistic, rng, permutations)})
    evaluated = [t for t in tests if t["p"] is not None]
    return {
        "counts": counts, "numeric_quantiles": quantiles, "tests": tests,
        "tests_run": len(evaluated),
        "tests_with_p_below_0_05": sum(1 for t in evaluated if t["p"] < 0.05),
        "expected_by_chance_at_0_05": round(0.05 * len(evaluated), 2),
        "caution": "panel sizes 32/32/128: low power, so a nonsignificant test is not evidence of equivalence; "
                   "tests are uncorrected and descriptive",
    }


def stratum(case: dict, keys=("mission", "terrain")) -> str:
    return "/".join(str(case[k]) for k in keys)


def headroom(lane: dict, final_pairs: list[dict]) -> dict:
    train = lane["cases"]["train"]
    rows = lane["reference_rows"]
    problems = []
    if len(rows) != len(train):
        problems.append("initial reference rows (%d) differ from train cases (%d)" % (len(rows), len(train)))
    table: dict[str, dict] = {}
    scores_by_stratum: dict[str, list[float]] = {}
    for case, row in zip(train, rows):
        if row.get("scenario_sha256") != case["sha256"]:
            problems.append("reference row %s scenario hash differs from the frozen train scenario" % row.get("case_index"))
        success = float(row["score"]) >= SUCCESS_SCORE_FLOOR
        for key in (case["mission"], stratum(case)):
            slot = table.setdefault(key, {"cases": 0, "initial_successes": 0, "score_sum": 0.0})
            slot["cases"] += 1
            slot["initial_successes"] += int(success)
            slot["score_sum"] += float(row["score"])
        scores_by_stratum.setdefault(stratum(case), []).append(float(row["score"]))
    for slot in table.values():
        slot["initial_mean_score"] = slot.pop("score_sum") / slot["cases"]
    train_success = sum(s["initial_successes"] for k, s in table.items() if "/" not in k)
    # Composition-adjusted expectation of the initial policy's panel mean.
    adjusted = {}
    final_cases = {c["file"].split("/")[-1]: c for c in lane["cases"]["final"]}
    initial_final = {p["file"]: p["initial"] for p in final_pairs}
    for panel, actual_scores in (("final", [(final_cases[f], r["score"]) for f, r in initial_final.items() if f in final_cases]),):
        if not actual_scores:
            continue
        expected, variance = 0.0, 0.0
        for case, _ in actual_scores:
            scores = scores_by_stratum.get(stratum(case))
            if not scores or len(scores) < 2:
                expected = None
                break
            expected += mean(scores)
            variance += statistics.variance(scores)
        actual = mean([score for _, score in actual_scores])
        if expected is not None:
            n = len(actual_scores)
            standard_error = math.sqrt(variance) / n
            adjusted[panel] = {"actual_initial_mean": actual, "composition_expected": expected / n,
                               "standard_error_of_expectation": standard_error,
                               "z": (actual - expected / n) / standard_error if standard_error else None}
    # Development: only the aggregate initial score exists.
    history = lane["history"]
    d0 = lane["initial_state"]["checkpoint"]["best_development_score"]
    expected_dev = None
    dev_cases = lane["cases"]["development"]
    if dev_cases and all(scores_by_stratum.get(stratum(c)) and len(scores_by_stratum[stratum(c)]) > 1 for c in dev_cases):
        expected_dev = mean([mean(scores_by_stratum[stratum(c)]) for c in dev_cases])
        variance = sum(statistics.variance(scores_by_stratum[stratum(c)]) for c in dev_cases)
        se = math.sqrt(variance) / len(dev_cases)
        adjusted["development"] = {"actual_initial_mean": d0, "composition_expected": expected_dev,
                                   "standard_error_of_expectation": se, "z": (d0 - expected_dev) / se if se else None}
    dev_success = None
    if history:
        first = history[0]["development_reward_components"]
        n = history[0]["development_episodes"]
        nonprimary = history[0]["development_score"] - first["primary"]
        dev_success = round((d0 - nonprimary) / (1000.0 / n), 1)
    return {
        "train_initial_by_group": table,
        "train_initial_successes": train_success, "train_cases": len(train),
        "development_initial_successes_inferred": dev_success,
        "development_inference_note": "aggregate only: (initial score - non-primary score of iteration 1) / (1000 / cases); +-1 case",
        "composition_adjusted_initial_difficulty": adjusted,
        "problems": problems,
    }


def final_diagnostic(lane: dict, pairs: list[dict]) -> dict:
    cases = {c["file"].split("/")[-1]: c for c in lane["cases"]["final"]}
    deltas = [p["selected"]["score"] - p["initial"]["score"] for p in pairs]
    groups: dict[str, dict] = {}
    for pair in pairs:
        case = cases.get(pair["file"])
        if case is None:
            continue
        for key in ("mission:" + str(case["mission"]), "terrain:" + str(case["terrain"]),
                    "size:" + str(case["size_bucket"]), "mission/terrain:" + stratum(case)):
            slot = groups.setdefault(key, {"cases": 0, "initial_successes": 0, "selected_successes": 0,
                                           "gained": 0, "lost": 0, "delta_sum": 0.0})
            slot["cases"] += 1
            slot["initial_successes"] += int(pair["initial"]["success"])
            slot["selected_successes"] += int(pair["selected"]["success"])
            slot["gained"] += int((not pair["initial"]["success"]) and pair["selected"]["success"])
            slot["lost"] += int(pair["initial"]["success"] and not pair["selected"]["success"])
            slot["delta_sum"] += pair["selected"]["score"] - pair["initial"]["score"]
    for slot in groups.values():
        slot["net"] = slot["gained"] - slot["lost"]
        slot["mean_delta"] = slot["delta_sum"] / slot["cases"]
        del slot["delta_sum"]
    n = len(deltas)
    return {
        "pairs": n,
        "initial_mean": mean([p["initial"]["score"] for p in pairs]),
        "selected_mean": mean([p["selected"]["score"] for p in pairs]),
        "mean_delta": mean(deltas), "paired_sd": sd(deltas),
        "normal_95_halfwidth": 1.96 * sd(deltas) / math.sqrt(n) if n > 1 else None,
        "initial_successes": sum(p["initial"]["success"] for p in pairs),
        "selected_successes": sum(p["selected"]["success"] for p in pairs),
        "groups": dict(sorted(groups.items())),
        "use": "DIAGNOSTIC ONLY: exposed outcomes; never a label, selector or threshold source",
    }


# ----------------------------------------------------------------------------
# history
# ----------------------------------------------------------------------------

def simulate_null(dev: list[float], initial: float, simulations: int, seed: int) -> dict:
    """Stationary AR(1) null: no true change; scores wander with the observed scale.

    Compares the observed best-minus-initial and best-minus-mean with what pure
    selection from such a series produces.  Crude: the observed spread also
    contains slow drift. This illustrates an assumed null rather than providing
    a calibrated selection p-value or a formal bound on the true optimism.
    """
    n = len(dev)
    rho = lag1(dev)
    if rho is None or simulations <= 0 or n < 5:
        return {}
    rho = min(max(rho, 0.0), 0.95)
    sigma = statistics.pstdev(dev)
    rng = random.Random(seed)
    over_initial, over_mean = [], []
    innovation = math.sqrt(1 - rho * rho) * sigma
    for _ in range(simulations):
        value = rng.gauss(0, sigma)
        series = [value]
        for _ in range(n):
            value = rho * value + innovation * rng.gauss(0, 1)
            series.append(value)
        looks = series[1:]
        over_initial.append(max(looks) - series[0])
        over_mean.append(max(looks) - mean(looks))
    over_initial.sort()
    over_mean.sort()
    observed_initial = max(dev) - initial
    observed_mean = max(dev) - mean(dev)
    return {
        "rho_used": rho, "sigma_used": sigma, "simulations": simulations,
        "effective_independent_looks": n * (1 - rho) / (1 + rho),
        "observed_best_minus_initial": observed_initial,
        "null_best_minus_initial": {"median": percentile(over_initial, 0.5), "p95": percentile(over_initial, 0.95),
                                    "p_null_at_least_observed": sum(v >= observed_initial for v in over_initial) / simulations},
        "observed_best_minus_series_mean": observed_mean,
        "null_best_minus_series_mean": {"median": percentile(over_mean, 0.5), "p95": percentile(over_mean, 0.95),
                                        "p_null_at_least_observed": sum(v >= observed_mean for v in over_mean) / simulations},
    }


def history_analysis(lane: dict, simulations: int, seed: int) -> dict:
    records = lane["history"]
    state = lane["initial_state"]["checkpoint"]
    initial = float(state["best_development_score"])
    dev = [float(r["development_score"]) for r in records]
    train = [float(r["train_rollout_score_before_update"]) for r in records]
    n = len(dev)
    cases = records[0]["development_episodes"]
    per_case = 1000.0 / cases
    successes = [r["development_reward_components"]["primary"] / per_case for r in records]
    selected = records[-1]["best_iteration"]
    problems = []
    first_best = 0
    running = initial
    for index, score in enumerate(dev, 1):
        if score > running:
            running, first_best = score, index
    if first_best != selected or abs(records[-1]["best_development_score"] - running) > 1e-9:
        problems.append("recorded best iteration/score does not match the strict-greater scan of development_score")
    if type(selected) is not int or not 0 <= selected <= n:
        raise AnalysisError('selected iteration is outside the recorded history')
    selected_score = initial if selected == 0 else dev[selected-1]
    selected_successes = lane_headroom_dev(records, initial, per_case) if selected == 0 else successes[selected-1]
    windows = {}
    for w in ((1, 3, 5, 10) if selected > 0 else ()):
        around = [dev[i] for i in range(max(0, selected - 1 - w), min(n, selected + w)) if i != selected - 1]
        windows[str(w)] = {"neighbor_mean": mean(around), "selected_minus_neighbor_mean": dev[selected - 1] - mean(around),
                           "neighbor_mean_minus_initial": mean(around) - initial}
    steps = [successes[i + 1] - successes[i] for i in range(n - 1)]
    reference = lane["reference_rows"]
    reference_mean = mean([float(r["score"]) for r in reference]) if reference else None
    tail = min(10, n)
    components = {}
    for key in ("primary", "survival", "protected_asset", "raid_progress", "time_bonus", "action_penalty", "excess_loss_debt"):
        series = [r["development_reward_components"][key] for r in records]
        components[key] = {"iteration_1": series[0], "first10_mean": mean(series[:tail]), "selected": series[selected - 1] if selected > 0 else None,
                           "last10_mean": mean(series[-tail:]), "latest": series[-1]}
    train_components = {}
    for key in ("primary", "survival", "protected_asset", "raid_progress", "time_bonus"):
        series = [r["train_reward_components"][key] for r in records]
        train_components[key] = {"first10_mean": mean(series[:tail]), "last10_mean": mean(series[-tail:])}
    positive = [r["actor_advantage"]["raw_positive"] for r in records]
    negative = [r["actor_advantage"]["raw_negative"] for r in records]
    zero = [r["actor_advantage"]["raw_zero"] for r in records]
    eligible = [r["actor_advantage"]["eligible"] for r in records]
    positive_share = [p / (p + q) if p + q else float("nan") for p, q in zip(positive, negative)]
    ticks = {
        "train_ticks_per_episode": mean([r["train_ticks"] / r["train_episodes"] for r in records]),
        "dev_ticks_per_episode": mean([r["development_ticks"] / r["development_episodes"] for r in records]),
        "train_ticks_per_second_in_rollout": mean([r["train_ticks"] / r["phase_timings"]["rollout_seconds"] for r in records]),
        "dev_ticks_per_second": mean([r["development_ticks"] / r["phase_timings"]["development_seconds"] for r in records]),
        "iteration_seconds_mean": mean([r["elapsed_seconds"] for r in records]),
        "train_episodes_per_iteration": records[0]["train_episodes"],
        "dev_episodes_per_iteration": cases,
    }
    keys = set()
    for r in records:
        keys |= set(r)
    return {
        "iterations": n, "selected_iteration": selected, "development_cases": cases, "points_per_development_case": per_case,
        "initial_development_score": initial,
        "initial_development_successes_inferred": lane_headroom_dev(records, initial, per_case),
        "first_update_minus_initial": dev[0] - initial,
        "selected_development_score": selected_score, "selected_development_successes": selected_successes,
        "selected_minus_initial": selected_score - initial,
        "selected_minus_initial_in_cases": (selected_score - initial) / per_case,
        "latest_development_score": dev[-1], "latest_minus_initial": dev[-1] - initial,
        "series_mean": mean(dev), "series_median": statistics.median(dev), "series_sd": statistics.pstdev(dev),
        "iterations_above_initial": sum(1 for v in dev if v > initial), "iterations_equal_initial": sum(1 for v in dev if v == initial),
        "iterations_below_initial": sum(1 for v in dev if v < initial),
        "development_success_counts": {"min": min(successes), "max": max(successes), "selected": selected_successes},
        "lag1_autocorrelation": lag1(dev), "slope_per_iteration": ols(dev),
        "adjacent_iteration_success_change": {"mean_abs": mean([abs(s) for s in steps]), "sd": sd(steps)},
        "selection_spike": windows,
        "null_selection": simulate_null(dev, initial, simulations, seed),
        "train_sampled": {
            "slope_per_iteration": ols(train), "first10_mean": mean(train[:tail]), "last10_mean": mean(train[-tail:]),
            "initial_greedy_reference_mean": reference_mean,
            "sampled_minus_greedy_reference_first10": None if reference_mean is None else mean(train[:tail]) - reference_mean,
            "sampled_minus_greedy_reference_last10": None if reference_mean is None else mean(train[-tail:]) - reference_mean,
            "lag1_autocorrelation": lag1(train),
            "note": "sampled (temperature) rollouts of the pre-update policy versus greedy development/final evaluation: "
                    "different quantities, never compared as like for like",
        },
        "train_dev_relation": {
            "pearson_same_iteration": pearson(dev, train),
            "pearson_dev_previous_vs_train": pearson(dev[:-1], train[1:]),
            "pearson_of_changes": pearson([dev[i + 1] - dev[i] for i in range(n - 1)], [train[i + 1] - train[i] for i in range(n - 1)]),
        },
        "credit": {
            "eligible_decisions_total": sum(eligible), "positive": sum(positive), "negative": sum(negative), "zero": sum(zero),
            "negative_share_of_nonzero": sum(negative) / max(1, sum(negative) + sum(positive)),
            "zero_share": sum(zero) / max(1, sum(eligible)),
            "positive_share_of_nonzero_first10": mean(positive_share[:tail]), "positive_share_of_nonzero_last10": mean(positive_share[-tail:]),
            "positive_share_slope_per_iteration": ols(positive_share),
            "eligible_per_iteration_first10": mean(eligible[:tail]), "eligible_per_iteration_last10": mean(eligible[-tail:]),
            "eligible_slope_per_iteration": ols([float(v) for v in eligible]),
            "meaning": "eligible = sampled decisions with more than one legal action; credit = (sampled episode score - "
                       "frozen initial greedy score on the same case/seed)/1000 shared by every eligible decision of the episode",
        },
        "development_components": components, "train_components": train_components,
        "cost_model": ticks,
        "recorded_fields_absent": [name for name in ("policy_entropy", "entropy", "forced_decisions", "total_decisions",
                                                    "per_case_development", "development_cases_detail") if not any(name in k for k in keys)],
        "problems": problems,
    }


def lane_headroom_dev(records: list[dict], initial: float, per_case: float) -> float:
    first = records[0]
    nonprimary = first["development_score"] - first["development_reward_components"]["primary"]
    return round((initial - nonprimary) / per_case, 1)


def archive_completeness(lane: dict) -> dict:
    archive = lane["root"] / "learning-000" / "actor-archive"
    last = lane["history"][-1]["iteration"]
    missing = [i for i in range(0, last + 1) if not (archive / ("iteration-%06d.json" % i)).is_file()]
    return {"expected_iterations": last + 1, "missing_policy_files": missing[:20], "missing_count": len(missing)}


def stage1_candidates(lane: dict, stride: int = 10, top_k: int = 5, bottom_k: int = 5) -> dict:
    """Final-outcome-blind candidate list for a later fresh-panel re-score.

    Uses only the recorded development series: iteration 0, the selected and the
    latest iterations, every ``stride``-th iteration, and the ``top_k`` and
    ``bottom_k`` development scores (ties broken by earlier iteration).
    """
    dev = {r["iteration"]: float(r["development_score"]) for r in lane["history"]}
    last = max(dev)
    selected = lane["history"][-1]["best_iteration"]
    tags: dict[int, list[str]] = {0: ["initial"]}
    tags.setdefault(selected, []).append("selected")
    tags.setdefault(last, []).append("latest")
    for i in range(stride, last + 1, stride):
        tags.setdefault(i, []).append("stride")
    ranked = sorted(dev, key=lambda i: (-dev[i], i))
    for i in ranked[:top_k]:
        tags.setdefault(i, []).append("top_dev")
    for i in sorted(dev, key=lambda i: (dev[i], i))[:bottom_k]:
        tags.setdefault(i, []).append("bottom_dev")
    initial = float(lane["initial_state"]["checkpoint"]["best_development_score"])
    return {
        "rule": "initial + selected + latest + every %dth + top %d + bottom %d by development score" % (stride, top_k, bottom_k),
        "count": len(tags),
        "candidates": [{"iteration": i, "development_score": initial if i == 0 else dev[i], "tags": tags[i]} for i in sorted(tags)],
    }


# ----------------------------------------------------------------------------
# driver
# ----------------------------------------------------------------------------

def analyze(campaign: Path, lanes: list[int] | None = None, permutations: int = 2000, simulations: int = 4000,
            seed: int = 20261113) -> dict:
    wanted = lanes if lanes else available_lanes(campaign)
    if not wanted:
        raise AnalysisError("no lane with learning-000/training.jsonl under " + str(campaign))
    loaded = [load_lane(campaign, lane) for lane in wanted]
    labelled = {"lane%d:%s" % (lane["lane"], panel): lane["cases"][panel] for lane in loaded for panel in PANELS}
    report: dict[str, Any] = {
        "schema": SCHEMA, "campaign": str(campaign), "lanes_analyzed": wanted,
        "seeds": {"permutation_and_simulation": seed}, "lanes": {},
        "ancestry": ancestry(loaded),
        "disjointness": overlap_matrix(labelled),
    }
    for lane in loaded:
        pairs, pair_problems = load_final_pairs(campaign, lane["lane"])
        report["lanes"][str(lane["lane"])] = {
            "load_problems": lane["problems"] + pair_problems,
            "manifest_info": {p: {k: v for k, v in info.items() if k != "all_row_generation_seeds"}
                              for p, info in lane["manifest_info"].items()},
            "composition": composition(lane["cases"], permutations, seed + lane["lane"]),
            "headroom": headroom(lane, pairs),
            "history": history_analysis(lane, simulations, seed + lane["lane"]),
            "final_diagnostic": final_diagnostic(lane, pairs),
            "archive": archive_completeness(lane),
            "stage1_candidates": stage1_candidates(lane),
        }
    return report


def fmt(value: Any, digits: int = 2) -> str:
    if value is None:
        return "n/a"
    if isinstance(value, float):
        return ("%." + str(digits) + "f") % value
    return str(value)


def render_text(report: dict) -> str:
    out = ["# Development-selection versus generalization (read-only)", "campaign: " + report["campaign"], ""]
    anc = report["ancestry"]
    out += ["## Ancestry and disjointness (all analyzed panels)",
            "panel seeds: " + json.dumps(anc["panel_settings_seeds"]),
            "consecutive seed differences: " + json.dumps(anc["consecutive_seed_differences"]),
            "generator sha256 values: %d distinct" % len(anc["generator_sha256_values"]),
            "row seeds shared between manifests: %d; repeated inside one manifest: %d" % (
                anc["row_seed_shared_between_manifests"], anc["row_seed_repeated_inside_a_manifest"])]
    dis = report["disjointness"]
    out.append("terrain of cases in cross-panel shared maps: " + json.dumps(dis["shared_map_terrains"]))
    for key, found in dis["cross_panel_shared"].items():
        out.append("shared %s between panels: %s" % (key, json.dumps(found) if found else "none"))
    dup = {label: {k: v for k, v in counts.items() if v} for label, counts in dis["within_panel_duplicates"].items()}
    out.append("within-panel duplicates (nonzero only): " + json.dumps({k: v for k, v in dup.items() if v}))
    for lane, data in report["lanes"].items():
        h, hist = data["headroom"], data["history"]
        out += ["", "## Lane %s" % lane, "load problems: " + json.dumps(data["load_problems"])]
        for panel, info in data["manifest_info"].items():
            out.append("manifest %s: rows %d, used %d, leading rows only %s, unused %d, hash mismatches %d, unlisted %d" % (
                panel, info["manifest_rows"], info["panel_cases"], info["used_rows_are_leading_rows"], info["unused_rows"],
                len(info["output_hash_mismatch"]), len(info["output_hash_unlisted"])))
        comp = data["composition"]
        out.append("composition counts:")
        for var in CATEGORICAL:
            out.append("  %-13s " % var + " | ".join("%s %s" % (p, json.dumps(comp["counts"][p][var], sort_keys=True)) for p in PANELS))
        out.append("composition tests run %d, p<0.05: %d (chance expectation %s)" % (
            comp["tests_run"], comp["tests_with_p_below_0_05"], comp["expected_by_chance_at_0_05"]))
        for test in comp["tests"]:
            if test["p"] is not None and test["p"] < 0.05:
                out.append("  p=%.4f %s %s (%s %.3f)" % (test["p"], test["pair"], test["variable"], test["kind"], test["statistic"]))
        out.append("initial-policy headroom on train: %s/%s successes" % (h["train_initial_successes"], h["train_cases"]))
        for key, slot in sorted(h["train_initial_by_group"].items()):
            if "/" not in key:
                out.append("  train %s: %d/%d initial successes, mean %.1f" % (key, slot["initial_successes"], slot["cases"], slot["initial_mean_score"]))
        out.append("development initial successes (inferred): %s of %d" % (h["development_initial_successes_inferred"], hist["development_cases"]))
        for panel, row in h["composition_adjusted_initial_difficulty"].items():
            out.append("  %s: initial mean %.1f vs composition-expected %.1f (SE %.1f, z %s)" % (
                panel, row["actual_initial_mean"], row["composition_expected"], row["standard_error_of_expectation"], fmt(row["z"])))
        out += ["history: %d iterations, selected %d, one development case = %.2f points" % (
                    hist["iterations"], hist["selected_iteration"], hist["points_per_development_case"]),
                "  initial dev %.2f; selected %.2f (+%.2f = %.2f cases); latest %.2f (%+.2f vs initial)" % (
                    hist["initial_development_score"], hist["selected_development_score"], hist["selected_minus_initial"],
                    hist["selected_minus_initial_in_cases"], hist["latest_development_score"], hist["latest_minus_initial"]),
                "  series mean %.1f sd %.1f; iterations above/equal/below initial: %d/%d/%d; success counts %s" % (
                    hist["series_mean"], hist["series_sd"], hist["iterations_above_initial"], hist["iterations_equal_initial"],
                    hist["iterations_below_initial"], json.dumps(hist["development_success_counts"])),
                "  lag-1 autocorrelation %s; adjacent-iteration |change| %.2f cases (sd %.2f)" % (
                    fmt(hist["lag1_autocorrelation"]), hist["adjacent_iteration_success_change"]["mean_abs"],
                    hist["adjacent_iteration_success_change"]["sd"]),
                "  first update moved dev by %+.2f" % hist["first_update_minus_initial"],
                "  selected minus neighbor mean by window: " + json.dumps({w: round(v["selected_minus_neighbor_mean"], 1) for w, v in hist["selection_spike"].items()}),
                "  neighbor mean minus initial by window (post hoc, descriptive): " + json.dumps({w: round(v["neighbor_mean_minus_initial"], 1) for w, v in hist["selection_spike"].items()})]
        null = hist["null_selection"]
        if null:
            out.append("  AR(1) null (no true change): best-initial observed %.1f vs null median %.1f p95 %.1f P(null>=obs) %.3f; "
                       "best-mean observed %.1f vs null median %.1f; effective looks %.1f" % (
                           null["observed_best_minus_initial"], null["null_best_minus_initial"]["median"],
                           null["null_best_minus_initial"]["p95"], null["null_best_minus_initial"]["p_null_at_least_observed"],
                           null["observed_best_minus_series_mean"], null["null_best_minus_series_mean"]["median"],
                           null["effective_independent_looks"]))
        tr = hist["train_sampled"]
        out += ["  sampled train score: first10 %.1f last10 %.1f slope %s +- %s /iteration; greedy initial reference mean %s" % (
                    tr["first10_mean"], tr["last10_mean"], fmt(tr["slope_per_iteration"]["slope"], 3),
                    fmt(tr["slope_per_iteration"]["stderr"], 3), fmt(tr["initial_greedy_reference_mean"], 1)),
                "  train/dev relation: " + json.dumps({k: None if v is None else round(v, 3) for k, v in hist["train_dev_relation"].items()}),
                "  credit: " + json.dumps({k: (round(v, 4) if isinstance(v, float) else v) for k, v in hist["credit"].items()
                                           if k not in ("meaning", "positive_share_slope_per_iteration", "eligible_slope_per_iteration")}),
                "  recorded fields absent: " + json.dumps(hist["recorded_fields_absent"]),
                "  cost model: " + json.dumps({k: round(v, 1) for k, v in hist["cost_model"].items()}),
                "  archive: " + json.dumps(data["archive"])]
        fd = data["final_diagnostic"]
        out += ["final (diagnostic only): %d pairs, initial %.2f selected %.2f delta %+.2f (+-%s), successes %d -> %d" % (
                    fd["pairs"], fd["initial_mean"], fd["selected_mean"], fd["mean_delta"], fmt(fd["normal_95_halfwidth"]),
                    fd["initial_successes"], fd["selected_successes"])]
        for key, slot in fd["groups"].items():
            if key.startswith("mission:") or key.startswith("terrain:"):
                out.append("  %-16s n=%d initial %d selected %d gained %d lost %d" % (
                    key, slot["cases"], slot["initial_successes"], slot["selected_successes"], slot["gained"], slot["lost"]))
        cand = data["stage1_candidates"]
        out.append("stage-1 candidate rule: %s -> %d checkpoints" % (cand["rule"], cand["count"]))
        out.append("  iterations: " + ",".join(str(c["iteration"]) for c in cand["candidates"]))
    return "\n".join(out)


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("campaign", help="campaign name under the runs root, or an absolute path")
    parser.add_argument("--lane", type=int, action="append", help="lane number (repeatable); default every lane with a history")
    parser.add_argument("--json", action="store_true", help="emit the full structured result")
    parser.add_argument("--permutations", type=int, default=2000, help="composition permutations (0 skips the tests)")
    parser.add_argument("--simulations", type=int, default=4000, help="AR(1) null simulations (0 skips)")
    parser.add_argument("--seed", type=int, default=20261113)
    args = parser.parse_args(argv)
    try:
        report = analyze(campaign_path(args.campaign), args.lane, args.permutations, args.simulations, args.seed)
    except (AnalysisError, KeyError, ValueError, OSError) as error:
        print("analysis refused: " + str(error), file=sys.stderr)
        return 2
    print(json.dumps(report, indent=1, sort_keys=True) if args.json else render_text(report))
    integrity_problems = any(
        lane['load_problems'] or lane['history']['problems'] or lane['headroom']['problems']
        or any(info['output_hash_mismatch'] or info['output_hash_unlisted']
               for info in lane['manifest_info'].values())
        for lane in report['lanes'].values()
    )
    return int(integrity_problems)


if __name__ == "__main__":
    sys.exit(main())
