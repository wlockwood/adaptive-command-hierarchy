"""ACH-1216: fresh-lineage comparison supervisor. Pure: a synthetic prepared bundle and a FAKE trainer process (a Python
script obeying the real CLI shape), run through the real owned-process runner. No real trainer, World, native process,
preview, optimizer or Cargo; nothing here spends an episode."""
import copy
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time
import unittest

import fresh_comparison_supervisor as sup
import prepare_credit_ablation as ablation

REAL = Path(__file__).resolve().parent.parent / "runs" / "ach-1208" / "fresh-credit-ablation-v1"

FAKE_TRAINER = r'''
import hashlib, json, os, sys, time
from pathlib import Path
args = sys.argv[1:]
mode = os.environ.get("FAKE_MODE", "ok")
fail_stage, fail_arm = os.environ.get("FAKE_FAIL_STAGE"), os.environ.get("FAKE_FAIL_ARM")
def flag(name): return args[args.index(name) + 1]
def activity(finished):
    path = os.environ.get("ACH_TRAIN_ACTIVITY_FILE")
    if path:
        Path(path).write_text(json.dumps({"schema_version": 2, "phase": "p", "finished_episodes": finished, "native_ticks": finished * 10}))
if "--gradient-config" in args:
    stage, out, n = "s1", Path(flag("--out")), int(flag("--iterations"))
    arm = "rms_scale" if "rms_scale" in flag("--gradient-config") else "standardize"
elif "--gradient-resume" in args:
    stage, out, n = "s2", Path(flag("--gradient-resume")), int(flag("--iterations"))
    arm = out.name
elif "--pipeline-job" in args:
    stage, arm = "final", "x"
else:
    sys.exit(9)
if mode == "fail" and stage == fail_stage and (fail_arm in (None, arm)):
    sys.exit(3)
activity(1)
if mode == "stall" and stage == fail_stage:
    Path(os.environ["FAKE_PIDFILE"]).write_text(str(os.getpid()))
    time.sleep(60)
if stage == "s1":
    out.mkdir(parents=True)
    config = json.loads(Path(flag("--gradient-config")).read_text())
    (out / "initial-state.json").write_text(json.dumps({"arm": arm}))
    policy = "research-best-policy.json" if config.get("research_only") else "best-policy.json"
    (out / policy).write_text(json.dumps({"winner_of": arm, "iteration": n}))
    done_i, done_e = n, int(os.environ["FAKE_STARTUP"]) + int(os.environ["FAKE_PHASE"]) * n
    if mode == "bad_count" and fail_arm in (None, arm): done_e += 1
    (out / "checkpoint.json").write_text(json.dumps({"completed_iterations": done_i, "completed_episodes": done_e, "best_iteration": n, "best_development_score": 1.5, "config": config}))
elif stage == "s2":
    cp = json.loads((out / "checkpoint.json").read_text())
    cp["completed_iterations"] += n
    cp["completed_episodes"] += int(os.environ["FAKE_PHASE"]) * n
    (out / "checkpoint.json").write_text(json.dumps(cp))
    policy = "research-best-policy.json" if cp["config"].get("research_only") else "best-policy.json"
    (out / policy).write_text(json.dumps({"winner_of": arm, "iteration": cp["completed_iterations"]}))
    (out / "initial-state.json").touch()  # resume must never rewrite it; the test compares bytes
else:
    job = json.loads(Path(flag("--pipeline-job")).read_text())
    out = Path(flag("--out")); out.mkdir(parents=True)
    (out / "result.json").write_text(json.dumps({"operation": "evaluate", "seed": job["seed"], "outcome_valid": True, "resource_valid": True,
        "policy_sha256": hashlib.sha256(Path(job["policy"]).read_bytes()).hexdigest(), "scenario": job["scenario"], "reward_profile": job["reward_profile"], "score": 0.0}))
'''


def sha(path):
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


