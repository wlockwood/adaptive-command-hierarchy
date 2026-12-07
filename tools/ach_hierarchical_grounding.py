"""Matched, side-scoped hierarchy evaluation in native MiniBAR openings."""
from __future__ import annotations

import hashlib
import json
import math
from pathlib import Path
import shutil

if __package__:
    from .audit_operations_delivery import audit_source_trace
    from .overnight_fixed_training import persist, raw
else:
    from audit_operations_delivery import audit_source_trace
    from overnight_fixed_training import persist, raw


ARMS = {
    "baseline": (False, False),
    "operations": (True, False),
    "quartermaster": (False, True),
    "both": (True, True),
}
LAYERS = ("operations", "quartermaster")
STRATEGY_LAYERS = ("strategy", "operations")
STRATEGY_ARMS = {"baseline": (False, False), "strategy": (True, False),
                 "operations": (False, True), "both": (True, True)}
STRATEGY_POSTURES = ("expand_economy", "reinforce_defense", "apply_pressure", "recover_energy")
CHOICE_EVIDENCE = {"operations": "operations_choices", "quartermaster": "investment_choices",
                   "strategy": "strategy_choices"}
SCORE_EPSILON = 1e-6
MIN_PROMOTION_CASES = 4
NATIVE_MANIFEST_CALL_LIMIT = 24
LOSS_BUDGET = {
    "active_per_case": 2,
    "active_per_panel_case": 0.5,
    "metal_per_case": 120.0,
    "metal_per_panel_case": 60.0,
}
TEMPORAL_SCORING = {
    "normalizers": {"combat_dps": 30_000, "combat_hp": 300_000,
                    "usable_energy": 300_000, "usable_metal": 300_000},
    "weights": {"combat_dps": 1, "combat_hp": 1, "usable_energy": 1, "usable_metal": 1},
}
# Give the investment selector room to act in scenarios originally authored
# for capability delivery only. These caps apply to side 0 in every cell.
INVESTMENT_OPPORTUNITIES = {"max_expansions": 2, "max_power_topups": 1, "max_defenses": 1}


def sha256(path: Path):
    with path.open("rb") as stream:
        digest = hashlib.sha256()
        for block in iter(lambda: stream.read(1 << 20), b""):
            digest.update(block)
    return digest.hexdigest()


def read(path: Path):
    return json.loads(path.read_bytes())


def casualty_evidence(arm):
    active = arm.get("active_casualties")
    unfinished = arm.get("unfinished_casualties")
    metal = arm.get("casualty_metal")
    if (type(active) is not int or active < 0
            or type(unfinished) is not int or unfinished < 0
            or active + unfinished != arm.get("casualties")
            or type(metal) not in (int, float) or not math.isfinite(metal) or metal < 0):
        raise ValueError("missing or invalid casualty evidence for bounded promotion")
    return active, unfinished, metal


def score_panel(panel, *, bounded_losses=False, candidate_layers=LAYERS):
    return _score_panel(panel, LAYERS, ARMS, bounded_losses=bounded_losses,
                        candidate_layers=candidate_layers)


