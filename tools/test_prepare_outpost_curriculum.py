"""Offline ACH-1052 contracts for the outpost curriculum specification; no simulator."""
import copy
import importlib.util
import json
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
SPEC = importlib.util.spec_from_file_location("outpost_curriculum", HERE / "prepare-outpost-curriculum.py")
outpost = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(outpost)


def fresh():
    catalog = outpost.load_catalog()
    return catalog, outpost.build_manifest(catalog)


def case(manifest, pair, mirror="a"):
    return next(c for c in manifest["capability_smoke"]["cases"] if c["pair"] == pair and c["mirror"] == mirror)


class NativeRules(unittest.TestCase):
    def test_snapping_follows_footprint_parity_and_rounds_ties_up(self):
        self.assertEqual(outpost.snap_coord(1536, 4), 1536)
        self.assertEqual(outpost.snap_coord(2040, 4), 2048)   # exact tie rounds up
        self.assertEqual(outpost.snap_coord(2039.9, 4), 2032)
        self.assertEqual(outpost.snap_coord(1544, 5), 1544)    # odd footprints centre on 16k+8
        self.assertEqual(outpost.snap_coord(1536, 5), 1544)    # floor(1536/16)*16 + 8
        self.assertEqual(outpost.snap_coord(1535, 5), 1528)

    def test_reservation_is_first_in_authored_order_but_income_is_the_maximum(self):
        nodes = [outpost.node("first", 1536, 1024, 1.0), outpost.node("second", 1664, 1024, 3.0)]
        reserved, income, rate = outpost.reservation_and_income(nodes, (1664, 1024), 500)
        self.assertEqual((reserved, income, rate), ("first", "second", 3.0))
        self.assertEqual(outpost.reservation_and_income(nodes, (4000, 1024), 500), (None, None, 0.0))
        reordered = list(reversed(nodes))
        self.assertEqual(outpost.reservation_and_income(reordered, (1664, 1024), 500)[0], "second")

    def test_a_marker_in_range_can_snap_out_of_range_in_both_mirrors(self):
        catalog, manifest = fresh()
        rng = catalog["unit_catalog"]["armmex"]["extract_range"]
        for mirror in ("a", "b"):
            row = case(manifest, 6, mirror)
            node = row["nodes"][0]
            marker = row["requested_sites"]["build_at_marker_edge_expect_rejection"]
            legal = row["requested_sites"]["build_at_legal_snapped_site"]
            before = (node["x"] - marker["x"]) ** 2 + (node["z"] - marker["z"]) ** 2
            snapped = (outpost.snap_coord(marker["x"], 4), outpost.snap_coord(marker["z"], 4))
            after = (node["x"] - snapped[0]) ** 2 + (node["z"] - snapped[1]) ** 2
            self.assertLessEqual(before, rng ** 2, mirror)
            self.assertGreater(after, rng ** 2, mirror)
            legal_snapped = (outpost.snap_coord(legal["x"], 4), outpost.snap_coord(legal["z"], 4))
            self.assertLessEqual((node["x"] - legal_snapped[0]) ** 2 + (node["z"] - legal_snapped[1]) ** 2, rng ** 2, mirror)

    def test_overlap_pair_reserves_the_poorer_first_node_and_earns_the_richer_yield(self):
        _, manifest = fresh()
        for mirror in ("a", "b"):
            row = case(manifest, 5, mirror)
            site = row["requested_sites"]["build_teacher_at_second"]
            reserved, income, rate = outpost.reservation_and_income(row["nodes"], (site["x"], site["z"]), 500)
            self.assertEqual((reserved, income, rate), ("first", "second", 3.0))


