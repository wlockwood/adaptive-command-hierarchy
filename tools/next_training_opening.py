"""Opening lane for next_training_pilot. Uses the existing metered timing engine."""

import argparse
import hashlib
import json
from pathlib import Path
import shutil
import sys
import time

from next_training_pilot import (
    GIB, MIB, REVIEW, ROOT, binary, owned_call, pin, read, require, verify, write,
)
from opening_timing import contract, engine
from opening_timing.clock import iso_after


FINANCE = REVIEW / "board-wave-20261118-finance"
PRIOR = ROOT / "runs/ach-opening-timing-minipilot-20261111/root-model-preparation-v1"
REQUIRED_GATES = ("zero_rejected_actions", "zero_rejected_jobs", "zero_unresolved_jobs",
                  "bootstrap_completed", "paid_choice_coverage")
METRICS = ("metal_usable_time", "energy_usable_time", "combat_dps_seconds",
           "combat_hp_seconds", "live_defense_hp_equivalent", "resource_value_lost")


def prepare_opening(directory, seed, updates):
    native = binary("ach-opening")
    evidence = binary("ach-opening-evidence")
    learner = binary("ach-opening-learn")
    matrix = read(FINANCE / "qualified-paid-choice-development-matrix-v2.json")
    require(matrix["development_only"] and matrix["unchanged_coverage_and_outcome_gates_pass"],
            "opening antecedents lack paid-choice coverage")
    cases = matrix["opportunities"]
    require(len(cases) == 3, "need two distinct training layouts and one final layout")
    templates = {}
    # Keep all bootstrap sites fixed. Change one independent observed metal vacancy
    # in each descendant and prospectively re-check the actual choice coverage.
    for i, (label, antecedent) in enumerate(zip(("train-a", "train-b", "final"), cases, strict=True)):
        source = verify(antecedent["input"])
        prior_manifest = read(verify(antecedent["manifest"]))
        reg = read(source.parent.parent / "registration.json")
        old_assets = {Path(asset["path"]).name: verify(asset) for asset in reg["assets"]}
        cfg, map_data = read(source), read(old_assets["map.json"])
        original = next(n for n in map_data["metal_nodes"] if n["x"] == 1152 and 280 <= n["z"] <= 336)
        shift = (16, -16, 24)[i]
        plans = [job for side in cfg["plans"] for job in side if job["definition"] == "armmex"]
        require(all(job["position"] != {"x": original["x"], "z": original["z"]} for job in plans),
                "fresh opening vacancy overlaps a mandatory extractor")
        original["z"] += shift
        map_data["map_name"] = f"ACH paid-choice pilot {seed} {label}"
        map_data.pop("content_hash", None)
        map_data["content_hash"] = "authored-sha256:" + hashlib.sha256(
            json.dumps(map_data, sort_keys=True, separators=(",", ":")).encode()).hexdigest()
        case = directory / label
        case.mkdir()
        catalog = case / "catalog.json"
        map_path = case / "map.json"
        scenario = case / "scenario.json"
        shutil.copyfile(old_assets["catalog.json"], catalog)
        write(map_path, map_data)
        cfg.update(seed=seed + 500 + i, name=f"ach-opening-pilot-{seed}-{label}", capture_replay=False,
                   catalog_path=str(catalog), map_path=str(map_path))
        require(cfg["investment_policy_per_side"] == [
            cfg["investment_policy_per_side"][0], None] and cfg["investment_policy_per_side"][0]["behavior"] == "teacher",
            "opening antecedent changed the fixed opponent or Teacher")
        cfg["investment_policy_per_side"][0] = None
        write(scenario, cfg)
        preview = owned_call([verify(native), "--preview", scenario], case, attempt="preview", seconds=25)
        engine.validate_preview(read(preview), read(preview), pin(catalog), pin(map_path))
        identities = {key: prior_manifest[key] for key in contract.SUPPLIED_IDENTITIES}
        require(prior_manifest["executable_identity"] == engine.fnv1a64_file(native["path"]),
                "opening preview uses a different executable from the source identity receipt")
        if templates:
            require(identities == source_identities, "opening templates use different build identities")
        source_identities = identities
        templates[label] = {"scenario": str(scenario), "catalog": str(catalog), "map": str(map_path),
                            "prepared_preview": str(preview)}

    model = directory / "model"
    model.mkdir()
    teacher_path, reward, ppo = (model / path for path in ("teacher.json", "reward.json", "ppo.json"))
    shutil.copyfile(PRIOR / "actor-margin1.json", teacher_path)
    shutil.copyfile(PRIOR / "reward.json", reward)
    shutil.copyfile(PRIOR / "ppo.json", ppo)
    reward_identity = read(ppo)["reward_contract"]
    actual = owned_call([verify(evidence), "reward-id", "--reward", reward], model, attempt="reward", seconds=25)
    require(actual.read_text().strip() == reward_identity, "opening reward identity mismatch")
    initial = model / "initial"
    owned_call([verify(learner), "init", "--config", ppo, "--actor", PRIOR / "actor-margin1.json",
                "--max-episodes", 4 * updates, "--seed", seed + 590, "--out", initial], model,
               attempt="initialize", seconds=25)
    rounds = [{"pairs": [
        {"template": ("train-a", "train-b")[i % 2], "simulator_seed": seed + 600 + r * 4 + i,
         "action_seed": seed + 700 + r * 4 + i} for i in range(4)
    ]} for r in range(updates)]
    final = [{"template": "final", "simulator_seed": seed + 800 + i} for i in range(2)]
    native_calls = 8 * updates + 4
    now = time.time()
    spec = {
        "format": contract.SPEC_FORMAT, "schema_version": 1, "mode": "native",
        "study": f"ach-paid-opening-pilot-{seed}", "candidate_rule": "final_checkpoint",
        "tools": {k: {"path": p["path"], "launcher": []}
                  for k, p in (("native", native), ("evidence", evidence), ("learner", learner))},
        "audit": {"path": str(Path(__file__).resolve()), "launcher": [sys.executable, "-B"],
                  "proposal_base": {"helper_dependencies": {
                      "pilot": pin(Path(__file__).with_name("next_training_pilot.py")),
                  }}, "required_gates": list(REQUIRED_GATES)},
        "model": {"actor": str(initial / "actor.json"), "checkpoint": str(initial / "checkpoint.json"),
                  "teacher_actor": str(teacher_path), "ppo": str(ppo), "reward": str(reward),
                  "reward_identity": reward_identity},
        "focal_side": 0, "horizon_ticks": 9000, "decision_interval_ticks": 90,
        "templates": templates, "source_identities": source_identities, "rounds": rounds, "final": final,
        "non_sampled_action_seed": seed + 599, "reference_cache": {"enabled": False, "proof": None},
        "credit_requirements": {"min_actor_samples": 8, "min_pair_keys": 2,
                                "min_physical_seeds": 2, "max_approx_kl": .05},
        "deadlines": {"train_cutoff": iso_after(6 * 86400, now), "final_cutoff": iso_after(6 * 86400 + 3600, now)},
        "limits": {"workers": 2, "max_native_calls": native_calls, "max_updates": updates,
                   "max_learning_episodes": updates * 4, "native_seconds": 180,
                   "preview_seconds": 25, "tool_seconds": 90, "child_bytes": 1536 * MIB, "case_bytes": 1600 * MIB,
                   "window_bytes": 8 * GIB, "min_free_bytes": 20 * GIB, "preview_output_bytes": 2 * MIB,
                   "converter_output_bytes": 4 * MIB, "audit_summary_bytes": 8 * MIB,
                   "learner_output_bytes": 16 * MIB, "shared_bytes": 32 * MIB, "closure_bytes": 64 * MIB,
                   "ledger_bytes": 4 * MIB, "compact_case_bytes": 4 * MIB, "max_raw_hold_cases": 1},
        "retention": {"compact": True, "compact_phases": list(contract.PHASES), "hold_keys": [],
                      "diagnostic_slots": [native_calls], "pinned_case_ids": []},
    }
    write(directory / "spec.json", spec)
    prepared = contract.prepare(spec, directory / "campaign")
    check = contract.check(directory / "campaign", prepared["contract"]["sha256"])
    write(directory / "check.json", check)
    return {"contract": prepared["contract"], "max_native_calls": native_calls, "max_updates": updates,
            "review_fields": {"decision": contract.REVIEW_DECISION, "study": spec["study"],
                              "contract_sha256": prepared["contract"]["sha256"]}}


