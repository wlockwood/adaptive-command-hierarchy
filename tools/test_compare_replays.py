#!/usr/bin/env python3
"""Tests for tools/compare_replays.py and embedded viewer comparison JS."""

from __future__ import annotations

import json
import subprocess
import tempfile
import unittest
from pathlib import Path

from compare_replays import (
    REPO_ROOT,
    build_comparison_bundle,
    inspect_pair_compatibility,
    load_replay_json,
    main as compare_main,
    render_comparison_html,
    sample_tick_at_time,
)

FIXTURES_DIR = REPO_ROOT / "tools" / "fixtures" / "compare_replays"


class CompareReplaysTest(unittest.TestCase):
    def test_synchronizes_by_native_time_and_handles_stride_and_early_terminal(self) -> None:
        left = load_replay_json(FIXTURES_DIR / "replay_matched_fast.json")
        right = load_replay_json(FIXTURES_DIR / "replay_matched_slow.json")

        # At t = 2.0s -> tick 60 on both: left samples frame 45 (stride delta 15),
        # right samples frame 0 (missing frame gap 0..120 -> delta 60). Never frame index!
        s_left = sample_tick_at_time(left, 2.0)
        s_right = sample_tick_at_time(right, 2.0)
        self.assertEqual(s_left["native_tick"], 60)
        self.assertEqual(s_left["sampled_frame_tick"], 45)
        self.assertEqual(s_left["stale_ticks"], 15)
        self.assertFalse(s_left["terminated_early"])

        self.assertEqual(s_right["native_tick"], 60)
        self.assertEqual(s_right["sampled_frame_tick"], 0)
        self.assertEqual(s_right["stale_ticks"], 60)
        self.assertFalse(s_right["terminated_early"])

        # At t = 5.0s -> tick 150: left ended early at tick 90 (censored!), right is alive at frame 120.
        t_left = sample_tick_at_time(left, 5.0)
        t_right = sample_tick_at_time(right, 5.0)
        self.assertTrue(t_left["terminated_early"])
        self.assertEqual(t_left["native_tick"], 90)
        self.assertFalse(t_right["terminated_early"])
        self.assertEqual(t_right["native_tick"], 150)
        self.assertEqual(t_right["sampled_frame_tick"], 120)

    def test_detects_matched_vs_unmatched_comparisons_without_picking_winner(self) -> None:
        left = load_replay_json(FIXTURES_DIR / "replay_matched_fast.json")
        right_matched = load_replay_json(FIXTURES_DIR / "replay_matched_slow.json")
        right_unmatched = load_replay_json(FIXTURES_DIR / "replay_unmatched_map.json")

        c_ok = inspect_pair_compatibility(left, right_matched)
        self.assertTrue(c_ok["matched"])
        self.assertEqual(c_ok["status_label"], "MATCHED SCENARIO / SEED PAIR")
        self.assertEqual(c_ok["left"]["policy_label"], "baseline-opening-v1")
        self.assertEqual(c_ok["right"]["bundle_label"], "candidate-ops-v2")
        self.assertIn("never picks a model", c_ok["statistical_claim"])

        c_bad = inspect_pair_compatibility(left, right_unmatched)
        self.assertFalse(c_bad["matched"])
        self.assertEqual(c_bad["status_label"], "UNMATCHED COMPARISON")
        joined = " ".join(c_bad["mismatches"])
        self.assertIn("Scenario differs", joined)
        self.assertIn("Seed differs", joined)
        self.assertIn("Map bounds differ", joined)

        producer_payload = {key: value for key, value in left.items() if key not in {"scenario", "policy_label"}}
        producer_payload["name"] = "recording-one"
        other_recording = {**producer_payload, "name": "recording-two"}
        unverified = inspect_pair_compatibility(producer_payload, other_recording)
        self.assertIsNone(unverified["matched"])
        self.assertIn("Scenario identity unavailable", " ".join(unverified["mismatches"]))

    def test_html_generation_and_node_runtime_verification(self) -> None:
        left = load_replay_json(FIXTURES_DIR / "replay_matched_fast.json")
        right = load_replay_json(FIXTURES_DIR / "replay_matched_slow.json")
        right_unmatched = load_replay_json(FIXTURES_DIR / "replay_unmatched_map.json")

        # XSS/script closing safety check + standalone CLI output check.
        left_xss = json.loads(json.dumps(left))
        left_xss["policy_label"] = "</script><script>alert(1)</script>"
        with tempfile.TemporaryDirectory() as tmp:
            out_html = Path(tmp) / "compare.html"
            rc = compare_main(
                [
                    "--left",
                    str(FIXTURES_DIR / "replay_matched_fast.json"),
                    "--right",
                    str(FIXTURES_DIR / "replay_matched_slow.json"),
                    "--left-label",
                    "reviewer baseline",
                    "--out",
                    str(out_html),
                ]
            )
            self.assertEqual(rc, 0)
            rendered = out_html.read_text(encoding="utf-8")
            self.assertNotIn("https://", rendered)
            self.assertNotIn("http://", rendered)
            self.assertIn("ACHViewport", rendered)
            self.assertIn("ACHModel", rendered)
            self.assertIn("ACHCompare", rendered)

            rendered_xss = render_comparison_html(left_xss, right)
            self.assertNotIn("</script><script>alert(1)</script>", rendered_xss)

            # Verify embedded JS behavior in Node against lightweight DOM/Canvas stubs:
            # tests zoom/pan independence, view switching (referee vs actor), missing frames,
            # early termination censorship, different map bounds & unmatched warning.
            harness = Path(tmp) / "verify_compare.cjs"
            harness.write_text(
                f"""
const assert = require("node:assert/strict");
const fs = require("node:fs");
const vm = require("node:vm");

const htmlText = fs.readFileSync({json.dumps(str(out_html))}, "utf8");
const dataMatch = htmlText.match(/<script id="ach-compare-data" type="application\\/json">([\\s\\S]*?)<\\/script>/);
const scripts = [...htmlText.matchAll(/<script>([\\s\\S]*?)<\\/script>/g)].map(m => m[1]);
assert.equal(scripts.length, 3);

function makeNode(id) {{
  return {{
    id,
    textContent: id === "ach-compare-data" ? dataMatch[1] : "",
    value: id.startsWith("mode-") ? "side0" : "0",
    min: "0", max: "1", step: "0.1",
    className: "",
    width: 640, height: 440,
    listeners: {{}},
    canvasText: [],
    addEventListener(n, fn) {{ this.listeners[n] = fn; }},
    removeEventListener() {{}},
    getBoundingClientRect() {{ return {{ left: 0, top: 0, width: 640, height: 440 }}; }},
    getContext() {{
      const node = this;
      return {{
        clearRect() {{}}, fillRect() {{}}, strokeRect() {{}}, beginPath() {{}},
        arc() {{}}, fill() {{}}, stroke() {{}}, fillText(value) {{ node.canvasText.push(value); }},
      }};
    }},
  }};
}}
const nodes = new Map();
const sandbox = {{
  document: {{
    getElementById(id) {{
      if (!nodes.has(id)) nodes.set(id, makeNode(id));
      return nodes.get(id);
    }},
  }},
  Number, Math, Map, Set, Array, Object, JSON, BigInt, String, Error,
}};
sandbox.globalThis = sandbox;
for (const code of scripts) vm.runInNewContext(code, sandbox);

const api = sandbox.ACHCompare;
let s = api.state();
assert.equal(s.compatibility.matched, true);
assert.match(nodes.get("policy-left").textContent, /reviewer baseline/);
api.seekSeconds(2);
s = api.state();
assert.match(s.left.timingText, /World frame 45.*15 ticks/);
assert.match(s.right.timingText, /World frame 0.*60 ticks/);

// Independent mode switching & time sync across stride/gap and early terminal.
api.setMode("left", "referee");
api.seekSeconds(4.5); // tick 135 -> left ended at 90, right active at 135 (frame 120)
s = api.state();
assert.equal(s.left.snapshot.state.referee, true);
assert.equal(s.right.snapshot.state.referee, false);
assert.equal(s.left.snapshot.terminatedEarly, true);
assert.equal(s.right.snapshot.terminatedEarly, false);
assert.match(s.left.timingText, /ENDED AT/);
assert.ok(nodes.get("canvas-left").canvasText.some(value => /TERMINAL \/ CENSORED/.test(value)));
assert.match(s.right.timingText, /Native tick 135/);

// Independent zoom & pan on left does NOT alter right camera.
const rightCamBefore = JSON.stringify(s.right.camera);
api.zoomStep("left", {{ x: 320, y: 220 }}, -400);
api.panStep("left", 40, -25);
s = api.state();
assert.ok(s.left.camera.zoom > 1.0);
assert.equal(JSON.stringify(s.right.camera), rightCamBefore);

// Loading unmatched map payload updates compatibility banner cleanly with different map bounds.
const unmatched = JSON.parse(fs.readFileSync({json.dumps(str(FIXTURES_DIR / "replay_unmatched_map.json"))}, "utf8"));
const notify = (id, name, values) => nodes.get(id).listeners[name](values);
const fixture = JSON.parse(dataMatch[1]);
(async () => {{
const file = nodes.get("file-right");
await notify("file-right", "change", {{ target: {{ ...file, files: [{{ text: async () => JSON.stringify(unmatched) }}] }} }});
s = api.state();
assert.equal(s.compatibility.matched, false);
assert.equal(s.compatibility.status_label, "UNMATCHED COMPARISON");
assert.equal(s.right.meta.mapSize.x, 1536);
assert.match(nodes.get("compat-badge").textContent, /UNMATCHED COMPARISON/);
notify("mode-right", "change", {{ target: {{ value: "referee1" }} }});
assert.equal(api.state().right.snapshot.state.referee, true);
assert.equal(api.state().right.snapshot.state.side, 1);
const rightCanvas = nodes.get("canvas-right");
notify("canvas-right", "wheel", {{ deltaY: -400, deltaMode: 0, clientX: 320, clientY: 220, preventDefault() {{}} }});
assert.ok(api.state().right.camera.zoom > 1);
notify("reset-cam-right", "click", {{}});
assert.equal(api.state().right.camera.zoom, 1);
api.seekSeconds(0);
const unit = api.state().right.snapshot.state.units[0];
const projection = sandbox.ACHViewport.project(unmatched.map_size, rightCanvas, api.state().right.camera);
notify("canvas-right", "click", {{ clientX: projection.x(unit.position), clientY: projection.z(unit.position) }});
assert.match(nodes.get("selection-right").textContent, new RegExp(`Selected unit #${{unit.id}}`));
await notify("file-right", "change", {{ target: {{ ...file, files: [{{ text: async () => "bad json" }}] }} }});
assert.match(nodes.get("file-error-right").textContent, /Unable to load/);
assert.equal(api.state().right.meta.mapSize.x, 1536);

api.loadPayload("right", {{ ...fixture.right, ticks_per_second: 15 }});
api.seekSeconds(2);
s = api.state();
assert.equal(s.left.snapshot.effectiveTick, 60);
assert.equal(s.right.snapshot.effectiveTick, 30);
api.seekSeconds(3.01);
assert.equal(api.state().left.snapshot.terminatedEarly, true);

for (const [slot, data] of Object.entries({{ left: fixture.left, right: fixture.right }})) {{
  const {{ scenario, policy_label, ...producer }} = data;
  api.loadPayload(slot, {{ ...producer, name: slot }});
}}
assert.equal(api.state().compatibility.matched, null);
assert.match(nodes.get("compat-badge").textContent, /PAIRING UNVERIFIED/);
console.log("NODE_COMPARE_OK");
}})().catch(error => {{ console.error(error); process.exitCode = 1; }});
""",
                encoding="utf-8",
            )
            proc = subprocess.run(
                ["node", str(harness)],
                capture_output=True,
                text=True,
            )
            self.assertEqual(proc.returncode, 0, proc.stderr)
            self.assertIn("NODE_COMPARE_OK", proc.stdout)

    def test_output_cannot_overwrite_input_recording(self) -> None:
        original = (FIXTURES_DIR / "replay_matched_fast.json").read_bytes()
        with tempfile.TemporaryDirectory() as tmp:
            recording = Path(tmp) / "replay.json"
            recording.write_bytes(original)
            with self.assertRaises(SystemExit) as rejected:
                compare_main(["--left", str(recording), "--out", str(recording)])
            self.assertEqual(rejected.exception.code, 2)
            self.assertEqual(recording.read_bytes(), original)


if __name__ == "__main__":
    unittest.main()
