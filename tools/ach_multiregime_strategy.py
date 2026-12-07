"""Evaluate matched multi-regime Strategy panels with reproducible paired bootstrap."""

from collections import Counter, defaultdict
import json
import math
import random
import statistics
try:
    from tools.audit_operations_delivery import audit_source_trace
except ModuleNotFoundError:
    from audit_operations_delivery import audit_source_trace

REGIMES = ("early_rush", "greedy_eco", "energy_crunch", "delayed_heavy")
STRATEGY_INPUTS = ("tick_fraction", "metal_stock_scale", "energy_stock_scale", "net_energy_flow_scale",
                   "remaining_metal_authorization_fraction", "remaining_energy_authorization_fraction",
                   "economy_metal_charge_fraction", "economy_energy_charge_fraction",
                   "military_metal_charge_fraction", "military_energy_charge_fraction", "bootstrap_ready",
                   "defense_shortfall_scale", "raid_shortfall_scale", "visible_opportunity", "urgent_defense",
                   "anonymous_contacts_scale", "posture_dwell_fraction", "current_expand_economy",
                   "current_reinforce_defense", "current_apply_pressure", "current_recover_energy",
                   "baseline_expand_economy", "baseline_reinforce_defense", "baseline_apply_pressure",
                   "baseline_recover_energy")
STRATEGY_ACTIONS = ("expand_economy", "reinforce_defense", "apply_pressure", "recover_energy")
STRATEGY_INPUTS_V2 = STRATEGY_INPUTS + (
    "net_metal_flow_scale", "friendly_economy_count_scale", "friendly_combat_value_scale",
    "visible_hostile_combat_scale", "visible_hostile_economy_scale", "first_contact_tick_fraction",
    "recent_casualty_metal_scale")
STRATEGY_INPUTS_V3 = STRATEGY_INPUTS_V2 + (
    "visible_hostile_turrets_scale", "visible_hostile_mobile_combat_scale",
    "visible_hostile_commander_seen", "current_siege_push", "baseline_siege_push")
STRATEGY_ACTIONS_V3 = ("eco_boom", "fortify_defense", "raider_pressure", "siege_push", "energy_stabilize")


def causal_audit_valid(audit):
    """Reject invalid source audits even when a wrapper reports incomplete."""
    if not isinstance(audit, dict):
        return False
    while True:
        if audit.get("disposition") not in ("verified", "incomplete"):
            return False
        if "source_audit" not in audit:
            return True
        audit = audit["source_audit"]
        if not isinstance(audit, dict):
            return False


def valid_policy(policy):
    if not isinstance(policy, dict) or set(policy) != {"schema_version", "feature_schema", "input_names", "action_names", "hidden", "parameters"}:
        return False
    hidden = policy["hidden"]
    if type(hidden) is not int or not 0 <= hidden <= 256:
        return False
    names = {"ach-strategy-policy-v1": STRATEGY_INPUTS, "ach-strategy-policy-v2": STRATEGY_INPUTS_V2,
             "ach-strategy-policy-v3": STRATEGY_INPUTS_V3}.get(policy["feature_schema"])
    if names is None:
        return False
    v3 = policy["feature_schema"] == "ach-strategy-policy-v3"
    if v3 and hidden not in (0, 16, 32):
        return False
    actions = STRATEGY_ACTIONS_V3 if v3 else STRATEGY_ACTIONS
    width = len(names) + 1
    count = len(actions) * width if hidden == 0 else hidden * width + len(actions) * (hidden + 1)
    params = policy["parameters"]
    valid = (policy["schema_version"] == 1 and type(policy["schema_version"]) is int
            and tuple(policy["input_names"]) == names
            and tuple(policy["action_names"]) == actions
            and isinstance(params, list) and len(params) == count and count <= 65536
            and all(type(p) in (int, float) and math.isfinite(p) for p in params))
    if not valid or not v3:
        return valid
    rows = len(actions) if hidden == 0 else hidden
    return all(params[row * width + 1 + feature] == 0.0
               for row in range(rows) for feature in (17, 18, 19, 20, 35))


