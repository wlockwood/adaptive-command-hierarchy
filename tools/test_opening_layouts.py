"""Pure tests for tools/opening_layouts.py: no simulator, no outcomes, no Cargo."""
import contextlib
import copy
import importlib.util
import io
import json
import shutil
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).parent
ROOT = HERE.parent
SPEC = importlib.util.spec_from_file_location("opening_layouts", HERE / "opening_layouts.py")
ol = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(ol)

COUNTS = {"train": 3, "selection": 1, "held_out": 2}
SMALL = {"train": 1, "selection": 1, "held_out": 1}
BAR = ROOT / "examples/bar-opening"


def load(path):
    return json.loads(Path(path).read_text(encoding="utf-8"))


class Shared(unittest.TestCase):
    """One generated bundle shared by the read-only tests."""

    @classmethod
    def setUpClass(cls):
        cls.tmp = tempfile.TemporaryDirectory()
        cls.out = Path(cls.tmp.name) / "a"
        cls.manifest = ol.generate_layouts(None, cls.out, 7, COUNTS)

    @classmethod
    def tearDownClass(cls):
        cls.tmp.cleanup()


class GenerationTests(Shared):
    def test_bounded_whole_layout_split_and_twins(self):
        m = self.manifest
        self.assertEqual(m["status"], "unqualified-proposal")
        self.assertEqual({s: len(v) for s, v in m["splits"].items()}, COUNTS)
        self.assertEqual(len(m["whole_layouts"]), 6)
        self.assertEqual(len(m["layouts"]), 12)  # two orientations per whole layout
        self.assertEqual((m["native_calls_made"], m["outcomes_read"]), (0, False))
        for w in m["whole_layouts"]:
            self.assertTrue(w["parity"]["all_pass"], w["parity"])
            ids = w["orientations"]
            self.assertEqual(ids, [w["layout_id"] + "#A", w["layout_id"] + "#B"])
        self.assertEqual(ol.check_split_leakage(m), [])
        self.assertEqual(m["leakage"]["violations"], [])

    def test_orientation_ids_are_reciprocal_and_share_split_family_and_map(self):
        by_id = {r["id"]: r for r in self.manifest["layouts"]}
        self.assertEqual(len(by_id), 12)
        for rec in by_id.values():
            twin = by_id[rec["reversal_of"]]
            self.assertEqual(twin["reversal_of"], rec["id"])
            self.assertEqual(rec["reciprocal_orientation_id"], twin["id"])
            for key in ("split", "family_id", "content_hash", "layout_id", "episode_seeds"):
                self.assertEqual(rec[key], twin[key])
            self.assertNotEqual(rec["role"], twin["role"])

    def test_families_never_cross_splits_and_hashes_are_unique(self):
        families = {}
        for w in self.manifest["whole_layouts"]:
            families.setdefault(w["family_id"], set()).add(w["split"])
        self.assertTrue(all(len(s) == 1 for s in families.values()), families)
        geometry = [w["hashes"]["geometry"] for w in self.manifest["whole_layouts"]]
        self.assertEqual(len(set(geometry)), len(geometry))
        contents = [w["hashes"]["map_content"] for w in self.manifest["whole_layouts"]]
        self.assertEqual(len(set(contents)), len(contents))

    def test_file_inventory_and_manifest_hash_match_final_bytes(self):
        for entry in self.manifest["files"]:
            data = (self.out / entry["path"]).read_bytes()
            self.assertEqual((len(data), ol.sha(data)), (entry["bytes"], entry["sha256"]))
        final = ol.sha((self.out / "manifest.json").read_bytes())
        self.assertEqual((self.out / "manifest.sha256").read_text().split()[0], final)
        self.assertEqual(ol.verify_manifest(self.out / "manifest.json"), [])

    def test_twin_configs_differ_only_in_reversed_starts_and_plans(self):
        reference = ol.default_source_config()
        for w in self.manifest["whole_layouts"]:
            for arm in ol.ARMS:
                a = load(self.out / f"configs/{w['layout_id']}.A.{arm}.json")
                b = load(self.out / f"configs/{w['layout_id']}.B.{arm}.json")
                self.assertEqual(a["starts"], b["starts"][::-1])
                self.assertEqual(a["plans"], b["plans"][::-1])
                strip = lambda c: {k: v for k, v in c.items() if k not in ("name", "starts", "plans")}
                self.assertEqual(strip(a), strip(b))
                self.assertFalse(a["capture_replay"])
                self.assertEqual(a["starting_resources"], {"metal": 1000, "energy": 1000})
                self.assertTrue(all(s["definition"] == "armcom" for s in a["starts"]))
        self.assertIn("rolling", reference["arm_sources"])

    def test_generated_configs_only_change_declared_keys(self):
        w = self.manifest["whole_layouts"][0]
        regime = w["wind"]["regime"]
        source = load(BAR / f"scenarios/opening-adaptive-{regime}.json")
        for arm in ol.ARMS:
            config = load(self.out / f"configs/{w['layout_id']}.A.{arm}.json")
            changed = {k for k in set(config) | set(source) if config.get(k) != source.get(k)}
            self.assertLessEqual(changed, {"name", "catalog_path", "map_path", "capture_replay", "adaptive_energy",
                                           "builder_scheduling", "adaptive_economy"})
            if arm == "baseline":
                self.assertNotIn("adaptive_economy", changed)
        rolling = load(self.out / f"configs/{w['layout_id']}.A.rolling.json")
        expected = load(BAR / "expansion/open-rolling.json")
        self.assertEqual(rolling["adaptive_economy"], expected["adaptive_economy"])
        self.assertEqual(rolling["builder_scheduling"], expected["builder_scheduling"])

    def test_wind_regimes_come_from_source_maps_and_contract(self):
        regimes = {r["name"]: r for r in self.manifest["wind_regimes"]}
        self.assertEqual((regimes["no-wind"]["allowed"], regimes["variable-wind"]["allowed"], regimes["high-wind"]["allowed"]),
                         (False, True, True))
        for w in self.manifest["whole_layouts"]:
            world = load(self.out / w["map"]["path"])
            src = load(BAR / f"adaptive-inputs/{w['wind']['regime']}-map.json")
            self.assertEqual((world["wind_min"], world["wind_max"]), (src["wind_min"], src["wind_max"]))
            self.assertEqual(world["static_blockers"], src["static_blockers"])
            self.assertEqual(world["metal_nodes"][:6], src["metal_nodes"])  # original nodes keep identity and order
            self.assertEqual(w["wind"]["min"], src["wind_min"])

    def test_shortlist_is_small_outcome_free_and_excludes_held_out(self):
        short = self.manifest["shortlist"]
        held = set(self.manifest["splits"]["held_out"])
        self.assertLessEqual(len(short["items"]), 8)
        self.assertTrue(short["items"])
        self.assertFalse({i["layout_id"] for i in short["items"]} & held)
        for item in short["items"]:
            self.assertTrue((self.out / item["config"]).is_file())
        ids = {a["id"] for a in self.manifest["acceptance"]}
        self.assertTrue({"AR-01", "AR-04", "AR-05", "AR-07", "AR-08"} <= ids)

    def test_metrics_show_reciprocal_sides(self):
        by_layout = {}
        for rec in self.manifest["layouts"]:
            by_layout.setdefault(rec["layout_id"], {})[rec["role"]] = rec["side_metrics"]
        for roles in by_layout.values():
            self.assertEqual(roles["A"], roles["B"][::-1])


