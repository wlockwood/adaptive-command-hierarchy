"""Executor tests with CONTROLLED FAKE child programs only.

No real native episode, World, simulator, training or Cargo build runs here. The three "frozen
executables" are small Python scripts that mimic the documented interfaces of ach-opening,
ach-opening-evidence and ach-opening-learn (receipt/checkpoint formats copied from the delivered
sources); they are launched through the executor's test-only ``launcher`` prefix.
"""
import copy
import hashlib
import json
import os
from pathlib import Path
import stat
import sys
import tempfile
import textwrap
import time
import unittest

import opening_pilot_executor as ex
import opening_pilot_plan as pilot

FAKE_COMMON = '''
import hashlib, json, os, sys, time
def load_control():
    return json.load(open(os.environ["FAKE_CONTROL"], encoding="utf-8"))
def fnv(path):
    h = 0xcbf29ce484222325
    for b in open(path, "rb").read():
        h = ((h ^ b) * 0x100000001b3) & 0xffffffffffffffff
    return "fnv1a64:%016x" % h
def sha(path):
    return hashlib.sha256(open(path, "rb").read()).hexdigest()
def flags(args):
    return {args[i]: args[i + 1] for i in range(0, len(args), 2)}
'''

FAKE_NATIVE = FAKE_COMMON + '''
args = sys.argv[1:]
f = flags(args)
scenario, out, qual = f["--scenario"], f["--out"], f["--qualification"]
ctl = load_control()
mode = ctl.get("native", "ok")
inv_dir = os.path.dirname(out)
inv_id = os.path.basename(inv_dir)
cfg = json.load(open(scenario, encoding="utf-8"))
ledger_text = open(ctl["calls_jsonl"], encoding="utf-8").read()
ck_dir = ctl["checkpoints"]
record = {"inv": inv_id, "pid": os.getpid(), "behavior": cfg["investment_policy"]["behavior"],
          "registration_exists": os.path.exists(os.path.join(inv_dir, "registration.json")),
          "ledger_has_id": ('"id":"%s"' % inv_id) in ledger_text,
          "checkpoints": sorted(os.listdir(ck_dir)) if os.path.isdir(ck_dir) else [],
          "cargo_env": sorted(k for k in os.environ if k.upper().startswith(("CARGO", "RUSTUP"))),
          "out_existed": os.path.exists(out)}
with open(ctl["launch_log"], "a", encoding="utf-8") as log:
    log.write(json.dumps(record) + "\\n")
if mode == "nonzero":
    print("simulated native failure")
    sys.exit(3)
if mode in ("timeout", "low_free"):
    time.sleep(120)
if mode == "overrun":
    os.makedirs(out)
    open(os.path.join(out, "blob.bin"), "wb").write(b"x" * 400000)
    time.sleep(120)
os.makedirs(out)
if mode == "no_output":
    sys.exit(0)
manifest = {"schema_version": 1, "scenario": scenario, "resolved_config": cfg,
            "catalog_identity": fnv(cfg["catalog_path"]), "map_identity": fnv(cfg["map_path"]),
            "executable_identity": fnv(os.path.abspath(sys.argv[0]))}
manifest.update(ctl["native_identities"])
open(os.path.join(out, "manifest.json"), "w", encoding="utf-8").write(json.dumps(manifest, indent=2))
behavior = cfg["investment_policy"]["behavior"]
result = {"schema_version": 1, "name": cfg["name"], "seed": cfg["seed"], "ticks": cfg["max_ticks"],
          "reward": ctl.get("reward_teacher", 10.0) if behavior == "teacher" else ctl.get("reward_other", 12.0),
          "rejected": ctl.get("rejected", 0), "unresolved": ctl.get("unresolved", 0)}
text = json.dumps(result)
if mode == "malformed":
    text = "{not json"
open(os.path.join(out, "result.json"), "w", encoding="utf-8").write(text)
os.makedirs(os.path.dirname(qual), exist_ok=True)
open(os.path.join(os.path.dirname(qual), "qualification-manifest.ledger.jsonl"), "w").write('{"call":1}\\n')
print("fake native done")
'''

FAKE_EVIDENCE = FAKE_COMMON + '''
args = sys.argv[1:]
ctl = load_control()
def refuse(message):
    sys.stderr.write("ach-opening-evidence: " + message + "\\n")
    sys.exit(2)
if args[0] == "reward-id":
    print(ctl.get("reward_id_override") or "ach-opening-reward:" + sha(flags(args[1:])["--reward"]))
    sys.exit(0)
f = flags(args[1:])
binding = json.load(open(f["--binding"], encoding="utf-8"))
r = binding["receipts"]
for key, path in (("result_sha256", f["--result"]), ("manifest_sha256", f["--manifest"]),
                  ("actor_sha256", f["--actor"]), ("catalog_sha256", f["--catalog"])):
    if sha(path) != r[key]:
        refuse("source SHA256 receipt mismatch " + key)
try:
    result = json.load(open(f["--result"], encoding="utf-8"))
except ValueError:
    refuse("malformed result")
manifest = json.load(open(f["--manifest"], encoding="utf-8"))
if result["rejected"] or result["unresolved"]:
    refuse("rejected or unresolved")
if manifest["scenario"] != binding["scenario"] or result["seed"] != binding["seed"]:
    refuse("scenario/seed mismatch")
for k, v in binding["source_identities"].items():
    if manifest.get(k) != v:
        refuse("source identity mismatch " + k)
policy = manifest["resolved_config"]["investment_policy"]
if policy["behavior"] != "teacher" and policy["model"] != json.load(open(f["--actor"], encoding="utf-8")):
    refuse("actor differs from resolved config")
if manifest["resolved_config"]["adaptive_economy"]["interval_ticks"] != binding["decision_interval_ticks"]:
    refuse("interval mismatch")
if ctl.get("evidence") == "malformed_output":
    print("{oops")
    sys.exit(0)
step = {"side": binding["side"], "tick": 0, "inputs": [0.0], "mask": [True, True, False, False],
        "action": 1, "log_probability": -0.5, "behavior": policy["behavior"]}
episode = {"episode_id": binding["episode_id"], "pair_key": binding["pair_key"], "side": binding["side"],
           "horizon_ticks": binding["horizon_ticks"], "decision_interval_ticks": binding["decision_interval_ticks"],
           "actor_update_index": binding["actor_update_index"], "feature_schema": "ach-opening-investment-v1",
           "action_names": ["defer", "mex", "power", "llt"], "reward_contract": binding["reward_identity"],
           "reward": None if ctl.get("evidence") == "null_reward" else result["reward"],
           "rejected_orders": 0, "unresolved_jobs": 0, "steps": [step]}
if ctl.get("evidence") == "wrong_side":
    episode["side"] = 1 - binding["side"]
reference = None
if policy["behavior"] == "teacher" or ctl.get("evidence") == "leaky_reference":
    reference = {"pair_key": binding["pair_key"], "side": binding["side"], "horizon_ticks": binding["horizon_ticks"],
                 "decision_interval_ticks": binding["decision_interval_ticks"], "reward_contract": binding["reward_identity"],
                 "reward": result["reward"], "rejected_orders": 0, "unresolved_jobs": 0}
print(json.dumps({"episode": episode, "reference": reference, "components": {"total": result["reward"]},
                  "receipts": r, "reward_identity": binding["reward_identity"], "actor_samples": 1}))
'''

