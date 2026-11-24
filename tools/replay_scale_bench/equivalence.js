"use strict";
/* ACH-1288 reference-vs-candidate equivalence check.
 *
 * Runs the viewer with and without the integrated caches over the same seeded
 * workload and the same scripted interaction. Compares, step by step:
 *   - a SHA-256 over every canvas call (method and arguments, including property sets) => identical
 *     draw-call streams, hence identical pixels for any canvas implementation;
 *   - the app tick, the sampled world-frame tick (native-tick selection) and the latest frame <= tick;
 *   - hit-test outcomes (announcement text and the selection panel) for a grid of click positions;
 *   - the text/class tree of every rendered panel.
 * Stub canvas is not a rasteriser: call-stream equality is the equivalence claim, not a pixel diff.
 */
const crypto = require("node:crypto");
const path = require("node:path");
const W = require("./workload.js");
const { loadViewer, VIEWER } = require("./viewer_harness.js");
const { reference } = require("./patched_app.js");
const Model = require(path.join(VIEWER, "model.js"));

const PANELS = ["hierarchy", "selection-detail", "mission-detail", "event-list", "actor-metrics", "team-objectives-detail",
  "clock", "map-time", "map-zoom", "feature-status", "announcement", "sample-state", "event-count"];

function dump(el) {
  let out = `${el.tagName}.${el.className}|${el.hidden}|${el.disabled}|${el.textContent}|${JSON.stringify(el.dataset)}`;
  for (const child of el.children) out += `(${dump(child)})`;
  return out;
}
const argText = a => typeof a === "number" ? (Number.isFinite(a) ? a : String(a)) : typeof a === "string" ? a : Array.isArray(a) ? JSON.stringify(a) : `[${typeof a}]`;

function runScenario(text, params, appTransform) {
  let hasher = crypto.createHash("sha256");
  const records = [];
  const sink = (name, args) => { hasher.update(name + "(" + args.map(argText).join(",") + ")"); };
  const map = { x: params.map || W.DEFAULTS.map, z: params.map || W.DEFAULTS.map };
  const h = loadViewer(text, W.iconBundle(), { map, sink, appTransform, instrument: false });
  const data = JSON.parse(text), frames = data.frames;
  const record = label => {
    const state = h.inspector.state();
    const latest = frames[Model.before(frames, state.tick) - 1] || frames[0];
    records.push({ label, tick: state.tick, frame: state.frame.tick, latest: latest.tick, draw: hasher.digest("hex"),
      panels: crypto.createHash("sha256").update(PANELS.map(id => dump(h.get(id))).join("\n")).digest("hex"),
      announce: h.get("announcement").textContent });
    hasher = crypto.createHash("sha256");
  };
  record("init");
  const ticks = [0, data.final_tick, Math.floor(data.final_tick / 2), Math.floor(data.final_tick / 3) + 7, data.final_tick - 1].filter(t => t >= 0);
  const modes = [["side0"], ["side1"], ["referee", 0], ["referee", 1]];
  for (const [mode, side] of modes) {
    h.setMode(mode, side); record(`mode ${mode} ${side ?? ""}`);
    for (const t of ticks) { h.seek(t); record(`seek ${t}`); }
    h.wheel(-240, 300, 300); record("zoom"); h.pan(37, -21); record("pan"); h.wheel(-480, 900, 200); record("zoom2");
    // Hit-test grid against the current camera: every visible unit and contact plus offsets and empty space.
    const state = h.inspector.state();
    const items = [...state.units, ...state.contacts, ...(state.features ? state.features.present : [])].slice(0, 80);
    for (const item of items) {
      const p = h.screenOf(item.position);
      for (const [dx, dy] of [[0, 0], [6, -4], [-13, 9], [17, 17], [30, 0]]) { h.click(p.x + dx, p.y + dy); record(`click ${item.id} ${dx},${dy}`); }
    }
    h.fit(); record("fit");
    const items2 = h.inspector.state().units.slice(0, 40);
    for (const item of items2) { const p = h.screenOf(item.position); h.click(p.x, p.y); record(`fit click ${item.id}`); }
    h.click(2, 2); record("clear");
  }
  // Toggle overlays, platoon selection and terrain mask.
  h.setMode("side0");
  for (const id of ["show-range", "show-missions", "show-health", "show-headings", "show-errors", "show-features"]) {
    h.get(id).checked = !h.get(id).checked; h.get(id).fire("change", {}); record(`toggle ${id}`);
    h.get(id).checked = !h.get(id).checked; h.get(id).fire("change", {});
  }
  const platoon = h.inspector.state().team?.platoons[0];
  if (platoon) { h.get("platoon-select").fire("change", { target: { value: platoon.id } }); record(`platoon ${platoon.id}`); h.get("platoon-select").fire("change", { target: { value: "" } }); }
  h.get("movement-class").value = "bot"; h.get("movement-class").fire("change", {}); record("mask bot");
  // Sustained playback: tick sequence and per-frame draw streams.
  h.setMode("referee", 0); h.get("speed").value = "4"; h.seek(0); record("pre-play");
  h.play();
  for (let i = 0; i < 40; i++) { h.animate(1, 1000 / 60); record(`play ${i}`); }
  return records;
}