def _score_panel(panel, layers, arms, *, bounded_losses, candidate_layers):
    if not candidate_layers or not set(candidate_layers) <= set(layers):
        raise ValueError("expected at least one known candidate layer")
    if not panel or any(set(row) != set(arms) for row in panel):
        raise ValueError("the complete matched four-cell panel is required")
    if bounded_losses and len(panel) < MIN_PROMOTION_CASES:
        raise ValueError("bounded loss promotion requires at least four fresh matched cases")
    if any(not math.isfinite(row[arm]["score"]) for row in panel for arm in arms):
        raise ValueError("the panel contains a non-finite score")
    means = {arm: math.fsum(row[arm]["score"] for row in panel) / len(panel) for arm in arms}
    solo = {arm: means[arm] - means["baseline"] for arm in layers}
    joint = means["both"] - means["baseline"]
    interaction = joint - sum(solo.values())
    failures = []
    budget_use = {arm: dict(additional_active=0, additional_metal=0.0) for arm in arms if arm != "baseline"}
    for index, row in enumerate(panel):
        baseline = row["baseline"]
        if bounded_losses:
            baseline_active, baseline_unfinished, baseline_metal = casualty_evidence(baseline)
        for arm, result in row.items():
            prefix = f"case {index + 1}, {arm}"
            if result["audit"]["disposition"] != "verified":
                failures.append(f"{prefix}: delivery audit {result['audit']['disposition']}")
            if result["resource_violations"]:
                failures.append(f"{prefix}: resource conservation {result['resource_violations']}")
            if bounded_losses:
                active, unfinished, metal = casualty_evidence(result)
                if arm != "baseline":
                    added_active, added_metal = max(0, active - baseline_active), max(0.0, metal - baseline_metal)
                    budget_use[arm]["additional_active"] += added_active
                    budget_use[arm]["additional_metal"] += added_metal
                    if added_active > LOSS_BUDGET["active_per_case"]:
                        failures.append(f"{prefix}: elevated active casualties beyond the case limit")
                    if added_metal > LOSS_BUDGET["metal_per_case"] + SCORE_EPSILON:
                        failures.append(f"{prefix}: elevated casualty metal beyond the case limit")
                    if unfinished > baseline_unfinished:
                        failures.append(f"{prefix}: elevated unfinished casualties")
            elif result["casualties"] > baseline["casualties"]:
                failures.append(f"{prefix}: elevated side-0 casualties")
            if result["unserved_requests"] > baseline["unserved_requests"]:
                failures.append(f"{prefix}: elevated unserved delivery requests")
            if result["score"] < baseline["score"] - SCORE_EPSILON:
                failures.append(f"{prefix}: score regressed against the matched baseline")
            if result.get("unresolved_objective_targets"):
                failures.append(f"{prefix}: unresolved physical objective identities")
            baseline_successes = set(map(tuple, baseline["successful_objectives"]))
            if not baseline_successes.issubset(map(tuple, result["successful_objectives"])):
                failures.append(f"{prefix}: lost a baseline physical objective")
            for layer, enabled in zip(layers, arms[arm], strict=True):
                if enabled and layer in candidate_layers and not result[CHOICE_EVIDENCE[layer]]:
                    failures.append(f"{prefix}: no actor-legal {layer.title()} choices")
    if bounded_losses:
        for arm, additions in budget_use.items():
            if additions["additional_active"] > len(panel) * LOSS_BUDGET["active_per_panel_case"]:
                failures.append(f"{arm}: exceeded panel active casualty budget")
            if additions["additional_metal"] > len(panel) * LOSS_BUDGET["metal_per_panel_case"] + SCORE_EPSILON:
                failures.append(f"{arm}: exceeded panel casualty metal budget")
    if joint <= SCORE_EPSILON:
        failures.append("the joint cell did not improve over baseline")
    if interaction < -SCORE_EPSILON:
        failures.append(f"negative {' × '.join(layer.title() for layer in layers)} interaction")
    # A positive interaction alone may mask the joint cell losing to a solo
    # gain when the other candidate is ineffective or harmful.
    if joint < max(solo.values()) - SCORE_EPSILON:
        failures.append("the joint cell regressed from the stronger solo cell")
    promote = [layer for layer, delta in solo.items()
               if layer in candidate_layers and delta > SCORE_EPSILON and not failures]
    return dict(means=means, solo_deltas=solo, joint_delta=joint, interaction=interaction,
                promote=promote, failures=failures, loss_budget=LOSS_BUDGET if bounded_losses else None,
                loss_budget_use=budget_use if bounded_losses else None)


def score_strategy_panel(panel):
    report = _score_panel(panel, STRATEGY_LAYERS, STRATEGY_ARMS, bounded_losses=True,
                          candidate_layers=STRATEGY_LAYERS)
    failures = report["failures"]
    for index, row in enumerate(panel, 1):
        for arm, result in row.items():
            if result.get("strategy_records_truncated"):
                failures.append(f"case {index}, {arm}: Strategy records truncated")
        operations, both = row["operations"], row["both"]
        if not set(map(tuple, operations["successful_objectives"])).issubset(
                map(tuple, both["successful_objectives"])):
            failures.append(f"case {index}, both: lost an Operations physical objective")
        if both["unserved_requests"] > operations["unserved_requests"]:
            failures.append(f"case {index}, both: elevated unserved requests over Operations")
    gain_under_operations = report["means"]["both"] - report["means"]["operations"]
    if gain_under_operations <= SCORE_EPSILON:
        failures.append("Strategy did not improve over the matched Operations control")
    report["strategy_gain_under_operations"] = gain_under_operations
    report["promote"] = (["strategy"] if not failures
                         and report["solo_deltas"]["strategy"] > SCORE_EPSILON else [])
    return report


def resource_violations(sides):
    violations = []
    for side in sides:
        for resource in ("metal", "energy"):
            economy = side["economy"]
            initial = side["initial_resources"][resource]
            generated, spent, overflow, stored = (
                economy[f"{resource}_{key}"] for key in ("generated", "spent", "overflow", "stored")
            )
            values = (initial, generated, spent, overflow, stored)
            if (not all(math.isfinite(value) and value >= 0 for value in values)
                    or not math.isclose(initial + generated, spent + overflow + stored,
                                        rel_tol=1e-8, abs_tol=1e-4)):
                violations.append(f"side {side['side']} {resource}")
    return violations


def _mobile_objective_identities(scenario, enemy, casualties):
    if scenario is None:
        return {}
    jobs = {str(job["frame"]): job for job in enemy["jobs"] if job["frame"] is not None}
    deaths = {str(row["unit"]): row for row in casualties
              if row["side"] == 1 and row["was_active"]}
    identities = {}
    if scenario.get("starts"):
        start = scenario["starts"][1]
        possible = [unit for unit, row in deaths.items() if unit not in jobs
                    and row["role"] == "builder" and row["definition"] == start["definition"]]
        if len(possible) == 1:
            p = start["position"]
            identities[possible[0]] = ("destroy", 1, start["definition"], p["x"], p["z"], "start")

    # The runtime assigns job 1,000,001 + index on side 1. A scripted
    # opponent without economy or energy transforms keeps its authored slots.
    opponent_economy = (scenario.get("adaptive_economy_per_side") or [None, None])[1]
    if not scenario.get("plans") or scenario.get("adaptive_energy") or scenario.get("adaptive_economy") \
            or opponent_economy is not None:
        return identities
    plan = scenario["plans"][1]
    for unit, job in jobs.items():
        death = deaths.get(unit)
        if (death is None or job.get("job") is None or job["requested_position"] is not None
                or job["completed_tick"] is None or not job.get("activated")):
            continue
        index = job["job"] - 1_000_001
        if 0 <= index < len(plan):
            step = plan[index]
            if step.get("kind") == "produce" and step["definition"] == job["definition"] == death["definition"]:
                p = step["position"]
                identities[unit] = ("destroy", 1, job["definition"], p["x"], p["z"], "authored_production", index)
    return identities