class SeedAndDeterminismTests(unittest.TestCase):
    def test_deterministic_repeat_and_seed_changes_assignment_only(self):
        with tempfile.TemporaryDirectory() as tmp:
            tmp = Path(tmp)
            first = ol.generate_layouts(None, tmp / "a", 3, SMALL)
            second = ol.generate_layouts(None, tmp / "b", 3, SMALL)
            self.assertEqual((tmp / "a/manifest.json").read_bytes(), (tmp / "b/manifest.json").read_bytes())
            more = ol.generate_layouts(None, tmp / "c", 3, dict(SMALL, seeds_per_layout=5))
            self.assertEqual([w["layout_id"] for w in first["whole_layouts"]], [w["layout_id"] for w in more["whole_layouts"]])
            self.assertEqual(len(more["layouts"]), len(first["layouts"]))  # seeds never create layouts
            self.assertEqual({r["hashes"]["map_content"] for r in more["layouts"]},
                             {r["hashes"]["map_content"] for r in first["layouts"]})
            self.assertEqual(len(more["whole_layouts"][0]["episode_seeds"]), 5)
            self.assertEqual(more["whole_layouts"][0]["episode_seeds"][:2], first["whole_layouts"][0]["episode_seeds"])
            other = ol.generate_layouts(None, tmp / "d", 4, SMALL)
            self.assertNotEqual(other["whole_layouts"][0]["episode_seeds"], first["whole_layouts"][0]["episode_seeds"])
            self.assertEqual(second["manifest_body_sha256"], first["manifest_body_sha256"])

    def test_refuses_overwrite_and_bad_arguments(self):
        with tempfile.TemporaryDirectory() as tmp:
            out = Path(tmp) / "x"
            out.mkdir()
            (out / "keep.txt").write_text("keep")
            with self.assertRaises(FileExistsError):
                ol.generate_layouts(None, out, 1, SMALL)
            self.assertEqual([p.name for p in out.iterdir()], ["keep.txt"])
            fresh = Path(tmp) / "fresh"
            for args in [(True, SMALL), (-1, SMALL), (2 ** 31, SMALL), ("1", SMALL),
                         (1, {"train": 1, "selection": 1}), (1, dict(SMALL, extra=1)), (1, dict(SMALL, train=0)),
                         (1, dict(SMALL, train=9)), (1, {"train": 8, "selection": 8, "held_out": 1}),
                         (1, dict(SMALL, seeds_per_layout=0)), (1, dict(SMALL, seeds_per_layout=9))]:
                with self.assertRaises(ValueError, msg=str(args)):
                    ol.generate_layouts(None, fresh, *args)
            self.assertFalse(fresh.exists())

    def test_cli_generate_and_verify_and_refusal(self):
        with tempfile.TemporaryDirectory() as tmp:
            out = Path(tmp) / "cli"
            buf = io.StringIO()
            with contextlib.redirect_stdout(buf):
                code = ol.main(["generate", "--out", str(out), "--seed", "2", "--train", "1", "--selection", "1", "--held-out", "1"])
            self.assertEqual(code, 0)
            self.assertIn(ol.sha((out / "manifest.json").read_bytes()), buf.getvalue())
            with contextlib.redirect_stdout(io.StringIO()):
                self.assertEqual(ol.main(["verify", str(out / "manifest.json")]), 0)
            with contextlib.redirect_stderr(io.StringIO()):
                self.assertEqual(ol.main(["generate", "--out", str(out), "--seed", "2", "--train", "1", "--selection", "1", "--held-out", "1"]), 2)


class TamperTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.out = Path(self.tmp.name) / "o"
        self.manifest = ol.generate_layouts(None, self.out, 11, SMALL)

    def tearDown(self):
        self.tmp.cleanup()

    def test_edited_map_config_or_manifest_is_detected(self):
        path = self.out / self.manifest["whole_layouts"][0]["map"]["path"]
        original = path.read_bytes()
        path.write_bytes(original.replace(b'"wind_max"', b'"wind_max_x"', 1))
        self.assertTrue(any("mismatch" in p or "reproduce" in p for p in ol.verify_manifest(self.out / "manifest.json")))
        path.write_bytes(original)
        self.assertEqual(ol.verify_manifest(self.out / "manifest.json"), [])
        cfg = self.out / self.manifest["layouts"][0]["configs"]["rolling"]["path"]
        cfg.write_bytes(cfg.read_bytes().replace(b'"max_ticks": 9000', b'"max_ticks": 8999'))
        self.assertTrue(ol.verify_manifest(self.out / "manifest.json"))

    def test_moving_a_layout_across_splits_is_a_leakage_problem(self):
        data = load(self.out / "manifest.json")
        data["whole_layouts"][0]["split"] = "held_out"
        (self.out / "manifest.json").write_text(json.dumps(data, indent=2, sort_keys=True))
        problems = ol.verify_manifest(self.out / "manifest.json")
        self.assertTrue(any(p.startswith("leakage:") for p in problems), problems)