def audit_opening(raw, cfg, manifest, coverage):
    require(raw["name"] == cfg["name"] and raw["seed"] == cfg["seed"] and raw["ticks"] == cfg["max_ticks"]
            and raw["schema_version"] == 1 and len(raw["sides"]) == 2,
            "opening result used different inputs or did not run its horizon")
    sides = {s["side"]: s for s in raw["sides"]}
    focal = sides[0]
    rows = focal.get("investment_decisions", [])
    census = focal["investment_offer_census"]
    offers = [r for r in census["rows"] if r["host_status"] == "offer_pass_evaluated"]
    require(not sides[1].get("investment_decisions") and not census["truncated"] and census["dropped_rows"] == 0
            and [r["tick"] for r in rows] == [r["tick"] for r in offers], "opening census and actor rows do not join")
    behavior = cfg["investment_policy_per_side"][0]["behavior"]
    for row, offer in zip(rows, offers, strict=True):
        mask = row["mask"]
        require(len(mask) == 4 and all(type(x) is bool for x in mask) and mask[0]
                and row["side"] == 0 and row["behavior"] == behavior and mask[row["action"]],
                "opening actor returned an invalid behavior or mask")
        for action, definitions in enumerate((("armmex",), ("armsolar", "armwin"), ("armllt",)), 1):
            require(not mask[action] or any(offer["stages"].get(f"{unit}/host_egress_allowed", 0) > 0
                                            for unit in definitions), "legal paid choice lacks a Host offer")
    coverage_report = coverage(rows)
    bootstrap_completed = True
    for side, results in sides.items():
        plan = manifest["effective_plan"]["sides"][side]
        jobs = {j["job"]: j for j in results["jobs"]}
        for i, step in enumerate(plan["bootstrap_jobs"][:plan["required_initial_jobs"]], 1):
            actual = jobs.get(side * 1_000_000 + i)
            bootstrap_completed &= bool(actual and actual["definition"] == step["definition"]
                                        and actual["completed_tick"] is not None and actual["activated"])
    casualties = raw["referee"]["casualties"]
    require(raw["referee"]["native_combat_enabled"] and not raw["referee"]["unattributed_casualties"],
            "native combat or casualty accounting incomplete")
    metrics = {key: focal["temporal"][key] for key in METRICS[:4]}
    metrics["live_defense_hp_equivalent"] = sum(
        u["health"] / u["max_health"] for u in focal["units"] if u["definition"] == "armllt" and u["active"])
    metrics["resource_value_lost"] = sum(
        c["source_cost"]["metal"] + c["source_cost"]["energy"] / 60 for c in casualties if c["side"] == 0)
    return {"structural_valid": True, "original_rows": rows, "coverage": coverage_report, "metrics": metrics,
            "outcome_gates": {
                "zero_rejected_actions": raw["rejected_actions"] == 0,
                "zero_rejected_jobs": all(s["rejected"] == 0 for s in sides.values()),
                "zero_unresolved_jobs": all(s["unresolved"] == 0 for s in sides.values()),
                "bootstrap_completed": bootstrap_completed and focal["macro_strategy"]["bootstrap_ready"],
                "paid_choice_coverage": (
                    coverage_report["passed"]
                    or behavior == "greedy"
                    or (behavior == "sampled" and coverage_report["timing_opportunities"] >= 1)
                ),
            }}