def integrity(result, summary, *, require_policy=True, policy=None, require_verified=False):
    try:
        side = next(row for row in result["sides"] if row["side"] == 0)
        supply = side["capability_supply"]
        observed = supply["observed_delivery"]
        trace = observed["source_trace"]
        macro = side["macro_strategy"]
        decisions = [row["policy"] for row in macro["decisions"] if row.get("policy")]
        policy_valid = not require_policy or valid_policy(policy)
        v3 = require_policy and isinstance(policy, dict) and policy.get("feature_schema") == "ach-strategy-policy-v3"
        audit = summary["audit"]
        if not causal_audit_valid(audit):
            return False
        while "source_audit" in audit:
            audit = audit["source_audit"]
        actual_audit = audit_source_trace(json.dumps(trace, allow_nan=False).encode("utf-8"))
        if actual_audit["disposition"] != audit["disposition"]:
            return False
        if (v3 or require_verified) and (summary["audit"]["disposition"] != "verified"
                                         or actual_audit["disposition"] != "verified"):
            return False
        legal = policy_valid and (bool(decisions) or not require_policy) and all(
            len(row["inputs"]) == 25 and all(type(value) in (int, float) and math.isfinite(value)
                                               for value in row["inputs"])
            and (not require_policy or policy["feature_schema"] != "ach-strategy-policy-v2"
                 or (len(row["inputs_v2"]) == 32 and row["inputs_v2"][:25] == row["inputs"]
                     and all(type(value) in (int, float) and math.isfinite(value) for value in row["inputs_v2"])))
            and (not v3 or (len(row["inputs_v3"]) == 37 and row["inputs_v3"][:25] == row["inputs"]
                 and all(type(value) in (int, float) and math.isfinite(value) for value in row["inputs_v3"])
                 and type(row.get("applies_doctrine", False)) is bool))
            and len(row["mask"]) == (5 if v3 else 4) and all(type(value) is bool for value in row["mask"])
            and type(row["action"]) is int and 0 <= row["action"] < (5 if v3 else 4) and row["mask"][row["action"]]
            for row in decisions)
        return bool(result["schema_version"] == 2 and result["ticks"] == 18000
                    and result["rejected_actions"] == 0 and not result["referee"]["unattributed_casualties"]
                    and causal_audit_valid(summary["audit"]) and not summary["resource_violations"]
                    and not summary["unresolved_objective_targets"] and not supply["records_truncated"]
                    and not observed["truncated"] and not observed["native_launches_truncated"]
                    and observed["native_launch_capture_available"] is True
                    and not trace["overflow"] and trace["schema"] == "operations-delivery-v2"
                    and trace["last_tick"] in (17999, 18000) and not macro["records_truncated"]
                    and not side.get("operations_polls_truncated", False) and legal)
    except (KeyError, StopIteration, TypeError, ValueError, OverflowError):
        return False


def trajectory_summary(polls, *, feature_count=25, windows=((3000, 7000), (7000, 13000))):
    """Summarize legal free-poll inputs in early and mid-game windows."""
    summary = []
    if windows not in (((3000, 7000),), ((3000, 7000), (7000, 13000))):
        raise ValueError('unsupported observation windows')
    for start, end in windows:
        vectors = [row["inputs"] for row in polls if start <= row["tick"] < end
                   and sum(row["mask"]) > 1]
        if feature_count not in (25, 32) or not vectors or any(len(row) != feature_count or not all(type(value) in (int, float) and math.isfinite(value)
                                                         for value in row) for row in vectors):
            raise ValueError("both windows require finite free observations of the requested schema")
        summary.extend(statistics.fmean(row[index] for row in vectors) for index in range(feature_count))
    return summary


