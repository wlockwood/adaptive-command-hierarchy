"""Focused tests for learner-only formation and Raid mask experiment preparation.

Only small synthetic fixtures in temporary directories are used; no native or cargo code runs.
Run from the repository root with: python -I -m unittest discover -s tools -p "test_prepare_motion_experiment.py"
"""
import copy
import hashlib
import importlib.util
import json
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

TOOL = Path(__file__).with_name("prepare-motion-experiment.py")
spec = importlib.util.spec_from_file_location("preparer", TOOL)
preparer = importlib.util.module_from_spec(spec)
spec.loader.exec_module(preparer)


def write_json(path, value, newline="\n"):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes((json.dumps(value, indent=2) + "\n").replace("\n", newline).encode("utf-8"))


def read_json(path):
    return json.loads(Path(path).read_text(encoding="utf-8"))


def make_scenario(name, learner=None, opponent=None):
    return {
        "name": name,
        "catalog_path": "../../resources/catalog.json",
        "map_path": "../../resources/map.json",
        "goal": {"kind": "raid", "target": [100, 200]},
        "bots": [
            {"name": "blue", "combat_execution": "coordinated", **(learner or {})},
            {"name": "red", "combat_execution": "synchronized", "travel_formation": "line",
             "travel_prediction": "turn_aware", **(opponent or {})},
        ],
    }


class Fixture:
    """A tiny PPO config with two train and one development scenario plus shared resources."""

    def __init__(self, root, side=0, scenarios=None):
        self.root = Path(root)
        self.base = self.root / "src" / "config" / "ppo.json"
        self.policy = self.root / "src" / "policy.json"
        self.scenarios = scenarios or {
            "train/a.json": make_scenario("a"),
            "train/b.json": make_scenario("b", learner={"travel_formation": "line"}),
            "development/c.json": make_scenario("c"),
        }
        for relative, scenario in self.scenarios.items():
            write_json(self.base.parent / relative, scenario)
        write_json(self.base.parent.parent / "resources/catalog.json", {"units": ["pawn", "flash"]})
        # CRLF so byte-for-byte copying (not re-encoding) is observable.
        write_json(self.base.parent.parent / "resources/map.json", {"size": [64, 32]}, newline="\r\n")
        write_json(self.policy, {"schema": "policy-test", "weights": [0.25]})
        write_json(self.base, {
            "side": side, "iterations": 3, "seed": 5,
            "train": [k for k in self.scenarios if k.startswith("train/")],
            "development": [k for k in self.scenarios if k.startswith("development/")],
        })

    def prepare(self, out, mode="nominal", travel_formation=None):
        return preparer.prepare(self.base, self.policy, Path(out), mode, travel_formation)

    def source(self, relative):
        return copy.deepcopy(self.scenarios[relative])


class TravelFormationOptionTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)

    def output_scenarios(self, out):
        return {relative: read_json(out / relative) for relative in
                ["train/00-a.json", "train/01-b.json", "development/00-c.json"]}

    def test_line_changes_only_the_learner_bot(self):
        fixture = Fixture(self.root)
        out = self.root / "out"
        receipt = fixture.prepare(out, travel_formation="line")
        produced = self.output_scenarios(out)
        for relative, source_key in [("train/00-a.json", "train/a.json"), ("train/01-b.json", "train/b.json"),
                                      ("development/00-c.json", "development/c.json")]:
            source = fixture.source(source_key)
            result = produced[relative]
            self.assertEqual(result["bots"][0]["travel_formation"], "line")
            # The opponent (including its own travel_formation and prediction) is byte-for-byte equal as data.
            self.assertEqual(result["bots"][1], source["bots"][1])
            # Everything except the learner formation and relocated resources is unchanged.
            expected = copy.deepcopy(source)
            expected["bots"][0]["travel_formation"] = "line"
            for key in ["catalog_path", "map_path"]:
                self.assertTrue(result[key].startswith("../inputs/"))
                expected[key] = result[key]
            self.assertEqual(result, expected)
        self.assertEqual(receipt["travel_formation_override"], "line")
        self.assertEqual({r["travel_formation"] for r in receipt["scenarios"]}, {"line"})

    def test_line_targets_the_configured_learner_side_only(self):
        fixture = Fixture(self.root, side=1)
        out = self.root / "out"
        fixture.prepare(out, mode="turn-aware", travel_formation="assigned")
        for relative, result in self.output_scenarios(out).items():
            self.assertNotIn("travel_formation", result["bots"][1], relative)
            # Side 0 (the opponent here) is left exactly as authored, motion modes included.
            self.assertEqual(result["bots"][0], fixture.source(
                {"train/00-a.json": "train/a.json", "train/01-b.json": "train/b.json",
                 "development/00-c.json": "development/c.json"}[relative])["bots"][0])
            self.assertEqual(result["bots"][1]["travel_prediction"], "turn_aware")
            self.assertEqual(result["bots"][1]["station_ordering"], "stable")

    def test_omitted_preserves_each_scenario_and_assigned_resets(self):
        fixture = Fixture(self.root)
        omitted = fixture.prepare(self.root / "omitted")
        produced = self.output_scenarios(self.root / "omitted")
        self.assertNotIn("travel_formation", produced["train/00-a.json"]["bots"][0])
        self.assertEqual(produced["train/01-b.json"]["bots"][0]["travel_formation"], "line")
        self.assertNotIn("travel_formation", produced["development/00-c.json"]["bots"][0])
        self.assertIsNone(omitted["travel_formation_override"])
        self.assertEqual([r["travel_formation"] for r in omitted["scenarios"]],
                         ["assigned", "line", "assigned"])

        assigned = fixture.prepare(self.root / "assigned", travel_formation="assigned")
        reset = self.output_scenarios(self.root / "assigned")
        for relative, result in reset.items():
            self.assertNotIn("travel_formation", result["bots"][0], relative)
            self.assertEqual(result["bots"][1]["travel_formation"], "line")  # opponent keeps its own line
        self.assertEqual(assigned["travel_formation_override"], "assigned")
        self.assertEqual({r["travel_formation"] for r in assigned["scenarios"]}, {"assigned"})
        # The reset differs from the omitted result only in scenario b; the other two are byte-identical.
        for relative in ["train/00-a.json", "development/00-c.json"]:
            self.assertEqual((self.root / "omitted" / relative).read_bytes(),
                             (self.root / "assigned" / relative).read_bytes())
        self.assertNotEqual((self.root / "omitted/train/01-b.json").read_bytes(),
                            (self.root / "assigned/train/01-b.json").read_bytes())

    def test_effective_flags_do_not_report_travel_formation(self):
        receipt = Fixture(self.root).prepare(self.root / "out", mode="combined", travel_formation="line")
        self.assertNotIn("travel_formation", receipt["effective_flags"])
        self.assertNotIn("travel_formation", receipt["chosen_flags"])
        self.assertEqual(receipt["effective_flags"], {"travel_prediction": "turn_aware", "station_ordering": "approach"})

    def test_historical_with_line_is_rejected_before_any_output(self):
        scenarios = {
            "train/a.json": make_scenario("a"),
            "train/b.json": make_scenario("b", learner={"combat_execution": "historical"}),
            "development/c.json": make_scenario("c"),
        }
        fixture = Fixture(self.root, scenarios=scenarios)
        out = self.root / "out"
        with self.assertRaisesRegex(ValueError, "coordinated/synchronized"):
            fixture.prepare(out, travel_formation="line")
        self.assertFalse(out.exists(), "a rejected run must not create even the output directory")
        # The source scenario that already says Line is rejected too when the flag is omitted.
        scenarios["train/b.json"]["bots"][0]["travel_formation"] = "line"
        fixture = Fixture(self.root / "second", scenarios=scenarios)
        with self.assertRaisesRegex(ValueError, "coordinated/synchronized"):
            fixture.prepare(self.root / "out2")
        self.assertFalse((self.root / "out2").exists())
        # An explicit reset to Assigned makes the same inputs valid for nominal mode.
        fixture.prepare(self.root / "out3", travel_formation="assigned")
        self.assertTrue((self.root / "out3/receipt.json").is_file())
        # Motion modes still require non-Historical execution even with Assigned.
        with self.assertRaises(ValueError):
            fixture.prepare(self.root / "out4", mode="turn-aware", travel_formation="assigned")
        self.assertFalse((self.root / "out4").exists())

    def test_historical_opponent_does_not_block_a_learner_line(self):
        scenarios = {key: make_scenario(key, opponent={"combat_execution": "historical"})
                     for key in ["train/a.json", "development/c.json"]}
        fixture = Fixture(self.root, scenarios=scenarios)
        fixture.prepare(self.root / "out", travel_formation="line")
        produced = read_json(self.root / "out/train/00-a.json")
        self.assertEqual(produced["bots"][1]["combat_execution"], "historical")

    def test_cli_rejection_exits_nonzero_without_creating_output(self):
        scenarios = {key: make_scenario(key, learner={"combat_execution": "historical"})
                     for key in ["train/a.json", "development/c.json"]}
        fixture = Fixture(self.root, scenarios=scenarios)
        out = self.root / "cli-out"
        command = [sys.executable, "-I", str(TOOL), "--mode", "nominal", "--travel-formation", "line",
                   "--out", str(out), "--base-config", str(fixture.base), "--initial-policy", str(fixture.policy)]
        result = subprocess.run(command, capture_output=True, text=True)
        self.assertEqual(result.returncode, 1, result.stderr)
        self.assertIn("error:", result.stderr)
        self.assertFalse(out.exists())
        # The same CLI accepts the flag when execution is coordinated.
        good = Fixture(self.root / "good")
        out = self.root / "cli-good"
        command[command.index("--base-config") + 1] = str(good.base)
        command[command.index("--initial-policy") + 1] = str(good.policy)
        command[command.index("--out") + 1] = str(out)
        result = subprocess.run(command, capture_output=True, text=True)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("no training started", result.stdout)
        self.assertEqual(read_json(out / "receipt.json")["travel_formation_override"], "line")
        # An unknown value is an argparse error.
        command[command.index("line")] = "diamond"
        command[command.index("--out") + 1] = str(self.root / "cli-bad")
        self.assertNotEqual(subprocess.run(command, capture_output=True, text=True).returncode, 0)
        self.assertFalse((self.root / "cli-bad").exists())

    def test_existing_output_is_refused_and_left_alone(self):
        fixture = Fixture(self.root)
        out = self.root / "out"
        out.mkdir()
        (out / "keep.txt").write_text("mine")
        with self.assertRaisesRegex(ValueError, "refusing to overwrite"):
            fixture.prepare(out, travel_formation="line")
        self.assertEqual([p.name for p in out.iterdir()], ["keep.txt"])

    def test_hashes_and_relative_resources_survive_relocation(self):
        fixture = Fixture(self.root)
        out = self.root / "out"
        receipt = fixture.prepare(out, travel_formation="line")
        moved = self.root / "elsewhere" / "deeper" / "moved"
        moved.parent.mkdir(parents=True)
        shutil.move(str(out), str(moved))
        self.assertFalse(out.exists())

        config = read_json(moved / "ppo.json")
        self.assertEqual(config["initial_policy"], "initial-policy.json")
        self.assertEqual(config["iterations"], 3)  # hyperparameters pass through
        self.assertEqual(config["side"], 0)
        for relative in config["train"] + config["development"]:
            self.assertFalse(Path(relative).is_absolute())
            scenario_path = moved / relative
            scenario = read_json(scenario_path)
            for key in ["catalog_path", "map_path"]:
                self.assertFalse(Path(scenario[key]).is_absolute())
                self.assertTrue((scenario_path.parent / scenario[key]).resolve().is_file(), scenario[key])

        # Every recorded output hash still matches the relocated bytes; the receipt itself is excluded.
        self.assertNotIn("receipt.json", receipt["output_sha256"])
        for relative, digest in receipt["output_sha256"].items():
            self.assertEqual(hashlib.sha256((moved / relative).read_bytes()).hexdigest(), digest, relative)
        self.assertEqual(sorted(receipt["output_sha256"]),
                         sorted(str(p.relative_to(moved)).replace("\\", "/") for p in moved.rglob("*")
                                if p.is_file() and p.name != "receipt.json"))
        # Resources are byte-identical copies (CRLF preserved), named by content hash, and deduplicated.
        map_source = fixture.base.parent.parent / "resources/map.json"
        copies = sorted((moved / "inputs").glob("map-*.json"))
        self.assertEqual(len(copies), 1)
        self.assertEqual(copies[0].read_bytes(), map_source.read_bytes())
        self.assertEqual(copies[0].name, f"map-{hashlib.sha256(map_source.read_bytes()).hexdigest()}.json")
        self.assertEqual(len(list((moved / "inputs").glob("catalog-*.json"))), 1)
        # Source provenance records hashes of the originals, including the shared resources.
        recorded = {Path(s["path"]).name: s["sha256"] for s in receipt["sources"]}
        self.assertEqual(recorded["map.json"], hashlib.sha256(map_source.read_bytes()).hexdigest())
        self.assertEqual(recorded["policy.json"], hashlib.sha256(fixture.policy.read_bytes()).hexdigest())
        self.assertEqual(read_json(moved / "receipt.json"), receipt)

    def test_raid_mask_preserves_omitted_resets_all_and_changes_learner_only(self):
        scenarios = {key: make_scenario(key, learner={"raid_plan_mask": "no_screen"},
                     opponent={"raid_plan_mask": "no_screen"})
                     for key in ["train/a.json", "train/b.json", "development/c.json"]}
        fixture = Fixture(self.root, scenarios=scenarios)
        for option in [None, "all", "no_screen"]:
            out = self.root / str(option)
            receipt = preparer.prepare(fixture.base, fixture.policy, out, "nominal",
                                      raid_plan_mask=option)
            self.assertEqual(receipt["raid_plan_mask_override"], option)
            for relative, result in self.output_scenarios(out).items():
                self.assertEqual(result["bots"][1]["raid_plan_mask"], "no_screen")
                if option == "all":
                    self.assertNotIn("raid_plan_mask", result["bots"][0])
                else:
                    self.assertEqual(result["bots"][0]["raid_plan_mask"], "no_screen")
                self.assertEqual(result["bots"][1], make_scenario("unused",
                    opponent={"raid_plan_mask": "no_screen"})["bots"][1])
                self.assertEqual(hashlib.sha256((out / relative).read_bytes()).hexdigest(),
                                 receipt["output_sha256"][relative])
            self.assertEqual({r["raid_plan_mask"] for r in receipt["scenarios"]},
                             {"all" if option == "all" else "no_screen"})

    def test_raid_mask_cli_and_side_one_only(self):
        fixture = Fixture(self.root, side=1)
        out = self.root / "mask-cli"
        command = [sys.executable, "-I", str(TOOL), "--mode", "nominal",
                   "--raid-plan-mask", "no_screen", "--out", str(out),
                   "--base-config", str(fixture.base), "--initial-policy", str(fixture.policy)]
        result = subprocess.run(command, capture_output=True, text=True)
        self.assertEqual(result.returncode, 0, result.stderr)
        for relative, value in self.output_scenarios(out).items():
            self.assertEqual(value["bots"][1]["raid_plan_mask"], "no_screen")
            self.assertNotIn("raid_plan_mask", value["bots"][0], relative)
        command[command.index("--raid-plan-mask") + 1] = "invalid"
        command[command.index("--out") + 1] = str(self.root / "bad")
        bad = subprocess.run(command, capture_output=True, text=True)
        self.assertNotEqual(bad.returncode, 0)
        self.assertFalse((self.root / "bad").exists())

    def test_surround_transit_freeze_reset_and_historical_preflight(self):
        scenarios = {key: make_scenario(key, learner={"surround_transit": "separated"},
                     opponent={"surround_transit": "separated"})
                     for key in ["train/a.json", "train/b.json", "development/c.json"]}
        fixture = Fixture(self.root, scenarios=scenarios)
        original = {p: p.read_bytes() for p in (self.root / "src").rglob("*.json")}
        for option in [None, "off", "separated"]:
            out = self.root / str(option)
            receipt = preparer.prepare(fixture.base, fixture.policy, out, "nominal",
                                      surround_transit=option)
            self.assertEqual(receipt["surround_transit_override"], option)
            for relative, value in self.output_scenarios(out).items():
                self.assertEqual(value["bots"][1]["surround_transit"], "separated")
                if option == "off":
                    self.assertNotIn("surround_transit", value["bots"][0])
                else:
                    self.assertEqual(value["bots"][0]["surround_transit"], "separated")
                self.assertEqual(hashlib.sha256((out / relative).read_bytes()).hexdigest(),
                                 receipt["output_sha256"][relative])
            self.assertEqual({r["surround_transit"] for r in receipt["scenarios"]},
                             {"off" if option == "off" else "separated"})
        self.assertEqual({p: p.read_bytes() for p in original}, original)
        historical = Fixture(self.root / "historical", scenarios={
            key: make_scenario(key, learner={"combat_execution": "historical"})
            for key in ["train/a.json", "development/c.json"]})
        out = self.root / "rejected"
        with self.assertRaisesRegex(ValueError, "require coordinated"):
            preparer.prepare(historical.base, historical.policy, out, "nominal",
                             surround_transit="separated")
        self.assertFalse(out.exists())

    def test_surround_transit_cli_side_one_and_invalid_value(self):
        fixture = Fixture(self.root, side=1)
        out = self.root / "transit-cli"
        command = [sys.executable, "-I", str(TOOL), "--mode", "nominal",
                   "--surround-transit", "separated", "--out", str(out),
                   "--base-config", str(fixture.base), "--initial-policy", str(fixture.policy)]
        result = subprocess.run(command, capture_output=True, text=True)
        self.assertEqual(result.returncode, 0, result.stderr)
        for relative, value in self.output_scenarios(out).items():
            self.assertEqual(value["bots"][1]["surround_transit"], "separated")
            self.assertNotIn("surround_transit", value["bots"][0], relative)
        command[command.index("--surround-transit") + 1] = "invalid"
        command[command.index("--out") + 1] = str(self.root / "bad-transit")
        self.assertNotEqual(subprocess.run(command, capture_output=True).returncode, 0)
        self.assertFalse((self.root / "bad-transit").exists())

    def test_preparation_does_not_modify_sources(self):
        fixture = Fixture(self.root)
        files = [p for p in (self.root / "src").rglob("*.json")]
        before = {p: p.read_bytes() for p in files}
        fixture.prepare(self.root / "out", travel_formation="line")
        self.assertEqual({p: p.read_bytes() for p in files}, before)


if __name__ == "__main__":
    unittest.main()