def _lost_protected_site(goal, jobs, casualties, destructions):
    target, deadline = goal["target"], goal.get("tick")
    matches = [row for row in destructions if row["unit"] == target]
    if type(deadline) is not int or len(matches) != 1 or matches[0]["tick"] <= deadline:
        return None
    losses = [row for row in casualties if row["unit"] == target and row["side"] == 0
              and row["tick"] == matches[0]["tick"] and row["was_active"] is True
              and row["role"] in ("structure", "factory")]
    sites = [row for row in jobs if row["frame"] == target]
    if len(losses) != 1 or len(sites) != 1:
        return None
    site = sites[0]
    position = site["requested_position"]
    if (site["definition"] == losses[0]["definition"] and site["state"] == "lost"
            and site["activated"] is True and type(site["completed_tick"]) is int
            and site["completed_tick"] <= deadline and position is not None
            and all(math.isfinite(position[axis]) for axis in ("x", "z"))):
        return site
    return None


def prepared_objective_jobs(result_path, scenario):
    """Return the prepared queues only when the native inputs attest their provenance."""
    if scenario.get("schema_version") != 2:
        return None
    native = Path(result_path).parent
    try:
        manifest = read(native / "manifest.json")
        plan = manifest["effective_plan"]
        resolved = manifest["resolved_config"]
        if (read(native / "scenario.json") != scenario or plan["schema_version"] != 1
                or len(plan["plan_sha256"]) != 64
                or any(resolved[key] != scenario[key] for key in ("name", "seed", "max_ticks", "schema_version"))):
            return None
        inputs = plan["inputs"]
        names = [("map.json", "map_sha256"), ("catalog.json", "catalog_sha256")]
        if inputs.get("wind_contract_sha256") is not None:
            names.append(("wind-contract.json", "wind_contract_sha256"))
        if any(sha256(native / "inputs" / name) != inputs[key] for name, key in names):
            return None
        try:
            preview = read(native.parent / "preview-process" / "stdout.log")
        except FileNotFoundError:
            preview = plan  # Direct native runs may omit an independent preview.
        if preview != plan or len(plan["sides"]) != 2:
            return None
        jobs = {side["side"]: side["host_jobs"] for side in plan["sides"]}
        if jobs.keys() == {0, 1} and all(isinstance(queue, list) for queue in jobs.values()):
            return jobs
    except (OSError, KeyError, TypeError, ValueError):
        return None
    return None


def _prepared_mobile_objective(mission, side, prepared_jobs, casualties, destructions):
    goal = mission["success"]
    kind, target, owner = goal["kind"], goal["target"], side["side"]
    matches = [job for job in side["jobs"] if job["frame"] == target]
    if len(matches) != 1:
        return None
    job = matches[0]
    index = job["job"] - owner * 1_000_000 - 1
    completed = job["completed_tick"]
    if not 0 <= index < len(prepared_jobs) or job["requested_position"] is not None:
        return None
    step = prepared_jobs[index]
    if step.get("kind") != "produce" or step.get("definition") != job["definition"]:
        return None
    position = step["position"]
    if not all(math.isfinite(position[axis]) for axis in ("x", "z")):
        return None
    deaths = [loss for loss in casualties if loss["unit"] == target and loss["side"] == owner
              and loss["definition"] == job["definition"]
              and loss["role"] in ("builder", "combat")]
    destroyed = [record["tick"] for record in destructions if record["unit"] == target]
    active = job["activated"] is True and type(completed) is int
    witnessed_loss = (len(deaths) == len(destroyed) == 1 and deaths[0]["tick"] == destroyed[0]
                       and job["state"] == "lost")
    start, stop = mission["issued"], min(mission["deadline"], mission["expires"])
    if kind == "destroy":
        if not witnessed_loss or not start <= destroyed[0] <= stop:
            return None
        if active and deaths[0]["was_active"] is True and completed <= destroyed[0]:
            return kind, owner, job["definition"], position["x"], position["z"], "prepared_production", index
        # A produced frame can be destroyed after placement but before release.
        # Its prepared queue slot and native project/frame identity still identify it.
        if (owner == 1 and job["activated"] is False and completed is None
                and deaths[0]["was_active"] is False and type(job.get("project")) is int
                and job["project"] > 0):
            return kind, owner, job["definition"], position["x"], position["z"], "prepared_production_frame", index
        return None
    else:
        if not active:
            return None
        witnessed_loss = witnessed_loss and deaths[0]["was_active"] is True and completed <= destroyed[0]
        deadline = goal["tick"]
        live = (job["state"] == "completed" and not destroyed and any(
            unit["unit"] == target and unit["definition"] == job["definition"]
            and unit["role"] in ("builder", "combat") and unit["active"] is True and unit["health"] > 0
            for unit in side["units"]
        ))
        valid = start <= deadline <= stop and completed <= deadline and (live or witnessed_loss and deadline < destroyed[0])
    if valid:
        return kind, owner, job["definition"], position["x"], position["z"], "prepared_production", index
    return None


