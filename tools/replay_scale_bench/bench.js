"use strict";
/* ACH-1288 replay scale benchmark.
 *   node --expose-gc tools/replay_scale_bench/bench.js --profile smoke|sweep [--only dim] [--out file] [--reference]
 * Measures the real viewer JS (read-only) against seeded synthetic workloads using a stub DOM
 * and call-counting stub canvas context. Not a GPU / real-browser measurement.
 */
const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");
const { performance } = require("node:perf_hooks");
const W = require("./workload.js");
const { loadViewer, stats } = require("./viewer_harness.js");
const Model = require(path.join(require("./viewer_harness.js").VIEWER, "model.js"));

const round = (v, d = 3) => (typeof v === "number" && Number.isFinite(v) ? Math.round(v * 10 ** d) / 10 ** d : v);
const mb = bytes => bytes / 1048576;
function heap() { if (global.gc) { global.gc(); global.gc(); } return process.memoryUsage().heapUsed; }

/** Time fn: one warm-up, then repeat until budget or maxReps. Returns stats in ms. */
function bench(fn, { minReps = 3, maxReps = 15, budgetMs = 300 } = {}) {
  fn();
  const samples = []; const start = performance.now();
  while (samples.length < maxReps && (samples.length < minReps || performance.now() - start < budgetMs)) {
    const t = performance.now(); fn(); samples.push(performance.now() - t);
  }
  return stats(samples);
}

/** Verbatim copy of the click loop in app.js (the reference the optimised picker must equal). */
function pickReference(targets, x, z) {
  let nearest = null, distance = 18;
  for (const target of targets) {
    const d = target.distance ? target.distance(x, z) : Math.hypot(target.x - x, target.z - z);
    if (d <= distance) { nearest = target; distance = d; }
  }
  return nearest?.selection || null;
}

function environment() {
  const cpus = os.cpus();
  return { node: process.version, v8: process.versions.v8, platform: `${process.platform} ${os.release()} ${process.arch}`,
    cpu: cpus[0]?.model?.trim(), logical_cpus: cpus.length, total_mem_gb: round(os.totalmem() / 2 ** 30, 1),
    gc_exposed: typeof global.gc === "function", stub_dom: true, canvas: "call-counting stub (no GPU, no raster)",
    date: new Date().toISOString().slice(0, 10) };
}

