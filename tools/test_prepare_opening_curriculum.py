"""ACH-1199: offline curriculum preparation. Pure: the real layout generator on the repository's real source inputs,
temp files for the (fake, hash-pinned) executable pins. No Cargo, World, native process, preview or optimizer."""
import copy
import json
import os
from pathlib import Path
import tempfile
import unittest
from unittest import mock

import opening_layouts as layouts
import prepare_opening_curriculum as curriculum


def write(path, value):
    Path(path).write_text(json.dumps(value, indent=2), encoding="utf-8")


class Base(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.tmp = tempfile.TemporaryDirectory()
        cls.root = Path(cls.tmp.name)
        cls.opening = cls.root / "frozen" / "ach-opening.exe"
        cls.paths = cls.root / "frozen" / "ach-opening-paths.exe"
        cls.source = cls.root / "source" / "runner.rs"
        for path, data in ((cls.opening, b"opening"), (cls.paths, b"paths"), (cls.source, b"source")):
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(data)

    @classmethod
    def tearDownClass(cls):
        cls.tmp.cleanup()

    def setUp(self):
        self.work = Path(tempfile.mkdtemp(dir=self.root))
        self.spec = {
            "format": curriculum.SPEC_FORMAT, "schema_version": 1, "label": "ach-1199-test", "seed": 20261102,
            "counts": {"train": 6, "selection": 2, "held_out": 2, "seeds_per_layout": 2},
            "required_wind_regimes": ["high-wind", "no-wind", "variable-wind"],
            "native": {"opening_executable": self.pin(self.opening), "paths_executable": self.pin(self.paths),
                       "caps": {"max_wall_seconds": 3600, "per_call_timeout_seconds": 120, "max_output_bytes": 1 << 30,
                                "min_free_bytes": 10 << 30},
                       "source_hashes": [self.pin(self.source)]}}
        self.spec_path = self.work / "spec.json"
        write(self.spec_path, self.spec)

    @staticmethod
    def pin(path):
        return {"path": str(path), "sha256": curriculum.sha256_file(path)}

    @staticmethod
    def real_contract_path():
        """The wind contract exactly as the real scenarios name it (adaptive_energy.wind_contract_path)."""
        cfg = layouts._normalize_source(None)
        ref = layouts.ROOT / cfg["reference_scenario"]
        scenario = json.loads(ref.read_text(encoding="utf-8-sig"))
        return (ref.parent / scenario["adaptive_energy"]["wind_contract_path"]).resolve().relative_to(layouts.ROOT.resolve()).as_posix()

    def write_source_config(self, name="source.json"):
        """A valid source config with absolute paths (a config file is resolved against its own directory)."""
        cfg = layouts.default_source_config()
        root = layouts.ROOT
        for regime in cfg["wind_regimes"]:
            regime["scenario"] = str(root / regime["scenario"])
        cfg["reference_scenario"] = str(root / cfg["reference_scenario"])
        cfg["arm_sources"] = {k: str(root / v) for k, v in cfg["arm_sources"].items()}
        cfg["movement_profiles"] = str(root / cfg["movement_profiles"])
        path = self.work / name
        write(path, cfg)
        return path

    def edit(self, change):
        spec = copy.deepcopy(self.spec)
        change(spec)
        write(self.spec_path, spec)

    def refused(self, needle, verb="prepare"):
        out = self.work / "refused"
        if verb == "prepare":
            with self.assertRaises(curriculum.CurriculumRefused) as caught:
                curriculum.prepare(self.spec_path, out)
            self.assertIn(needle, " ".join(caught.exception.problems))
            self.assertFalse(out.exists())
            self.assertFalse((self.work / "refused.partial").exists())
        else:
            report = curriculum.check(self.spec_path)
            self.assertFalse(report["ready"])
            self.assertIn(needle, " ".join(report["missing"]))


class Plan(Base):
    def test_ten_whole_layouts_twenty_orientations_isolated_families_and_wind_coverage(self):
        report = curriculum.check(self.spec_path)
        self.assertTrue(report["ready"], report)
        self.assertEqual((report["whole_layouts"], report["orientations"]), (10, 20))
        families = report["families_by_split"]
        used = [set(v) for v in families.values()]
        self.assertFalse(used[0] & used[1] or used[0] & used[2] or used[1] & used[2], "a family crosses splits")
        self.assertTrue(all(families.values()))

    def test_the_requests_cover_all_twenty_orientations_with_static_and_world_and_heldout_is_validity_only(self):
        manifest = curriculum.prepare(self.spec_path, self.work / "out")
        requests = json.loads((self.work / "out" / "qualification-requests.json").read_text())
        layout_manifest = json.loads((self.work / "out" / "layouts" / "manifest.json").read_text())
        all_orientations = {o["id"] for o in layout_manifest["layouts"]}
        self.assertEqual(len(all_orientations), 20)
        self.assertEqual(len(layout_manifest["whole_layouts"]), 10)
        for kind in ("static_path", "world_run"):
            rows = [r for r in requests["requests"] if r["kind"] == kind]
            self.assertEqual(len(rows), 20, kind)
            self.assertEqual({r["orientation_id"] for r in rows}, all_orientations, kind)
        for whole in layout_manifest["whole_layouts"]:  # both mates of every one of the ten layouts
            self.assertEqual(len(whole["orientations"]), 2)
            for oid in whole["orientations"]:
                self.assertEqual(sorted(r["kind"] for r in requests["requests"] if r["orientation_id"] == oid),
                                 ["static_path", "world_run"])
        self.assertEqual((requests["caps"]["static_path_checks"], requests["caps"]["world_runs"], requests["caps"]["captures"]),
                         (20, 20, 0))
        held = [r for r in requests["requests"] if r["split"] == "held_out"]
        self.assertEqual(len(held), 8)  # 2 whole layouts x 2 mates x (static + World)
        self.assertTrue(all(r["fitness_access"] == "forbidden" and r["purpose"] == "layout_qualification_validity" for r in held))
        self.assertFalse(any("fitness_access" in r for r in requests["requests"] if r["split"] != "held_out"))
        self.assertIn("validity only", requests["held_out_policy"])
        self.assertIn("never used for selection, fitness or optimization", requests["held_out_policy"])
        self.assertEqual(manifest["caps"], requests["caps"])
        for request in requests["requests"]:
            self.assertTrue((self.work / "out" / "layouts" / request["config"]).is_file(), request["config"])
        self.assertIn("never writes", requests["qualification_receipt"])

    def test_the_requested_orientations_are_exactly_what_the_executor_preflight_demands(self):
        import opening_pilot_executor as executor
        curriculum.prepare(self.spec_path, self.work / "out")
        requests = json.loads((self.work / "out" / "qualification-requests.json").read_text())
        layout_manifest = json.loads((self.work / "out" / "layouts" / "manifest.json").read_text())
        # Preflight iterates the learning, selection AND held-out plan splits and refuses any orientation absent from
        # the qualification receipt; every manifest split must therefore be one of those, and all must be requested.
        self.assertEqual({o["split"] for o in layout_manifest["layouts"]}, set(executor.SPLIT_MAP.values()))
        demanded = {o["id"] for o in layout_manifest["layouts"] if o["split"] in executor.SPLIT_MAP.values()}
        self.assertEqual({r["orientation_id"] for r in requests["requests"]}, demanded)
        text = json.dumps(requests["requests"])
        for check in executor.QUALIFICATION_CHECKS:
            self.assertIn(check, text, f"no request names the required {check} check")

    def test_no_qualification_receipt_or_check_status_is_ever_emitted(self):
        curriculum.prepare(self.spec_path, self.work / "out")
        for path in (self.work / "out").rglob("*"):
            self.assertNotIn("receipt", path.name.lower())
        requests = json.loads((self.work / "out" / "qualification-requests.json").read_text())
        text = json.dumps(requests)
        for forbidden in ('"qualified_orientations"', '"AR-04": "passed"', '"checks": {'):
            self.assertNotIn(forbidden, text)

    def test_generation_and_manifest_reproduce_byte_for_byte_and_verify(self):
        first = curriculum.prepare(self.spec_path, self.work / "a")
        second = curriculum.prepare(self.spec_path, self.work / "b")
        self.assertEqual(first, second)
        for relative in ("layouts/manifest.json", "qualification-requests.json", "curriculum-manifest.json"):
            self.assertEqual((self.work / "a" / relative).read_bytes(), (self.work / "b" / relative).read_bytes())
        self.assertEqual(layouts.verify_manifest(self.work / "a" / "layouts" / "manifest.json"), [])
        self.assertEqual(curriculum.sha256_file(self.work / "a" / "layouts" / "manifest.json"), first["layout_manifest_sha256"])

    def test_the_input_closure_is_resolved_pinned_and_recorded(self):
        summary = curriculum.prepare(self.spec_path, self.work / "out")
        closure = summary["input_closure_sha256"]
        self.assertTrue(any(path.endswith("opening-adaptive-no-wind.json") for path in closure))
        self.assertTrue(any(path.endswith("bar-ground-movement-v1.json") for path in closure))
        self.assertTrue(all(len(digest) == 64 for digest in closure.values()))
        contract = self.real_contract_path()
        self.assertIn(contract, closure, "the nested adaptive_energy.wind_contract_path must be in the closure")
        self.assertEqual(closure[contract], curriculum.sha256_file(layouts.ROOT / contract))
        self.edit(lambda s: s.update(pinned_inputs=closure))
        curriculum.prepare(self.spec_path, self.work / "pinned")  # exact pins are accepted
        drifted = dict(closure)
        first = sorted(drifted)[0]
        drifted[first] = "0" * 64
        self.edit(lambda s: s.update(pinned_inputs=drifted))
        self.refused("differs from pinned_inputs")


class Refusals(Base):
    def test_pool_capacity_fails_cleanly_and_counts_are_never_reduced(self):
        for counts, needle in ((dict(train=9, selection=2, held_out=2, seeds_per_layout=2), "max_per_split"),
                               (dict(train=8, selection=8, held_out=2, seeds_per_layout=2), "max_layouts_total"),
                               (dict(train=6, selection=2, held_out=2, seeds_per_layout=9), "seeds_per_layout")):
            self.edit(lambda s, counts=counts: s.update(counts=counts))
            self.refused(needle)
            self.refused(needle, verb="check")

    def test_a_generator_failure_is_a_clean_refusal(self):
        with mock.patch.object(layouts, "_plan", side_effect=ValueError("not enough disjoint geometries")):
            self.refused("cannot produce these counts")

    def test_missing_wind_coverage_and_split_leakage_are_refused(self):
        self.edit(lambda s: s.update(required_wind_regimes=["high-wind", "no-wind", "variable-wind", "storm"]))
        self.refused("wind regimes not covered", verb="check")
        real = layouts._plan

        def leaky(cfg, seed, counts, out):
            manifest, files = real(cfg, seed, counts, out)
            manifest = copy.deepcopy(manifest)
            train_family = next(w["family_id"] for w in manifest["whole_layouts"] if w["split"] == "train")
            next(w for w in manifest["whole_layouts"] if w["split"] == "selection")["family_id"] = train_family
            return manifest, files
        self.edit(lambda s: None)
        with mock.patch.object(layouts, "_plan", leaky):
            self.refused("split leakage", verb="check")

    def test_bad_native_pins_caps_and_unknown_fields_are_refused(self):
        target = self.root / "target" / "debug" / "ach-opening.exe"
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_bytes(b"mutable")
        for change, needle in (
                (lambda s: s["native"].update(opening_executable=self.pin(target)), "Cargo target"),
                (lambda s: s["native"]["paths_executable"].update(sha256="0" * 64), "differ from the pinned sha256"),
                (lambda s: s["native"].pop("source_hashes"), "source_hashes"),
                (lambda s: s["native"]["caps"].pop("max_output_bytes"), "native.caps"),
                (lambda s: s.update(surprise=1), "unknown spec field")):
            self.edit(change)
            self.refused(needle, verb="check")

    def test_snapshot_drift_between_planning_and_generation_leaves_nothing_behind(self):
        real = curriculum.input_closure
        calls = []

        def drifting(cfg):
            calls.append(1)
            closure = dict(real(cfg))
            if len(calls) > 1:
                closure[sorted(closure)[0]] = "f" * 64
            return closure
        with mock.patch.object(curriculum, "input_closure", drifting):
            self.refused("snapshot drift")

    def test_a_bundle_that_does_not_reproduce_is_refused_with_nothing_left(self):
        with mock.patch.object(layouts, "verify_manifest", return_value=["x does not reproduce from the recorded inputs"]):
            self.refused("does not reproduce")

    def test_existing_output_is_never_overwritten(self):
        curriculum.prepare(self.spec_path, self.work / "out")
        with self.assertRaises(FileExistsError):
            curriculum.prepare(self.spec_path, self.work / "out")


class ReviewRegressions(Base):
    """ACH-1199 root review F2/F3 and the hardening observations: each test fails on the pre-review preparer."""

    def refused_with(self, *needles):
        out = self.work / "refused"
        with self.assertRaises(curriculum.CurriculumRefused) as caught:
            curriculum.prepare(self.spec_path, out)
        text = " ".join(caught.exception.problems)
        self.assertTrue(any(n in text for n in needles), text)
        self.assertFalse(out.exists())
        self.assertFalse((self.work / "refused.partial").exists())
        return text

    def test_a_stale_pin_on_the_real_nested_wind_contract_is_refused_by_name(self):
        closure = curriculum.prepare(self.spec_path, self.work / "good")["input_closure_sha256"]
        contract = self.real_contract_path()
        stale = dict(closure)
        stale[contract] = "0" * 64
        self.edit(lambda s: s.update(pinned_inputs=stale))
        self.assertIn(contract, self.refused_with("differs from pinned_inputs"))

    def test_the_wind_contract_changing_between_planning_and_generation_is_refused_and_nothing_is_kept(self):
        contract_name = Path(self.real_contract_path()).name
        real_read, real_generate = layouts._read, layouts.generate_layouts
        state = {"generating": False}

        def read(path):
            data, digest, size = real_read(path)
            return (data, "e" * 64, size) if state["generating"] and Path(path).name == contract_name else (data, digest, size)

        def generate(*args, **kwargs):
            state["generating"] = True
            try:
                return real_generate(*args, **kwargs)
            finally:
                state["generating"] = False
        with mock.patch.object(layouts, "_read", read), mock.patch.object(layouts, "generate_layouts", generate), \
                mock.patch.object(layouts, "verify_manifest", return_value=[]):
            self.refused_with("differs from the planned snapshot")

    def test_the_generator_receives_the_in_memory_snapshot_not_a_reopenable_path(self):
        seen = []
        real_generate = layouts.generate_layouts

        def generate(source_config, *args, **kwargs):
            seen.append(type(source_config))
            return real_generate(source_config, *args, **kwargs)
        source = self.write_source_config()
        self.edit(lambda s: s.update(source_config=self.pin(source)))
        with mock.patch.object(layouts, "generate_layouts", generate):
            summary = curriculum.prepare(self.spec_path, self.work / "out")
        self.assertEqual(seen, [dict])
        self.assertEqual(summary["source_config_sha256"], curriculum.sha256_file(source))
        self.assertEqual(summary["spec_sha256"], curriculum.sha256_file(self.spec_path))
        manifest = json.loads((self.work / "out" / "layouts" / "manifest.json").read_text())
        self.assertEqual(manifest["source_config"], layouts._normalize_source(json.loads(source.read_text()), source.parent))

    def test_a_source_config_file_edited_during_generation_is_refused_not_silently_accepted(self):
        source = self.write_source_config()
        self.edit(lambda s: s.update(source_config=self.pin(source)))
        real_generate = layouts.generate_layouts

        def generate(*args, **kwargs):
            source.write_bytes(source.read_bytes() + b" ")  # a later reader of the path would see different bytes
            return real_generate(*args, **kwargs)
        with mock.patch.object(layouts, "generate_layouts", generate):
            self.refused_with("source_config file changed during preparation")

    def test_a_source_config_edited_between_validation_and_the_single_read_is_refused(self):
        source = self.write_source_config()
        self.edit(lambda s: s.update(source_config=self.pin(source)))
        real_validate = curriculum.validate_spec

        def validate(spec):
            result = real_validate(spec)
            source.write_bytes(source.read_bytes() + b" ")
            return result
        with mock.patch.object(curriculum, "validate_spec", validate):
            self.refused_with("source_config bytes changed after validation")

    def test_a_spec_edited_during_generation_cannot_be_claimed_by_the_output(self):
        real_generate = layouts.generate_layouts

        def generate(*args, **kwargs):
            edited = dict(json.loads(self.spec_path.read_text()), label="a-different-label")
            self.spec_path.write_text(json.dumps(edited), encoding="utf-8")
            return real_generate(*args, **kwargs)
        with mock.patch.object(layouts, "generate_layouts", generate):
            self.refused_with("spec file changed during preparation")

    def test_the_closure_follows_the_nested_contract_and_refuses_anything_outside_the_repository(self):
        repo = self.work / "repo"
        repo.mkdir()
        outside = self.work / "outside"
        outside.mkdir()
        for name in ("cat.json", "map.json", "wind.json", "profiles.json"):
            (repo / name).write_text(json.dumps({"name": name}), encoding="utf-8")
        scenario = {"catalog_path": "cat.json", "map_path": "map.json", "adaptive_energy": {"wind_contract_path": "wind.json"}}
        (repo / "scenario.json").write_text(json.dumps(scenario), encoding="utf-8")
        cfg = {"wind_regimes": [{"scenario": "scenario.json"}], "reference_scenario": "scenario.json",
               "arm_sources": {}, "movement_profiles": "profiles.json"}
        closure = curriculum.input_closure(cfg, root=repo)
        self.assertEqual(sorted(closure), ["cat.json", "map.json", "profiles.json", "scenario.json", "wind.json"])
        (repo / "wind.json").write_text(json.dumps({"name": "changed"}), encoding="utf-8")
        self.assertNotEqual(curriculum.input_closure(cfg, root=repo)["wind.json"], closure["wind.json"])
        (outside / "wind.json").write_text("{}", encoding="utf-8")
        scenario["adaptive_energy"]["wind_contract_path"] = str(outside / "wind.json")
        (repo / "scenario.json").write_text(json.dumps(scenario), encoding="utf-8")
        with self.assertRaises(curriculum.CurriculumRefused) as caught:
            curriculum.input_closure(cfg, root=repo)
        self.assertIn("outside the repository", " ".join(caught.exception.problems))

    def test_a_file_the_generator_read_but_the_closure_did_not_resolve_is_refused(self):
        real = curriculum.input_closure
        contract = self.real_contract_path()

        def missing_one(cfg, root=None):
            closure = dict(real(cfg, root))
            closure.pop(contract)
            return closure
        with mock.patch.object(curriculum, "input_closure", missing_one):
            self.refused_with("the generator read " + contract)

    def test_a_file_the_generator_consumed_with_different_bytes_than_the_closure_hashed_is_refused(self):
        real = curriculum.input_closure
        contract = self.real_contract_path()

        def wrong_hash(cfg, root=None):
            closure = dict(real(cfg, root))
            closure[contract] = "0" * 64
            return closure
        with mock.patch.object(curriculum, "input_closure", wrong_hash):
            self.refused_with("consumed different bytes")

    def test_malformed_inputs_are_structured_refusals_not_exceptions(self):
        for change, needle in (
                (lambda s: s.update(pinned_inputs=["not", "a", "map"]), "pinned_inputs must map"),
                (lambda s: s.update(pinned_inputs={"a.json": "not-hex"}), "pinned_inputs must map"),
                (lambda s: s["native"].update(surprise=1), "unknown native field"),
                (lambda s: s.update(required_wind_regimes=["high-wind"]), "must include"),
                (lambda s: s.update(seed=2**31), "seed must be an integer in"),
                (lambda s: s.update(seed=-1), "seed must be an integer in")):
            self.edit(change)
            self.refused(needle, verb="check")
        malformed = self.work / "malformed.json"
        write(malformed, {"wind_regimes": 3})
        self.edit(lambda s: s.update(source_config=self.pin(malformed)))
        report = curriculum.check(self.spec_path)
        self.assertFalse(report["ready"])
        self.assertIn("does not resolve", " ".join(report["missing"]))
        self.edit(lambda s: s.update(source_config=self.pin(malformed)))
        with self.assertRaises(curriculum.CurriculumRefused):
            curriculum.prepare(self.spec_path, self.work / "never")
        self.assertFalse((self.work / "never").exists())


    def test_repository_drive_preparation_plans_exact_target_path_semantics(self):
        # Existing fixtures live on the system temp drive. Real preparation is
        # on the repository drive, so relpath may switch absolute/relative form.
        # Use an owned repository-local temp output and assert the plan's actual
        # future stage path, as well as full final generator reproduction.
        parent = layouts.ROOT / "runs" / "ach-1208"
        plans = []
        original = layouts._plan
        def observed(*args, **kwargs):
            plans.append(Path(args[3]).resolve())
            return original(*args, **kwargs)
        with tempfile.TemporaryDirectory(prefix="curriculum-path-regression-", dir=parent) as owned:
            out = Path(owned) / "curriculum"
            with mock.patch.object(layouts, "_plan", observed):
                curriculum.prepare(self.spec_path, out)
            self.assertEqual(plans[0], out.with_name("curriculum.partial") / "layouts")
            self.assertEqual(layouts.verify_manifest(out / "layouts" / "manifest.json"), [])
            self.assertFalse(out.with_name("curriculum.partial").exists())

    def test_executable_alias_into_mutable_cargo_target_is_refused(self):
        target = self.work / "target" / "release" / "ach-opening.exe"
        target.parent.mkdir(parents=True); target.write_bytes(b"mutable executable")
        alias = self.work / "innocent.exe"
        try: os.symlink(target, alias)
        except OSError as error: self.skipTest(f"symlinks unavailable: {error}")
        problems = []
        self.assertIsNone(curriculum._pin(self.pin(alias), "alias", problems, executable=True))
        self.assertIn("Cargo target", " ".join(problems))


class CheckIsReadOnly(Base):
    def test_check_writes_nothing_and_never_generates(self):
        before = sorted(p.name for p in self.work.iterdir())
        with mock.patch.object(layouts, "generate_layouts", side_effect=AssertionError("check must not generate")):
            self.assertTrue(curriculum.check(self.spec_path)["ready"])
        self.assertEqual(sorted(p.name for p in self.work.iterdir()), before)

    def test_the_cli_exit_codes(self):
        self.assertEqual(curriculum.main(["check", "--spec", str(self.spec_path)]), 0)
        self.edit(lambda s: s["counts"].update(train=9))
        self.assertEqual(curriculum.main(["check", "--spec", str(self.spec_path)]), 2)
        self.assertEqual(curriculum.main(["prepare", "--spec", str(self.spec_path), "--out", str(self.work / "x")]), 2)


if __name__ == "__main__":
    unittest.main()