def physical_objective_evidence(sides, objectives, *, scenario=None, casualties=(), destructions=(), prepared_jobs=None):
    """Resolve targets inside their own native run before comparing arms."""
    by_side = {side["side"]: side for side in sides}
    owned_sites = {str(unit["unit"]): unit for unit in by_side[0]["units"]
                   if unit["role"] in ("structure", "factory") and unit["active"] and unit["health"] > 0}
    enemy_sites = {str(job["frame"]): job for job in by_side[1]["jobs"]
                   if job["frame"] is not None and job["completed_tick"] is not None
                   and job["requested_position"] is not None}
    mobile = _mobile_objective_identities(scenario, by_side[1], casualties)
    resolved, unresolved = set(), set()
    if (scenario or {}).get("schema_version") != 2:
        prepared_jobs = None
    for row in objectives:
        if row["physical_success"] is not True:
            continue
        goal = row["mission"]["success"]
        kind = goal["kind"]
        if kind not in ("protect_until", "destroy"):
            continue
        target = goal["target"]
        if kind == "protect_until":
            evidence = owned_sites.get(str(target))
            position = evidence["position"] if evidence else None
            owner = 0
            if position is None and (scenario or {}).get("schema_version") == 2:
                evidence = _lost_protected_site(goal, by_side[0]["jobs"], casualties, destructions)
                position = evidence["requested_position"] if evidence else None
        else:
            evidence = enemy_sites.get(str(target))
            position = evidence["requested_position"] if evidence else None
            owner = 1
        if position is None:
            identity = mobile.get(str(target)) if kind == "destroy" else None
            if identity is None and prepared_jobs is not None:
                identity = _prepared_mobile_objective(row["mission"], by_side[owner], prepared_jobs[owner],
                                                      casualties, destructions)
            if identity is not None:
                resolved.add(identity)
            else:
                unresolved.add((kind, target))
        else:
            resolved.add((kind, owner, evidence["definition"], position["x"], position["z"]))
    return sorted(resolved), sorted(unresolved)


def summarize(result_path, scenario, output):
    result = read(result_path)
    if (result["name"], result["seed"], result["ticks"]) != (
            scenario["name"], scenario["seed"], scenario["max_ticks"]):
        raise ValueError(f"result does not match the frozen case: {result_path}")
    sides = sorted(result["sides"], key=lambda side: side["side"])
    if [side["side"] for side in sides] != [0, 1] or not result["referee"]["native_combat_enabled"]:
        raise ValueError(f"expected two native combat sides: {result_path}")
    side = sides[0]
    supply = side.get("capability_supply") or {}
    observed = supply.get("observed_delivery") or {}
    trace = observed.get("source_trace")
    audit = {"disposition": "incomplete", "reason": "missing source trace"}
    if trace:
        wire = raw(trace)
        (output / "delivery-source-trace.json").write_bytes(wire)
        audit = audit_source_trace(wire)
        if not observed["native_launch_capture_available"]:
            audit = {"disposition": "incomplete", "reason": "native launch capture unavailable",
                     "source_audit": audit}
        if trace["last_tick"] not in (result["ticks"] - 1, result["ticks"]):
            audit = {"disposition": "incomplete", "reason": "source trace ended before the final poll",
                     "source_audit": audit}
    if supply.get("records_truncated") or observed.get("truncated"):
        audit = {"disposition": "incomplete", "reason": "delivery records truncated", "source_audit": audit}
    referee = result["referee"]
    if referee["unattributed_casualties"]:
        audit = {"disposition": "incomplete", "reason": "unattributed casualties", "source_audit": audit}
    persist(output / "delivery-audit.json", audit)
    records = supply.get("records", [])
    pending = {(row["request"], row["revision"]) for row in records
               if row["phase"] == "advice" and row["reasons"]}
    supplied = {(row["binding"]["request"], row["binding"]["revision"])
                for row in observed.get("deliveries", []) if row["ready_for_request"]}
    objectives = [{key: objective[key] for key in ("mission", "actor_status", "physical_success")}
                  for objective in side["objectives"]]
    successful_objectives, unresolved_objective_targets = physical_objective_evidence(
        sides, objectives, scenario=scenario, casualties=referee["casualties"],
        destructions=referee.get("destructions", ()), prepared_jobs=prepared_objective_jobs(result_path, scenario),
    )
    policy_events = (event["fact"] for event in (trace or {}).get("events", [])
                     if event["kind"] == "policy")
    casualties = [row for row in referee["casualties"] if row["side"] == 0]
    active_casualties = sum(row["was_active"] for row in casualties)
    macro = side.get("macro_strategy") or {}
    postures = [event["policy"] for event in macro.get("decisions", []) if event.get("policy")]
    return dict(score=side["temporal_score"]["total"] + len(successful_objectives),
                temporal_score=side["temporal_score"], objectives=objectives,
                successful_objectives=successful_objectives,
                unresolved_objective_targets=unresolved_objective_targets,
                casualties=len(casualties), active_casualties=active_casualties,
                unfinished_casualties=len(casualties) - active_casualties,
                casualty_metal=math.fsum(row["source_cost"]["metal"] for row in casualties),
                opponent_casualties=sum(row["side"] == 1 for row in referee["casualties"]),
                resource_violations=resource_violations(sides), unserved_requests=len(pending - supplied),
                operations_choices=sum(sum(event["mask"]) > 1 for event in policy_events),
                investment_choices=sum(sum(event["mask"]) > 1 for event in side.get("investment_decisions", [])),
                strategy_choices=sum(sum(event["mask"]) > 1 for event in postures),
                strategy_overrides=sum(event["action"] != event["baseline"] or event.get("applies_doctrine", False) for event in postures),
                strategy_records_truncated=macro.get("records_truncated", False),
                audit=audit, result=str(result_path))


