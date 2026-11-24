"""Offline tests for diagnose_navigation_congestion on synthetic traces.

The synthetic events copy the field names the Rust producers serialize
(TerrainNavigationReport / RouteUnitDecision / PositioningReport); no run
directory or native episode is needed.
"""
import contextlib
import gzip
import io
import json
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import diagnose_navigation_congestion as dnc  # noqa: E402


def entry(unit, status, choice=None, deferred=False):
    return {"unit": unit, "goal": {"x": 500.0, "z": 400.0}, "waypoint": {"x": 10.0, "z": 20.0},
            "choice": choice, "candidates": [None, None], "candidate_failures": [None, None],
            "features": None, "status": status, "selected_at": 0, "selection_refresh_deferred": deferred}


def nav_event(entries, searches=0, cache_hits=0, unavailable=None, as_object=False):
    detail = {"schema_version": 1, "searches": searches, "cache_hits": cache_hits, "known_threats": 0,
              "unknown_threats": 0, "entries": entries, "unavailable": unavailable}
    return {"tier": "unit", "event": "terrain_navigation", "mission": {"id": 1, "revision": 1}, "unit": None,
            "detail": detail if as_object else json.dumps(detail)}


def pos_event(blocked=(), stations=()):
    detail = {"phase": "formation", "focus": None, "minimum_spacing": 96.0, "enemy_to_own_power": None,
              "blocked_units": list(blocked), "objective_conflict": None,
              "stations": [[u, {"x": 1.0, "z": 2.0}] for u in stations], "travel_waypoints": []}
    return {"tier": "unit", "event": "combat_positioning", "mission": None, "unit": None, "detail": json.dumps(detail)}


def decision(tick, events=(), platoons=None, side=0):
    row = {"tick": tick, "side": side, "events": list(events), "issued": []}
    if platoons is not None:
        row["team"] = {"platoons": [{"platoon": p, "decision": {"events": list(ev), "issued": []}}
                                    for p, ev in platoons.items()]}
    return row


def starved_force(count, cap=32, passes=3):
    """count units, all need a search each pass; only `cap` are served, the tail is deferred."""
    rows = []
    for tick in range(passes):
        entries = []
        for unit in range(count):
            if unit < cap:
                entries.append(entry(unit, "selected", choice=0))
            else:
                entries.append(entry(unit, "search_deferred"))
        rows.append(decision(tick * 15, [nav_event(entries, searches=cap)]))
    return rows


class DecodeTests(unittest.TestCase):
    def test_detail_accepts_string_object_and_rejects_garbage(self):
        self.assertEqual(dnc._detail({"detail": '{"a":1}'}), {"a": 1})
        self.assertEqual(dnc._detail({"detail": {"a": 1}}), {"a": 1})
        self.assertIsNone(dnc._detail({"detail": "not json"}))
        self.assertIsNone(dnc._detail({"detail": "[1]"}))
        self.assertIsNone(dnc._detail({}))

    def test_extract_decisions_shapes(self):
        row = decision(1, [nav_event([entry(1, "cached", 0)])])
        self.assertEqual(dnc.extract_decisions(row), [row])
        self.assertEqual(dnc.extract_decisions([row, row]), [row, row])
        self.assertEqual(dnc.extract_decisions({"name": "x", "decisions": [row]}), [row])
        self.assertEqual(dnc.extract_decisions({"replay": {"decisions": [row]}}), [row])
        self.assertEqual(dnc.extract_decisions({"manifest": 1}), [])

    def test_platoon_events_are_found_and_object_details_accepted(self):
        rows = [decision(5, platoons={"7": [nav_event([entry(1, "selected", 0)], searches=1, as_object=True)]})]
        case = dnc.analyze_decisions(rows)
        self.assertEqual(case["navigation_passes"], 1)
        self.assertEqual(case["totals"]["searches"], 1)
        self.assertEqual(case["per_pass"][0]["platoon"], "7")