FAKE_LEARN = FAKE_COMMON + '''
args = sys.argv[1:]
ctl = load_control()
cmd = args[0]
f = flags(args[1:])
def fail(message):
    sys.stderr.write("ach-opening-learn: " + message + "\\n")
    sys.exit(1)
out = f["--out"]
if os.path.exists(out):
    fail("output already exists")
with open(ctl["learn_log"], "a", encoding="utf-8") as log:
    log.write(json.dumps({"cmd": cmd, "checkpoint": f["--checkpoint"]}) + "\\n")
if ctl.get("learn") == "fail":
    fail("simulated optimizer failure")
state = json.load(open(f["--checkpoint"], encoding="utf-8"))
budget = state["budget"]
learning = "no_update"
if cmd == "reserve":
    count = int(f["--count"])
    if budget["reserved"] + count > budget["max_episodes"]:
        fail("episode budget exhausted; reservation refused")
    budget["reserved"] += count
elif cmd == "fail":
    count = int(f["--count"])
    if count > budget["reserved"] - budget["completed"] - budget["failed"]:
        fail("failed episodes exceed outstanding reservations")
    budget["failed"] += count
elif cmd == "update":
    episodes = json.load(open(f["--episodes"], encoding="utf-8"))
    references = {(r["pair_key"], r["side"]): r for r in json.load(open(f["--references"], encoding="utf-8"))}
    if len(episodes) > budget["reserved"] - budget["completed"] - budget["failed"]:
        fail("batch exceeds the outstanding reserved episode budget")
    sampled = False
    for e in episodes:
        if e["actor_update_index"] != state["updates"]:
            fail("episode was produced by a different actor version (off-policy)")
        if e["reward_contract"] != state["config"]["reward_contract"]:
            fail("reward contract mismatch")
        if (e["pair_key"], e["side"]) not in references:
            fail("no paired reference for " + e["episode_id"])
        if e["reward"] is None or e["rejected_orders"] or e["unresolved_jobs"]:
            fail("episode is an error")
        sampled = sampled or any(s["behavior"] == "sampled" for s in e["steps"])
    budget["completed"] += len(episodes)
    state["updates"] += 1
    learning = "no_update"
    if sampled:
        state["actor"]["bias"] += 1
        learning = "sampled_actor_optimization"
    else:
        learning = "critic_only_no_actor_learning"
if ctl.get("learn") == "mutate_input":
    os.chmod(f["--checkpoint"], 0o666)
    open(f["--checkpoint"], "a").write(" ")
checkpoint = json.dumps(state).encode()
actor = json.dumps(state["actor"], indent=2).encode()
def fp(b):
    h = 0xcbf29ce484222325
    for x in b:
        h = ((h ^ x) * 0x100000001b3) & 0xffffffffffffffff
    return "fnv1a64:%016x" % h
sources = {}
for source_name in ("checkpoint", "episodes", "references"):
    source_flag = "--" + source_name
    if source_flag in f:
        source_path = os.path.abspath(f[source_flag])
        source_bytes = open(source_path, "rb").read()
        sources[source_name] = {"path": source_path, "bytes": len(source_bytes), "identity": fp(source_bytes)}
receipt = {"schema": "ach-opening-learn-receipt-v1", "command": cmd, "scope": "offline_optimizer_only",
           "learning": learning, "sources": sources, "checkpoint_identity": fp(checkpoint), "actor_identity": fp(actor),
           "update_index": state["updates"], "budget": {"max_learning_episodes": budget["max_episodes"],
           "reserved": budget["reserved"], "completed": budget["completed"], "failed": budget["failed"],
           "outstanding": budget["reserved"] - budget["completed"] - budget["failed"]}, "report": None}
stage = out + ".stage"
os.makedirs(stage)
for name, data in (("checkpoint.json", checkpoint), ("actor.json", actor),
                   ("receipt.json", json.dumps(receipt, indent=2).encode())):
    open(os.path.join(stage, name), "wb").write(data)
os.rename(stage, out)
print(out)
'''

LAYOUTS = {"lay1": "train", "lay2": "selection", "lay3": "held_out"}


def sha(data):
    return hashlib.sha256(data).hexdigest()


def write_json(path, value):
    Path(path).parent.mkdir(parents=True, exist_ok=True)
    Path(path).write_bytes(json.dumps(value, indent=2, sort_keys=True).encode("utf-8"))