def freeze_cases(source, destination, *, investment_opportunities=INVESTMENT_OPPORTUNITIES):
    cases = {}
    for path in sorted((source / "transfer").glob("*/scenario.json")):
        source_bytes = path.read_bytes()
        config = json.loads(source_bytes)
        if not 1 <= config["max_ticks"] <= 9000 or not config["operations"]:
            raise ValueError(f"unsupported held-out scenario: {path}")
        if (config.get("operations_policy_per_side") or config.get("investment_policy")
                or config.get("investment_policy_per_side") or config.get("adaptive_energy")):
            raise ValueError(f"unexpected actor or wind override in {path}")
        frozen = destination / path.parent.name
        frozen.mkdir(parents=True)
        (frozen / "original-scenario.json").write_bytes(source_bytes)
        pins = {"scenario": sha256(frozen / "original-scenario.json")}
        for key, filename in (("catalog_path", "catalog.json"), ("map_path", "map.json")):
            local = frozen / filename
            shutil.copyfile(path.parent / config[key], local)
            config[key] = str(local)
            pins[key] = sha256(local)
        config["capture_replay"] = False
        config.setdefault("qualification_stage", "C")
        config["capture_capability_supply_records"] = 8192
        config["observed_capability_delivery"] = True
        config["adaptive_economy_per_side"][0].update(investment_opportunities)
        config["macro_strategy_per_side"][0]["bootstrap_economy"] = True
        config["temporal_scoring"] = TEMPORAL_SCORING
        cases[path.parent.name] = (config, pins)
    if not 2 <= len(cases) <= 6 or len({row[0]["seed"] for row in cases.values()}) != len(cases):
        raise ValueError("expect two to six held-out cases with distinct authored seeds")
    return cases


def evaluate(opening, output, cases, baseline, candidates, run_command, *,
             bounded_losses=False, candidate_layers=LAYERS):
    """Predeclare all overlays, charge each native call through ach-opening, and score."""
    actors = {
        arm: ((candidates if learn_operations else baseline)["operations"],
              (candidates if learn_qm else baseline)["quartermaster"])
        for arm, (learn_operations, learn_qm) in ARMS.items()
    }
    expectations = ["complete the frozen matched four-cell horizon",
                    "verify actor-legal delivery, physical objectives, economy and casualties"]
    if bounded_losses:
        expectations.append(f"apply the fresh-panel loss budget {json.dumps(LOSS_BUDGET, sort_keys=True)}")
    results, receipt = execute_matrix(opening, output, cases, actors, run_command, expectations)
    report = score_panel(list(results.values()), bounded_losses=bounded_losses,
                         candidate_layers=candidate_layers)
    report.update(schema="ach-hierarchical-grounding-v2", cases=results,
                  candidate_layers=list(candidate_layers),
                  scoring={"temporal": TEMPORAL_SCORING, "per_distinct_physical_objective_success": 1,
                           "objective_identity": ["kind", "owner", "definition", "x", "z"]},
                  **receipt)
    persist(output / "report.json", report)
    return report


def _opening_arm(frozen, arm, actors):
    operations, quartermaster = actors
    return dict(frozen, name=f"{frozen['name']} [{arm}]",
                operations_policy_per_side=[operations, None],
                investment_policy_per_side=[
                    dict(behavior="greedy" if quartermaster else "teacher",
                         seed=frozen["seed"], model=quartermaster), None])


def strategy_arm(frozen, arm, actors):
    strategy, operations = actors
    side, opponent = frozen["macro_strategy_per_side"]
    if side is None or side.get("posture_policy") is not None:
        raise ValueError("Strategy evaluation requires a scripted side-0 macro controller")
    trained = dict(side, posture_policy=strategy) if strategy is not None else side
    if strategy is not None and strategy.get('feature_schema') == 'ach-strategy-policy-v3':
        trained['doctrine_actuation'] = True
    return dict(frozen, name=f"{frozen['name']} [{arm}]",
                macro_strategy_per_side=[trained, opponent],
                operations_policy_per_side=[operations, None], temporal_scoring=TEMPORAL_SCORING)