class MetricTests(unittest.TestCase):
    def test_budget_exhaustion_and_starvation_for_96_units(self):
        case = dnc.analyze_decisions(starved_force(96), name="c96")
        self.assertEqual(case["unit_count"], 96)
        self.assertEqual(case["size_bucket"], "65-96")
        self.assertTrue(case["in_scope"])
        self.assertEqual(case["navigation_passes"], 3)
        self.assertEqual(case["totals"]["search_deferred"], 64 * 3)
        self.assertEqual(case["totals"]["budget_reached_passes"], 3)
        self.assertEqual(case["totals"]["budget_exhausted_passes"], 3)
        self.assertEqual(case["rates"]["budget_exhausted_pass_rate"], 1.0)
        self.assertAlmostEqual(case["rates"]["search_deferred_entry_rate"], 64 / 96)
        self.assertEqual(case["peaks"]["max_search_deferred_in_pass"], 64)
        self.assertEqual(case["starvation"]["units_ever_deferred"], 64)
        self.assertEqual(case["starvation"]["units_never_served_after_deferral"], 64)
        self.assertEqual(case["starvation"]["max_consecutive_deferrals"], 3)

    def test_rotation_clears_starvation_run(self):
        # unit 40 is deferred twice, then served; it is not "never served".
        rows = [decision(t, [nav_event([entry(40, "search_deferred" if t < 2 else "selected", None if t < 2 else 0)],
                                       searches=32)]) for t in range(3)]
        case = dnc.analyze_decisions(rows)
        self.assertEqual(case["starvation"]["units_ever_deferred"], 1)
        self.assertEqual(case["starvation"]["units_never_served_after_deferral"], 0)
        self.assertEqual(case["starvation"]["max_consecutive_deferrals"], 2)

    def test_budget_reached_without_deferral_is_not_exhaustion(self):
        rows = [decision(0, [nav_event([entry(u, "selected", 0) for u in range(32)], searches=32)])]
        case = dnc.analyze_decisions(rows)
        self.assertEqual(case["totals"]["budget_reached_passes"], 1)
        self.assertEqual(case["totals"]["budget_exhausted_passes"], 0)
        self.assertEqual(case["unit_count"], 32)
        self.assertEqual(case["size_bucket"], "<=32")

    def test_cap_option_changes_reached_but_not_exhausted(self):
        rows = [decision(0, [nav_event([entry(u, "selected", 0) for u in range(10)], searches=10)])]
        self.assertEqual(dnc.analyze_decisions(rows, cap=10)["totals"]["budget_reached_passes"], 1)
        self.assertEqual(dnc.analyze_decisions(rows, cap=32)["totals"]["budget_reached_passes"], 0)

    def test_hold_rates_and_cascade_share(self):
        entries = ([entry(i, "spacing_wait") for i in range(2)] + [entry(i, "spacing_wait_cascade") for i in range(2, 5)]
                   + [entry(i, "cached", 0) for i in range(5, 10)])
        case = dnc.analyze_decisions([decision(0, [nav_event(entries)])])
        self.assertEqual(case["totals"]["spacing_wait"], 2)
        self.assertEqual(case["totals"]["spacing_wait_cascade"], 3)
        self.assertAlmostEqual(case["rates"]["spacing_wait_hold_rate"], 0.2)
        self.assertAlmostEqual(case["rates"]["spacing_wait_cascade_hold_rate"], 0.3)
        self.assertAlmostEqual(case["rates"]["hold_rate"], 0.5)
        self.assertAlmostEqual(case["rates"]["cascade_share_of_holds"], 0.6)
        self.assertAlmostEqual(case["peaks"]["max_hold_rate_in_pass"], 0.5)

    def test_blocked_endpoints_from_both_events(self):
        rows = [decision(0, [nav_event([entry(1, "no_admissible_candidate"), entry(2, "corridor_invalidated"),
                                        entry(3, "positioning_guard"), entry(4, "cached", 0)]),
                             pos_event(blocked=[7, 8], stations=[1, 2])])]
        case = dnc.analyze_decisions(rows)
        self.assertEqual(case["totals"]["blocked_navigation"], 3)
        self.assertEqual(case["totals"]["blocked_positioning"], 2)
        self.assertAlmostEqual(case["rates"]["navigation_blocked_entry_rate"], 0.75)
        self.assertEqual(case["unit_count"], 6)  # units 1,2,3,4 + blocked 7,8 + stations 1,2 overlap
        self.assertEqual(case["peaks"]["max_blocked_positioning_in_pass"], 2)

    def test_refresh_deferred_and_cache_accounting(self):
        entries = [entry(1, "refresh_deferred", 0, deferred=True), entry(2, "cached", 0), entry(3, "selected", 0)]
        case = dnc.analyze_decisions([decision(0, [nav_event(entries, searches=1, cache_hits=1)])])
        self.assertEqual(case["totals"]["refresh_deferred"], 1)
        self.assertEqual(case["totals"]["cache_hits"], 1)
        self.assertEqual(case["totals"]["cache_misses"], 1)
        self.assertEqual(case["totals"]["search_deferred"], 0)

    def test_shared_queries_counter_present_only_with_patch(self):
        row = nav_event([entry(1, "selected", 0)], searches=1)
        detail = json.loads(row["detail"])
        detail["shared_queries"] = 5
        patched = dict(row, detail=json.dumps(detail))
        self.assertEqual(dnc.analyze_decisions([decision(0, [row])])["totals"]["shared_queries"], 0)
        self.assertEqual(dnc.analyze_decisions([decision(0, [patched])])["totals"]["shared_queries"], 5)

    def test_unavailable_reasons_counted_without_entries(self):
        rows = [decision(0, [nav_event([], unavailable="own_static_budget")]),
                decision(15, [nav_event([], unavailable="terrain_unknown")]),
                decision(30, [nav_event([], unavailable="own_static_budget")])]
        case = dnc.analyze_decisions(rows)
        self.assertEqual(case["unavailable_reasons"], {"own_static_budget": 2, "terrain_unknown": 1})
        self.assertEqual(case["navigation_passes"], 3)

    def test_empty_and_malformed_events_do_not_crash(self):
        rows = [decision(0, [{"event": "terrain_navigation", "detail": "garbage"},
                             {"event": "other", "detail": "{}"}]), decision(1)]
        case = dnc.analyze_decisions(rows)
        self.assertEqual(case["passes"], 0)
        self.assertEqual(case["rates"]["hold_rate"], 0.0)

    def test_same_tick_platoons_are_separate_passes(self):
        a = [nav_event([entry(1, "selected", 0)], searches=32)]
        b = [nav_event([entry(2, "search_deferred")], searches=32)]
        case = dnc.analyze_decisions([decision(0, platoons={"1": a, "2": b})])
        self.assertEqual(case["navigation_passes"], 2)
        self.assertEqual(case["totals"]["budget_exhausted_passes"], 1)
        self.assertEqual(case["totals"]["budget_reached_passes"], 2)

    def test_scope_flags_across_32_to_128(self):
        for count, bucket, scope in ((32, "<=32", True), (33, "33-64", True), (128, "97-128", True),
                                     (129, ">128", False), (31, "<=32", False)):
            rows = [decision(0, [nav_event([entry(u, "cached", 0) for u in range(count)])])]
            case = dnc.analyze_decisions(rows)
            self.assertEqual((case["size_bucket"], case["in_scope"]), (bucket, scope), count)