function measurePoint(params, options = {}) {
  const out = { params };
  const norm = W.normalize(params);
  const t0 = performance.now();
  const text = W.generateJson(params);
  out.gen_ms = round(performance.now() - t0, 1);
  out.json_mb = round(mb(text.length), 3);
  out.estimate_mb = round(mb(W.estimate(params).bytes_estimate), 2);
  const map = { x: norm.map, z: norm.map };

  // ---- parse / prepare / memory (model.js in the main realm) ----
  // Retained heap of the parsed object and of the prepared model: median of 3 gc-settled trials.
  const trials = { parse: [], prepare: [] };
  if (global.gc) for (let i = 0; i < 3; i++) {
    const b = heap(); let o = JSON.parse(text); const a = heap(); let m = Model.prepare(o); const c = heap();
    trials.parse.push(a - b); trials.prepare.push(c - a); o = null; m = null;
  }
  const med = list => list.length ? [...list].sort((x, y) => x - y)[Math.floor(list.length / 2)] : null;
  let parsed = JSON.parse(text);
  out.parse_ms = round(bench(() => { JSON.parse(text); }, { maxReps: 7, budgetMs: 400 }).median, 2);
  let prepared = Model.prepare(parsed);
  out.prepare_ms = round(bench(() => { Model.prepare(parsed); }, { maxReps: 7, budgetMs: 400 }).median, 2);
  out.heap_parse_mb = global.gc ? round(mb(med(trials.parse)), 2) : null;
  out.heap_prepare_mb = global.gc ? round(mb(med(trials.prepare)), 2) : null;

  // ---- frame lookup and snapshots ----
  const ticks = []; for (let i = 0; i < 4096; i++) ticks.push(Math.floor((i * 2654435761 % 1000003) / 1000003 * parsed.final_tick));
  const lookupStart = performance.now(); let sink = 0;
  for (let rep = 0; rep < 10; rep++) for (const t of ticks) sink += Model.before(prepared.frames, t);
  out.frame_lookup_ns = round((performance.now() - lookupStart) * 1e6 / (10 * ticks.length), 1);
  void sink;
  let k = 0;
  out.snapshot_side_ms = round(bench(() => { Model.snapshot(prepared, ticks[k++ % ticks.length], "side0", 0); }).median, 3);
  out.snapshot_referee_ms = round(bench(() => { Model.snapshot(prepared, ticks[k++ % ticks.length], "referee", 0); }).median, 3);
  out.final_events = prepared.sides[0].events.length;
  parsed = null; prepared = null;

  // ---- real viewer under the stub DOM ----
  const heapBeforeViewer = heap();
  const viewerOptions = { map, ...(options.viewer || {}) };
  const h = loadViewer(text, W.iconBundle(), viewerOptions);
  out.viewer_init_ms = round(h.initMs, 2); // JSON.parse + prepare + icons + first render with cold terrain
  const mid = Math.floor(norm.frames / 2) * norm.stride;
  const seekTicks = Array.from({ length: 12 }, (_, i) => Math.round((i + 1) / 13 * (norm.frames - 1)) * norm.stride);

  // render (full app render(): snapshot + all panels + draw)
  let r = 0;
  h.resetCounters();
  const renderStats = bench(() => { h.seek(seekTicks[r++ % seekTicks.length]); }, { maxReps: 12, budgetMs: 500 });
  const renders = renderStats.n + 1;
  out.render_ms = round(renderStats.median, 2); out.render_p95_ms = round(renderStats.p95, 2);
  out.render_dom_nodes = Math.round(h.stats.elements / renders);
  out.render_draw_calls = Math.round(h.ctx.total / renders);
  out.render_snapshots = round(h.calls.snapshot / renders, 2);

  h.seek(mid); h.fit();
  h.resetCounters();
  const drawStats = bench(() => h.wheel(1), { maxReps: 15, budgetMs: 400 });
  out.draw_ms = round(drawStats.median, 2);
  out.draw_calls = Math.round(h.ctx.total / (drawStats.n + 1));
  out.draw_snapshots = round(h.calls.snapshot / (drawStats.n + 1), 2);
  out.draw_share_pct = out.render_ms ? Math.round(100 * out.draw_ms / out.render_ms) : null;

  // visible-unit drawing: one fully zoomed view (units mostly off-screen) vs fit
  for (let i = 0; i < 40; i++) h.wheel(-300, 300, 300);
  const zoomed = h.inspector.viewport().zoom;
  h.resetCounters();
  const zoomedStats = bench(() => h.pan(1, 0), { maxReps: 15, budgetMs: 400 });
  out.draw_zoomed_ms = round(zoomedStats.median, 2);
  out.draw_zoomed_calls = Math.round(h.ctx.total / (zoomedStats.n + 1));
  out.zoom_reached = round(zoomed, 1);
  h.fit();

  // zoom / pan interaction sequence from fit
  const zoomTimes = [], panTimes = [];
  for (let i = 0; i < 24; i++) zoomTimes.push(h.time(() => h.wheel(-120, 200 + i * 10, 300)));
  for (let i = 0; i < 24; i++) panTimes.push(h.time(() => h.pan(20 * (i % 2 ? -1 : 1), 10)));
  for (let i = 0; i < 24; i++) zoomTimes.push(h.time(() => h.wheel(120, 600, 300)));
  const z = stats(zoomTimes), pn = stats(panTimes);
  out.zoom_event_ms = round(z.median, 2); out.zoom_event_p95_ms = round(z.p95, 2);
  out.pan_event_ms = round(pn.median, 2); out.pan_event_p95_ms = round(pn.p95, 2);
  h.fit();

  // hit test: end-to-end click (choose() re-renders hierarchy+selection+draw) and the picker loop alone
  h.seek(mid);
  const state = h.inspector.state();
  const own = state.units.filter(u => u.side === state.side);
  const targetsXY = [...state.units, ...state.contacts].map(item => { const s = h.screenOf(item.position); return { x: s.x, z: s.y, selection: { kind: item.visibility ? "contact" : "unit", id: String(item.id) } }; });
  out.hit_targets = targetsXY.length;
  const probe = own[Math.floor(own.length / 2)];
  const clickAt = probe ? h.screenOf(probe.position) : { x: 10, y: 10 };
  h.resetCounters();
  const clickStats = bench(() => h.click(clickAt.x, clickAt.y), { maxReps: 12, budgetMs: 400 });
  out.click_ms = round(clickStats.median, 2);
  out.click_snapshots = round(h.calls.snapshot / (clickStats.n + 1), 2);
  const picked = probe ? pickReference(targetsXY, clickAt.x, clickAt.y) : null;
  const pickStats = bench(() => { for (let i = 0; i < 200; i++) pickReference(targetsXY, clickAt.x + (i % 7) - 3, clickAt.y + (i % 5) - 2); }, { maxReps: 15, budgetMs: 200 });
  out.pick_loop_us = round(pickStats.median * 1000 / 200, 2);
  out.pick_found = picked ? picked.kind : null;
  h.click(1, 1); // clear selection

  // referee mode (authoritative world: all units, extra snapshots per draw)
  h.setMode("referee", 0);
  h.seek(mid);
  h.resetCounters();
  const refRender = bench(() => { h.seek(seekTicks[r++ % seekTicks.length]); }, { maxReps: 10, budgetMs: 400 });
  out.referee_render_ms = round(refRender.median, 2);
  out.referee_render_snapshots = round(h.calls.snapshot / (refRender.n + 1), 2);
  h.resetCounters();
  const refDraw = bench(() => h.wheel(1), { maxReps: 12, budgetMs: 400 });
  out.referee_draw_ms = round(refDraw.median, 2);
  out.referee_draw_snapshots = round(h.calls.snapshot / (refDraw.n + 1), 2);
  out.referee_draw_calls = Math.round(h.ctx.total / (refDraw.n + 1));
  h.setMode("side0", 0);

  // sustained playback: 4x speed => ~2 ticks per 60 Hz frame; each tick change is a full render()
  h.get("speed").value = "4";
  h.seek(0);
  h.resetCounters();
  h.play();
  const play = h.animate(150, 1000 / 60);
  h.get("play").fire("click", {}); // pause
  const ps = stats(play.frameTimes.slice(1));
  out.playback_frames = ps.n; out.playback_ticks = play.ticks;
  out.playback_frame_ms = round(ps.median, 2); out.playback_p95_ms = round(ps.p95, 2); out.playback_max_ms = round(ps.max, 2);
  out.playback_dom_nodes_per_frame = Math.round(h.stats.elements / Math.max(1, ps.n));
  h.get("speed").value = "1";

  // terrain: rebuild cost when the mask selection changes the raster cache key
  const layerBefore = h.doc.contexts.reduce((a, c) => a + c.total, 0);
  const mc = h.get("movement-class"); mc.value = "bot";
  const terrainMs = h.time(() => mc.fire("change", {}));
  out.terrain_samples = norm.terrain * norm.terrain;
  out.terrain_rebuild_ms = round(terrainMs, 2);
  out.terrain_rebuild_calls = h.doc.contexts.reduce((a, c) => a + c.total, 0) - layerBefore;
  mc.value = ""; mc.fire("change", {});

  // memory growth: 300 renders over the capture; a leak would retain per-render state
  for (let i = 0; i < 300; i++) h.seek(seekTicks[i % seekTicks.length]); // warm up (JIT, caches)
  const settle = heap();
  for (let i = 0; i < 1000; i++) h.seek(seekTicks[i % seekTicks.length]);
  const settled = heap();
  out.heap_viewer_mb = global.gc ? round(mb(settle - heapBeforeViewer), 2) : null;
  out.heap_growth_1000_renders_kb = global.gc ? round((settled - settle) / 1024, 1) : null;
  return out;
}