def strategy_calibration_returns(outcomes, oracle):
    """Return supported posture deltas with the per-game grounding limits."""
    baseline = outcomes["baseline"]
    active, unfinished, metal = casualty_evidence(baseline)
    returns = []
    for posture in STRATEGY_POSTURES:
        option = oracle["options"][posture]
        result = outcomes[posture]
        result_active, result_unfinished, result_metal = casualty_evidence(result)
        supported = (option["eligible"]
                     and result["unserved_requests"] <= baseline["unserved_requests"]
                     and result_active - active <= LOSS_BUDGET["active_per_case"]
                     and result_unfinished <= unfinished
                     and result_metal - metal <= LOSS_BUDGET["metal_per_case"] + SCORE_EPSILON)
        returns.append(option["gain"] if supported else None)
    return tuple(returns)


def score_strategy_headroom(cases, regimes):
    arms = {"baseline", "identity", *STRATEGY_POSTURES}
    if not cases or set(cases) != set(regimes) or any(set(row) != arms for row in cases.values()):
        raise ValueError("Strategy headroom requires a complete posture matrix and case regimes")

    def valid(result):
        return (math.isfinite(result["score"]) and result["audit"]["disposition"] == "verified"
                and not result["resource_violations"] and not result.get("unresolved_objective_targets")
                and not result.get("strategy_records_truncated"))

    oracle = {}
    for case, outcomes in cases.items():
        baseline, identity = outcomes["baseline"], outcomes["identity"]
        objectives = set(map(tuple, baseline["successful_objectives"]))
        identity_matches = (identity["score"] == baseline["score"]
                            and casualty_evidence(identity) == casualty_evidence(baseline)
                            and identity["unserved_requests"] == baseline["unserved_requests"]
                            and objectives == set(map(tuple, identity["successful_objectives"]))
                            and identity.get("strategy_overrides", 0) == 0)
        verified_reference = valid(baseline) and valid(identity) and identity_matches
        options = {}
        for posture in STRATEGY_POSTURES:
            result = outcomes[posture]
            gain = result["score"] - baseline["score"]
            retains = objectives.issubset(map(tuple, result["successful_objectives"]))
            options[posture] = dict(gain=gain, eligible=bool(
                verified_reference and valid(result) and retains and result["strategy_overrides"] > 0))
        best = max((posture for posture, row in options.items()
                    if row["eligible"] and row["gain"] > SCORE_EPSILON),
                   key=lambda posture: options[posture]["gain"], default=None)
        oracle[case] = dict(regime=regimes[case], posture=best, gain=options[best]["gain"] if best else 0.,
                            verified_reference=verified_reference, options=options)
        supported = strategy_calibration_returns(outcomes, oracle[case])
        oracle[case]["promotion_compatible_gain"] = max(
            (gain for gain in supported if gain is not None and gain > SCORE_EPSILON), default=0.)
    by_regime = {}
    for regime in sorted(set(regimes.values())):
        rows = [row for row in oracle.values() if row["regime"] == regime]
        by_regime[regime] = dict(cases=len(rows), verified_references=sum(row["verified_reference"] for row in rows),
                                 mean_gain=math.fsum(row["gain"] for row in rows) / len(rows),
                                 mean_promotion_compatible_gain=math.fsum(
                                     row["promotion_compatible_gain"] for row in rows) / len(rows))
    return dict(oracle=oracle, by_regime=by_regime,
                mean_eligible_gain=math.fsum(row["gain"] for row in oracle.values()) / len(oracle),
                mean_promotion_compatible_gain=math.fsum(
                    row["promotion_compatible_gain"] for row in oracle.values()) / len(oracle))


def strategy_posture_preferences(identity, *, minimum_tick_fraction=0., maximum_tick_fraction=1.):
    inputs = identity["input_names"]
    width = 1 + len(inputs)
    if (identity["feature_schema"] not in ("ach-strategy-policy-v1", "ach-strategy-policy-v2") or identity["hidden"] != 0
            or tuple(identity["action_names"]) != STRATEGY_POSTURES
            or len(identity["parameters"]) != width * len(STRATEGY_POSTURES)):
        raise ValueError("Strategy headroom requires the linear Strategy identity actor")
    if not 0. <= minimum_tick_fraction < maximum_tick_fraction <= 1.:
        raise ValueError("the Strategy preference boundary must be inside the opening")
    margin = max(abs(weight) for weight in identity["parameters"])
    if margin <= 0. or not math.isfinite(margin):
        raise ValueError("Strategy identity needs a finite positive action margin")
    preferences = {}
    for action, posture in enumerate(STRATEGY_POSTURES):
        if (minimum_tick_fraction, maximum_tick_fraction) == (0., 1.):
            parameters = identity["parameters"].copy()
            parameters[action * width] += margin + 1.
            preferences[posture] = dict(identity, parameters=parameters)
            continue
        count = len(STRATEGY_POSTURES)
        bounded_end = maximum_tick_fraction < 1.
        hidden = count + 1 + bounded_end
        parameters = [weight * 8. / margin for weight in identity["parameters"]]
        for out in range(count):
            parameters[out * width] -= 4.
        for boundary in ((minimum_tick_fraction, maximum_tick_fraction) if bounded_end else (minimum_tick_fraction,)):
            gate = [0.] * width
            gate[0] = -2048. * boundary
            gate[1 + inputs.index("tick_fraction")] = 2048.
            parameters.extend(gate)
        for out in range(count):
            row = [0.] * (hidden + 1)
            row[out + 1] = margin / 2.
            if out == action:
                row[count + 1] = margin + 1.
                if bounded_end:
                    row[-1] = -(margin + 1.)
                else:
                    row[0] = margin + 1.
            parameters.extend(row)
        preferences[posture] = dict(identity, hidden=hidden, parameters=parameters)
    return preferences