class Bundle:
    """A small synthetic prepared bundle with the real manifest layout (2 train / 2 monitor / 2 final cases)."""

    def __init__(self, root, pairs=(2, 2, 2), iterations=3):
        self.root = Path(root)
        self.bundle = self.root / "bundle"
        prepared = self.bundle / "prepared"
        (prepared / "configs").mkdir(parents=True)
        self.trainer = self.root / "frozen" / "fake_trainer.py"
        self.trainer.parent.mkdir()
        self.trainer.write_text(FAKE_TRAINER, encoding="utf-8")
        self.policy = self.root / "origin" / "untrained.json"
        self.policy.parent.mkdir()
        self.policy.write_text(json.dumps({"origin": True}), encoding="utf-8")
        train, monitor, final = pairs
        panels = {}
        for name, count, seed0 in (("train", train, 100), ("monitor", monitor, 200), ("final", final, 300)):
            rows = []
            for i in range(count):
                relative = f"train/{i:04d}.json"
                path = prepared / "panels" / name / relative
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_text(json.dumps({"case": name, "i": i}), encoding="utf-8")
                rows.append({"file": relative, "seed": seed0 + i, "sha256": sha(path)})
            panels[name] = {"cases_used": rows}
        configs = {}
        for arm in sup.ARMS:
            config = {"train": [f"../panels/train/{r['file']}" for r in panels["train"]["cases_used"]],
                      "development": [f"../panels/monitor/{r['file']}" for r in panels["monitor"]["cases_used"]],
                      "scenario_seed_overrides": {f"../panels/{p}/{r['file']}": [r["seed"]] for p in ("train", "monitor")
                                                  for r in panels[{"train": "train", "monitor": "monitor"}[p]]["cases_used"]},
                      "actor_advantage_normalization": arm, "iterations": iterations, "reward_profile": "resource_value_v1",
                      "research_only": True, "allow_unsafe_reward": True}
            path = prepared / "configs" / f"{arm}.json"
            path.write_text(json.dumps(config), encoding="utf-8")
            configs[f"configs/{arm}.json"] = sha(path)
        budget = ablation.budget(train, monitor, final, iterations)
        self.manifest = {"format": "credit-ablation-manifest", "schema_version": 3, "preparation_ready": True, "launch_ready": False,
                         "launch_blockers": ["blocker A (quoted)", "blocker B (quoted)"], "lineage_origin": {"authority": "root"},
                         "trainer": {"resolved": str(self.trainer), "sha256": sha(self.trainer)},
                         "initial_policy": {"resolved": str(self.policy), "sha256": sha(self.policy)},
                         "configs": configs, "panels": panels, "budget": budget}
        self.manifest_path = prepared / "ablation-manifest.json"
        self.write_manifest()
        self.hash_inventory()
        self.startup = monitor + 2 * train
        self.phase = train + monitor

    def write_manifest(self):
        self.manifest_path.write_text(json.dumps(self.manifest, indent=1), encoding="utf-8")

    def hash_inventory(self):
        files = [p for p in (self.bundle / "prepared").rglob("*") if p.is_file()]
        (self.bundle / "input-file-hashes.json").write_text(json.dumps(
            {str(p.relative_to(self.bundle)): sha(p) for p in files}), encoding="utf-8")

    def contract(self, plan, **overrides):
        data = {"format": sup.CONTRACT_FORMAT, "schema_version": 1, "contract_id": "TEST-CONTRACT", "plan_sha256": plan["plan_sha256"],
                "bundle_manifest_sha256": plan["bundle_manifest_sha256"], "trainer_sha256": plan["trainer"]["sha256"],
                # fixed (year 2100) so repeated calls give identical contract bytes
                "not_after_unix_seconds": 4_102_444_800, "max_episodes_total": plan["accounting"]["total_episodes"],
                "max_attempts": plan["accounting"]["attempts"],
                "caps": {"wall_seconds_total": 300, "per_attempt_wall_seconds": 60, "max_output_bytes_per_attempt": 10_000_000,
                         "min_free_bytes": 1, "max_seconds_without_progress": 30}}
        data.update(overrides)
        path = self.root / "contract.json"
        path.write_text(json.dumps(data), encoding="utf-8")
        return path, sha(path)


class Base(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name)
        self.b = Bundle(self.root)
        self.out = self.root / "out"
        self.env_backup = dict(os.environ)
        self.addCleanup(self.restore_env)
        os.environ.update(FAKE_STARTUP=str(self.b.startup), FAKE_PHASE=str(self.b.phase))
        self.info, problems = sup.load_bundle(self.b.bundle)
        self.assertEqual(problems, [])
        self.plan = sup.build_plan(self.info, self.out)

    def restore_env(self):
        os.environ.clear()
        os.environ.update(self.env_backup)

    def run_sup(self, *, execute=True, verifier=None, clock=None, free_bytes=None, contract=None, stop_after=None, **overrides):
        path, digest = contract or self.b.contract(self.plan, **overrides)
        return sup.execute(self.b.bundle, self.out, path, digest, do_execute=execute, verifier=verifier or (lambda a, b, m: {"identical": True, "problems": [], "bound_to": {}}),
                           clock=clock, free_bytes=free_bytes or (lambda: 10**12), argv_prefix=(sys.executable,), stop_after=stop_after)

    def ledger(self):
        return sup.Ledger(self.out)