function main() {
  const args = process.argv.slice(2);
  const opt = { profile: "smoke" };
  for (let i = 0; i < args.length; i++) {
    if (args[i] === "--profile") opt.profile = args[++i];
    else if (args[i] === "--only") opt.only = args[++i].split(",");
    else if (args[i] === "--out") opt.out = args[++i];
    else if (args[i] === "--compact") opt.compact = true;
    else if (args[i] === "--reference") opt.reference = true;
    else if (args[i] === "--patched") opt.reference = false;
    else throw new Error(`unknown argument ${args[i]}`);
  }
  const profiles = JSON.parse(fs.readFileSync(path.join(__dirname, "fixtures", "profiles.json"), "utf8"));
  const profile = profiles[opt.profile];
  if (!profile) throw new Error(`unknown profile ${opt.profile}`);
  const results = [];
  for (const dim of Object.keys(profile.sweeps)) {
    if (opt.only && !opt.only.includes(dim)) continue;
    for (const value of profile.sweeps[dim]) {
      const params = { ...profile.base, ...(profile.sweep_base?.[dim] || {}), [dim]: value };
      const point = measurePoint(params, opt.reference ? { viewer: { appTransform: require("./patched_app.js").reference } } : {});
      results.push({ dim, value, ...point });
      if (!opt.compact) process.stderr.write(`${dim}=${value}: render ${point.render_ms} ms, draw ${point.draw_ms} ms\n`);
    }
  }
  const report = { profile: opt.profile, variant: opt.reference ? "reference (caches removed in memory)" : "integrated viewer", environment: environment(), base: profile.base, results };
  const text = JSON.stringify(report, null, opt.compact ? 0 : 1);
  if (text.length > 400000) throw new Error("benchmark output exceeds bound");
  if (opt.out) fs.writeFileSync(opt.out, text); else process.stdout.write(text + "\n");
}

module.exports = { measurePoint, pickReference, bench, environment };
if (require.main === module) main();