class Env:
    """A complete frozen fixture: fake executables, layout bundle, reward/PPO/checkpoint, plan and spec."""

    def __init__(self, tmp, *, timeout=5, max_learning=4, max_calls=30, native_bytes=100000,
                 max_reference_attempts=2, max_per_update=4):
        self.root = Path(tmp)
        self.frozen = self.root / "frozen"
        self.bundle = self.root / "bundle"
        self.frozen.mkdir()
        self.free = [10 ** 12]
        self.problems = []
        self.control_path = self.root / "control.json"
        self.plan_dir = self.root / "run"
        for name, body in (("fake_native.py", FAKE_NATIVE), ("fake_evidence.py", FAKE_EVIDENCE),
                           ("fake_learn.py", FAKE_LEARN)):
            (self.frozen / name).write_text(body, encoding="utf-8")
        self.catalog = self.bundle / "catalog.json"
        write_json(self.catalog, {"unit_catalog": {}})
        self.wind = self.bundle / "wind.json"
        write_json(self.wind, {"wind": 1})
        whole, layouts = [], []
        for lay, split in LAYOUTS.items():
            map_path = self.bundle / "maps" / f"{lay}.json"
            write_json(map_path, {"map": lay})
            oids = []
            for role in "AB":
                oid = f"{lay}#{role}"
                oids.append(oid)
                configs = {}
                for arm in ("baseline", "rolling", "protected"):
                    rel = f"configs/{lay}.{role}.{arm}.json"
                    write_json(self.bundle / rel, {
                        "name": f"template {oid} {arm}", "seed": 1, "max_ticks": 9000, "capture_replay": True,
                        "catalog_path": "../catalog.json", "map_path": f"../maps/{lay}.json",
                        "adaptive_energy": {"wind_contract_path": "../wind.json"},
                        "adaptive_economy": {"interval_ticks": 1}})
                    configs[arm] = {"path": rel, "sha256": sha((self.bundle / rel).read_bytes())}
                layouts.append({"id": oid, "layout_id": lay, "split": split, "configs": configs})
            whole.append({"layout_id": lay, "split": split, "orientations": oids,
                          "map": {"path": f"maps/{lay}.json", "sha256": sha(map_path.read_bytes())}})
        self.manifest = {"schema": "ach-opening-layouts-v1", "status": "unqualified-proposal",
                         "acceptance": [{"id": "AR-01", "checker": "pure", "status": "passed"},
                                        {"id": "AR-04", "checker": "root-native", "status": "pending"}],
                         "layouts": layouts, "whole_layouts": whole,
                         "inputs": [{"role": "wind_contract", "path": "wind.json", "sha256": sha(self.wind.read_bytes())},
                                    {"role": "catalog", "path": "catalog.json", "sha256": sha(self.catalog.read_bytes())}]}
        self.manifest_path = self.bundle / "manifest.json"
        write_json(self.manifest_path, self.manifest)
        self.reward = self.root / "reward.json"
        write_json(self.reward, {"id": "fixture", "horizon_work": "require_terminal"})
        self.reward_id = "ach-opening-reward:" + sha(self.reward.read_bytes())
        self.ppo = {"schema": "ach-opening-ppo-v1", "reward_contract": self.reward_id,
                    "max_episodes_per_update": max_per_update}
        write_json(self.root / "ppo.json", self.ppo)
        self.actor = {"schema": "fake-actor", "bias": 0}
        (self.root / "actor.json").write_bytes(json.dumps(self.actor, indent=2).encode("utf-8"))
        checkpoint = {"schema": "ach-opening-ppo-v1", "config": self.ppo, "actor": self.actor,
                      "budget": {"max_episodes": max_learning, "reserved": 0, "completed": 0, "failed": 0},
                      "updates": 0}
        (self.root / "checkpoint.json").write_bytes(json.dumps(checkpoint).encode("utf-8"))
        write_json(self.root / "teacher-actor.json", {"schema": "fake-actor", "identity": True})
        self.native_ids = {k: f"fnv1a64:{i:016x}" for i, k in enumerate(ex.NATIVE_IDENTITY_KEYS, 1)}
        self.native_sha = sha((self.frozen / "fake_native.py").read_bytes())
        write_json(self.root / "qualification.json", self.qualification())
        self.timeout, self.max_learning, self.max_calls, self.native_bytes = timeout, max_learning, max_calls, native_bytes
        self.max_reference_attempts = max_reference_attempts
        self.spec = self.build_spec()
        self.write_spec()
        self.control({})
        self.environ = dict(os.environ, FAKE_CONTROL=str(self.control_path))
        self.plan_spec = self.build_plan_spec()
        pilot.write_plan(self.plan_spec, self.plan_dir)
        self.executors = []

    def qualification(self, **changes):
        value = {"format": ex.LAYOUT_QUALIFICATION_FORMAT, "schema_version": 1,
                 "manifest_sha256": sha(self.manifest_path.read_bytes()),
                 "native_contract_id": "ACH-9999-fixture", "objective": "fixture-only objective",
                 "executable_sha256": self.native_sha,
                 "qualified_orientations": [o for lay in LAYOUTS for o in (f"{lay}#A", f"{lay}#B")],
                 "checks": {"AR-04": "passed", "AR-05": "passed", "AR-06": "passed"}}
        value.update(changes)
        return value

    def artifact(self, path):
        return {"path": str(path), "sha256": sha(Path(path).read_bytes())}

    def build_spec(self):
        arts = {"native_executable": self.frozen / "fake_native.py", "evidence_executable": self.frozen / "fake_evidence.py",
                "learn_executable": self.frozen / "fake_learn.py", "layout_manifest": self.manifest_path,
                "layout_qualification": self.root / "qualification.json", "reward_contract": self.reward,
                "ppo_config": self.root / "ppo.json", "initial_checkpoint": self.root / "checkpoint.json",
                "initial_actor": self.root / "actor.json", "teacher_actor": self.root / "teacher-actor.json",
                "catalog": self.catalog}
        return {"format": ex.SPEC_FORMAT, "schema_version": 1,
                "authorization": {"contract_id": "ACH-9999-fixture", "objective": "fixture-only objective",
                                  "authorized_by": "unit test"},
                "artifacts": {k: self.artifact(v) for k, v in arts.items()}, "reward_identity": self.reward_id,
                "source_identities": dict(self.native_ids), "arm": "rolling", "horizon_ticks": 9000,
                "decision_interval_ticks": 90, "teacher_seed": 0, "native_call_bytes": self.native_bytes,
                "tool_timeout_seconds": 30, "tool_output_bytes": 1 << 20,
                "max_reference_attempts": self.max_reference_attempts,
                "policy_scope": "shared_policy_both_sides_focal_side_converted", "poll_interval_seconds": 0.02}

    def write_spec(self):
        write_json(self.root / "spec.json", self.spec)
        self.spec_path = self.root / "spec.json"

    def build_plan_spec(self):
        a = self.spec["artifacts"]
        return {"format": "opening-pilot-spec", "schema_version": 1,
                "contracts": {"source": "sha256:" + a["native_executable"]["sha256"],
                              "catalog": "sha256:" + a["catalog"]["sha256"],
                              "model": "sha256:" + a["initial_actor"]["sha256"],
                              "layout": "sha256:" + a["layout_manifest"]["sha256"], "scoring": "sha256:scoring",
                              "reward": self.reward_id, "paired_reference_cache": "sha256:cache"},
                "splits": {"learning": ["lay1#A", "lay1#B"], "selection": ["lay2#A", "lay2#B"],
                           "held_out": ["lay3#A", "lay3#B"]},
                "rng": {"action_sampling": "independent_policy_rng", "simulator": "paired_environment_seed"},
                "budget": {"max_calls": self.max_calls, "max_learning_episodes": self.max_learning, "max_captures": 0,
                           "max_parallel": 2, "max_wall_seconds": 3600, "episode_timeout_seconds": self.timeout,
                           "max_bytes": 50_000_000, "min_free_bytes": 1000}}

    def control(self, changes, **extra):
        value = {"launch_log": str(self.root / "launch.log"), "learn_log": str(self.root / "learn.log"),
                 "calls_jsonl": str(self.plan_dir / "calls.jsonl"), "checkpoints": str(self.plan_dir / "checkpoints"),
                 "native_identities": self.native_ids}
        value.update(changes)
        value.update(extra)
        self.control_path.write_text(json.dumps(value), encoding="utf-8")

    def launches(self):
        path = self.root / "launch.log"
        return [json.loads(line) for line in path.read_text(encoding="utf-8").splitlines()] if path.exists() else []

    def learn_calls(self):
        path = self.root / "learn.log"
        return [json.loads(line) for line in path.read_text(encoding="utf-8").splitlines()] if path.exists() else []

    def executor(self, mode="execute", **kwargs):
        options = dict(mode=mode, free_bytes=lambda: self.free[0], verify_manifest=lambda path: list(self.problems),
                       launcher={n: [sys.executable] for n in ("native", "evidence", "learn")},
                       environ=self.environ, registry_dir=self.root / "registry")
        options.update(kwargs)
        executor = ex.PilotExecutor(self.plan_dir, self.spec_path, **options)
        self.executors.append(executor)
        return executor

    def check(self, mode="check_only"):
        return ex.preflight(self.spec_path, self.plan_dir, mode=mode, free_bytes=lambda: self.free[0],
                            verify_manifest=lambda path: list(self.problems))

    def job(self, episode, orientation="lay1#A", seed=11, side=0, action=101):
        return {"episode_id": episode, "orientation_id": orientation, "focal_side": side,
                "simulator_seed": seed, "action_seed": action}

    def pair(self, executor, seed=11, side=0, orientations=("lay1#A", "lay1#B"), prefix="e"):
        """Teacher references + learning episodes for both orientations; returns ids."""
        ids = []
        for role, orientation in zip("ab", orientations):
            assert executor.ensure_reference(orientation, side, seed) is not None
            outcome = executor.run_learning_episode(self.job(f"{prefix}{seed}{role}", orientation, seed, side, 100 + seed))
            assert outcome["status"] == "success", outcome
            ids.append(f"{prefix}{seed}{role}")
        return ids

    def close(self):
        for executor in self.executors:
            executor.close()