class PlanAndCheck(Base):
    def test_research_winner_uses_checkpoint_contract_and_frozen_name(self):
        for arm in sup.ARMS:
            path = self.info['prepared']/'configs'/f'{arm}.json'
            config = json.loads(path.read_text())
            config.update(reward_profile='resource_value_v3', research_only=True)
            path.write_text(json.dumps(config))
            run = self.out/'runs'/arm
            run.mkdir(parents=True)
            (run/'checkpoint.json').write_text(json.dumps({'config': config}))
            (run/'research-best-policy.json').write_text(json.dumps({'arm': arm}))
        plan = sup.build_plan(self.info, self.out)
        self.assertTrue(all(s['job']['reward_profile'] == 'resource_value_v3' for s in plan['stages'] if s['stage'] == 'final'))
        sup.freeze_winners(plan, sup.Ledger(self.out))
        for arm in sup.ARMS:
            self.assertTrue((self.out/'final'/'frozen'/f'{arm}-research-winner.json').is_file())
            self.assertFalse((self.out/'final'/'frozen'/f'{arm}-winner.json').exists())

    def test_accounting_matches_the_budget_and_the_staged_plan_is_exact(self):
        accounting = self.plan["accounting"]
        self.assertTrue(accounting["matches_manifest_budget"])
        self.assertEqual((accounting["trainer_episodes"], accounting["final_episodes"], accounting["total_episodes"]), (36, 6, 42))
        keys = [s["key"] for s in self.plan["stages"]]
        self.assertEqual(keys[:6], ["s1:standardize", "s1:rms_scale", "gate:initial", "s2:standardize", "s2:rms_scale", "gate:freeze"])
        s1 = self.plan["stages"][0]
        self.assertEqual((s1["episodes"], s1["expect"]), (self.b.startup + self.b.phase, {"completed_iterations": 1, "completed_episodes": self.b.startup + self.b.phase}))
        self.assertEqual(s1["argv"][1:3], ["--gradient-config", str(self.b.bundle / "prepared" / "configs" / "standardize.json")])
        self.assertEqual(s1["argv"][-2:], ["--iterations", "1"])
        s2 = self.plan["stages"][3]
        self.assertEqual((s2["argv"][1], s2["argv"][-2:], s2["episodes"]), ("--gradient-resume", ["--iterations", "2"], 2 * self.b.phase))
        per_arm = sum(s["episodes"] for s in self.plan["stages"] if s["stage"] in ("s1", "s2") and s["arm"] == "standardize")
        self.assertEqual(per_arm, self.b.info_budget if hasattr(self.b, "info_budget") else ablation.budget(2, 2, 2, 3)["trainer_episodes_per_arm"])
        finals = [s for s in self.plan["stages"] if s["stage"] == "final"]
        self.assertEqual((len(finals), {s["arm"] for s in finals}), (6, {"initial", "standardize", "rms_scale"}))
        self.assertEqual(self.plan["plan_sha256"], sup.build_plan(self.info, self.out)["plan_sha256"])  # deterministic
        self.assertIn("first update phase", self.plan["not_gated_by_the_proof"])

    def test_every_path_in_the_plan_is_absolute_even_for_a_relative_bundle_argument(self):
        """Children run with cwd=out, so a relative config path would not resolve (found on the real bundle)."""
        previous = Path.cwd()
        os.chdir(self.root)
        try:
            info, problems = sup.load_bundle("bundle")
            plan = sup.build_plan(info, self.out)
        finally:
            os.chdir(previous)
        self.assertEqual(problems, [])
        for stage in plan["stages"]:
            for token in (stage["argv"] or [])[1:]:
                if token.startswith("--") or token.isdigit():
                    continue
                self.assertTrue(Path(token).is_absolute(), (stage["key"], token))
            for token in stage.get("env", {}).values():
                self.assertTrue(Path(token).is_absolute())
            if "job" in stage:
                self.assertTrue(Path(stage["job"]["scenario"]).is_absolute() and Path(stage["job"]["policy"]).is_absolute())

    def test_plan_and_check_launch_nothing_and_write_nothing(self):
        before = sorted(p.name for p in self.root.iterdir())
        self.assertEqual(sup.main(["check", "--bundle", str(self.b.bundle)]), 0)
        self.assertEqual(sup.main(["plan", "--bundle", str(self.b.bundle), "--out", str(self.out)]), 0)
        self.assertEqual(sorted(p.name for p in self.root.iterdir()), before)
        self.assertFalse(self.out.exists())

    def test_gates_separate_completed_from_pending_and_quote_the_manifest_blockers(self):
        gates = {g["gate"]: g for g in sup.gates(self.info, [])}
        self.assertEqual(gates["prepared bundle integrity and pins"]["status"], "completed")
        self.assertEqual(gates["blocker A (quoted)"]["status"], "pending (not attestable here)")
        self.assertEqual(gates["root-reviewed contract bound to the plan hash"]["status"], "pending")
        self.assertEqual(gates["registered native episode budget"]["status"], "pending")
        failed = {g["gate"]: g for g in sup.gates(self.info, ["a pin differs"])}
        self.assertEqual(failed["prepared bundle integrity and pins"]["status"], "FAILED")

    def test_stale_pins_are_found(self):
        cases = {
            "trainer bytes": lambda: self.b.trainer.write_text(FAKE_TRAINER + "\n# changed", encoding="utf-8"),
            "a config": lambda: (self.b.bundle / "prepared" / "configs" / "rms_scale.json").write_text("{}", encoding="utf-8"),
            "a panel case": lambda: (self.b.bundle / "prepared" / "panels" / "final" / "train" / "0000.json").write_text("{}", encoding="utf-8"),
            "the initial policy": lambda: self.b.policy.write_text("{}", encoding="utf-8"),
        }
        for label, mutate in cases.items():
            with tempfile.TemporaryDirectory() as tmp:
                bundle = Bundle(tmp)
                mutate_target = {"trainer bytes": bundle.trainer, "a config": bundle.bundle / "prepared" / "configs" / "rms_scale.json",
                                 "a panel case": bundle.bundle / "prepared" / "panels" / "final" / "train" / "0000.json",
                                 "the initial policy": bundle.policy}[label]
                mutate_target.write_text("changed", encoding="utf-8")
                _, problems = sup.load_bundle(bundle.bundle)
                self.assertTrue(problems, label)

    def test_final_isolation_is_enforced(self):
        manifest = copy.deepcopy(self.b.manifest)
        manifest["panels"]["final"]["cases_used"][0]["seed"] = manifest["panels"]["train"]["cases_used"][0]["seed"]
        self.b.manifest = manifest
        self.b.write_manifest()
        self.b.hash_inventory()
        _, problems = sup.load_bundle(self.b.bundle)
        self.assertTrue(any("shares a hash or seed" in p for p in problems), problems)
        config_path = self.b.bundle / "prepared" / "configs" / "standardize.json"
        config = json.loads(config_path.read_text())
        config["development"].append("../panels/final/train/0000.json")
        config_path.write_text(json.dumps(config), encoding="utf-8")
        self.b.manifest["configs"]["configs/standardize.json"] = sha(config_path)
        self.b.write_manifest()
        self.b.hash_inventory()
        _, problems = sup.load_bundle(self.b.bundle)
        self.assertTrue(any("references a final-panel case" in p for p in problems), problems)

    def test_a_manifest_budget_that_disagrees_with_the_recomputed_arithmetic_is_refused(self):
        self.b.manifest["budget"] = dict(self.b.manifest["budget"], trainer_episodes_per_arm=self.b.manifest["budget"]["trainer_episodes_per_arm"] - 1)
        self.b.write_manifest()
        self.b.hash_inventory()
        _, problems = sup.load_bundle(self.b.bundle)
        self.assertTrue(any("differs from the recomputed episode arithmetic" in p for p in problems), problems)

    def test_a_launch_ready_or_unprepared_manifest_is_refused(self):
        for key, value in (("launch_ready", True), ("preparation_ready", False)):
            with tempfile.TemporaryDirectory() as tmp:
                bundle = Bundle(tmp)
                bundle.manifest[key] = value
                bundle.write_manifest()
                bundle.hash_inventory()
                _, problems = sup.load_bundle(bundle.bundle)
                self.assertTrue(problems, key)


