"""Run the two-case Strategy mechanism diagnostic from the approved plan."""
import argparse
from copy import deepcopy
import json
import os
from pathlib import Path
import subprocess
import time

from tools import ach_hierarchical_grounding as grounding
from tools import ach_multiregime_all_pairs as matched
from tools import ach_multiregime_fit as fit
from tools import ach_multiregime_strategy as panel
from tools import ach_multiwave_census as census
from tools import audit_strategy_decision as audit
from tools.ach_hierarchical_campaign import run_command

RUNS = Path("E:/ach/runs")
SCOUT = RUNS / "hierarchical-strategy-multiregime-20261204/scout-iteration-1"
PARITY = RUNS / "hierarchical-multiwave-20261129/identity-parity-wave2"
FIRST_DIAGNOSTIC = RUNS / "hierarchical-strategy-decision-20261205"
ANCHORS = {"scout1-greedy_eco-01": 3104, "scout1-energy_crunch-01": 4821}
FUNDED_GREEDY = {"scout1-greedy_eco-01": 3554}
CONTRACT_ANCHORS = {"scout1-greedy_eco-01": 3554, "scout1-fortified_front-01": 3560}
CONTRACT_FORTIFIED_IDENTITY_SHA256 = "70200a0ab8c031de02a0b7d1f390601faf4f569ef30e1d36c7fb61249a4b3af7"
CONTROLS = ("scripted", "identity", "same_action")
ALTERNATIVES = ("expand_economy", "apply_pressure")
ACTION = {"same_action": 1, "expand_economy": 0, "apply_pressure": 2}


def causal_scope_verified(finding, arm):
    trace = finding["trace"]
    policy = trace["branch_poll"]["policy"]
    return (finding["hard_integrity"] is True
            and finding["only_registered_override"] is True
            and policy["action"] == ACTION[arm] and policy["mask"][ACTION[arm]] is True
            and all(trace[key] is True for key in ("same_actor_observation", "same_recorded_prefix",
                                                   "pre_poll_checkpoint_matches")))


def arm_scenario(base, arm, actors, *, layer="strategy_full"):
    scenario = grounding.strategy_arm(deepcopy(base), arm, actors)
    if arm in ACTION:
        options = scenario["multiwave"]
        options["probes"] = [{"layer": layer, "tick": options["strategy_audit_tick"],
                              "action": ACTION[arm]}, None]
    return scenario


def parity_runs(binary, root, env):
    out = root / "schema1-parity"
    out.mkdir()
    matches = []
    for row in census.read(PARITY / "receipt.json")["legacy"]:
        reference = Path(row["reviewed"])
        scenario = PARITY / ("legacy-" + row["case"]) / "scenario.json"
        if census.sha256(reference) != row["reviewed_sha256"] or census.sha256(scenario) != row["scenario"]:
            raise ValueError("an exposed schema-1 input differs from its frozen pin")
        folder = out / row["case"]
        folder.mkdir()
        native = folder / "native"
        manifest = folder / "contract.json"
        census.persist(manifest, {"schema_version": 2, "max_calls": 1, "max_captures": 0,
                                 "expectations": ["Previously exposed schema 1 byte parity"],
                                 "binary": census.sha256(binary), "scenario": row["scenario"]})
        with (folder / "process.log").open("wb") as log:
            subprocess.run([str(binary), "--scenario", str(scenario), "--out", str(native),
                            "--qualification", str(manifest)], env=env, stdout=log,
                           stderr=subprocess.STDOUT, timeout=240, check=True)
        ledger = manifest.with_suffix(".ledger.jsonl")
        registrations = [json.loads(line) for line in ledger.read_bytes().splitlines()]
        output = native / "result.json"
        exact = output.read_bytes() == reference.read_bytes()
        matches.append({"case": row["case"], "result": str(output), "exact": exact,
                        "result_sha256": census.sha256(output), "ledger_sha256": census.sha256(ledger)})
        if (not exact or census.sha256(native / "scenario.json") != row["scenario"]
                or len(registrations) != 1 or registrations[0]["recorded_before_execution"] is not True):
            census.persist(out / "receipt.json", {"matches": matches, "passed": False})
            raise ValueError("schema-1 byte parity failed")
    census.persist(out / "receipt.json", {"matches": matches, "passed": len(matches) == 2})
    if len(matches) != 2:
        raise ValueError("two exposed parity controls required")