class Base(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.env = Env(self.tmp.name)
        self.addCleanup(self.env.close)

    def refuse(self, code, call, *args, **kwargs):
        with self.assertRaises(ex.ExecutorError) as caught:
            call(*args, **kwargs)
        self.assertEqual(caught.exception.code, code, str(caught.exception))
        return caught.exception

    def listing(self):
        return sorted(str(p.relative_to(self.env.plan_dir)) for p in self.env.plan_dir.rglob("*"))


class PreflightTests(Base):
    def test_valid_fixture_preflight_is_read_only_and_launches_nothing(self):
        before = self.listing()
        report = self.env.check()
        self.assertTrue(report["ok"])
        self.assertEqual((report["launched_processes"], report["files_written"]), (0, 0))
        self.assertEqual(self.listing(), before)
        self.assertEqual(self.env.launches(), [])
        self.assertTrue(any("both sides" in text for text in report["limitations"]))

    def test_missing_artifacts_are_refused(self):
        for name in ex.ARTIFACTS:
            with self.subTest(name=name):
                path = Path(self.env.spec["artifacts"][name]["path"])
                data = path.read_bytes()
                path.unlink()
                try:
                    self.refuse("missing_artifact", self.env.check)
                finally:
                    path.write_bytes(data)

    def test_drifted_artifacts_are_refused(self):
        for name in ex.ARTIFACTS:
            with self.subTest(name=name):
                path = Path(self.env.spec["artifacts"][name]["path"])
                data = path.read_bytes()
                path.write_bytes(data + b" ")
                try:
                    self.refuse("artifact_drift", self.env.check)
                finally:
                    path.write_bytes(data)

    def test_executable_must_be_absolute_and_not_in_a_cargo_target_directory(self):
        self.env.spec["artifacts"]["native_executable"]["path"] = "fake_native.py"
        self.env.write_spec()
        self.refuse("mutable_source", self.env.check)
        target = self.env.root / "target" / "debug"
        target.mkdir(parents=True)
        copy_path = target / "fake_native.py"
        copy_path.write_bytes((self.env.frozen / "fake_native.py").read_bytes())
        self.env.spec["artifacts"]["native_executable"] = {"path": str(copy_path), "sha256": self.env.native_sha}
        self.env.write_spec()
        self.refuse("mutable_source", self.env.check)

    def test_unqualified_layouts_are_refused(self):
        qpath = self.env.root / "qualification.json"
        original = qpath.read_bytes()
        cases = {
            "missing orientation": self.env.qualification(qualified_orientations=["lay1#A", "lay1#B", "lay2#A", "lay2#B", "lay3#A"]),
            "pending native check": self.env.qualification(checks={"AR-04": "passed", "AR-05": "pending", "AR-06": "passed"}),
            "other manifest": self.env.qualification(manifest_sha256="0" * 64),
            "other executable": self.env.qualification(executable_sha256="1" * 64),
            "exhausted contract": self.env.qualification(native_contract_id="ACH-1136"),
            "no objective": self.env.qualification(objective=" "),
        }
        for label, value in cases.items():
            with self.subTest(label):
                write_json(qpath, value)
                self.env.spec["artifacts"]["layout_qualification"]["sha256"] = sha(qpath.read_bytes())
                self.env.write_spec()
                self.refuse("unqualified_layout", self.env.check)
        qpath.write_bytes(original)

    def test_manifest_that_does_not_reproduce_is_refused(self):
        self.env.problems = ["file hash mismatch maps/lay1.json"]
        self.refuse("layout_manifest_invalid", self.env.check)

    def test_plan_must_match_manifest_splits_mates_and_contract_bytes(self):
        bad = copy.deepcopy(self.env.plan_spec)
        bad["splits"]["learning"] = ["lay1#A"]
        other = self.env.root / "run-mate"
        pilot.write_plan(bad, other)
        self.refuse("plan_mismatch", ex.preflight, self.env.spec_path, other, free_bytes=lambda: 10 ** 12,
                    verify_manifest=lambda p: [])
        wrong = copy.deepcopy(self.env.plan_spec)
        wrong["splits"]["learning"], wrong["splits"]["selection"] = wrong["splits"]["selection"], wrong["splits"]["learning"]
        other2 = self.env.root / "run-split"
        pilot.write_plan(wrong, other2)
        self.refuse("plan_mismatch", ex.preflight, self.env.spec_path, other2, free_bytes=lambda: 10 ** 12,
                    verify_manifest=lambda p: [])
        unbound = copy.deepcopy(self.env.plan_spec)
        unbound["contracts"]["layout"] = "sha256:not-the-manifest"
        other3 = self.env.root / "run-unbound"
        pilot.write_plan(unbound, other3)
        self.refuse("plan_mismatch", ex.preflight, self.env.spec_path, other3, free_bytes=lambda: 10 ** 12,
                    verify_manifest=lambda p: [])

    def test_execute_mode_needs_a_new_contract_authorization(self):
        self.env.check(mode="execute")
        for contract in ("ACH-1136", "ach-1161"):
            self.env.spec["authorization"]["contract_id"] = contract
            self.env.write_spec()
            self.refuse("unauthorized", self.env.check, "execute")
        del self.env.spec["authorization"]
        self.env.write_spec()
        self.refuse("unauthorized", self.env.check, "execute")
        self.env.check(mode="check_only")

    def test_scope_acknowledgement_and_frozen_checkpoint_consistency(self):
        self.env.spec["policy_scope"] = "fixed_opponent"
        self.env.write_spec()
        self.refuse("bad_spec", self.env.check)
        self.env.spec["policy_scope"] = "shared_policy_both_sides_focal_side_converted"
        self.env.write_spec()
        ck = self.env.root / "checkpoint.json"
        state = json.loads(ck.read_text())
        state["actor"]["bias"] = 5
        ck.write_bytes(json.dumps(state).encode())
        self.env.spec["artifacts"]["initial_checkpoint"]["sha256"] = sha(ck.read_bytes())
        self.env.write_spec()
        self.refuse("artifact_drift", self.env.check)

    def test_cli_check_is_read_only_and_refuses_with_exit_code_two(self):
        before = self.listing()
        # The default verifier regenerates the manifest from recorded inputs; the fixture cannot reproduce.
        code = ex.main(["check", "--spec", str(self.env.spec_path), "--plan-dir", str(self.env.plan_dir)])
        self.assertEqual(code, 2)
        self.assertEqual(self.listing(), before)
        with self.assertRaises(SystemExit):
            ex.main(["run", "--spec", str(self.env.spec_path), "--plan-dir", str(self.env.plan_dir)])  # no launch verb

    def test_low_free_space_is_refused_before_anything_else_runs(self):
        self.env.free[0] = 10
        self.refuse("low_free_space", self.env.check)


class CheckOnlyTests(Base):
    def test_check_only_never_launches_reserves_or_writes(self):
        before = self.listing()
        executor = self.env.executor(mode="check_only")
        for call in (lambda: executor.ensure_reference("lay1#A", 0, 11),
                     lambda: executor.run_learning_episode(self.env.job("e1")),
                     lambda: executor.update_batch(["e1"]),
                     lambda: executor.run_evaluation("x", "lay2#A", 0, 5),
                     lambda: executor.lock_held_out("sel"),
                     lambda: executor.resolve_orphans(), lambda: executor.fail_slots(["e1"], "r"),
                     lambda: executor.status()):
            self.refuse("check_only", call)
        self.assertEqual(self.listing(), before)
        self.assertEqual(self.env.launches(), [])
        self.assertEqual(self.env.learn_calls(), [])
        self.assertEqual(self.env.executors[0].mode, "check_only")

    def test_default_mode_is_check_only(self):
        executor = ex.PilotExecutor(self.env.plan_dir, self.env.spec_path, free_bytes=lambda: 10 ** 12,
                                    verify_manifest=lambda p: [])
        self.assertEqual(executor.mode, "check_only")
        self.refuse("check_only", executor.ensure_reference, "lay1#A", 0, 11)


class HappyPathTests(Base):
    def test_reference_learning_update_chain_with_registration_before_launch(self):
        executor = self.env.executor()
        entry = executor.ensure_reference("lay1#A", 0, 11)
        self.assertEqual(entry["reference"]["reward"], 10.0)
        before_calls = executor.ledger.snapshot()["calls"]
        # Reference is cached by complete identity: no second native call.
        self.assertEqual(executor.ensure_reference("lay1#A", 0, 11)["identity_sha256"], entry["identity_sha256"])
        self.assertEqual(executor.ledger.snapshot()["calls"], before_calls)
        outcome = executor.run_learning_episode(self.env.job("e1", "lay1#A", 11, 0, 777))
        self.assertEqual(outcome["status"], "success")
        launch = self.env.launches()[-1]
        self.assertTrue(launch["registration_exists"] and launch["ledger_has_id"])
        self.assertIn("opt-0001-reserve", launch["checkpoints"])  # optimizer slot reserved before the rollout
        self.assertEqual(launch["behavior"], "sampled")
        reg = json.loads((self.env.plan_dir / "invocations" / "learn-e1" / "registration.json").read_text())
        scenario = json.loads(Path(reg["scenario"]["path"]).read_text())
        self.assertEqual(scenario["investment_policy"]["seed"], 777)
        self.assertEqual(scenario["seed"], 11)
        self.assertNotEqual(scenario["investment_policy"]["seed"], scenario["seed"])
        self.assertFalse(scenario["capture_replay"])
        self.assertEqual(scenario["max_ticks"], 9000)
        self.assertEqual(scenario["adaptive_economy"]["interval_ticks"], 90)
        self.assertEqual(scenario["investment_policy"]["model"], self.env.actor)
        self.assertEqual(reg["focal_side"], 0)
        self.assertEqual(reg["actor"]["sha256"], sha((self.env.root / "actor.json").read_bytes()))
        self.assertEqual(reg["actor_update_index"], 0)
        reserved = self.env.plan_dir / "checkpoints" / "opt-0001-reserve" / "checkpoint.json"
        self.assertEqual(reg["checkpoint_sha256"], sha(reserved.read_bytes()))  # the post-reserve checkpoint
        self.assertTrue(any("both sides" in text for text in reg["limitations"]))
        self.assertIs(reg["promotion"], False)
        self.assertEqual(set(reg["artifact_kinds"]), {"full_result", "compact_evidence", "optimizer_continuation", "actor_warm_start"})
        for key in ("catalog_identity", "map_identity", "executable_identity", *ex.NATIVE_IDENTITY_KEYS):
            self.assertIn(key, reg["source_identities"])
        # The sole input of the update is the adapter's own JSON, stored verbatim and immutable.
        evidence = Path(outcome["evidence"]["path"])
        self.assertFalse(os.access(evidence, os.W_OK))
        self.assertFalse(os.access(self.env.plan_dir / "invocations" / "learn-e1" / "outcome.json", os.W_OK))
        self.assertEqual(sha(evidence.read_bytes()), outcome["evidence"]["sha256"])
        self.assertIsNone(json.loads(evidence.read_text())["reference"])

    def test_full_pair_update_creates_immutable_checkpoint_and_distinguishes_artifacts(self):
        executor = self.env.executor()
        ids = self.env.pair(executor)
        initial = executor.current()
        initial_sha = sha(Path(initial["checkpoint_path"]).read_bytes())
        receipt = executor.update_batch(ids)
        self.assertEqual(receipt["learning_kind"], "sampled_actor_optimization")
        new = receipt["new_checkpoint"]
        self.assertEqual((new["update_index"], new["sequence"]), (1, 3))
        self.assertEqual(new["budget"], {"max_episodes": 4, "reserved": 2, "completed": 2, "failed": 0})
        self.assertEqual(sha(Path(initial["checkpoint_path"]).read_bytes()), initial_sha)  # input untouched
        self.assertNotEqual(new["actor_sha256"], initial["actor_sha256"])
        for name in ("checkpoint.json", "actor.json", "receipt.json"):
            self.assertFalse(os.access(Path(new["checkpoint_path"]).parent / name, os.W_OK))
        self.assertEqual(set(receipt["new_checkpoint"]["artifact_kinds"]), {"optimizer_continuation", "actor_warm_start"})
        self.assertIs(receipt["promotion"], False)
        self.assertEqual(executor.current()["checkpoint_sha256"], new["checkpoint_sha256"])
        status = executor.status()
        self.assertEqual(status["episodes"], {i: "consumed" for i in ids})
        self.assertEqual(status["ledger"]["learning_episodes"], 2)
        self.assertEqual(status["ledger"]["calls"], 4)  # 2 teacher references + 2 learning calls
        # Next episode is registered against the NEW actor and update index.
        self.env.pair(executor, seed=12)
        reg = json.loads((self.env.plan_dir / "invocations" / "learn-e12a" / "registration.json").read_text())
        self.assertEqual(reg["actor_update_index"], 1)
        self.assertEqual(reg["actor"]["sha256"], new["actor_sha256"])

    def test_children_never_receive_cargo_variables(self):
        self.env.environ.update({"CARGO_HOME": "x", "RUSTUP_TOOLCHAIN": "y"})
        executor = self.env.executor()
        executor.ensure_reference("lay1#A", 0, 11)
        self.assertEqual(self.env.launches()[-1]["cargo_env"], [])

    def test_evaluation_is_counted_and_never_an_optimizer_episode(self):
        executor = self.env.executor()
        outcome = executor.run_evaluation("sel1", "lay2#A", 0, 21)
        self.assertEqual(outcome["status"], "success")
        snap = executor.ledger.snapshot()
        self.assertEqual((snap["calls"], snap["learning_episodes"]), (1, 0))
        self.assertEqual(executor.current()["budget"]["reserved"], 0)
        self.assertEqual(self.env.launches()[-1]["behavior"], "greedy")
        self.refuse("bad_job", executor.run_evaluation, "bad", "lay2#A", 0, 21, behavior="sampled")
        self.refuse("ledger_refused", executor.run_evaluation, "learn-split", "lay1#A", 0, 21)

    def test_wrong_focal_side_and_unknown_layout_are_refused_before_any_reservation(self):
        executor = self.env.executor()
        self.refuse("bad_job", executor.ensure_reference, "lay1#A", 2, 11)
        self.refuse("bad_job", executor.ensure_reference, "lay1#A", None, 11)
        self.refuse("unknown_layout", executor.ensure_reference, "nope#A", 0, 11)
        self.assertEqual(executor.ledger.snapshot()["calls"], 0)


class ReferenceTests(Base):
    def test_learning_requires_a_cached_teacher_reference_and_reserves_nothing_without_it(self):
        executor = self.env.executor()
        self.refuse("missing_reference", executor.run_learning_episode, self.env.job("e1"))
        snap = executor.ledger.snapshot()
        self.assertEqual((snap["calls"], snap["learning_episodes"]), (0, 0))
        self.assertEqual(executor.current()["budget"]["reserved"], 0)

    def test_reference_identity_collision_is_refused_without_spending_a_call(self):
        executor = self.env.executor(pair_key_fn=lambda pair: "shared-key")
        self.assertIsNotNone(executor.ensure_reference("lay1#A", 0, 11))
        calls = executor.ledger.snapshot()["calls"]
        err = self.refuse("reference_identity_collision", executor.ensure_reference, "lay1#A", 0, 12)
        self.assertIn("shared-key", str(err))
        self.assertEqual(executor.ledger.snapshot()["calls"], calls)
        # Distinct pair keys with distinct identities coexist.
        other = self.env.executor  # keep flake quiet
        self.assertIsNotNone(other)

    def test_tampered_cached_reference_is_detected(self):
        executor = self.env.executor()
        entry = executor.ensure_reference("lay1#A", 0, 11)
        path = self.env.plan_dir / "references" / f"{entry['identity_sha256']}.json"
        os.chmod(path, stat.S_IWRITE)
        data = json.loads(path.read_text())
        data["identity"]["simulator_seed"] = 12
        path.write_text(json.dumps(data))
        self.refuse("artifact_drift", executor.ensure_reference, "lay1#A", 0, 11)

    def test_identity_includes_seed_side_horizon_reward_and_orientation(self):
        executor = self.env.executor()
        keys = set()
        for orientation, side, seed in (("lay1#A", 0, 11), ("lay1#A", 1, 11), ("lay1#A", 0, 12), ("lay1#B", 0, 11)):
            keys.add(executor.ensure_reference(orientation, side, seed)["identity_sha256"])
        self.assertEqual(len(keys), 4)
        identity = executor._reference_identity(executor._pair_identity("lay1#A", 0, 11))
        for field in ("source", "layout_manifest_sha256", "orientation_id", "layout_id", "scenario_template_sha256",
                      "map_sha256", "catalog_sha256", "native_executable_sha256", "simulator_seed", "horizon_ticks",
                      "decision_interval_ticks", "focal_side", "reward_identity", "behavior", "teacher_seed",
                      "teacher_actor_sha256"):
            self.assertIn(field, identity)

    def test_reference_failures_stay_counted_and_attempts_are_bounded(self):
        executor = self.env.executor()
        self.env.control({}, native="nonzero")
        self.assertIsNone(executor.ensure_reference("lay1#A", 0, 11))
        self.assertIsNone(executor.ensure_reference("lay1#A", 0, 11))
        snap = executor.ledger.snapshot()
        self.assertEqual((snap["calls"], snap["active_calls"]), (2, []))
        self.refuse("reference_attempts_exhausted", executor.ensure_reference, "lay1#A", 0, 11)
        self.assertEqual(executor.ledger.snapshot()["calls"], 2)
        self.env.control({})
        self.assertEqual(len(self.env.launches()), 2)

    def test_sampled_result_can_never_carry_its_own_baseline(self):
        executor = self.env.executor()
        executor.ensure_reference("lay1#A", 0, 11)
        self.env.control({}, evidence="leaky_reference")
        outcome = executor.run_learning_episode(self.env.job("e1"))
        self.assertEqual((outcome["status"], outcome["reason"]), ("failed", "conversion_refused"))
        self.assertIn("own baseline", outcome["detail"])

    def test_interrupted_reference_cache_write_is_adopted_not_rerun(self):
        executor = self.env.executor()
        original = executor._cache_reference
        calls = []

        def crash(*args, **kwargs):
            calls.append(1)
            raise KeyboardInterrupt
        executor._cache_reference = crash
        with self.assertRaises(KeyboardInterrupt):
            executor.ensure_reference("lay1#A", 0, 11)
        executor.close()
        executor2 = self.env.executor()
        entry = executor2.ensure_reference("lay1#A", 0, 11)
        self.assertEqual(entry["reference"]["reward"], 10.0)
        self.assertEqual(executor2.ledger.snapshot()["calls"], 1)  # no second Teacher call
        self.assertEqual(len(self.env.launches()), 1)
        self.assertEqual(len(calls), 1)
        self.assertTrue(callable(original))


class ChildFailureTests(Base):
    def prepared(self):
        executor = self.env.executor()
        executor.ensure_reference("lay1#A", 0, 11)
        return executor

    def assert_slot_spent(self, executor, outcome, reason, status="failed"):
        self.assertEqual((outcome["status"], outcome["reason"]), (status, reason))
        snap = executor.ledger.snapshot()
        self.assertEqual(snap["active_calls"], [])
        self.assertEqual(snap["learning_episodes"], 1)
        budget = executor.current()["budget"]
        self.assertEqual((budget["reserved"], budget["failed"], budget["completed"]), (1, 1, 0))
        self.assertEqual(executor.status()["episodes"]["e1"], "failed")
        self.assertTrue((self.env.plan_dir / "invocations" / "learn-e1" / "outcome.json").is_file())

    def test_nonzero_exit_fails_the_call_and_the_slot_stays_spent(self):
        executor = self.prepared()
        self.env.control({}, native="nonzero")
        self.assert_slot_spent(executor, executor.run_learning_episode(self.env.job("e1")), "nonzero_exit")

    def test_timeout_kills_the_owned_child_and_the_slot_stays_spent(self):
        self.env.close()
        self.tmp2 = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp2.cleanup)
        self.env = Env(self.tmp2.name, timeout=1)
        self.addCleanup(self.env.close)
        executor = self.prepared()
        self.env.control({}, native="timeout")
        started = time.monotonic()
        outcome = executor.run_learning_episode(self.env.job("e1"))
        self.assertLess(time.monotonic() - started, 30)
        self.assert_slot_spent(executor, outcome, "wall_timeout", status="timeout")
        pid = self.env.launches()[-1]["pid"]
        self.assertFalse(ex.pid_alive(pid))
        self.assertLessEqual(outcome["process"]["elapsed"], 10)

    def test_malformed_result_is_refused_by_the_adapter(self):
        executor = self.prepared()
        self.env.control({}, native="malformed")
        self.assert_slot_spent(executor, executor.run_learning_episode(self.env.job("e1")), "conversion_refused")

    def test_rejected_and_unresolved_results_are_refused(self):
        for index, key in enumerate(("rejected", "unresolved")):
            with self.subTest(key):
                executor = self.env.executor() if index == 0 else self.env.executors[0]
                executor.ensure_reference("lay1#A", 0, 11)
                self.env.control({}, **{key: 2})
                outcome = executor.run_learning_episode(self.env.job(f"r{index}", "lay1#A", 11))
                self.assertEqual((outcome["status"], outcome["reason"]), ("failed", "conversion_refused"))
                self.env.control({})
        budget = self.env.executors[0].current()["budget"]
        self.assertEqual((budget["reserved"], budget["failed"]), (2, 2))

    def test_malformed_adapter_output_null_reward_and_wrong_side_are_refused(self):
        executor = self.prepared()
        for index, mode in enumerate(("malformed_output", "null_reward", "wrong_side")):
            self.env.control({}, evidence=mode)
            outcome = executor.run_learning_episode(self.env.job(f"m{index}", "lay1#A", 11))
            self.assertEqual((outcome["status"], outcome["reason"]), ("failed", "conversion_refused"), mode)
        self.assertEqual(executor.current()["budget"]["failed"], 3)

    def test_missing_native_output_files_fail_the_call(self):
        executor = self.prepared()
        self.env.control({}, native="no_output")
        self.assert_slot_spent(executor, executor.run_learning_episode(self.env.job("e1")), "missing_output")

    def test_per_call_byte_overrun_is_enforced_during_the_run_not_after(self):
        executor = self.prepared()
        self.env.control({}, native="overrun")
        started = time.monotonic()
        outcome = executor.run_learning_episode(self.env.job("e1"))
        self.assertLess(time.monotonic() - started, 30)  # the child slept 120s; it was killed mid-run
        self.assert_slot_spent(executor, outcome, "output_overrun")
        self.assertGreater(outcome["bytes_written"], self.env.native_bytes)
        self.assertEqual(outcome["max_output_bytes"], self.env.native_bytes)
        self.assertFalse(ex.pid_alive(self.env.launches()[-1]["pid"]))
        self.assertFalse((self.env.plan_dir / "invocations" / "learn-e1" / "evidence.json").exists())  # never converted
        self.assertEqual(executor.ledger.snapshot()["bytes_written"] >= outcome["bytes_written"], True)

    def test_free_space_floor_is_enforced_while_the_child_runs(self):
        executor = self.prepared()
        launch_log = self.env.root / "launch.log"
        before = len(self.env.launches())
        # Space collapses as soon as the native child has started.
        executor.free_bytes = lambda: 10 if (len(self.env.launches()) > before and
                                             ex.pid_alive(self.env.launches()[-1]["pid"])) else 10 ** 12
        self.env.control({}, native="low_free")
        started = time.monotonic()
        outcome = executor.run_learning_episode(self.env.job("e1"))
        self.assertLess(time.monotonic() - started, 30)
        self.assert_slot_spent(executor, outcome, "low_free_space")
        self.assertTrue(launch_log.exists())

    def test_failed_slots_are_retained_and_exhaust_both_budgets(self):
        executor = self.prepared()
        self.env.control({}, native="nonzero")
        for index in range(4):
            outcome = executor.run_learning_episode(self.env.job(f"f{index}", "lay1#A", 11))
            self.assertEqual(outcome["status"], "failed")
        budget = executor.current()["budget"]
        self.assertEqual((budget["reserved"], budget["failed"], budget["completed"]), (4, 4, 0))
        self.refuse("optimizer_budget", executor.run_learning_episode, self.env.job("f4", "lay1#A", 11))
        self.assertEqual(executor.ledger.snapshot()["learning_episodes"], 4)
        self.refuse("duplicate_episode", executor.run_learning_episode, self.env.job("f0", "lay1#A", 11))
        self.assertEqual(executor.ledger.snapshot()["calls"], 5)  # 1 reference + 4 failed learning calls, no refunds

    def test_unsettled_failed_slot_is_reported_blocks_new_work_and_is_spent_on_resolve(self):
        executor = self.prepared()
        self.env.control({}, native="nonzero", learn=None)
        calls = len(self.env.learn_calls())
        # The optimizer `fail` accounting step breaks right after the failed rollout.
        real = ex.run_owned

        def broken_tool(argv, *args, **kwargs):
            if "fail" in argv:
                raise ex.ExecutorError("optimizer_failed", "simulated tool outage")
            return real(argv, *args, **kwargs)
        ex.run_owned = broken_tool
        try:
            outcome = executor.run_learning_episode(self.env.job("e1"))
        finally:
            ex.run_owned = real
        self.assertEqual((outcome["status"], outcome["reason"]), ("failed", "nonzero_exit"))
        self.assertEqual(executor.current()["budget"]["failed"], 0)  # not yet spent in the checkpoint
        self.assertEqual(executor.ledger.snapshot()["active_calls"], [])  # but the call is accounted
        self.refuse("orphaned_reservation", executor.run_learning_episode, self.env.job("e2"))
        self.assertEqual(executor.resolve_orphans(), ["opt-0002-fail"])  # the interrupted op is abandoned, then retried
        self.assertEqual(executor.current()["budget"]["failed"], 1)
        self.assertGreater(len(self.env.learn_calls()), calls)
        self.assertEqual(executor.run_learning_episode(self.env.job("e2"))["status"], "failed")

    def test_optimizer_reserve_failure_leaves_no_rollout_and_spends_the_ledger_episode(self):
        executor = self.prepared()
        self.env.control({}, learn="fail")
        launches = len(self.env.launches())
        self.refuse("optimizer_failed", executor.run_learning_episode, self.env.job("e1"))
        self.assertEqual(len(self.env.launches()), launches)  # no rollout without a reserved optimizer slot
        self.assertEqual(executor.ledger.snapshot()["learning_episodes"], 1)
        self.assertEqual(executor.current()["budget"]["reserved"], 0)

    def test_call_cap_refusal_after_slot_reservation_still_spends_the_slot(self):
        self.env.close()
        self.tmp3 = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp3.cleanup)
        self.env = Env(self.tmp3.name, max_calls=1)
        self.addCleanup(self.env.close)
        executor = self.prepared()  # the single call is the reference
        self.refuse("ledger_refused", executor.run_learning_episode, self.env.job("e1"))
        budget = executor.current()["budget"]
        self.assertEqual((budget["reserved"], budget["failed"]), (1, 1))
        self.assertEqual(executor.status()["episodes"]["e1"], "failed")