class LeakageRuleTests(unittest.TestCase):
    def base(self):
        def rec(layout, role, split, family, content):
            other = "B" if role == "A" else "A"
            return {"id": f"{layout}#{role}", "layout_id": layout, "split": split, "family_id": family,
                    "content_hash": content, "reversal_of": f"{layout}#{other}", "reciprocal_orientation_id": f"{layout}#{other}"}

        def whole(layout, split, family, content, geometry, terrain, flat=False):
            return {"layout_id": layout, "split": split, "family_id": family, "terrain_flat": flat,
                    "hashes": {"map_content": content, "geometry": geometry, "terrain": terrain}}
        return {"layouts": [rec("l1", "A", "train", "f1", "c1"), rec("l1", "B", "train", "f1", "c1"),
                            rec("l2", "A", "held_out", "f2", "c2"), rec("l2", "B", "held_out", "f2", "c2")],
                "whole_layouts": [whole("l1", "train", "f1", "c1", "g1", "t1"), whole("l2", "held_out", "f2", "c2", "g2", "t2")]}

    def test_clean_manifest_passes(self):
        self.assertEqual(ol.check_split_leakage(self.base()), [])

    def test_each_leak_is_rejected(self):
        cases = {}
        m = self.base(); m["whole_layouts"][1]["family_id"] = "f1"; cases["family"] = m
        m = self.base(); m["whole_layouts"][1]["hashes"]["map_content"] = "c1"; cases["content"] = m
        m = self.base(); m["whole_layouts"][1]["hashes"]["geometry"] = "g1"; cases["geometry"] = m
        m = self.base(); m["whole_layouts"][1]["hashes"]["terrain"] = "t1"; cases["terrain"] = m
        m = self.base(); m["layouts"][1]["split"] = "selection"; cases["twin split"] = m
        m = self.base(); m["layouts"][1]["reversal_of"] = "l2#A"; cases["unpaired"] = m
        m = self.base(); del m["layouts"][3]; cases["missing twin"] = m
        m = self.base(); m["whole_layouts"].append(copy.deepcopy(m["whole_layouts"][0]) | {"layout_id": "l1-seed2"}); cases["seed variant as new layout"] = m
        for name, manifest in cases.items():
            self.assertTrue(ol.check_split_leakage(manifest), name)

    def test_flat_terrain_is_the_only_exempt_terrain_sharing(self):
        m = self.base()
        for w in m["whole_layouts"]:
            w["hashes"]["terrain"] = "flat"; w["terrain_flat"] = True
        self.assertEqual([p for p in ol.check_split_leakage(m) if "terrain" in p], [])


class SourceGeometryTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.cfg = ol._normalize_source(None)
        cls.ctx = ol._load_context(cls.cfg)

    def world(self, family, params, node_set):
        return ol._build_world(self.ctx, self.ctx.regimes[0], family, params, node_set, "t", "t")

    def test_plateau_mask_follows_slope_not_elevation(self):
        world = self.world("plateau", {"rise": 384}, "center")
        layer = next(l for l in world["passability"] if l["movement_class"] == "bot2")
        cols = layer["cols"]
        top, cliff = layer["passable"][32 * cols + 32], layer["passable"][32 * cols + 22]
        self.assertGreater(max(world["heights"]["values"]), 300)
        self.assertTrue(top, "a high flat plateau must stay passable")
        self.assertFalse(cliff, "steep cliff cell must be blocked")
        lifted = copy.deepcopy(world["heights"])
        lifted["values"] = [v + 5000 for v in lifted["values"]]
        self.assertEqual(ol.passability_from_height(lifted, self.ctx.classes, self.ctx.profiles), world["passability"])
        checks, _ = ol._geometry_checks(self.ctx, world, self.ctx.regimes[0]["scenario"], self.ctx.regimes[0])
        self.assertTrue(all(c["pass"] for c in checks), [c for c in checks if not c["pass"]])
        self.assertLessEqual(self.ctx.last_ramp["gradient"], 0.7 * self.ctx.last_ramp["limit"] + 1e-9)

    def test_point_symmetric_families_have_exact_half_turn_heights(self):
        for family, params in (("serpentine", {"gap_z": 1792}), ("plateau", {"rise": 192})):
            values = self.world(family, params, "center")["heights"]["values"]
            self.assertEqual(values, values[::-1], family)

    def test_ridge_wall_and_gap(self):
        world = self.world("ridge", {"gap_z": 2048, "half": 128}, "near")
        layer = next(l for l in world["passability"] if l["movement_class"] == "bot3")
        cols = layer["cols"]
        self.assertTrue(layer["passable"][31 * cols + 31])    # inside the gap
        self.assertFalse(layer["passable"][10 * cols + 31])   # on the wall
        self.assertFalse(all(layer["passable"]))

    def test_unbuildable_or_unreachable_candidates_are_rejected_with_reasons(self):
        cfg = copy.deepcopy(self.cfg)
        cfg["node_sets"]["wall"] = [[2048, 2560, 3000], [1024, 3264, 2000]]  # node placed on the ridge wall
        cfg["families"] = [{"family": "ridge", "params": [{"gap_z": 1408, "half": 128}], "node_sets": ["wall"]}]
        ctx = ol._load_context(ol._normalize_source(cfg))
        pool, rejected = ol._candidates(ctx)
        self.assertEqual(pool, [])
        self.assertTrue(any("site_buildability" in r or "resources_reachable" in r for r in rejected[0]["reasons"]), rejected)

    def test_node_rules_reject_close_edge_and_start_nodes(self):
        for nodes in ([[1792, 1920, 2500], [1800, 1930, 2500]], [[128, 2048, 2000]], [[700, 900, 2000]]):
            cfg = copy.deepcopy(self.cfg)
            cfg["node_sets"]["bad"] = nodes
            cfg["families"] = [{"family": "open", "params": [{}], "node_sets": ["bad"]}]
            ctx = ol._load_context(ol._normalize_source(cfg))
            pool, rejected = ol._candidates(ctx)
            self.assertEqual(pool, [], nodes)
            self.assertTrue(rejected[0]["reasons"][0].startswith("node_rules"), rejected)

    def test_source_config_validation(self):
        for patch in ({"unknown": 1}, {"bounds": {"nope": 1}}, {"bounds": {"edge_margin": -1}},
                      {"family_policy": "none"}, {"families": [{"family": "maze", "params": [{}], "node_sets": ["near"]}]},
                      {"node_sets": {"x": [[2048, 2048, 2750]]}}):
            with self.assertRaises(ValueError, msg=str(patch)):
                ol._normalize_source(patch)

    def test_too_few_families_cannot_fill_disjoint_splits(self):
        cfg = copy.deepcopy(self.cfg)
        cfg["families"] = cfg["families"][:2]
        with tempfile.TemporaryDirectory() as tmp:
            with self.assertRaises(ValueError):
                ol.generate_layouts(cfg, Path(tmp) / "o", 1, SMALL)
            self.assertFalse((Path(tmp) / "o").exists())


