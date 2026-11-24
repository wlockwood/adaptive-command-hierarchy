"""ACH-1288 replay scale benchmark: generator, bounded benchmark smoke and equivalence checks.

Runs node scripts under tools/replay_scale_bench/. Nothing here reads real captures, starts Cargo or
native runs, or writes into the viewer sources. The benchmark smoke uses a stub DOM and a
call-counting stub canvas; it says nothing about GPU or real-browser speed.

Run from tools/: python -B -m unittest test_replay_scale_bench
"""
from __future__ import annotations

import hashlib
import json
import shutil
import subprocess
import unittest
from pathlib import Path

TOOLS = Path(__file__).resolve().parent
BENCH = TOOLS / "replay_scale_bench"
REPO = TOOLS.parent
VIEWER = REPO / "crates" / "ach-runner" / "viewer"
NODE = shutil.which("node")


def run_node(*args: str, timeout: int = 120) -> subprocess.CompletedProcess:
    return subprocess.run([NODE, *args], cwd=BENCH, capture_output=True, text=True, timeout=timeout, encoding="utf-8")


def sha(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def generate(**params) -> dict:
    done = run_node("workload.js", json.dumps(params))
    if done.returncode != 0:
        raise RuntimeError(done.stderr.strip().splitlines()[-1] if done.stderr.strip() else "workload failed")
    return json.loads(done.stdout)


@unittest.skipIf(NODE is None, "node is not installed")
class GeneratorTests(unittest.TestCase):
    def test_same_seed_is_byte_identical_and_seed_changes_output(self):
        a = generate(units_per_side=6, frames=5, seed=7)
        b = generate(units_per_side=6, frames=5, seed=7)
        c = generate(units_per_side=6, frames=5, seed=8)
        self.assertEqual(a["sha256_16"], b["sha256_16"])
        self.assertNotEqual(a["sha256_16"], c["sha256_16"])

    def test_dimensions_are_independent(self):
        base = dict(units_per_side=10, buildings=3, contacts=4, frames=6, terrain=8, features=2)
        ref = generate(**base)["counts"]
        self.assertEqual(ref["actor_units_f0"], [13, 13])
        self.assertEqual(ref["referee_units_f0"], 26)
        self.assertEqual(ref["contacts_f0"], [4, 4])
        self.assertEqual(ref["terrain_samples"], 64)
        for key, value, field, expected in [
            ("units_per_side", 1, "actor_units_f0", [4, 4]), ("buildings", 0, "actor_units_f0", [10, 10]),
            ("contacts", 0, "contacts_f0", [0, 0]), ("terrain", 16, "terrain_samples", 256),
            ("frames", 3, "frames", 3), ("features", 5, "features", 5),
        ]:
            counts = generate(**{**base, key: value})["counts"]
            self.assertEqual(counts[field], expected, key)
            for other in ("terrain_samples", "contacts_f0", "features"):
                if other != field:
                    self.assertEqual(counts[other], ref[other], f"{key} must not change {other}")

    def test_size_is_bounded_and_estimate_is_conservative(self):
        small = generate(units_per_side=20, buildings=5, contacts=10, frames=10, terrain=16, platoons=2)
        self.assertLessEqual(small["bytes"], small["estimate"]["bytes_estimate"])
        for oversized in ({"units_per_side": 100000}, {"units_per_side": 2000, "frames": 5000}, {"terrain": 4096}, {"bogus": 1}):
            with self.assertRaises(RuntimeError, msg=str(oversized)):
                generate(**oversized)


@unittest.skipIf(NODE is None, "node is not installed")
class BenchmarkSmokeTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.before = {name: sha(VIEWER / name) for name in ("app.js", "viewport.js", "model.js")}
        done = run_node("--expose-gc", "bench.js", "--profile", "smoke", "--compact", timeout=180)
        if done.returncode != 0:
            raise RuntimeError(done.stderr[-2000:])
        cls.stdout = done.stdout
        cls.report = json.loads(done.stdout)

    def test_viewer_sources_are_untouched(self):
        self.assertEqual(self.before, {name: sha(VIEWER / name) for name in self.before})

    def test_output_is_bounded_and_measurements_are_finite(self):
        self.assertLess(len(self.stdout), 100_000)
        self.assertEqual(self.report["environment"]["canvas"], "call-counting stub (no GPU, no raster)")
        results = self.report["results"]
        self.assertEqual(len(results), 4)
        for point in results:
            for key in ("parse_ms", "prepare_ms", "frame_lookup_ns", "render_ms", "draw_ms", "zoom_event_ms", "pan_event_ms",
                        "click_ms", "playback_frame_ms", "terrain_rebuild_ms", "pick_loop_us"):
                self.assertIsInstance(point[key], (int, float), key)
                self.assertGreaterEqual(point[key], 0, key)

    def test_exact_counts_scale_with_force_and_expose_team_redraw_cost(self):
        by = {(p["dim"], p["value"]): p for p in self.report["results"]}
        one, many = by[("units_per_side", 1)], by[("units_per_side", 24)]
        self.assertGreater(many["draw_calls"], one["draw_calls"])
        self.assertGreater(many["render_dom_nodes"], one["render_dom_nodes"])
        # Draw-call count does not shrink at 32x zoom: off-screen markers are still issued.
        self.assertEqual(many["draw_zoomed_calls"], many["draw_calls"])
        legacy, team = by[("platoons", 0)], by[("platoons", 2)]
        self.assertEqual(legacy["draw_snapshots"], 0)
        self.assertEqual(team["draw_snapshots"], 0)
        self.assertEqual(team["referee_draw_snapshots"], 0)
        reference = run_node("--expose-gc", "bench.js", "--profile", "smoke", "--only", "platoons", "--reference", "--compact")
        self.assertEqual(reference.returncode, 0, reference.stderr)
        reference_team = next(point for point in json.loads(reference.stdout)["results"] if point["value"] == 2)
        self.assertEqual(reference_team["draw_snapshots"], 2)
        self.assertEqual(reference_team["referee_draw_snapshots"], 6)


@unittest.skipIf(NODE is None, "node is not installed")
class EquivalenceTests(unittest.TestCase):
    def test_integrated_caches_match_reference_draw_streams_hits_and_ticks(self):
        done = run_node("equivalence.js", timeout=180)
        self.assertEqual(done.returncode, 0, done.stderr[-1500:])
        summary = json.loads(done.stdout)
        for name, result in summary.items():
            self.assertTrue(result["equal"], f"{name}: {result.get('difference')}")
            self.assertTrue(result["native_tick_selection"], name)
            self.assertGreater(result["distinct_draw_streams"], 20, name)

    def test_cache_mutations_are_detected(self):
        for option in ("--mutate", "--mutate-initial-side", "--mutate-assignment-reset"):
            with self.subTest(option=option):
                done = run_node("equivalence.js", option, timeout=180)
                self.assertEqual(done.returncode, 0, done.stderr[-1500:])
                summary = json.loads(done.stdout)
                self.assertTrue(any(not result["equal"] for result in summary.values()))

    def test_reference_roundtrip_preserves_all_non_cache_changes(self):
        script = """
const { transform, reference } = require('./patched_app.js');
const app = require('node:fs').readFileSync(process.argv[1], 'utf8');
require('node:assert/strict').equal(transform(reference(app)), app);
"""
        done = run_node("-e", script, str(VIEWER / "app.js"))
        self.assertEqual(done.returncode, 0, done.stderr)


if __name__ == "__main__":
    unittest.main()