def regime_separability(rows, *, binary_labels=None):
    """Cross-validate a nearest-centroid classifier by whole map geometry."""
    if not rows or set(row["regime"] for row in rows) != set(REGIMES):
        raise ValueError("feature data must contain all four regimes")
    if binary_labels is not None and (set(binary_labels) != set(REGIMES)
                                      or set(binary_labels.values()) != {True, False}):
        raise ValueError("binary labels must classify all four regimes into two groups")
    groups = defaultdict(list)
    width = len(rows[0]['inputs'])
    if width not in (25, 32, 50, 64):
        raise ValueError('trajectory summaries require supported feature windows')
    for row in rows:
        vector = row["inputs"]
        if len(vector) != width or not all(type(value) in (int, float) and math.isfinite(value) for value in vector):
            raise ValueError("trajectory summaries must contain finite actor-derived values of one schema")
        groups[row["geometry"]].append(row)
    predictions = []
    for geometry, held_out in groups.items():
        if len({row["regime"] for row in held_out}) != 1:
            raise ValueError("one geometry cannot cross regimes")
        train = [row for name, group in groups.items() if name != geometry for row in group]
        means = [statistics.fmean(row["inputs"][i] for row in train) for i in range(width)]
        scales = [statistics.pstdev(row["inputs"][i] for row in train) for i in range(width)]
        scales = [scale if scale > 1e-12 else 1.0 for scale in scales]
        centroids = {}
        for regime in REGIMES:
            examples = [row["inputs"] for row in train if row["regime"] == regime]
            if not examples:
                raise ValueError("every held-out fold needs all four training regimes")
            centroids[regime] = [(statistics.fmean(x[i] for x in examples) - means[i]) / scales[i]
                                 for i in range(width)]
        held = [(statistics.fmean(row["inputs"][i] for row in held_out) - means[i]) / scales[i]
                for i in range(width)]
        guess = min(REGIMES, key=lambda name: sum((a - b) ** 2 for a, b in zip(held, centroids[name])))
        prediction = {"geometry": geometry, "actual": held_out[0]["regime"], "predicted": guess}
        if binary_labels is not None:
            binary_centroids = {}
            for label in (False, True):
                examples = [row["inputs"] for row in train if binary_labels[row["regime"]] == label]
                binary_centroids[label] = [(statistics.fmean(x[i] for x in examples) - means[i]) / scales[i]
                                           for i in range(width)]
            prediction["binary_actual"] = binary_labels[held_out[0]["regime"]]
            prediction["binary_predicted"] = min((False, True), key=lambda label: sum(
                (a - b) ** 2 for a, b in zip(held, binary_centroids[label])))
        predictions.append(prediction)
    result = {"accuracy": sum(row["actual"] == row["predicted"] for row in predictions) / len(predictions),
              "chance": 0.25, "predictions": predictions}
    if binary_labels is not None:
        result["binary_accuracy"] = sum(row["binary_actual"] == row["binary_predicted"]
                                        for row in predictions) / len(predictions)
    return result


def fixed_posture_oracle(rows):
    """Choose one regime-level preference, with scripted identity as fallback."""
    if set(row["regime"] for row in rows) != set(REGIMES):
        raise ValueError("oracle requires all four regimes")
    viable = STRATEGY_ACTIONS[:3]
    groups = {name: [row for row in rows if row["regime"] == name] for name in REGIMES}
    if any(len(cases) < 2 for cases in groups.values()) or len({len(cases) for cases in groups.values()}) != 1:
        raise ValueError("oracle requires at least two balanced cases per regime")
    winners, gains, objectives = {}, [], [0, 0]
    valid = True
    for regime, cases in groups.items():
        valid &= all(row["baseline"]["integrity"] is True
                     and all(row["arms"][name]["integrity"] is True for name in viable) for row in cases)
        means = {"identity": 0.0}
        means.update({name: statistics.fmean(row["arms"][name]["score"] - row["baseline"]["score"]
                                            for row in cases) for name in viable})
        winner = max(means, key=means.get)
        winners[regime] = winner
        for row in cases:
            baseline = row["baseline"]
            selected = baseline if winner == "identity" else row["arms"][winner]
            gains.append(selected["score"] - baseline["score"])
            objectives[0] += baseline["objectives"]
            objectives[1] += selected["objectives"]
    mean_gain = statistics.fmean(gains)
    return {"winners": winners, "mean_gain": mean_gain, "integrity": bool(valid),
            "baseline_objectives": objectives[0], "oracle_objectives": objectives[1],
            "passed": bool(valid and mean_gain >= 1.0 and len(set(winners.values())) >= 2
                           and objectives[1] >= objectives[0])}


def native_arm(result, summary, *, require_policy=True, policy=None, require_verified=False):
    """Reduce a native result and its verified audit summary to panel measurements."""
    side = next(row for row in result["sides"] if row["side"] == 0)
    policies = [row["policy"] for row in side["macro_strategy"]["decisions"] if row.get("policy")]
    overrides = [row for row in policies if row["action"] != row["baseline"] or row.get("applies_doctrine", False)]
    names = STRATEGY_ACTIONS_V3 if any(row.get("inputs_v3") is not None for row in policies) else STRATEGY_ACTIONS
    counts = Counter(names[row["action"]] for row in overrides if type(row["action"]) is int
                     and 0 <= row["action"] < len(names)
                     and (not row.get("inputs_v3") or (sum(row["mask"]) > 1
                          and row["action"] != row["baseline"])))
    return {"score": summary["score"], "objectives": len(summary["successful_objectives"]),
            "factory_survived": any(unit["role"] == "factory" and unit["active"] and unit["health"] > 0
                                    for unit in side["units"]),
            "casualty_metal": summary["casualty_metal"], "integrity": integrity(result, summary, require_policy=require_policy, policy=policy, require_verified=require_verified),
            "delivery_disposition": summary["audit"]["disposition"],
            "posture": counts.most_common(1)[0][0] if counts else None,
            "overrides": len(overrides), "posture_counts": dict(counts)}