def scope_strategy_residual(actor, *, minimum_tick_fraction, maximum_tick_fraction):
    return scope_strategy_residual_windows(actor, ((minimum_tick_fraction, maximum_tick_fraction),))


def scope_strategy_residual_windows(actor, windows):
    """Scope greedy Strategy selection to ordered, disjoint phases in the v1 format."""
    inputs = actor["input_names"]
    actions = actor["action_names"]
    weights = actor["parameters"]
    width = 1 + len(inputs)
    baseline = [f"baseline_{action}" for action in STRATEGY_POSTURES]
    if (actor["feature_schema"] != "ach-strategy-policy-v1" or actor["hidden"] != 0
            or tuple(actions) != STRATEGY_POSTURES or len(weights) != width * len(actions)
            or not {"tick_fraction", *baseline}.issubset(inputs)
            or not all(math.isfinite(weight) for weight in weights)):
        raise ValueError("Strategy phase scoping requires a linear Strategy actor")
    windows = tuple(windows)
    if (not windows or any(not 0. <= start < end <= 1. for start, end in windows)
            or any(left[1] >= right[0] for left, right in zip(windows, windows[1:]))):
        raise ValueError("invalid Strategy phase scope")

    size = max(1., max(abs(weight) for weight in weights))
    parameters = []
    slope = 32_768.
    tick = 1 + inputs.index("tick_fraction")
    for feature in baseline:
        indicator = 1 + inputs.index(feature)
        identity = [0.] * width
        identity[indicator] = slope
        parameters.extend(identity)
        for window in windows:
            for boundary in window:
                gate = [0.] * width
                gate[0] = -slope * (boundary + 2.)
                gate[tick] = slope
                gate[indicator] = 2. * slope
                parameters.extend(gate)
    # A common monotone transform preserves relative learned logits.
    parameters.extend(weight / size / width for weight in weights)
    count = len(actions)
    gates = [16.] + [-8., 8.] * len(windows)
    hidden = count * (len(gates) + 1)
    for action in range(count):
        row = [0.] * (1 + hidden)
        start = 1 + action * len(gates)
        # The baseline boost is canceled only between the two edges of a window.
        row[start:start + len(gates)] = gates
        # Sum the gate terms first to preserve small logit differences in f32.
        row[1 + count * len(gates) + action] = 1.
        parameters.extend(row)
    return dict(actor, hidden=hidden, parameters=parameters)


def evaluate_strategy_headroom(opening, output, cases, regimes, identity, run_command, *, before_execution=None,
                               minimum_tick_fraction=0., maximum_tick_fraction=1.):
    actors = {"baseline": (None, None), "identity": (identity, None)}
    preferences = strategy_posture_preferences(identity, minimum_tick_fraction=minimum_tick_fraction,
                                                maximum_tick_fraction=maximum_tick_fraction)
    actors.update({posture: (policy, None) for posture, policy in preferences.items()})
    results, receipt = execute_matrix(
        opening, output, cases, actors, run_command,
        ["compare all four legal fixed Strategy postures against the scripted opening",
         "verify resource conservation, delivery audit completeness and physical objective retention"],
        scenario_for_arm=strategy_arm, before_execution=before_execution,
    )
    report = score_strategy_headroom(results, regimes)
    report.update(schema="ach-strategy-native-headroom-v1", cases=results,
                  minimum_tick_fraction=minimum_tick_fraction, maximum_tick_fraction=maximum_tick_fraction,
                  **receipt)
    persist(output / "headroom.json", report)
    return report


def evaluate_strategy(opening, output, cases, strategy, operations, run_command, *, before_execution=None):
    for actor, schema in ((strategy, "ach-strategy-policy-v1"),
                          (operations, "ach-operations-policy-v1")):
        if actor.get("feature_schema") != schema:
            raise ValueError(f"expected actor schema {schema}")
    actors = {arm: (strategy if use_strategy else None, operations if use_operations else None)
              for arm, (use_strategy, use_operations) in STRATEGY_ARMS.items()}
    results, receipt = execute_matrix(
        opening, output, cases, actors, run_command,
        ["complete the matched Strategy × Operations native horizon",
         "verify delivery, resource conservation, and physical objective retention"],
        scenario_for_arm=strategy_arm, before_execution=before_execution,
    )
    report = score_strategy_panel(list(results.values()))
    report.update(schema="ach-strategy-operations-grounding-v1", cases=results,
                  scoring={"temporal": TEMPORAL_SCORING, "per_distinct_physical_objective_success": 1},
                  **receipt)
    persist(output / "report.json", report)
    return report