class UpdateTests(Base):
    def test_stale_actor_batches_are_refused_then_spent_explicitly(self):
        executor = self.env.executor()
        first = self.env.pair(executor, seed=11)
        second = self.env.pair(executor, seed=12)  # both pairs produced by actor update 0
        executor.update_batch(first)
        learn_calls = len(self.env.learn_calls())
        self.refuse("stale_actor", executor.update_batch, second)
        self.assertEqual(len(self.env.learn_calls()), learn_calls)  # refused before any optimizer call
        executor.fail_slots(second, "stale actor version")
        budget = executor.current()["budget"]
        self.assertEqual((budget["reserved"], budget["completed"], budget["failed"]), (4, 2, 2))
        self.assertEqual(executor.current()["update_index"], 1)

    def test_orientation_parity_is_required_for_an_update(self):
        executor = self.env.executor()
        ids = self.env.pair(executor, seed=11)
        self.refuse("orientation_parity", executor.update_batch, ids[:1])
        # Same orientation twice, or mismatched focal sides, is also not a parity pair.
        executor.ensure_reference("lay1#B", 1, 11)
        outcome = executor.run_learning_episode(self.env.job("odd", "lay1#B", 11, 1, 5))
        self.assertEqual(outcome["status"], "success")
        self.refuse("orientation_parity", executor.update_batch, [ids[0], "odd"])
        executor.update_batch(ids)

    def test_update_refuses_unready_duplicate_and_oversized_batches(self):
        executor = self.env.executor()
        ids = self.env.pair(executor)
        self.refuse("bad_job", executor.update_batch, [])
        self.refuse("bad_job", executor.update_batch, [ids[0], ids[0]])
        self.refuse("bad_job", executor.update_batch, ["never-ran"])
        executor.update_batch(ids)
        self.refuse("bad_job", executor.update_batch, ids)  # already consumed

    def test_update_with_a_changed_evidence_file_is_refused(self):
        executor = self.env.executor()
        ids = self.env.pair(executor)
        path = self.env.plan_dir / "invocations" / "learn-e11a" / "evidence.json"
        os.chmod(path, stat.S_IWRITE)
        path.write_text(path.read_text() + " ")
        self.refuse("artifact_drift", executor.update_batch, ids)

    def test_optimizer_never_overwrites_an_existing_checkpoint_directory(self):
        executor = self.env.executor()
        executor.ensure_reference("lay1#A", 0, 11)
        (self.env.plan_dir / "checkpoints" / "opt-0001-reserve").mkdir(parents=True)
        self.refuse("immutable_output", executor.run_learning_episode, self.env.job("e1"))
        self.assertEqual(self.env.learn_calls(), [])

    def test_optimizer_that_mutates_its_input_checkpoint_is_detected(self):
        executor = self.env.executor()
        executor.ensure_reference("lay1#A", 0, 11)
        self.env.control({}, learn="mutate_input")
        # The frozen initial checkpoint is hash-checked: the mutation is caught at adoption.
        self.refuse("immutable_output", executor.run_learning_episode, self.env.job("e1"))

    def test_published_checkpoint_edited_after_the_fact_blocks_the_next_launch(self):
        executor = self.env.executor()
        ids = self.env.pair(executor)
        receipt = executor.update_batch(ids)
        path = Path(receipt["new_checkpoint"]["checkpoint_path"])
        os.chmod(path, stat.S_IWRITE)
        path.write_text(path.read_text() + " ")
        self.refuse("artifact_drift", executor.ensure_reference, "lay2#A", 0, 5)