class Contract(Base):
    def test_the_contract_must_match_hash_plan_expiry_and_caps(self):
        good = self.b.contract(self.plan)
        self.assertEqual(sup.load_contract(good[0], good[1], self.plan, int(time.time()))["contract_id"], "TEST-CONTRACT")
        bad_cases = {
            "typed hash differs": lambda: (good[0], "0" * 64),
            "another plan": lambda: self.b.contract(self.plan, plan_sha256="1" * 64),
            "another manifest": lambda: self.b.contract(self.plan, bundle_manifest_sha256="1" * 64),
            "another trainer": lambda: self.b.contract(self.plan, trainer_sha256="1" * 64),
            "expired": lambda: self.b.contract(self.plan, not_after_unix_seconds=int(time.time()) - 1),
            "too few episodes": lambda: self.b.contract(self.plan, max_episodes_total=41),
            "too few attempts": lambda: self.b.contract(self.plan, max_attempts=3),
            "missing cap": lambda: self.b.contract(self.plan, caps={"wall_seconds_total": 1}),
            "no id": lambda: self.b.contract(self.plan, contract_id=""),
        }
        for label, make in bad_cases.items():
            path, digest = make()
            with self.assertRaises(sup.Refused, msg=label):
                sup.load_contract(path, digest, self.plan, int(time.time()))

    def test_nothing_launches_without_execute_even_with_a_valid_contract(self):
        def forbidden(*a, **k):
            raise AssertionError("a child was launched")
        path, digest = self.b.contract(self.plan)
        report = sup.execute(self.b.bundle, self.out, path, digest, do_execute=False, runner=forbidden, free_bytes=lambda: 10**12)
        self.assertEqual(report["launched"], 0)
        self.assertEqual(report["would_run"], ["s1:standardize", "s1:rms_scale"])
        self.assertFalse(self.out.exists())

    def test_a_dry_run_never_lists_a_stage_before_its_gate_has_actually_run(self):
        self.run_sup(stop_after="s1:rms_scale")  # both S1 attempts done, the initial-state gate not yet run
        after_s1 = self.run_sup(execute=False)
        self.assertEqual(after_s1["would_run"], ["gate:initial"])  # no S2 attempt may be listed before the proof
        self.run_sup(stop_after="s2:rms_scale")
        after_s2 = self.run_sup(execute=False)
        self.assertEqual(after_s2["would_run"], ["gate:freeze"])  # no final evaluation before the winners are frozen
        self.assertEqual(self.ledger().of("freeze_gate"), [])

    def test_the_cli_run_without_execute_launches_nothing(self):
        path, digest = self.b.contract(self.plan)
        code = sup.main(["run", "--bundle", str(self.b.bundle), "--out", str(self.out), "--contract", str(path), "--contract-sha256", digest])
        self.assertEqual(code, 0)
        self.assertFalse(self.out.exists())
        self.assertEqual(sup.main(["run", "--bundle", str(self.b.bundle), "--out", str(self.out), "--contract", str(path),
                                   "--contract-sha256", "0" * 64]), 2)


