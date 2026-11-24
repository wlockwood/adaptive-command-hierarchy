"""Focused offline tests. Run: python -B -m unittest discover -s tools -p test_engagement_order_metrics.py"""
from __future__ import annotations

from contextlib import redirect_stdout
import hashlib
import importlib.util
import io
import json
from pathlib import Path
import tempfile
import sys
from contextlib import redirect_stderr
import unittest

if str(Path(__file__).resolve().parent) not in sys.path:
    sys.path.insert(0, str(Path(__file__).resolve().parent))

SPEC = importlib.util.spec_from_file_location("metrics", Path(__file__).with_name("engagement-order-metrics.py"))
metrics = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(metrics)

CATALOG = {"pawn": {"metal_cost": 54.0}, "rock": {"metal_cost": 120.0}, "foe": {"metal_cost": 10.0}}


def unit(uid, definition, x, rng, shots=0, health=100.0):
    shots_val = list(shots) if isinstance(shots, (list, tuple)) else ([shots] if shots is not None else None)
    row = dict(id=uid, definition=definition, health=health, range=rng, position={"x": x, "z": 0.0})
    if shots_val is not None:
        row["shots_fired"] = shots_val
    return row


def frame(own, foes, tick=None, contacts=None, referee_own=None):
    actor0 = {"side": 0, "units": own}
    if contacts is not None:
        actor0["contacts"] = contacts
    out = {"actors": [actor0, {"side": 1, "units": foes}]}
    if tick is not None:
        out["tick"] = tick
    if referee_own is not None:
        out["referee"] = {"units": [{**u, "side": 0} for u in referee_own]}
    return out


def replay(frames, losses=0, final_tick=None, sample_stride=None):
    out = {
        "frames": frames,
        "final_tick": (frames[-1]["tick"] if frames and "tick" in frames[-1] else len(frames) - 1) if final_tick is None else final_tick,
        "summary": {"outcomes": [{"side": 0, "success": True, "losses": losses}]},
    }
    if sample_stride is not None:
        out["sample_stride"] = sample_stride
    return out