class FileTests(unittest.TestCase):
    def test_paths_json_jsonl_gz_directory_and_skips(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "a.json").write_text(json.dumps({"name": "named", "decisions": starved_force(40)}))
            (root / "b.jsonl").write_text("\n".join(json.dumps(r) for r in starved_force(36)) + "\n")
            with gzip.open(root / "c.json.gz", "wt", encoding="utf-8") as handle:
                json.dump(starved_force(50), handle)
            (root / "manifest.json").write_text(json.dumps({"seed": 1}))
            (root / "broken.json").write_text("{nope")
            report = dnc.analyze_paths([root])
            names = sorted(c["name"] for c in report["cases"])
            self.assertEqual(names, ["b", "c.json", "named"])
            self.assertEqual({c["unit_count"] for c in report["cases"]}, {40, 36, 50})
            reasons = {Path(s["path"]).name: s["reason"] for s in report["skipped"]}
            self.assertIn("no terrain_navigation", reasons["manifest.json"])
            self.assertIn("unreadable", reasons["broken.json"])
            self.assertEqual(len(report["cases"]), 3)

    def test_cli_writes_json_and_prints_table(self):
        with tempfile.TemporaryDirectory() as tmp:
            trace = Path(tmp) / "t.json"
            trace.write_text(json.dumps(starved_force(80)))
            out = Path(tmp) / "out.json"
            buffer = io.StringIO()
            with contextlib.redirect_stdout(buffer):
                code = dnc.main([str(trace), "--json", str(out), "--no-per-pass", "--cap", "32"])
            self.assertEqual(code, 0)
            self.assertIn("ach-navigation-congestion-v1", buffer.getvalue())
            self.assertIn("   80 ", buffer.getvalue())
            data = json.loads(out.read_text())
            self.assertEqual(data["format"], dnc.FORMAT)
            self.assertNotIn("per_pass", data["cases"][0])
            self.assertEqual(data["cases"][0]["totals"]["search_deferred"], 48 * 3)

    def test_cli_rejects_bad_range(self):
        with self.assertRaises(SystemExit):
            with contextlib.redirect_stderr(io.StringIO()):
                dnc.main(["x", "--min-units", "10", "--max-units", "5"])


if __name__ == "__main__":
    unittest.main()