class Execution(Base):
    def test_the_full_staged_run_charges_exactly_the_plan_and_keeps_final_isolated(self):
        report = self.run_sup()
        ledger = self.ledger()
        self.assertEqual(report["launched"], 4 + 6)
        self.assertEqual(ledger.charged(), 42)  # 2 x 18 trainer + 6 final
        self.assertTrue(all(ledger.state(s["key"]) == "done" for s in self.plan["stages"] if s["argv"]))
        self.assertEqual([r["identical"] for r in ledger.of("initial_gate")], [True])
        for arm in sup.ARMS:
            checkpoint = json.loads((self.out / "runs" / arm / "checkpoint.json").read_text())
            self.assertEqual((checkpoint["completed_iterations"], checkpoint["completed_episodes"]), (3, self.b.startup + 3 * self.b.phase))
            frozen = self.out / "final" / "frozen" / f"{arm}-research-winner.json"
            self.assertEqual(sha(frozen), ledger.of("winner_frozen", arm)[0]["sha256"])
            self.assertEqual(json.loads(frozen.read_text())["winner_of"], arm)
        order = [r["kind"] for r in ledger.rows]
        self.assertLess(order.index("freeze_gate"), min(i for i, r in enumerate(ledger.rows) if r["kind"] == "precharge" and r["key"].startswith("final:")))
        self.assertLess(order.index("initial_gate"), min(i for i, r in enumerate(ledger.rows) if r["kind"] == "precharge" and r["key"].startswith("s2:")))
        jobs = sorted((self.out / "final" / "jobs").glob("*.json"))
        self.assertEqual(len(jobs), 6)
        scenarios = {json.loads(j.read_text())["scenario"] for j in jobs}
        self.assertTrue(all("/final/" in s.replace("\\", "/") or "\\final\\" in s for s in scenarios))
        self.assertEqual(len(scenarios), 2)
        self.assertEqual(status_keys(sup.status(self.out))["done"], 10)
        text = json.dumps(report)
        for banned in ("winner", "rank", "promot", "best arm"):
            self.assertNotIn(banned, text)

    def test_resume_continues_from_the_ledger_without_resetting_or_relaunching(self):
        first = self.run_sup(stop_after="s1:standardize")
        self.assertEqual(first["launched"], 1)
        before = [r["row_sha256"] for r in self.ledger().rows]
        second = self.run_sup()
        after = self.ledger()
        self.assertEqual([r["row_sha256"] for r in after.rows[:len(before)]], before)  # history untouched
        self.assertEqual(len(after.of("contract_accepted")), 1)
        self.assertEqual(len(after.of("precharge", "s1:standardize")), 1)
        self.assertEqual(second["launched"], 9)
        self.assertEqual(after.charged(), 42)

    def test_resume_never_rewrites_the_immutable_initial_snapshot(self):
        self.run_sup(stop_after="s1:rms_scale")
        snapshots = {a: (self.out / "runs" / a / "initial-state.json").read_bytes() for a in sup.ARMS}
        self.run_sup()
        # the fake resume `touch`es the file (no content change); a real resume must not change it either
        for arm, data in snapshots.items():
            self.assertEqual((self.out / "runs" / arm / "initial-state.json").read_bytes(), data)

    def test_a_startup_mismatch_halts_before_any_later_update_phase(self):
        verifier = lambda a, b, m: {"identical": False, "problems": ["initial rng differs between the arms"], "bound_to": {}}
        with self.assertRaises(sup.Refused):
            self.run_sup(verifier=verifier)
        ledger = self.ledger()
        self.assertEqual(ledger.charged(), 2 * (self.b.startup + self.b.phase))
        self.assertEqual(ledger.of("precharge", "s2:standardize"), [])
        with self.assertRaises(sup.Refused) as caught:  # a rerun stays halted even with a passing verifier
            self.run_sup()
        self.assertIn("initial-state comparison failed", " ".join(caught.exception.problems))
        self.assertEqual(self.ledger().charged(), 2 * (self.b.startup + self.b.phase))

    def test_a_partial_failure_halts_without_retry_or_refund(self):
        os.environ.update(FAKE_MODE="fail", FAKE_FAIL_STAGE="s1", FAKE_FAIL_ARM="rms_scale")
        with self.assertRaises(sup.Refused):
            self.run_sup()
        ledger = self.ledger()
        self.assertEqual(ledger.state("s1:standardize"), "done")
        self.assertEqual(ledger.state("s1:rms_scale"), "failed")
        charged = ledger.charged()
        os.environ["FAKE_MODE"] = "ok"
        with self.assertRaises(sup.Refused) as caught:
            self.run_sup()
        self.assertIn("halted", " ".join(caught.exception.problems))
        self.assertEqual(self.ledger().charged(), charged)  # no refund, no second attempt
        self.assertEqual(len(self.ledger().of("launch_intent", "s1:rms_scale")), 1)

    def test_a_wrong_episode_count_in_the_checkpoint_is_a_failed_attempt(self):
        os.environ.update(FAKE_MODE="bad_count", FAKE_FAIL_STAGE="s1", FAKE_FAIL_ARM="standardize")
        with self.assertRaises(sup.Refused) as caught:
            self.run_sup()
        self.assertIn("completed_episodes", " ".join(caught.exception.problems))

    def test_duplicate_attempts_are_refused_directly(self):
        self.run_sup(stop_after="s1:standardize")
        path, digest = self.b.contract(self.plan)
        contract = sup.load_contract(path, digest, self.plan, int(time.time()))
        with self.assertRaises(sup.Refused) as caught:
            sup.run_stage(self.plan["stages"][0], self.ledger(), contract, self.plan, runner=lambda *a, **k: 1 / 0, clock=time.time,
                          free_bytes=lambda: 10**12)
        self.assertIn("duplicates, retries and refunds are refused", " ".join(caught.exception.problems))

    def test_a_launch_intent_without_a_result_blocks_everything_and_nothing_is_refunded(self):
        self.run_sup(stop_after="s1:standardize")
        ledger = self.ledger()
        ledger.append("precharge", key="s1:rms_scale", episodes=self.b.startup + self.b.phase)
        ledger.append("launch_intent", key="s1:rms_scale")  # simulated crash after the intent was made durable
        with self.assertRaises(sup.Refused) as caught:
            self.run_sup()
        self.assertIn("unreconciled", " ".join(caught.exception.problems))
        self.assertEqual(self.ledger().state("s1:rms_scale"), "in_flight")

    def test_the_ledger_is_hash_chained_and_tampering_is_detected(self):
        self.run_sup(stop_after="s1:standardize")
        path = self.out / sup.LEDGER_NAME
        lines = path.read_text(encoding="utf-8").splitlines()
        row = json.loads(lines[1])
        row["episodes"] = 1
        lines[1] = json.dumps(row, sort_keys=True)
        path.write_text(chr(10).join(lines) + chr(10), encoding="utf-8")
        with self.assertRaises(sup.Refused):
            sup.Ledger(self.out)

    def test_a_second_supervisor_cannot_run_concurrently(self):
        self.out.mkdir()
        (self.out / ".supervisor.lock").write_text("x")
        with self.assertRaises(sup.Refused) as caught:
            self.run_sup()
        self.assertIn("another supervisor", " ".join(caught.exception.problems))
        self.assertTrue((self.out / ".supervisor.lock").exists())  # a lock we did not create is left alone