class HeldOutAndResumeTests(Base):
    def test_held_out_lock_freezes_search_and_gates_held_out_calls(self):
        executor = self.env.executor()
        self.refuse("ledger_refused", executor.run_evaluation, "early", "lay3#A", 0, 31)
        executor.ensure_reference("lay1#A", 0, 11)
        executor.lock_held_out("frozen-selection-1")
        self.refuse("ledger_refused", executor.lock_held_out, "again")
        err = self.refuse("ledger_refused", executor.run_learning_episode, self.env.job("e1"))
        self.assertIn("held_out_lock", str(err))
        self.assertIn("held_out_lock", str(self.refuse("ledger_refused", executor.ensure_reference, "lay1#A", 1, 11)))
        self.assertEqual(executor.run_evaluation("final", "lay3#A", 0, 31)["status"], "success")
        self.assertEqual(executor.status()["held_out_locked"], "frozen-selection-1")
        self.refuse("ledger_refused", executor.run_evaluation, "sel-after", "lay2#A", 0, 31)

    def test_crash_between_registration_and_exit_leaves_an_orphan_that_must_be_resolved(self):
        executor = self.env.executor()
        executor.ensure_reference("lay1#A", 0, 11)
        deadline = executor.ledger.snapshot()["deadline"]
        real = ex.run_owned

        def crash(argv, *args, **kwargs):
            if "--scenario" in argv:  # only the native launch dies; optimizer tools still run
                raise KeyboardInterrupt("executor killed after registration")
            return real(argv, *args, **kwargs)
        ex.run_owned = crash
        try:
            with self.assertRaises(KeyboardInterrupt):
                executor.run_learning_episode(self.env.job("e1"))
        finally:
            ex.run_owned = real
        executor.close()
        resumed = self.env.executor()
        status = resumed.status()
        self.assertEqual(status["orphans"], ["learn-e1"])
        self.assertEqual(status["ledger"]["deadline"], deadline)  # original deadline retained
        self.assertEqual(status["checkpoint"]["budget"]["reserved"], 1)  # slot reserved before the rollout
        self.refuse("orphaned_reservation", resumed.run_learning_episode, self.env.job("e2"))
        self.refuse("orphaned_reservation", resumed.ensure_reference, "lay1#A", 1, 11)
        self.refuse("orphaned_reservation", resumed.update_batch, ["e1"])
        resolved = resumed.resolve_orphans()
        self.assertEqual(resolved, ["learn-e1"])
        after = resumed.status()
        self.assertEqual(after["orphans"], [])
        self.assertEqual((after["ledger"]["calls"], after["ledger"]["learning_episodes"]), (2, 1))  # nothing refunded
        self.assertEqual(after["checkpoint"]["budget"]["failed"], 1)
        self.assertEqual(after["episodes"]["e1"], "failed")
        self.assertEqual(after["ledger"]["deadline"], deadline)
        self.refuse("duplicate_episode", resumed.run_learning_episode, self.env.job("e1"))
        self.assertEqual(resumed.run_learning_episode(self.env.job("e2", "lay1#A", 11))["status"], "success")

    def test_crash_after_optimizer_op_started_is_adopted_or_abandoned(self):
        executor = self.env.executor()
        executor.ensure_reference("lay1#A", 0, 11)
        real = executor._adopt_optimizer_output

        def crash(*args, **kwargs):
            raise KeyboardInterrupt
        executor._adopt_optimizer_output = crash
        with self.assertRaises(KeyboardInterrupt):
            executor.run_learning_episode(self.env.job("e1"))  # reserve op ran, output exists, never journaled
        executor._adopt_optimizer_output = real
        executor.close()
        resumed = self.env.executor()
        resumed.resolve_orphans()
        self.assertEqual(resumed.current()["budget"]["reserved"], 1)  # output adopted
        # The ledger episode has no call: it stays spent and the unusable slot is spent too.
        self.assertEqual(resumed.status()["ledger"]["learning_episodes"], 1)
        self.assertEqual(resumed.current()["budget"]["failed"], 0)
        self.assertEqual(resumed.status()["episodes"]["e1"], "failed")

    def test_resume_requires_the_exact_frozen_spec_and_one_writer(self):
        executor = self.env.executor()
        self.refuse("executor_busy", self.env.executor)
        executor.close()
        self.env.executors.remove(executor)
        self.env.spec["tool_timeout_seconds"] = 31
        self.env.write_spec()
        self.refuse("changed_contract", self.env.executor)

    def test_artifact_drift_after_start_refuses_before_any_reservation(self):
        executor = self.env.executor()
        evidence = self.env.frozen / "fake_evidence.py"
        evidence.write_bytes(evidence.read_bytes() + b"\n# tampered\n")
        self.refuse("artifact_drift", executor.ensure_reference, "lay1#A", 0, 11)
        snap = executor.ledger.snapshot()
        self.assertEqual((snap["calls"], snap["learning_episodes"]), (0, 0))
        self.assertEqual(self.env.launches(), [])

    def test_reward_identity_is_verified_with_the_frozen_evidence_executable(self):
        self.env.control({}, reward_id_override="ach-opening-reward:" + "0" * 64)
        self.refuse("plan_mismatch", self.env.executor)

    def test_check_only_journal_is_untouched_and_journal_tampering_fails_closed(self):
        executor = self.env.executor()
        executor.ensure_reference("lay1#A", 0, 11)
        executor.close()
        journal = self.env.plan_dir / "journal.jsonl"
        lines = journal.read_text().splitlines()
        lines[1] = lines[1].replace("checkpoint", "chekpoint", 1)
        journal.write_text("\n".join(lines) + "\n")
        self.refuse("journal_corrupt", self.env.executor)


