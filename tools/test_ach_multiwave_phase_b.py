import tempfile
import unittest
from pathlib import Path

from tools import ach_multiwave_census as census


def control(case_id, geometry, seed, family, *, split="development", polls=None):
    polls = dict.fromkeys(census.ACTIONS, ()) if polls is None else polls
    return {
        "case_id": case_id, "geometry": geometry, "seed": seed, "family": family,
        "split": split, "polls": polls,
        "poll_counts": {layer: census.poll_summary(layer, rows) for layer, rows in polls.items()},
        "constructor_release": {"observed": True, "releases": []},
    }


def terrain_corpus():
    cases, reports = {}, {}
    for family in ("corridor", "open", "split-lane"):
        for layout in ("a", "b"):
            geometry = f"{family}-{layout}"
            for sibling in range(3):
                name = f"{geometry}-{sibling}"
                seed = len(cases) + 1
                item = control(name, geometry, seed, family)
                cases[name] = {"geometry": geometry, "meta": item}
                reports[name] = item
    return cases, reports


def late_poll(tick, mask, *, inputs=(0.5,)):
    return {"tick": tick, "inputs": list(inputs), "mask": mask, "baseline": 0, "action": 0}


class PhaseBCensusTests(unittest.TestCase):
    def test_development_cohort_needs_two_complete_geometries_in_three_families(self):
        cases, reports = terrain_corpus()
        cohort = census.select_probe_cohort(cases, reports, ["development"], False)
        self.assertEqual(cohort, sorted(cases))
        with self.assertRaisesRegex(ValueError, "three terrain families"):
            census.select_probe_cohort(
                cases, {name: row for name, row in reports.items() if name != "open-a-2"},
                ["development"], False,
            )

    def test_exhausted_family_fallback_requires_two_families_and_four_geometries(self):
        cases, reports = terrain_corpus()
        verified = {name: row for name, row in reports.items() if row["family"] != "corridor"}
        failed = {f"corridor-pilot-{i}": {"family": "corridor", "status": "completed", "layout_valid": False,
                                          "operations_multiobjective": 0} for i in range(2)}
        floor = census.a3_development_floor(failed, "corridor")
        self.assertEqual(census.select_probe_cohort(cases, verified, ["development"], False, floor=floor),
                         sorted(verified))
        with self.assertRaisesRegex(ValueError, "two terrain families"):
            census.select_probe_cohort(cases, {n: r for n, r in verified.items() if r["family"] == "open"},
                                       ["development"], False, floor=floor)
        with self.assertRaisesRegex(ValueError, "overlap"):
            census.a3_development_floor(dict(failed, passed=dict(next(iter(failed.values())),
                operations_multiobjective=10)), "corridor")

    def test_a3_development_floors_count_total_geometries_across_terrain_families(self):
        cases, reports = terrain_corpus()
        for row in reports.values():
            if row["geometry"] == "split-lane-a":
                row["family"] = "corridor"
        cohort = census.select_probe_cohort(cases, reports, ["development"], False, a3=True)
        self.assertEqual(cohort, sorted(cases))
        verified = {name: row for name, row in reports.items() if row["family"] != "open"}
        cohort = census.select_probe_cohort(cases, verified, ["development"], False, floor=2)
        self.assertEqual(cohort, sorted(verified))

    def test_a3_quartermaster_plans_all_payable_alternatives_including_defer(self):
        polls = {"quartermaster": [dict(late_poll(6500, [True, True, False, False]), action=1, baseline=1),
                                    late_poll(12030, [True, False, True, True])],
                 "strategy": [], "operations": []}
        rows = [control("a1", "a", 1, "open", polls=polls)]
        plan = census.probe_schedule(rows, exhaustive_quartermaster=True)
        self.assertEqual({(row["tick"], row["action"]) for row in plan}, {(6500, 0), (12030, 2), (12030, 3)})

    def test_execution_cannot_drop_siblings_even_with_a_rescheduled_subset(self):
        cases, reports = terrain_corpus()
        names = sorted(cases)
        plan = {"splits": ["development"], "provisional": False, "valid_case_ids": names,
                "schedule": []}
        controls, schedule = census.locked_probe_inputs(cases, reports, plan)
        self.assertEqual([row["case_id"] for row in controls], names)
        self.assertEqual(schedule, [])
        with self.assertRaisesRegex(ValueError, "locked cohort"):
            census.locked_probe_inputs(cases, reports, dict(plan, valid_case_ids=names[:-1]))

    def test_geometry_siblings_require_independent_seeds(self):
        cases, reports = terrain_corpus()
        cases["open-a-2"]["meta"]["seed"] = cases["open-a-1"]["meta"]["seed"]
        with self.assertRaisesRegex(ValueError, "independent sibling seeds"):
            census.select_probe_cohort(cases, reports, ["development"], False)

    def test_scout_requires_explicit_provisional_mode_and_never_drops_manifest_siblings(self):
        sample = control("scout-1", "scout-open", 1, "open", split="scout")
        cases = {"scout-1": {"geometry": sample["geometry"], "meta": sample}}
        reports = {"scout-1": sample}
        self.assertEqual(census.select_probe_cohort(cases, reports, ["scout"], True), ["scout-1"])
        with self.assertRaisesRegex(ValueError, "provisional"):
            census.select_probe_cohort(cases, reports, ["scout"], False)
        with self.assertRaisesRegex(ValueError, "scout"):
            census.select_probe_cohort(cases, reports, ["scout", "development"], True)
        sibling = dict(sample, case_id="scout-2", seed=2)
        cases["scout-2"] = {"geometry": sibling["geometry"], "meta": sibling}
        with self.assertRaisesRegex(ValueError, "complete"):
            census.select_probe_cohort(cases, reports, ["scout"], True)

    def test_geometry_threshold_and_support_separate_unsupported_zero_and_zero_gain(self):
        _, reports = terrain_corpus()
        anchors = {"open-a": 0.7, "open-b": 0.001, "corridor-a": 0.001, "corridor-b": 0.0}
        poll = late_poll(6500, [True, True, True, False])
        choices = [dict(row, decision=poll, action=1, gain=anchors[row["geometry"]],
                        eligible=True, audit_verified=True)
                   for row in reports.values() if row["geometry"] in anchors]
        case_reports = list(reports.values())
        report = census.headroom(case_reports, choices)
        self.assertGreater(report["worst_seed_consistent_ceiling"], 0.08)
        self.assertEqual(report["geometries_at_0_08"], 1)
        self.assertEqual(report["geometry_headroom"]["corridor-b"]["best_eligible_floor"], 0)
        self.assertIsNone(report["geometry_headroom"]["split-lane-a"]["best_eligible_floor"])
        self.assertEqual(report["replicated_geometries_with_eligible_support"], 4)
        self.assertEqual(report["replicated_geometries_without_measured_support"], 2)
        missing = census.headroom(case_reports, choices[1:])
        self.assertIsNone(missing["geometry_headroom"][choices[0]["geometry"]]["best_eligible_floor"])

    def test_late_table_counts_planned_unmeasured_without_blocking_sparse_qm(self):
        reports = []
        for seed in (1, 2, 3):
            name = f"split-lane-a-{seed}"
            operations = [late_poll(6500, [True, True, True, False, False])]
            strategy = [late_poll(12300, [True, True, False, False])]
            polls = {"operations": operations, "strategy": strategy, "quartermaster": []}
            reports.append(control(name, "split-lane-a", seed, "split-lane", polls=polls))
        plan = census.probe_schedule(reports)
        self.assertEqual({row["layer"] for row in plan}, {"operations", "strategy"})
        report = census.census_metrics(reports, [], plan)
        layers = report["development"]["layers"]
        self.assertEqual(layers["operations"]["by_wave"]["wave2"]["planned_probes"], 6)
        self.assertEqual(layers["operations"]["by_wave"]["wave2"]["unmeasured_probes"], 6)
        self.assertEqual(layers["strategy"]["by_wave"]["wave3"]["planned_probes"], 3)
        self.assertEqual(layers["quartermaster"]["planned_probes"], 0)
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "CENSUS.md"
            census.persist_census_table(path, report, provisional=True)
            table = path.read_text(encoding="utf-8")
        self.assertIn("Provisional scout", table)
        self.assertIn("Wave 2", table)
        self.assertIn("Wave 3", table)
        self.assertIn("Unmeasured", table)


if __name__ == "__main__":
    unittest.main()