def execute_matrix(opening, output, cases, actors, run_command, expectations, *, before_execution=None,
                   scenario_for_arm=_opening_arm):
    """Execute a frozen call budget using the same native validator and delivery audit."""
    calls = len(cases) * len(actors)
    if not calls:
        raise ValueError("native qualification needs cases and arms")
    output.mkdir()
    opening_hash = sha256(opening)
    matrix = {}
    for case, (frozen, pins) in cases.items():
        matrix[case] = {}
        for arm, models in actors.items():
            folder = output / case / arm
            folder.mkdir(parents=True)
            scenario = scenario_for_arm(frozen, arm, models)
            path = folder / "scenario.json"
            persist(path, scenario)
            matrix[case][arm] = dict(path=path, scenario=scenario, scenario_sha256=sha256(path),
                                     inputs=pins)
    persist(output / "matrix.json", {
        case: {arm: dict(scenario=str(cell["path"]), sha256=cell["scenario_sha256"],
                         inputs=cell["inputs"]) for arm, cell in cells.items()}
        for case, cells in matrix.items()
    })
    matrix_hash = sha256(output / "matrix.json")
    qualifications = []
    for start in range(0, calls, NATIVE_MANIFEST_CALL_LIMIT):
        count = min(calls - start, NATIVE_MANIFEST_CALL_LIMIT)
        index = len(qualifications) + 1
        name = "qualification.json" if calls <= NATIVE_MANIFEST_CALL_LIMIT else f"qualification-{index:02}.json"
        manifest = output / name
        contract = dict(schema_version=2, max_calls=count, max_captures=0,
                        matrix_sha256=matrix_hash, opening_sha256=opening_hash,
                        expectations=expectations)
        if calls > NATIVE_MANIFEST_CALL_LIMIT:
            contract["matrix_call_range"] = [start + 1, start + count]
        persist(manifest, contract)
        qualifications.append((manifest, sha256(manifest), count))
    # Preflight every arm before spending a single native call.
    for cells in matrix.values():
        for cell in cells.values():
            path = cell["path"]
            run_command([opening, "--preview", path], path.parent / "preview-process")
    if before_execution is not None:
        before_execution()
    results = {}
    expected_registrations = []
    for case, cells in matrix.items():
        results[case] = {}
        for arm, cell in cells.items():
            path, scenario = cell["path"], cell["scenario"]
            native = path.parent / "native"
            index = len(expected_registrations) // NATIVE_MANIFEST_CALL_LIMIT
            qualification, qualification_hash, _ = qualifications[index]
            if (sha256(opening) != opening_hash or sha256(qualification) != qualification_hash
                    or sha256(path) != cell["scenario_sha256"] or any(
                    sha256(Path(scenario[key])) != cell["inputs"][key]
                    for key in ("catalog_path", "map_path"))):
                raise ValueError(f"frozen grounding inputs changed: {path}")
            run_command([opening, "--scenario", path, "--out", native, "--qualification", qualification],
                        path.parent / "episode-process")
            if (sha256(native / "scenario.json") != cell["scenario_sha256"]
                    or sha256(native / "inputs/qualification-manifest.json") != qualification_hash or any(
                    sha256(native / "inputs" / name) != cell["inputs"][key]
                    for key, name in (("catalog_path", "catalog.json"), ("map_path", "map.json")))):
                raise ValueError(f"native run did not consume the pinned inputs: {native}")
            expected_registrations.append((scenario["name"], scenario["max_ticks"], scenario["qualification_stage"]))
            results[case][arm] = summarize(native / "result.json", scenario, path.parent)
            persist(output / "progress.json", results)
    receipts = []
    for index, (qualification, qualification_hash, count) in enumerate(qualifications):
        ledger = qualification.with_suffix(".ledger.jsonl")
        start = index * NATIVE_MANIFEST_CALL_LIMIT
        expected_rows = expected_registrations[start:start + count]
        registrations = [json.loads(line) for line in ledger.read_bytes().splitlines()]
        if len(registrations) != count or any(
                (row["case"], row["max_ticks"], row["stage"]) != expected
                or row["call"] != call or row["recorded_before_execution"] is not True or row["full_capture"] is not False
                for call, (row, expected) in enumerate(zip(registrations, expected_rows), 1)):
            raise ValueError(f"native qualification ledger differs from the frozen matrix: {ledger}")
        receipts.append(dict(qualification_sha256=qualification_hash, native_ledger_sha256=sha256(ledger)))
    receipt = dict(native_calls=calls, opening_sha256=opening_hash)
    if len(receipts) == 1:
        receipt.update(receipts[0])
    else:
        receipt.update(matrix_sha256=matrix_hash, qualification_receipts=[
            dict(manifest=manifest.name, native_calls=count, **digest)
            for (manifest, _, count), digest in zip(qualifications, receipts, strict=True)
        ])
    return results, receipt