class EngagementOrderMetrics(unittest.TestCase):
    def test_absence_without_current_referee_evidence_does_not_prove_death(self):
        p = unit("p", "pawn", 0.0, 180.0)
        for first_referee in (None, [p]):
            frames = [frame([p], [], tick=0, referee_own=first_referee), frame([], [], tick=10)]
            out = metrics.analyze(replay(frames), CATALOG)
            self.assertIsNone(out["units"]["p"]["died"])
            self.assertIsNone(out["metal_lost"])

    def test_unsampled_exposure_can_occur_between_two_unexposed_samples(self):
        out = metrics._exposure_bounds([0, 10], [False, False], [0, 10])
        self.assertEqual(out["min_ticks"], 0)
        self.assertEqual(out["max_ticks"], 9)

    def test_missing_presence_is_unknown_for_exposure_upper_bound(self):
        self.assertEqual(metrics._exposure_bounds([0], [False], [0, 10])['max_ticks'], 10)

    def test_first_event_bounds_do_not_assume_continuity_or_missing_shot_counters(self):
        p0 = unit('p', 'pawn', 0., 180., shots=0)
        pm = unit('p', 'pawn', 0., 180., shots=None)
        p1 = unit('p', 'pawn', 150., 180., shots=1)
        foe = unit('f', 'foe', 200., 100.)
        out = metrics.analyze(replay([frame([p0], [foe], tick=0),
              frame([pm], [foe], tick=10), frame([p1], [foe], tick=20)]), CATALOG)
        self.assertEqual(out['units']['p']['first_shot_bounds']['after_tick'], 0)
        # Exposure may have occurred briefly between the earlier unexposed samples.
        self.assertEqual(out['units']['p']['first_exposed_bounds']['after_tick'], 0)

    def test_later_referee_death_uses_latest_confirmed_alive_bound(self):
        p = unit("p", "pawn", 0.0, 180.0)
        frames = [frame([p], [], tick=0), frame([], [], tick=10, referee_own=[p]),
                  frame([], [], tick=20, referee_own=[])]
        out = metrics.analyze(replay(frames), CATALOG)
        self.assertEqual(out["units"]["p"]["died_bounds"],
                         {"after_tick": 10, "by_tick": 20, "exact": False})
        self.assertEqual(out["units"]["p"]["last_seen_tick"], 0)
        self.assertEqual(out["metal_lost"], 54.0)

    def test_short_unit_exposed_before_long_fire_and_death_are_counted_with_legacy_timebase_label(self):
        foe = unit("f", "foe", 200.0, 100.0)
        frames = [
            frame([unit("p", "pawn", 0.0, 180.0), unit("r", "rock", -500.0, 475.0)], [foe]),
            frame([unit("p", "pawn", 150.0, 180.0), unit("r", "rock", -400.0, 475.0)], [foe]),
            frame([unit("p", "pawn", 150.0, 180.0), unit("r", "rock", -300.0, 475.0)], [foe]),
            frame([unit("r", "rock", -200.0, 475.0, shots=1)], [foe], referee_own=[]),
        ]
        out = metrics.analyze(replay(frames, losses=1), CATALOG)
        self.assertEqual(out["schema"], metrics.SCHEMA)
        self.assertEqual(out["timebase"], "legacy_frame_index")
        self.assertEqual(out["first_long_fire"], 3)
        self.assertEqual(out["first_short_exposure"], 1)
        self.assertEqual(out["short_exposed_ticks_before_long_fire"], 2)
        self.assertEqual(out["metal_lost"], 54.0)
        self.assertEqual(out["units"]["p"]["died"], 3)
        self.assertIsNone(out["units"]["r"]["died"])
        with self.assertRaisesRegex(ValueError, "legacy_frame_index"):
            metrics.analyze(replay(frames, losses=1), CATALOG, allow_legacy_index=False)

    def test_missing_cost_leaves_metal_unknown_not_zero(self):
        frames = [frame([unit("x", "mystery", 0.0, 10.0)], []), frame([], [], referee_own=[])]
        self.assertIsNone(metrics.analyze(replay(frames), {})["metal_lost"])

    def test_no_long_range_fire_counts_all_short_exposure(self):
        foe = unit("f", "foe", 100.0, 150.0)
        frames = [frame([unit("p", "pawn", 0.0, 180.0)], [foe])] * 3
        out = metrics.analyze(replay(frames), CATALOG)
        self.assertIsNone(out["first_long_fire"])
        self.assertEqual(out["short_exposed_ticks_before_long_fire"], 3)

    def test_native_tick_nonuniform_stride_and_terminal_frame_replace_frame_indices(self):
        foe = unit("f", "foe", 200.0, 100.0)
        frames = [
            frame([unit("p", "pawn", 0.0, 180.0), unit("r", "rock", -500.0, 475.0)], [foe], tick=0),
            frame([unit("p", "pawn", 150.0, 180.0), unit("r", "rock", -400.0, 475.0)], [foe], tick=10),
            frame([unit("p", "pawn", 150.0, 180.0), unit("r", "rock", -300.0, 475.0)], [foe], tick=20),
            frame([unit("r", "rock", -200.0, 475.0, shots=1)], [foe], tick=25, referee_own=[]),
        ]
        out = metrics.analyze(replay(frames, losses=1, sample_stride=10), CATALOG)
        self.assertEqual(out["timebase"], "native_tick")
        self.assertEqual(out["sample_stride"], 10)
        self.assertEqual(out["final_tick"], 25)
        self.assertEqual(out["first_short_exposure"], 10)
        self.assertEqual(out["first_short_exposure_bounds"], {"after_tick": 0, "by_tick": 10, "exact": False})
        self.assertEqual(out["first_long_fire"], 25)
        self.assertEqual(out["first_long_fire_bounds"], {"after_tick": 20, "by_tick": 25, "exact": False})
        self.assertEqual(out["short_exposed_samples_before_long_fire"], 2)
        self.assertEqual(out["short_exposed_ticks_before_long_fire"], 20)
        self.assertEqual(
            out["short_exposed_ticks_before_long_fire_bounds"],
            {"min": 2, "max": 24, "approx": 20, "method": "backward_hold"},
        )
        self.assertEqual(out["units"]["p"]["died"], 25)
        self.assertEqual(out["units"]["p"]["died_bounds"], {"after_tick": 20, "by_tick": 25, "exact": False})

    def test_late_spawned_reinforcements_are_discovered_and_not_marked_dead_at_start(self):
        foe = unit("f", "foe", 200.0, 100.0)
        frames = [
            frame([unit("p1", "pawn", 0.0, 180.0)], [foe], tick=0),
            frame([unit("p1", "pawn", 0.0, 180.0), unit("r_late", "rock", 150.0, 475.0, shots=[0, 0])], [foe], tick=10),
            frame([unit("p1", "pawn", 0.0, 180.0), unit("r_late", "rock", 150.0, 475.0, shots=[1, 2])], [foe], tick=20),
        ]
        out = metrics.analyze(replay(frames, losses=0, sample_stride=10), CATALOG)
        self.assertIn("r_late", out["units"])
        late = out["units"]["r_late"]
        self.assertTrue(late["spawned_after_start"])
        self.assertEqual(late["first_seen_tick"], 10)
        self.assertEqual(late["last_seen_tick"], 20)
        self.assertIsNone(late["died"])
        self.assertEqual(late["first_shot"], 20)
        self.assertEqual(late["mount_count"], 2)
        self.assertEqual(late["shots_by_mount"], [1, 2])
        self.assertEqual(late["shots_launched"], 3)
        self.assertEqual(out["first_long_fire"], 20)
        self.assertEqual(out["metal_lost"], 0.0)

    def test_duplicate_nonmonotonic_and_mixed_ticks_are_refused(self):
        frames_dup = [frame([], [], tick=0), frame([], [], tick=10), frame([], [], tick=10)]
        with self.assertRaisesRegex(ValueError, "duplicate"):
            metrics.analyze(replay(frames_dup), CATALOG)

        frames_dec = [frame([], [], tick=0), frame([], [], tick=20), frame([], [], tick=10)]
        with self.assertRaisesRegex(ValueError, "nonmonotonic"):
            metrics.analyze(replay(frames_dec), CATALOG)

        frames_mix = [frame([], [], tick=0), frame([], [])]
        with self.assertRaisesRegex(ValueError, "mixed timebase"):
            metrics.analyze(replay(frames_mix), CATALOG)

    def test_sensor_only_disappearance_and_removed_contacts_are_not_counted_as_deaths(self):
        p = unit("p", "pawn", 0.0, 180.0, shots=None, health=100.0)
        p_dmg = unit("p", "pawn", 0.0, 180.0, shots=None, health=65.0)
        p_reappear = unit("p", "pawn", 0.0, 180.0, shots=None, health=65.0)
        g = unit("g", "rock", -300.0, 475.0, shots=[0, 1], health=100.0)
        g_ref = unit("g", "rock", -300.0, 475.0, shots=[0, 1], health=100.0)
        frames = [
            frame([p, g], [], tick=0, contacts=[{"id": "c1"}], referee_own=[p, g_ref]),
            frame([p_dmg], [], tick=5, contacts=[], referee_own=[p_dmg, g_ref]),
            frame([p_reappear], [], tick=10, contacts=[], referee_own=[p_reappear, g_ref]),
        ]
        # Also exercise temporary absence + reappearance on a separate unit.
        frames[0]["actors"][0]["units"].append(unit("temp", "pawn", 10.0, 180.0, shots=None, health=80.0))
        frames[0]["referee"]["units"].append({**unit("temp", "pawn", 10.0, 180.0, shots=None, health=80.0), "side": 0})
        frames[2]["actors"][0]["units"].append(unit("temp", "pawn", 10.0, 180.0, shots=None, health=80.0))
        frames[2]["referee"]["units"].append({**unit("temp", "pawn", 10.0, 180.0, shots=None, health=80.0), "side": 0})

        out = metrics.analyze(replay(frames, losses=0, sample_stride=5), CATALOG)
        self.assertIsNone(out["units"]["g"]["died"])
        self.assertEqual(out["units"]["g"]["status"], "sensor_only_disappearance")
        self.assertIsNone(out["units"]["temp"]["died"])
        self.assertEqual(out["units"]["temp"]["status"], "reappeared_alive_at_end")
        self.assertEqual(out["metal_lost"], 0.0)
        self.assertEqual(len(out["removed_contacts"]), 1)
        self.assertEqual(out["removed_contacts"][0]["contact_id"], "c1")
        # Shots, damage, and hits stay distinct; absent shots_fired stays None.
        self.assertIsNone(out["units"]["p"]["shots_launched"])
        self.assertEqual(out["units"]["p"]["observed_damage_taken"], 35.0)
        self.assertIsNone(out["units"]["p"]["confirmed_hits"])
        self.assertIsNone(out["confirmed_hits"])
        self.assertEqual(out["total_shots_launched"], 1)
        self.assertEqual(out["total_observed_damage_taken"], 35.0)

    def test_cli_refuses_source_paths_aliases_and_existing_outputs(self):
        import os
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            run = root / "run"
            run.mkdir()
            source = run / "replay.json"
            source.write_text(json.dumps(replay([frame([], [], tick=0)])), encoding="utf-8")
            catalog = root / "catalog.json"
            catalog.write_text(json.dumps({"unit_catalog": CATALOG}), encoding="utf-8")
            alias = root / "alias.json"
            os.link(source, alias)
            output = root / "existing.json"
            output.write_text("keep", encoding="utf-8")
            before = {p: p.read_bytes() for p in (source, catalog, alias, output)}
            for target in (source, catalog, alias, run / "new.json", output):
                with self.subTest(target=target), redirect_stdout(io.StringIO()), redirect_stderr(io.StringIO()):
                    rc = metrics.main([str(run), "--catalog", str(catalog), "--output", str(target)])
                    self.assertEqual(rc, 2)
                self.assertEqual({p: p.read_bytes() for p in before}, before)
            with redirect_stdout(io.StringIO()), redirect_stderr(io.StringIO()):
                rc = metrics.main([str(run), "--catalog", str(catalog), "--output", str(output),
                                   "--replace-existing"])
            self.assertEqual(rc, 0)
            self.assertEqual(json.loads(output.read_text())[0]["schema"], metrics.SCHEMA)

    def test_cli_preserves_original_capture_and_writes_versioned_report(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            run_dir = root / "run1"
            run_dir.mkdir()
            cat_path = root / "catalog.json"
            cat_path.write_text(json.dumps({"unit_catalog": CATALOG}), encoding="utf-8")
            rep_path = run_dir / "replay.json"
            frames = [frame([unit("p", "pawn", 0.0, 180.0, shots=[1])], [], tick=0)]
            rep_path.write_text(json.dumps(replay(frames, sample_stride=1)), encoding="utf-8")
            before_hash = hashlib.sha256(rep_path.read_bytes()).hexdigest()

            out_path = root / "report.json"
            buf = io.StringIO()
            with redirect_stdout(buf):
                rc = metrics.main([str(run_dir), "--catalog", str(cat_path), "--output", str(out_path)])
            self.assertEqual(rc, 0)
            after_hash = hashlib.sha256(rep_path.read_bytes()).hexdigest()
            self.assertEqual(before_hash, after_hash)
            written = json.loads(out_path.read_text(encoding="utf-8"))
            self.assertEqual(len(written), 1)
            self.assertEqual(written[0]["schema"], metrics.SCHEMA)
            self.assertEqual(written[0]["timebase"], "native_tick")


if __name__ == "__main__":
    unittest.main()