class LimitsBeforeLaunch(Base):
    def test_owned_child_timeout_cannot_exceed_absolute_contract_deadline(self):
        path, digest = self.b.contract(self.plan, not_after_unix_seconds=1002)
        contract = sup.load_contract(path, digest, self.plan, 1000)
        ledger = sup.Ledger(self.out)
        ledger.append("contract_accepted", contract_sha256=digest, plan_sha256="x", contract_id="t")
        ledger.rows[-1]["time"] = 1000
        observed = []

        def runner(*args, **kwargs):
            observed.append(kwargs["timeout_seconds"])
            return {"status": "timeout", "returncode": None, "bytes_written": 0, "elapsed": 1.75}

        sup.run_stage(self.plan["stages"][0], ledger, contract, self.plan,
                      runner=runner, clock=lambda: 1000.25, free_bytes=lambda: 10**12)
        self.assertEqual(len(observed), 1)
        self.assertGreater(observed[0], 0)
        self.assertLessEqual(observed[0], 1.75)

    def assert_nothing_launched(self):
        ledger = self.ledger() if (self.out / sup.LEDGER_NAME).exists() else None
        self.assertTrue(ledger is None or (ledger.of("launch_intent") == [] and ledger.of("precharge") == []))

    def test_an_expired_contract_never_reaches_popen(self):
        import itertools
        now = time.time()
        # Valid when loaded (first clock reading), expired by the time the first attempt is checked.
        clock = itertools.chain([now], itertools.repeat(now + 10_000))
        contract = self.b.contract(self.plan, not_after_unix_seconds=int(now) + 100)
        with self.assertRaises(sup.Refused) as caught:
            self.run_sup(clock=lambda: next(clock), contract=contract)
        self.assertIn("expired", " ".join(caught.exception.problems))
        self.assert_nothing_launched()

    def test_low_free_space_is_refused_before_charging_or_launching(self):
        with self.assertRaises(sup.Refused) as caught:
            self.run_sup(free_bytes=lambda: 0, caps={"wall_seconds_total": 300, "per_attempt_wall_seconds": 60,
                                                    "max_output_bytes_per_attempt": 10**7, "min_free_bytes": 10**9,
                                                    "max_seconds_without_progress": 30})
        self.assertIn("free space", " ".join(caught.exception.problems))
        self.assert_nothing_launched()

    def test_a_pinned_input_changing_after_planning_is_refused_before_anything_runs(self):
        self.b.trainer.write_text(FAKE_TRAINER + "\n# drift", encoding="utf-8")
        with self.assertRaises(sup.Refused):
            self.run_sup()
        self.assertFalse((self.out / sup.LEDGER_NAME).exists())

    def test_a_frozen_winner_changing_before_a_final_evaluation_is_a_stale_pin(self):
        self.run_sup(stop_after="s2:rms_scale")
        ledger = self.ledger()
        sup.freeze_winners(dict(self.plan, out=str(self.out)), ledger)
        (self.out / "final" / "frozen" / "standardize-research-winner.json").write_text("{\"tampered\": 1}", encoding="utf-8")
        with self.assertRaises(sup.Refused) as caught:
            self.run_sup()
        self.assertIn("stale pin", " ".join(caught.exception.problems))

    def test_the_total_attempt_and_episode_caps_apply_at_the_stage_level(self):
        path, digest = self.b.contract(self.plan)
        contract = sup.load_contract(path, digest, self.plan, int(time.time()))
        ledger = sup.Ledger(self.out)
        ledger.append("contract_accepted", contract_sha256=digest, plan_sha256="x", contract_id="t")
        ledger.append("precharge", key="other", episodes=contract["max_episodes_total"])
        with self.assertRaises(sup.Refused) as caught:
            sup.run_stage(self.plan["stages"][0], ledger, contract, self.plan, runner=lambda *a, **k: 1 / 0, clock=time.time,
                          free_bytes=lambda: 10**12)
        self.assertIn("exceed max_episodes_total", " ".join(caught.exception.problems))