def evaluate(rows, *, bootstrap_samples=10000, seed=17, phase="development"):
    if phase not in ("development", "qualification"):
        raise ValueError("unsupported panel evaluation phase")
    if bootstrap_samples < 100 or len(rows) < 16:
        raise ValueError("a panel needs at least 16 games and 100 bootstrap samples")
    counts = Counter(row["regime"] for row in rows)
    if set(counts) != set(REGIMES) or min(counts.values()) < 4 or len(set(counts.values())) != 1:
        raise ValueError("the panel must balance at least four cases per regime")
    for field in ("case_id", "geometry", "seed"):
        if len({row[field] for row in rows}) != len(rows):
            raise ValueError(f"panel repeats a {field}")
    by_regime = defaultdict(list)
    differences = []
    for row in rows:
        control, learned = row["baseline"], row["learned"]
        for arm in (control, learned):
            if not all(math.isfinite(arm[key]) for key in ("score", "objectives", "casualty_metal")):
                raise ValueError("panel contains a non-finite measurement")
        delta = learned["score"] - control["score"]
        differences.append(delta)
        by_regime[row["regime"]].append(delta)
    mean = statistics.fmean(differences)
    randomizer = random.Random(seed)
    draws = sorted(statistics.fmean(randomizer.choice(differences) for _ in differences)
                   for _ in range(bootstrap_samples))
    lower = draws[int(0.025 * (bootstrap_samples - 1))]
    upper = draws[int(0.975 * (bootstrap_samples - 1))]
    wins = sum(delta > 0 for delta in differences)
    losses = sum(delta < 0 for delta in differences)
    ties = len(rows) - wins - losses
    win_rate = wins / (wins + losses) if wins + losses else 0.0
    means = {regime: statistics.fmean(by_regime[regime]) for regime in REGIMES}
    integrity = all(arm["integrity"] is True for row in rows for arm in (row["baseline"], row["learned"]))
    control_objectives = sum(row["baseline"]["objectives"] for row in rows)
    learned_objectives = sum(row["learned"]["objectives"] for row in rows)
    control_factories = sum(row["baseline"]["factory_survived"] for row in rows)
    learned_factories = sum(row["learned"]["factory_survived"] for row in rows)
    control_metal = statistics.fmean(row["baseline"]["casualty_metal"] for row in rows)
    learned_metal = statistics.fmean(row["learned"]["casualty_metal"] for row in rows)
    loss_limit = control_metal * (1.05 if mean >= 1.0 else 1.0)
    overrides = {row["regime"] for row in rows if row["learned"]["overrides"] > 0}
    posture_by_regime = {regime: Counter() for regime in REGIMES}
    for row in rows:
        learned = row["learned"]
        if learned["overrides"] > 0:
            counts = learned.get("posture_counts")
            posture_by_regime[row["regime"]].update(counts if counts is not None else [learned["posture"]])
    dominant = {max(counts, key=lambda posture: (counts[posture], posture))
                for counts in posture_by_regime.values() if counts}
    adaptive = len(overrides) >= 2 and len(dominant) >= 2
    broad_support = sum(value > 0 for value in means.values()) >= 3 and win_rate >= 0.6
    statistical = broad_support if phase == "qualification" else lower > 0 or broad_support
    safety = (integrity and learned_objectives >= control_objectives and learned_factories >= control_factories
              and learned_metal <= loss_limit + 1e-9)
    witness = {}
    for name in ("baseline", "learned"):
        counts = Counter(row[name].get("delivery_disposition", "unknown") for row in rows)
        witness[name] = {"verified_delivery_games": counts["verified"],
                         "verified_delivery_rate": counts["verified"] / len(rows),
                         "incomplete_delivery_games": counts["incomplete"],
                         "other_delivery_games": len(rows) - counts["verified"] - counts["incomplete"]}
    return {"passed": bool(mean >= (0.5 if phase == "development" else 0.25) and statistical and safety and adaptive), "phase": phase,
            "delivery_witness": witness,
            "paired_mean": mean, "bootstrap_95_low": lower, "bootstrap_95_high": upper,
            "regime_mean": means, "wins": wins, "ties": ties, "losses": losses, "win_rate": win_rate,
            "integrity": integrity, "adaptive": adaptive, "safety": safety,
            "posture_by_regime": {regime: dict(counts) for regime, counts in posture_by_regime.items()},
            "control_objectives": control_objectives, "learned_objectives": learned_objectives,
            "control_factories": control_factories, "learned_factories": learned_factories,
            "control_casualty_metal": control_metal, "learned_casualty_metal": learned_metal}
