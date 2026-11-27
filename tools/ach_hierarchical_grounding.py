"""Matched, side-scoped Operations × Quartermaster opening evaluation."""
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
SCORE_EPSILON = 1e-6
MIN_PROMOTION_CASES = 4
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
    if not candidate_layers or not set(candidate_layers) <= set(LAYERS):
        raise ValueError("expected at least one known candidate layer")
    if not panel or any(set(row) != set(ARMS) for row in panel):
        raise ValueError("the complete matched four-cell panel is required")
    if bounded_losses and len(panel) < MIN_PROMOTION_CASES:
        raise ValueError("bounded loss promotion requires at least four fresh matched cases")
    if any(not math.isfinite(row[arm]["score"]) for row in panel for arm in ARMS):
        raise ValueError("the panel contains a non-finite score")
    means = {arm: math.fsum(row[arm]["score"] for row in panel) / len(panel) for arm in ARMS}
    solo = {arm: means[arm] - means["baseline"] for arm in LAYERS}
    joint = means["both"] - means["baseline"]
    interaction = joint - sum(solo.values())
    failures = []
    budget_use = {arm: dict(additional_active=0, additional_metal=0.0) for arm in ARMS if arm != "baseline"}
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
            operations, quartermaster = ARMS[arm]
            if operations and "operations" in candidate_layers and not result["operations_choices"]:
                failures.append(f"{prefix}: no actor-legal Operations choices")
            if quartermaster and "quartermaster" in candidate_layers and not result["investment_choices"]:
                failures.append(f"{prefix}: no actor-legal Quartermaster choices")
    if bounded_losses:
        for arm, additions in budget_use.items():
            if additions["additional_active"] > len(panel) * LOSS_BUDGET["active_per_panel_case"]:
                failures.append(f"{arm}: exceeded panel active casualty budget")
            if additions["additional_metal"] > len(panel) * LOSS_BUDGET["metal_per_panel_case"] + SCORE_EPSILON:
                failures.append(f"{arm}: exceeded panel casualty metal budget")
    if joint <= SCORE_EPSILON:
        failures.append("the joint cell did not improve over baseline")
    if interaction < -SCORE_EPSILON:
        failures.append("negative Operations × Quartermaster interaction")
    # A positive interaction alone may mask the joint cell losing to a solo
    # gain when the other candidate is ineffective or harmful.
    if joint < max(solo.values()) - SCORE_EPSILON:
        failures.append("the joint cell regressed from the stronger solo cell")
    promote = [layer for layer, delta in solo.items()
               if layer in candidate_layers and delta > SCORE_EPSILON and not failures]
    return dict(means=means, solo_deltas=solo, joint_delta=joint, interaction=interaction,
                promote=promote, failures=failures, loss_budget=LOSS_BUDGET if bounded_losses else None,
                loss_budget_use=budget_use if bounded_losses else None)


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


def physical_objective_evidence(sides, objectives):
    """Resolve targets inside their own native run before comparing arms."""
    by_side = {side["side"]: side for side in sides}
    owned_sites = {str(unit["unit"]): unit for unit in by_side[0]["units"]
                   if unit["role"] in ("structure", "factory") and unit["active"] and unit["health"] > 0}
    enemy_sites = {str(job["frame"]): job for job in by_side[1]["jobs"]
                   if job["frame"] is not None and job["completed_tick"] is not None
                   and job["requested_position"] is not None}
    resolved, unresolved = set(), set()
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
        else:
            evidence = enemy_sites.get(str(target))
            position = evidence["requested_position"] if evidence else None
            owner = 1
        if position is None:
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
    successful_objectives, unresolved_objective_targets = physical_objective_evidence(sides, objectives)
    policy_events = (event["fact"] for event in (trace or {}).get("events", [])
                     if event["kind"] == "policy")
    casualties = [row for row in referee["casualties"] if row["side"] == 0]
    active_casualties = sum(row["was_active"] for row in casualties)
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


def execute_matrix(opening, output, cases, actors, run_command, expectations, *, before_execution=None):
    """Execute a frozen call budget using the same native validator and delivery audit."""
    output.mkdir()
    qualification = output / "qualification.json"
    calls = len(cases) * len(actors)
    opening_hash = sha256(opening)
    matrix = {}
    for case, (frozen, pins) in cases.items():
        matrix[case] = {}
        for arm, (operations, quartermaster) in actors.items():
            folder = output / case / arm
            folder.mkdir(parents=True)
            scenario = dict(frozen, name=f"{frozen['name']} [{arm}]",
                            operations_policy_per_side=[operations, None],
                            investment_policy_per_side=[
                                dict(behavior="greedy" if quartermaster else "teacher",
                                     seed=frozen["seed"], model=quartermaster), None])
            path = folder / "scenario.json"
            persist(path, scenario)
            matrix[case][arm] = dict(path=path, scenario=scenario, scenario_sha256=sha256(path),
                                     inputs=pins)
    persist(output / "matrix.json", {
        case: {arm: dict(scenario=str(cell["path"]), sha256=cell["scenario_sha256"],
                         inputs=cell["inputs"]) for arm, cell in cells.items()}
        for case, cells in matrix.items()
    })
    persist(qualification, dict(schema_version=2, max_calls=calls, max_captures=0,
                                matrix_sha256=sha256(output / "matrix.json"),
                                opening_sha256=opening_hash,
                                expectations=expectations))
    qualification_hash = sha256(qualification)
    # Preflight every arm before spending a single native call.
    for cells in matrix.values():
        for cell in cells.values():
            path = cell["path"]
            run_command([opening, "--preview", path], path.parent / "preview-process")
    if before_execution is not None:
        before_execution()
    results = {}
    expected_registrations = []
    ledger = qualification.with_suffix(".ledger.jsonl")
    for case, cells in matrix.items():
        results[case] = {}
        for arm, cell in cells.items():
            path, scenario = cell["path"], cell["scenario"]
            native = path.parent / "native"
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
    registrations = [json.loads(line) for line in ledger.read_bytes().splitlines()]
    if len(registrations) != calls or any(
            (row["case"], row["max_ticks"], row["stage"]) != expected
            or row["call"] != index or row["recorded_before_execution"] is not True or row["full_capture"] is not False
            for index, (row, expected) in enumerate(zip(registrations, expected_registrations), 1)):
        raise ValueError("native qualification ledger differs from the frozen matrix")
    return results, dict(native_calls=calls, opening_sha256=opening_hash,
                         qualification_sha256=qualification_hash, native_ledger_sha256=sha256(ledger))