def alive(pid):
    if os.name == "nt":
        out = subprocess.run(["tasklist", "/FI", f"PID eq {pid}", "/NH"], capture_output=True, text=True).stdout
        return str(pid) in out
    try:
        os.kill(pid, 0)
        return True
    except OSError:
        return False


def status_keys(status):
    counts = {}
    for state in status["attempts"].values():
        counts[state] = counts.get(state, 0) + 1
    return counts


class OwnedCleanup(Base):
    def test_a_stalled_child_is_killed_with_its_tree_and_the_attempt_is_failed_and_charged(self):
        pidfile = self.root / "pid.txt"
        os.environ.update(FAKE_MODE="stall", FAKE_FAIL_STAGE="s1", FAKE_PIDFILE=str(pidfile))
        with self.assertRaises(sup.Refused):
            self.run_sup(caps={"wall_seconds_total": 300, "per_attempt_wall_seconds": 60, "max_output_bytes_per_attempt": 10**7,
                               "min_free_bytes": 1, "max_seconds_without_progress": 2})
        ledger = self.ledger()
        self.assertEqual(ledger.of("result", "s1:standardize")[-1]["status"], "stalled")
        self.assertEqual(ledger.state("s1:standardize"), "failed")
        self.assertEqual(ledger.charged(), self.b.startup + self.b.phase)
        pid = int(pidfile.read_text())
        deadline = time.time() + 10
        while alive(pid) and time.time() < deadline:
            time.sleep(0.2)
        self.assertFalse(alive(pid), "the stalled child is still running")

    def test_a_timeout_kills_the_child_and_is_recorded(self):
        pidfile = self.root / "pid.txt"
        os.environ.update(FAKE_MODE="stall", FAKE_FAIL_STAGE="s1", FAKE_PIDFILE=str(pidfile))
        with self.assertRaises(sup.Refused):
            self.run_sup(caps={"wall_seconds_total": 300, "per_attempt_wall_seconds": 2, "max_output_bytes_per_attempt": 10**7,
                               "min_free_bytes": 1, "max_seconds_without_progress": 100})
        self.assertEqual(self.ledger().of("result", "s1:standardize")[-1]["status"], "timeout")
        pid = int(pidfile.read_text())
        deadline = time.time() + 10
        while alive(pid) and time.time() < deadline:
            time.sleep(0.2)
        self.assertFalse(alive(pid))