def audit_cli(argv=None, coverage=None):
    if coverage is None:
        from next_training_pilot import opening_coverage as coverage
    parser = argparse.ArgumentParser(description="Verify an opening case against its registered native inputs.")
    parser.add_argument("--proposal", required=True, type=Path)
    parser.add_argument("--case", required=True)
    parser.add_argument("--result", required=True, type=Path)
    parser.add_argument("--out", required=True, type=Path)
    args = parser.parse_args(argv)
    proposal = read(args.proposal)
    for dependency in proposal.get("helper_dependencies", {}).values():
        verify(dependency)
    case, = proposal["cases"]
    result = args.result
    cfg = read(verify(case["scenario"]))
    m_path, r_path = result / "manifest.json", result / "result.json"
    manifest = read(m_path)
    qualification = verify(proposal["qualification"])
    require(read(qualification)["max_calls"] == 1, "opening call was not individually metered")
    ledger, = qualification.with_suffix(".ledger.jsonl").read_text().splitlines()
    spend = json.loads(ledger)
    require(case["name"] == args.case and spend["recorded_before_execution"] and not spend["full_capture"]
            and spend["case"] == cfg["name"] and spend["max_ticks"] == cfg["max_ticks"]
            and pin(result / "scenario.json")["sha256"] == case["scenario"]["sha256"]
            and pin(result / "inputs/qualification-manifest.json")["sha256"] == proposal["qualification"]["sha256"]
            and Path(manifest["executable"]).resolve() == verify(proposal["runtime"]["executable"]).resolve()
            and manifest["effective_plan"] == read(verify(case["preview"])),
            "opening result failed its metered scenario, executable or plan binding")
    for asset in case["assets"]:
        verify(asset)
        require(pin(result / "inputs" / asset["output_name"])["sha256"] == asset["sha256"],
                "opening result consumed different assets")
    report = audit_opening(read(r_path), cfg, manifest, coverage)
    write(args.out, {**report, "raw_result": pin(r_path), "raw_manifest": pin(m_path)})
    return 0