class ChangedInputTests(unittest.TestCase):
    """Run against a private copy of the source inputs so edits cannot touch the repository."""

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.root = Path(self.tmp.name) / "src"
        for rel in ["examples/bar-opening/scenarios/opening-adaptive-no-wind.json",
                    "examples/bar-opening/scenarios/opening-adaptive-variable-wind.json",
                    "examples/bar-opening/scenarios/opening-adaptive-high-wind.json",
                    "examples/bar-opening/adaptive-inputs/no-wind-map.json",
                    "examples/bar-opening/adaptive-inputs/variable-wind-map.json",
                    "examples/bar-opening/adaptive-inputs/high-wind-map.json",
                    "examples/bar-opening/wind-inputs/catalog.json", "examples/bar-opening/wind-inputs/wind-contract.json",
                    "examples/bar-opening/expansion/open-baseline.json", "examples/bar-opening/expansion/open-rolling.json",
                    "examples/bar-opening/expansion/open-protected.json", "tools/fixtures/bar-ground-movement-v1.json"]:
            (self.root / rel).parent.mkdir(parents=True, exist_ok=True)
            shutil.copy(ROOT / rel, self.root / rel)
        cfg = ol.default_source_config()
        self.cfg_path = Path(self.tmp.name) / "source.json"
        self.write_cfg(cfg)

    def write_cfg(self, cfg):
        for r in cfg["wind_regimes"]:
            r["scenario"] = str(Path("src") / r["scenario"])
        cfg["reference_scenario"] = str(Path("src") / cfg["reference_scenario"])
        cfg["arm_sources"] = {k: str(Path("src") / v) for k, v in cfg["arm_sources"].items()}
        cfg["movement_profiles"] = str(Path("src") / cfg["movement_profiles"])
        self.cfg_path.write_text(json.dumps(cfg), encoding="utf-8")

    def tearDown(self):
        self.tmp.cleanup()

    def test_source_config_file_with_relative_paths_matches_default_layouts(self):
        out = Path(self.tmp.name) / "o"
        manifest = ol.generate_layouts(self.cfg_path, out, 5, SMALL)
        default = ol.generate_layouts(None, Path(self.tmp.name) / "d", 5, SMALL)
        self.assertEqual([w["hashes"] for w in manifest["whole_layouts"]], [w["hashes"] for w in default["whole_layouts"]])
        self.assertEqual(ol.verify_manifest(out / "manifest.json"), [])

    def test_changed_input_is_detected_by_verify(self):
        out = Path(self.tmp.name) / "o"
        ol.generate_layouts(self.cfg_path, out, 5, SMALL)
        catalog = self.root / "examples/bar-opening/wind-inputs/catalog.json"
        data = json.loads(catalog.read_text(encoding="utf-8"))
        data["unit_catalog"]["armmex"]["metal_cost"] += 1
        catalog.write_text(json.dumps(data), encoding="utf-8")
        problems = ol.verify_manifest(out / "manifest.json")
        self.assertTrue(problems)
        self.assertTrue(any("inputs" in p or "reproduce" in p for p in problems), problems)

    def test_protected_arm_edits_and_nonreciprocal_plans_are_refused(self):
        rolling = self.root / "examples/bar-opening/expansion/open-rolling.json"
        data = json.loads(rolling.read_text(encoding="utf-8"))
        data["starting_resources"]["metal"] = 5000
        rolling.write_text(json.dumps(data), encoding="utf-8")
        with self.assertRaises(ValueError) as caught:
            ol.generate_layouts(self.cfg_path, Path(self.tmp.name) / "o1", 5, SMALL)
        self.assertIn("protected", str(caught.exception))
        shutil.copy(ROOT / "examples/bar-opening/expansion/open-rolling.json", rolling)
        for name in ("no-wind", "variable-wind", "high-wind"):
            path = self.root / f"examples/bar-opening/scenarios/opening-adaptive-{name}.json"
            data = json.loads(path.read_text(encoding="utf-8"))
            data["plans"][1][1]["position"]["x"] += 8
            path.write_text(json.dumps(data), encoding="utf-8")
        ref = self.root / "examples/bar-opening/scenarios/opening-adaptive-variable-wind.json"
        for name in ("rolling", "baseline", "protected"):
            path = self.root / f"examples/bar-opening/expansion/open-{name}.json"
            data = json.loads(path.read_text(encoding="utf-8"))
            data["plans"][1][1]["position"]["x"] += 8
            path.write_text(json.dumps(data), encoding="utf-8")
        with self.assertRaises(ValueError):
            ol.generate_layouts(self.cfg_path, Path(self.tmp.name) / "o2", 5, SMALL)
        self.assertFalse((Path(self.tmp.name) / "o2").exists())
        self.assertTrue(ref.is_file())


if __name__ == "__main__":
    unittest.main()