class CatalogFacts(unittest.TestCase):
    def test_nominal_build_time_comes_from_the_pinned_catalog(self):
        catalog, manifest = fresh()
        derived = manifest["provenance"]["derived"]["armmex"]
        self.assertAlmostEqual(derived["nominal_build_seconds_with_one_constructor"], 22.5)
        self.assertAlmostEqual(derived["nominal_resource_draw_per_second_at_full_rate"]["metal"], 50 / 22.5)
        self.assertAlmostEqual(derived["nominal_resource_draw_per_second_at_full_rate"]["energy"], 500 / 22.5)
        self.assertIn("armmex", catalog["unit_catalog"]["armck"]["build_options"])

    def test_extract_range_is_recorded_as_a_fallback_not_a_bar_value(self):
        _, manifest = fresh()
        note = manifest["provenance"]["extract_range"]
        self.assertEqual(note["value"], 500.0)
        self.assertIn("fallback", note["provenance"])
        self.assertIn("not a proven BAR", note["provenance"])

    def test_a_changed_catalog_is_refused(self):
        original = outpost.CATALOG_SHA256
        try:
            outpost.CATALOG_SHA256 = "0" * 64
            with self.assertRaises(ValueError):
                outpost.load_catalog()
        finally:
            outpost.CATALOG_SHA256 = original

    def test_prebuilt_fixtures_are_pinned_and_labeled_as_not_construction(self):
        _, manifest = fresh()
        pinned = manifest["provenance"]["prebuilt_defense_diagnostics_not_construction"]
        self.assertTrue(pinned)
        for relative, digest in pinned.items():
            self.assertEqual(outpost.sha(outpost.ROOT / relative), digest, relative)
        self.assertIn("say nothing about construction", manifest["provenance"]["prebuilt_note"])


class ManifestContracts(unittest.TestCase):
    def test_the_generated_manifest_validates_and_is_deterministic(self):
        catalog, manifest = fresh()
        self.assertTrue(outpost.validate_manifest(manifest, catalog))
        self.assertEqual(outpost.dump(manifest), outpost.dump(outpost.build_manifest(catalog)))

    def test_nothing_is_marked_native_runnable_and_there_is_no_scalar_reward(self):
        _, manifest = fresh()
        self.assertIs(manifest["native_runnable"], False)
        self.assertIsNone(manifest["scalar_reward"])
        self.assertIn("NOT NATIVE-RUNNABLE", manifest["status"])
        flags = []
        stack = [manifest]
        while stack:
            item = stack.pop()
            if isinstance(item, dict):
                flags += [v for k, v in item.items() if k == "native_runnable"]
                stack += [v for v in item.values() if isinstance(v, (dict, list))]
            elif isinstance(item, list):
                stack += [v for v in item if isinstance(v, (dict, list))]
        self.assertGreater(len(flags), 30)
        self.assertTrue(all(flag is False for flag in flags))

    def test_every_case_has_a_matched_no_build_control_and_zero_base_income(self):
        _, manifest = fresh()
        for row in manifest["capability_smoke"]["cases"]:
            roles = [a["role"] for a in row["arms"]]
            self.assertIn("matched_no_build_control", roles, row["id"])
            self.assertEqual(row["base_income"], {"metal": 0, "energy": 0})
            self.assertEqual(row["split"], "development")

    def test_episode_count_and_seed_allocation_are_declared_up_front(self):
        _, manifest = fresh()
        smoke = manifest["capability_smoke"]
        self.assertEqual(smoke["episodes"], sum(len(c["arms"]) for c in smoke["cases"]))
        self.assertEqual(smoke["retries"], 0)
        self.assertEqual(sorted({c["seed"] for c in smoke["cases"]}), list(range(882001, 882013)))
        self.assertEqual(manifest["budget_caps"]["training_native_calls"], 0)

    def test_metal_and_energy_components_stay_separate(self):
        _, manifest = fresh()
        components = manifest["metric_components"]
        self.assertIn("metal_spent", components)
        self.assertIn("energy_spent", components)
        self.assertFalse(any("exchange" in c or "converted" in c for c in components))
        self.assertTrue(any("bank balance" in f for f in manifest["forbidden"]))
        self.assertTrue(any("converting generated metal into energy" in f for f in manifest["forbidden"]))

    def test_verified_and_missing_mechanics_are_separate_and_cite_sources(self):
        _, manifest = fresh()
        for item in manifest["mechanics"]["verified"]:
            self.assertTrue(item["source"])
            self.assertIn("not execution", item["verified_by"])
        ids = {m["id"] for m in manifest["mechanics"]["missing"]}
        for required in ("build_cancel_commands", "construction_job", "per_extractor_income", "late_placement_timeout"):
            self.assertIn(required, ids)
        verified = {m["id"] for m in manifest["mechanics"]["verified"]}
        self.assertIn("cancel.gap", verified)
        self.assertFalse(verified & ids)

    def test_committed_files_match_the_generator(self):
        catalog, manifest = fresh()
        for name, text in {"manifest.json": outpost.dump(manifest), "README.md": outpost.render_readme(manifest)}.items():
            path = outpost.OUT_DEFAULT / name
            self.assertTrue(path.exists(), f"{path} not generated yet")
            self.assertEqual(path.read_text(encoding="utf-8"), text, name)