def summarize_rounds(root, round_count):
    """Aggregate per-round credit, paired-delta signs, and probe effect diagnostics."""
    summaries = []
    for r in range(round_count):
        credit_path = root / f"round-{r:02d}-credit.json"
        probe_path = root / f"round-{r:02d}-probe.json"
        if not credit_path.is_file():
            continue
        credit = read(credit_path)
        probe = read(probe_path) if probe_path.is_file() else {}
        deltas = [ep["paired_delta"] for ep in credit.get("episodes", [])]
        summaries.append({
            "round": r,
            "actor_samples": credit.get("actor_samples", 0),
            "positive_episodes": sum(1 for d in deltas if d > 0),
            "negative_episodes": sum(1 for d in deltas if d < 0),
            "neutral_episodes": sum(1 for d in deltas if d == 0),
            "mean_paired_delta": (sum(deltas) / len(deltas)) if deltas else None,
            "min_paired_delta": min(deltas) if deltas else None,
            "max_paired_delta": max(deltas) if deltas else None,
            "first_batch_gradient_norm": credit.get("first_batch_gradient_norm"),
            "actor_parameter_delta_l2": probe.get("actor_parameter_delta_l2"),
            "max_state_kl": probe.get("max_state_kl"),
            "mechanism_established": probe.get("mechanism_established"),
        })
    return summaries


def run_opening(directory, inputs, review):
    root = directory / "campaign"
    digest = inputs["contract"]["sha256"]
    check = contract.check(root, digest)
    require(check["native_calls"] == inputs["max_native_calls"] and check["updates"] == inputs["max_updates"],
            "opening pilot budget mismatch")
    frozen, actual = contract.load_contract(root, digest)
    result = engine.Campaign(root, frozen, actual, review=review).execute()
    if result["status"] != engine.COMPLETE:
        return {"status": "opening_gate_stopped", "terminal": result}
    final = read(verify(result["final_report"]))
    comparisons = []
    for pair in final["pairs"]:
        reports, coverage = {}, {}
        for label in ("teacher", "greedy"):
            folder = verify(pair[label]).parents[2]
            accepted = read(folder / "accepted.json")
            require(accepted["evidence"] == pair[label] and accepted["pair_key"] == pair["pair_key"],
                    "final metrics do not belong to the accepted paired evidence")
            audit = read(verify(accepted["audit"]))
            reports[label], coverage[label] = audit["metrics"], audit["coverage"]
        delta = {key: reports["greedy"][key] - reports["teacher"][key] for key in METRICS}
        comparisons.append({"pair_key": pair["pair_key"], "metrics": reports, "coverage": coverage,
                            "delta": delta, "reward_delta": pair["paired_reward_delta"]})
    report = {
        "status": "opening_comparison_complete",
        "terminal": result,
        "round_summaries": summarize_rounds(root, len(result.get("rounds", []))),
        "held_out_comparisons": comparisons,
    }
    write(root / "pilot-comparison.json", report)
    return report


if __name__ == "__main__":
    raise SystemExit(audit_cli())