@unittest.skipUnless((REAL / "prepared" / "ablation-manifest.json").is_file(), "the prepared fresh-lineage bundle is absent")
class RealPreparedBundle(unittest.TestCase):
    """Read-only against the actual prepared bundle: nothing is launched and nothing is written."""

    def test_the_real_bundle_verifies_and_its_plan_is_the_documented_336(self):
        info, problems = sup.load_bundle(REAL)
        self.assertEqual(problems, [])
        out = Path(tempfile.gettempdir()) / "ach-1216-never-created"
        plan = sup.build_plan(info, out)
        accounting = plan["accounting"]
        self.assertEqual((accounting["trainer_episodes"], accounting["final_episodes"], accounting["total_episodes"], accounting["attempts"]),
                         (288, 48, 336, 52))
        self.assertTrue(accounting["matches_manifest_budget"])
        s1, s2 = plan["stages"][0], plan["stages"][3]
        self.assertEqual((s1["episodes"], s2["episodes"]), (80, 64))
        self.assertEqual(info["pinned_files"], 151)
        self.assertFalse(out.exists())
        gates = sup.gates(info, problems)
        pending = [g for g in gates if g["status"].startswith("pending")]
        self.assertTrue(any("initialization proof" in g["gate"] for g in pending))
        self.assertEqual([g for g in gates if g["status"] == "FAILED"], [])

    def test_the_real_plan_references_only_pinned_final_cases_and_the_pinned_trainer(self):
        info, _ = sup.load_bundle(REAL)
        plan = sup.build_plan(info, Path(tempfile.gettempdir()) / "ach-1216-never-created")
        finals = [s for s in plan["stages"] if s["stage"] == "final"]
        self.assertEqual(len(finals), 48)
        self.assertTrue(all(s["argv"][0] == info["trainer"]["path"] for s in plan["stages"] if s["argv"]))
        self.assertEqual(len({s["case_sha256"] for s in finals}), 16)


if __name__ == "__main__":
    unittest.main()