def verify_existing_parity():
    """Reuse the two byte comparisons only with the original diagnostic binary."""
    build_path = FIRST_DIAGNOSTIC / "build-receipt.json"
    build = census.read(build_path)
    run = census.read(FIRST_DIAGNOSTIC / "receipt.json")
    if (run["controls_native"]["opening_sha256"] != build["binary_sha256"]
            or run["alternatives_native"]["opening_sha256"] != build["binary_sha256"]
            or census.sha256(Path(build["binary"])) != build["binary_sha256"]):
        raise ValueError("the follow-up must use the verified first diagnostic binary")
    parity_path = FIRST_DIAGNOSTIC / "schema1-parity/receipt.json"
    parity = census.read(parity_path)
    references = {row["case"]: row for row in census.read(PARITY / "receipt.json")["legacy"]}
    if (not parity["passed"] or len(parity["matches"]) != 2
            or {row["case"] for row in parity["matches"]} != references.keys()):
        raise ValueError("the parity receipt needs both exposed controls")
    pins = {build_path: census.sha256(build_path), parity_path: census.sha256(parity_path)}
    for row in parity["matches"]:
        reference = references[row["case"]]
        native = Path(row["result"])
        frozen = Path(reference["reviewed"])
        ledger = native.parent.parent / "contract.ledger.jsonl"
        contract = ledger.with_name("contract.json")
        if (row["exact"] is not True or row["result_sha256"] != reference["reviewed_sha256"]
                or census.read(contract)["binary"] != build["binary_sha256"]):
            raise ValueError("schema-1 control is not bound to the pinned binary and reference")
        pins.update({native: row["result_sha256"], frozen: reference["reviewed_sha256"],
                     ledger: row["ledger_sha256"], contract: census.sha256(contract)})
    census.verify_pins(pins)
    return build, pins


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--root", type=Path, required=True)
    parser.add_argument("--funded-greedy", action="store_true",
                        help="run only the preregistered Greedy Economy admission at tick 3554")
    parser.add_argument("--raid-demand", action="store_true",
                        help="run the bounded raid-demand contrast on the funded Greedy Economy case")
    parser.add_argument("--contract-contrast", action="store_true",
                        help="run two preregistered funded anchors with a newly built delivery contract")
    args = parser.parse_args()
    if sum((args.raid_demand, args.funded_greedy, args.contract_contrast)) > 1:
        parser.error("select one follow-up diagnostic")
    root = args.root.resolve()
    if RUNS.resolve() not in root.parents or (root / "reservation.json").exists():
        raise ValueError("expected a fresh diagnostic namespace under E:/ach/runs")
    funded_anchor = args.funded_greedy or args.raid_demand or args.contract_contrast
    anchors = CONTRACT_ANCHORS if args.contract_contrast else FUNDED_GREEDY if funded_anchor else ANCHORS
    alternatives = ("apply_pressure",) if args.raid_demand else ALTERNATIVES
    layer = "strategy_raid_demand" if args.raid_demand else "strategy_full"
    parity_pins = {}
    if args.funded_greedy:
        build, parity_pins = verify_existing_parity()
        protected = census.read(FIRST_DIAGNOSTIC / "protected-before.json")
        census.verify_pins({Path(path): digest for path, digest in protected.items()})
        root.mkdir(exist_ok=False)
        (root / "tmp").mkdir()
        census.persist(root / "protected-before.json", protected)
    else:
        build = census.read(root / "build-receipt.json")
        protected = census.read(root / "protected-before.json")
    binary = Path(build["binary"])
    if census.sha256(binary) != build["binary_sha256"]:
        raise ValueError("native binary changed")
    build_pins = {Path(p): h for p, h in build.get("source_pins", {}).items()}
    if args.contract_contrast:
        identity_path = (SCOUT / "native/scout1-fortified_front-01/matrix/"
                         "scout1-fortified_front-01/identity/native/result.json")
        build_pins[identity_path] = CONTRACT_FORTIFIED_IDENTITY_SHA256
    census.verify_pins(build_pins)
    manifest = SCOUT / "inputs/scout.json"
    archived = census.read(SCOUT / "receipt.json")
    if census.sha256(manifest) != archived["manifest_sha256"]:
        raise ValueError("previously exposed scout manifest changed")
    corpus, corpus_pins = census.load_corpus(manifest)
    cases = {}
    for name, tick in anchors.items():
        case = corpus[name]
        scenario = deepcopy(case["scenario"])
        scenario["multiwave"]["strategy_audit_tick"] = tick
        assets = {f"{key}_path": corpus_pins[case["assets"][key]] for key in ("map", "catalog")}
        cases[name] = (scenario, assets)
    env = dict(os.environ, ACH_DATA_ROOT="E:/ach", TMP=str(root / "tmp"),
               TEMP=str(root / "tmp"), TMPDIR=str(root / "tmp"), TEMPDIR=str(root / "tmp"))
    deadline = time.time() + 3600
    identity = fit.export(fit.initialize(0, 0, "v2"))
    census.persist(root / "reservation.json", {
        "protocol": ("Two-case committed-work delivery contrast" if args.contract_contrast
                     else "Greedy Economy bounded raid demand" if args.raid_demand
                     else "Greedy Economy fixed admission anchor" if args.funded_greedy
                     else "two exposed cases, exact full-posture choice at one tick"),
        "anchors": anchors, "arms": [*CONTROLS, *alternatives], "action_indices": ACTION, "layer": layer,
        "opening_sha256": build["binary_sha256"], "manifest_sha256": archived["manifest_sha256"],
        "planned_strategy_calls": len(anchors) * (len(CONTROLS) + len(alternatives)),
        "planned_exposed_schema1_calls": 0 if parity_pins else 2, "sealed_calls": 0,
        "reused_parity_pins": {str(p): h for p, h in parity_pins.items()},
    })

    def stage(name, arms):
        def launch(argv, logs):
            run_command(argv, logs, deadline, cwd=Path.cwd(), env=env)
            if logs.name == "episode-process":
                print(logs.parent.parent.name, logs.parent.name, "finished", flush=True)
        return grounding.execute_matrix(binary, root / name, cases,
                {a: (None if a == "scripted" else identity, None) for a in arms},
                launch, ["Exposed Strategy diagnostic with preregistered inputs"],
                scenario_for_arm=lambda base, arm, models: arm_scenario(base, arm, models, layer=layer),
                before_execution=lambda: census.verify_pins({**corpus_pins, **parity_pins,
                                                              **build_pins, binary: build["binary_sha256"]}))

    def checked(summary, arm):
        path = Path(summary["result"])
        raw = census.read(path)
        if not panel.integrity(raw, summary, require_policy=arm != "scripted",
                               policy=identity if arm != "scripted" else None):
            raise ValueError(f"hard integrity failed: {path}")
        return raw

    report = {"status": "started", "sealed_calls": 0, "cases": {}}
    try:
        if not parity_pins:
            parity_runs(binary, root, env)
        controls, report["controls_native"] = stage("controls", CONTROLS)
        for name, arms in controls.items():
            scripted, original, sham = (checked(arms[key], key) for key in CONTROLS)
            if matched.identity_projection(scripted) != matched.identity_projection(original):
                raise ValueError(f"scripted/identity state parity failed: {name}")
            if dict(original, name=sham["name"]) != sham:
                raise ValueError(f"same-action probe changed state or telemetry: {name}")
            case = audit.compare(original, sham, side=0, anchor=anchors[name])
            if not all(case[key] is True for key in ("same_actor_observation", "same_recorded_prefix",
                                                     "pre_poll_checkpoint_matches")):
                raise ValueError(f"same-action boundary parity failed: {name}")
            if case["control_poll"]["policy"]["baseline"] != ACTION["same_action"]:
                raise ValueError(f"registered anchor no longer uses the pinned baseline: {name}")
            if not all(case["control_poll"]["policy"]["mask"][ACTION[arm]] for arm in alternatives):
                raise ValueError(f"registered alternatives are no longer legal: {name}")
            report["cases"][name] = {"controls": arms, "same_action_parity": True}
            if funded_anchor:
                side = next(row for row in original["sides"] if row["side"] == 0)
                events = side["capability_supply"]["observed_delivery"]["source_trace"]["events"]
                admissions = [row for row in events if row["tick"] == anchors[name] and row["kind"] == "admission"]
                if not admissions:
                    raise ValueError("identity has no native admission at the registered anchor")
                report["cases"][name]["identity_anchor_admissions"] = admissions
        census.persist(root / "controls-verified.json", report)
        branches, report["alternatives_native"] = stage("alternatives", alternatives)
        for name, arms in branches.items():
            reference = controls[name]["identity"]
            baseline = census.read(Path(reference["result"]))
            findings = {}
            for arm, result in arms.items():
                raw = census.read(Path(result["result"]))
                trace = audit.compare(baseline, raw, side=0, anchor=anchors[name])
                macro = next(side["macro_strategy"] for side in raw["sides"] if side["side"] == 0)
                overrides = [(row["tick"], row["policy"]["action"]) for row in macro["decisions"]
                             if row.get("policy") and row["policy"]["action"] != row["policy"]["baseline"]]
                scoped = overrides == [(anchors[name], ACTION[arm])]
                valid = panel.integrity(raw, result, policy=identity)
                findings[arm] = {"trace": trace, "summary": result,
                                 "result_sha256": census.sha256(Path(result["result"])),
                                 "only_registered_override": scoped, "hard_integrity": valid,
                                 "paired_score": result["score"] - reference["score"]}
            report["cases"][name]["alternatives"] = findings
        findings = [(arm, result) for case in report["cases"].values()
                    for arm, result in case["alternatives"].items()]
        for arm, result in findings:
            result["causal_scope_verified"] = causal_scope_verified(result, arm)
            if args.raid_demand:
                trace = result["trace"]
                control_intent = trace["control_poll"]["intent"]
                demand = trace["branch_poll"]["multiwave_demand"]
                result["raid_demand_only_verified"] = (
                    not trace["changed_intent"]
                    and demand == {"expires": trace["anchor"] + 300,
                                   "defense_multiplier": control_intent["defense_demand_multiplier"],
                                   "raid_multiplier": 1.5})
                result["causal_scope_verified"] &= result["raid_demand_only_verified"]
        report["status"] = ("measured" if all(result["causal_scope_verified"] for _, result in findings)
                            else "completed_with_unverified_alternatives")
    except Exception as error:
        report.update(status="stopped", error=str(error))
        raise
    finally:
        report["protected_unchanged"] = {
            path: census.sha256(Path(path)) == digest for path, digest in protected.items()
        }
        report["registered_calls"] = {
            stage: sum(len(p.read_bytes().splitlines()) for p in (root / stage).rglob("*.ledger.jsonl"))
            for stage in ("schema1-parity", "controls", "alternatives")
        }
        census.persist(root / "receipt.json", report)


if __name__ == "__main__":
    main()
