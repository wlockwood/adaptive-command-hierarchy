"""Static fixture tests; the trainer is inert bytes and is never executed."""
import importlib.util
import json
import shutil
from pathlib import Path
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[1]
def module(name, filename):
    spec = importlib.util.spec_from_file_location(name, ROOT / "tools" / filename)
    value = importlib.util.module_from_spec(spec); spec.loader.exec_module(value)
    return value
prepare = module("prepare_campaign", "prepare-safe-campaign.py")
controller = module("safe_campaign", "run-safe-campaign.py")


class PreparationTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory(); self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name).resolve()
        self.repo = self.root / "repo"
        archive = self.repo / "examples/bar-diverse-platoon-sources"
        original = ROOT / "examples/bar-diverse-platoon-sources"
        for relative in ["source-index.json", *prepare.GUARD_HASHES, *[str(p.relative_to(original)) for p in (original / "inputs").iterdir()]]:
            target = archive / relative; target.parent.mkdir(parents=True, exist_ok=True)
            target.write_bytes((original / relative).read_bytes())
        self.extended = self.repo / "examples/bar-extended-platoons"
        entries, hashes = [], {}
        for partition, count, seeds in [("train", 8, [307, 311]), ("development", 6, [313, 317])]:
            for index in range(count):
                path = f"{partition}/case{index}.json"
                scenario = {"bots":[{"mission":"raid","deadline":1800},{"mission":"defend"}], "spawns":[{"health_fraction":1.0}], "sensors":[{"sight":0}], "map_path":"../inputs/map.json", "catalog_path":"../inputs/catalog.json", "seed":seeds[0], "name":path}
                target = self.extended / path; target.parent.mkdir(parents=True, exist_ok=True)
                target.write_bytes(prepare.json_bytes(scenario)); hashes[path] = prepare.digest(target.read_bytes())
                entries.append({"partition":partition,"path":path,"seeds":seeds})
        for field in ("map", "catalog"):
            source = next((archive / "inputs").glob(f"{field}-*.json"))
            target = self.extended / "inputs" / f"{field}.json"; target.parent.mkdir(exist_ok=True)
            target.write_bytes(source.read_bytes())
        entries.append({"partition":"evaluation","path":"evaluation/FORBIDDEN.json","seeds":[401,409]})
        manifest = {"scenarios":entries,"output_sha256":hashes, **{f"{field}_sha256": prepare.digest((self.extended / "inputs" / f"{field}.json").read_bytes()) for field in ("map","catalog")}}
        (self.extended / "split-manifest.json").write_bytes(prepare.json_bytes(manifest))
        self.trainer = self.root / "trainer.exe"; self.trainer.write_bytes(b"inert trainer")
        shutil.copytree(ROOT / "examples/bar-retention-guards", self.repo / "examples/bar-retention-guards")
        self.model = self.root / "model.json"
        self.model.write_bytes(prepare.json_bytes({"schema_version":1,"feature_schema":"ach-platoon-features-v2","input_names":prepare.INPUT_NAMES,"action_names":prepare.ACTION_NAMES,"hidden":8,"parameters":[0.0] * (8 * 65 + 4 * 9)}))

    def generate(self, name="prepared", **options):
        return prepare.prepare(self.trainer, self.model, self.root / name, repo_root=self.repo, **options)

    def test_frozen_copies_exact_40_cases_allowed_changes_and_controller_contract(self):
        plan_path = self.generate()
        plan = json.loads(plan_path.read_bytes())
        receipt = json.loads((plan_path.parent / "preparation.json").read_bytes())
        self.assertEqual(receipt["optimization_cells"], 40)
        self.assertEqual(len(receipt["scenarios"]), 20)
        self.assertEqual(Path(plan["trainer"]).read_bytes(), self.trainer.read_bytes())
        configs = [json.loads(Path(row["config"]).read_bytes()) for row in plan["configs"]]
        self.assertEqual([row["seed"] for row in configs], [127, 131])
        for config in configs:
            self.assertEqual(len(config["train"]), 11); self.assertEqual(len(config["development"]), 9)
            self.assertEqual(config["seeds"], [307,311]); self.assertEqual(config["development_seeds"], [313,317])
            self.assertEqual(list(config["scenario_seed_overrides"].values()).count([7,19]), 3)
            self.assertEqual(list(config["scenario_seed_overrides"].values()).count([31,43]), 3)
            self.assertEqual(Path(config["initial_policy"]).read_bytes(), self.model.read_bytes())
            self.assertNotIn("aggregate_loss_cap", config)
            self.assertNotIn("allow_infeasible_reference", config)
        for row in receipt["scenarios"]:
            original = json.loads(Path(row["source"]).read_bytes())
            copied = json.loads(Path(row["copy"]).read_bytes())
            for field in ("map_path", "catalog_path"):
                resource = Path(original[field]); resource = resource if resource.is_absolute() else Path(row["source"]).parent / resource
                self.assertEqual(Path(copied[field]).read_bytes(), resource.read_bytes())
                copied[field] = original[field]
            self.assertEqual(copied, original)
        self.assertEqual(len(receipt["resources"]), 2)
        controller.validate_plan(plan)
        self.assertFalse(any("evaluation" in str(p.relative_to(plan_path.parent)) for p in plan_path.parent.rglob("*")))

    def test_target_sight_is_the_only_optional_scenario_change(self):
        plan = self.generate(target_sight=True, allow_infeasible_reference=True)
        receipt = json.loads((plan.parent / "preparation.json").read_bytes())
        for row in receipt["scenarios"]:
            original = json.loads(Path(row["source"]).read_bytes())
            copied = json.loads(Path(row["copy"]).read_bytes())
            self.assertTrue(copied["bots"][0].pop("maintain_target_sight"))
            copied["map_path"], copied["catalog_path"] = original["map_path"], original["catalog_path"]
            self.assertEqual(copied, original)
            self.assertIn("bots[0].maintain_target_sight", row["declared_changes"])
        config = json.loads(Path(json.loads(plan.read_bytes())["configs"][0]["config"]).read_bytes())
        self.assertTrue(config["allow_infeasible_reference"])

    def test_all_retention_binds_68_exact_cells_and_guarded_recipe(self):
        path = self.generate(all_retention=True, reference_guard=True, allow_infeasible_reference=True)
        plan = json.loads(path.read_bytes())
        receipt = json.loads((path.parent / "preparation.json").read_bytes())
        self.assertEqual(receipt["optimization_cells"], 68)
        self.assertEqual(len(receipt["scenarios"]), 34)
        guards = [row for row in receipt["scenarios"] if "/scenarios/guards/" in row["copy"].replace("\\", "/")]
        index = json.loads((self.repo / "examples/bar-retention-guards/source-index.json").read_bytes())
        self.assertEqual(len(guards), 20)
        self.assertEqual({(row["source_sha256"], tuple(row["seeds"])) for row in guards},
                         {(row["portable_sha256"], tuple(row["seeds"])) for row in index["scenarios"]})
        for item in plan["configs"]:
            config = json.loads(Path(item["config"]).read_bytes())
            self.assertEqual((len(config["train"]), len(config["development"])), (15, 19))
            self.assertEqual(len(config["scenario_seed_overrides"]), 20)
            self.assertTrue(config["safe_search"]["bootstrap_preserve_reference"])
            self.assertEqual(config["safe_search"]["pair_scale_multipliers"], [1, .1, .01, .001])
        controller.validate_plan(plan)
        self.assertFalse(any("evaluation" in str(p.relative_to(path.parent)) for p in path.parent.rglob("*")))

    def test_all_retention_rejects_changed_index_or_scenario_before_writes(self):
        root = self.repo / "examples/bar-retention-guards"
        index = root / "source-index.json"
        original = index.read_bytes()
        index.write_bytes(original + b" ")
        with self.assertRaises(ValueError): self.generate("bad-index", all_retention=True)
        self.assertFalse((self.root / "bad-index").exists())
        index.write_bytes(original)
        source = root / json.loads(original)["scenarios"][0]["scenario"]
        source.write_bytes(source.read_bytes() + b" ")
        with self.assertRaises(ValueError): self.generate("bad-case", all_retention=True)
        self.assertFalse((self.root / "bad-case").exists())

    def test_invalid_options_model_hashes_and_existing_output_are_refused_before_writes(self):
        for options in [{"population":3},{"workers":0},{"hours":float("inf")},{"max_generations":0},{"minimum_free_gib":-1},{"patience_generations":0}]:
            with self.subTest(options=options):
                with self.assertRaises(ValueError): self.generate("invalid", **options)
                self.assertFalse((self.root / "invalid").exists())
        valid = self.model.read_bytes()
        for change in [{"feature_schema":"ach-platoon-features-v1"},{"schema_version":True},{"hidden":33},{"parameters":[0]},{"action_names":["wrong"]}]:
            model = json.loads(valid); model.update(change); self.model.write_bytes(prepare.json_bytes(model))
            with self.assertRaises(ValueError): self.generate("invalid")
            self.assertFalse((self.root / "invalid").exists())
        self.model.write_bytes(valid)
        model = json.loads(valid); model["parameters"][0] = 10**400
        with self.assertRaises(ValueError): prepare.validate_model(prepare.json_bytes(model))
        model["parameters"][0] = float("nan")
        with self.assertRaises(ValueError): prepare.validate_model(json.dumps(model).encode())
        self.generate()
        with self.assertRaises(FileExistsError): self.generate()
        scenario = self.extended / "train/case0.json"; scenario.write_bytes(scenario.read_bytes() + b" ")
        with self.assertRaises(ValueError): self.generate("changed")
        self.assertFalse((self.root / "changed").exists())


if __name__ == "__main__": unittest.main()