function compare(params, candidateTransform) {
  const text = W.generateJson(params);
  const ref = runScenario(text, params, reference);
  const cand = runScenario(text, params, candidateTransform);
  if (ref.length !== cand.length) return { equal: false, steps: ref.length, difference: `step count ${ref.length} vs ${cand.length}` };
  for (let i = 0; i < ref.length; i++) {
    if (JSON.stringify(ref[i]) !== JSON.stringify(cand[i])) return { equal: false, steps: ref.length, difference: `step ${i} (${ref[i].label}) differs`, ref: ref[i], cand: cand[i] };
  }
  // Native-tick selection: the sampled frame is always the latest recorded frame at or before the tick.
  const native = cand.every(r => r.frame === r.latest);
  const distinct = new Set(ref.map(r => r.draw)).size;
  return { equal: true, steps: ref.length, native_tick_selection: native, distinct_draw_streams: distinct };
}

const CASES = {
  legacy: { seed: 11, units_per_side: 14, buildings: 5, contacts: 6, launches: 3, frames: 9, stride: 30, terrain: 16, features: 6, platoons: 0, map: 2048 },
  team: { seed: 12, units_per_side: 18, buildings: 4, contacts: 5, launches: 4, frames: 8, stride: 25, terrain: 12, features: 4, platoons: 3, map: 4096, operations_per_decision: 2 },
  single: { seed: 13, units_per_side: 1, buildings: 0, contacts: 0, launches: 0, frames: 2, stride: 30, terrain: 4, features: 0, platoons: 1, map: 512 },
};

module.exports = { compare, runScenario, CASES };

if (require.main === module) {
  const mutations = {
    "--mutate": ["refereeContexts?.tick !== tick", "refereeContexts === null"],
    "--mutate-initial-side": ["initialSnapshots[side]", "initialSnapshots[0]"],
    "--mutate-assignment-reset": ["    assignmentIndex = null;", ""],
  };
  const mutation = mutations[process.argv[2]];
  if (process.argv[2] && !mutation) throw new Error(`Unknown equivalence option ${process.argv[2]}`);
  const candidate = mutation ? source => source.replaceAll(...mutation) : undefined;
  const summary = {};
  for (const [name, params] of Object.entries(CASES)) {
    const result = compare(params, candidate);
    summary[name] = { equal: result.equal, steps: result.steps, native_tick_selection: result.native_tick_selection, distinct_draw_streams: result.distinct_draw_streams, difference: result.difference };
  }
  console.log(JSON.stringify(summary));
  process.exitCode = Object.values(summary).every(r => r.equal) === !mutation ? 0 : 1;
}