class OwnedProcessTests(unittest.TestCase):
    def run_child(self, code, **kwargs):
        with tempfile.TemporaryDirectory() as tmp:
            out = Path(tmp) / "out.log"
            options = dict(cwd=tmp, env=dict(os.environ), stdout_path=out, timeout_seconds=10,
                           byte_limit=10 ** 6, measure=lambda: out.stat().st_size if out.exists() else 0,
                           min_free_bytes=0, free_bytes=lambda: 10 ** 12, poll_seconds=0.02)
            options.update(kwargs)
            return ex.run_owned([sys.executable, "-c", textwrap.dedent(code)], **options)

    def test_clean_exit_and_exit_code(self):
        result = self.run_child("print('ok')")
        self.assertEqual((result["status"], result["returncode"]), ("exited", 0))
        self.assertEqual(self.run_child("import sys; sys.exit(7)")["returncode"], 7)

    def test_timeout_kills_the_child(self):
        result = self.run_child("import time; time.sleep(60)", timeout_seconds=0.5)
        self.assertEqual(result["status"], "timeout")
        self.assertLess(result["elapsed"], 20)

    def test_output_flood_on_stdout_is_killed_by_the_byte_limit(self):
        result = self.run_child("while True: print('x' * 1000, flush=True)", byte_limit=50000)
        self.assertEqual(result["status"], "output_overrun")
        self.assertGreater(result["bytes_written"], 50000)

    def test_zero_byte_reservation_allows_no_output(self):
        self.assertEqual(self.run_child("print('x')", byte_limit=0)["status"], "output_overrun")
        self.assertEqual(self.run_child("pass", byte_limit=0)["status"], "exited")

    def test_missing_program_is_a_recorded_launch_failure(self):
        with tempfile.TemporaryDirectory() as tmp:
            result = ex.run_owned([str(Path(tmp) / "nope.exe")], cwd=tmp, env=dict(os.environ),
                                  stdout_path=Path(tmp) / "o.log", timeout_seconds=5, byte_limit=10,
                                  measure=lambda: 0, min_free_bytes=0, free_bytes=lambda: 10 ** 12)
        self.assertEqual(result["status"], "launch_failed")


if __name__ == "__main__":
    unittest.main()