class InvariantsCatchViolations(unittest.TestCase):
    def broken(self, mutate):
        catalog, manifest = fresh()
        mutate(manifest)
        with self.assertRaises(ValueError):
            outpost.validate_manifest(manifest, catalog, used_seeds=set())

    def test_native_runnable_claims_are_rejected(self):
        self.broken(lambda m: m.update(native_runnable=True))
        self.broken(lambda m: m["training_families"][0].update(native_runnable=True))

    def test_overlapping_seed_allocations_are_rejected(self):
        self.broken(lambda m: m["training_families"][0]["seeds"].update(development=m["training_families"][0]["seeds"]["learning"]))
        self.broken(lambda m: m["reserved_regression"].update(learning_seeds=[882001, 882012]))

    def test_seeds_outside_the_reserved_span_are_rejected(self):
        self.broken(lambda m: m["capability_smoke"].update(seeds=[1, 12]))

    def test_seeds_already_used_under_examples_are_rejected(self):
        catalog, manifest = fresh()
        with self.assertRaises(ValueError):
            outpost.validate_manifest(manifest, catalog, used_seeds={882005})

    def test_held_out_layouts_cannot_leak_into_training(self):
        def leak(m):
            m["training_families"][0]["layout_families"]["held_out"].append("open-flat")
        self.broken(leak)

    def test_held_out_attack_timing_cannot_overlap_the_training_window(self):
        def overlap(m):
            m["training_families"][0]["attack_onset_ticks"]["held_out"] = [1000, 2000]
        self.broken(overlap)

    def test_a_missing_no_build_control_is_rejected(self):
        self.broken(lambda m: case(m, 1)["arms"].pop())

    def test_pair_contracts_are_enforced(self):
        def wide_gap(m):
            for r in m["capability_smoke"]["cases"]:
                if r["pair"] == 3:
                    r["features"][0]["gap_width"] = 40
        self.broken(wide_gap)

        def enough_metal(m):
            for r in m["capability_smoke"]["cases"]:
                if r["pair"] == 7:
                    r["initial_storage"]["metal"] = 400
        self.broken(enough_metal)

        def plenty_of_energy(m):
            for r in m["capability_smoke"]["cases"]:
                if r["pair"] == 8:
                    r["initial_storage"]["energy"] = 5000
        self.broken(plenty_of_energy)

        def clear_site(m):
            for r in m["capability_smoke"]["cases"]:
                if r["pair"] == 4:
                    r["own_structures"][0]["x"] = 3000
        self.broken(clear_site)

        def swap_order(m):
            for r in m["capability_smoke"]["cases"]:
                if r["pair"] == 5:
                    r["nodes"].reverse()
        self.broken(swap_order)

    def test_mirror_symmetry_and_yield_consistency_are_enforced(self):
        def shift(m):
            case(m, 2, "b")["nodes"][0]["x"] += 16
        self.broken(shift)

        def yield_tamper(m):
            case(m, 1)["nodes"][0]["yield_value"] += 1.0
        self.broken(yield_tamper)

    def test_wrong_declared_reservation_is_rejected(self):
        def wrong(m):
            case(m, 5)["declared_expectations"]["reserved_node"]["build_teacher_at_second"] = "second"
        self.broken(wrong)


class CommandLine(unittest.TestCase):
    def run_main(self, *argv):
        import sys
        old = sys.argv
        sys.argv = ["prepare-outpost-curriculum.py", *argv]
        try:
            outpost.main()
        finally:
            sys.argv = old

    def test_it_writes_new_files_and_refuses_to_overwrite_different_ones(self):
        with tempfile.TemporaryDirectory() as directory:
            self.run_main("--out", directory)
            manifest = json.loads((Path(directory) / "manifest.json").read_text(encoding="utf-8"))
            self.assertIs(manifest["native_runnable"], False)
            self.run_main("--out", directory)  # identical output is idempotent
            (Path(directory) / "README.md").write_text("changed", encoding="utf-8")
            with self.assertRaises(SystemExit):
                self.run_main("--out", directory)

    def test_check_mode_writes_nothing(self):
        with tempfile.TemporaryDirectory() as directory:
            with self.assertRaises(SystemExit):
                self.run_main("--out", directory, "--check")
            self.assertEqual(list(Path(directory).iterdir()), [])


if __name__ == "__main__":
    unittest.main()
