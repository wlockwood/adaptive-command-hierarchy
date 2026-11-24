"use strict";
/* Average repeated bench.js reports and print bounded markdown tables.
 *   node summarize.js --ref a.json,b.json [--patched c.json,d.json] [--json out.json] [--tables parse,render,compare]
 * Counts are identical across runs; timings are averaged (run-to-run spread is printed as max/min ratio). */
const fs = require("node:fs");

function load(list) { return list.split(",").map(file => JSON.parse(fs.readFileSync(file, "utf8"))); }
function average(runs) {
  const out = [];
  runs[0].results.forEach((point, index) => {
    const row = { dim: point.dim, value: point.value };
    for (const key of Object.keys(point)) {
      if (["dim", "value", "params"].includes(key)) continue;
      const values = runs.map(r => r.results[index][key]).filter(v => typeof v === "number");
      row[key] = values.length ? Math.round(values.reduce((a, b) => a + b, 0) / values.length * 1000) / 1000 : point[key];
      if (values.length > 1 && key.endsWith("_ms")) row[`${key}__spread`] = Math.round(Math.max(...values) / Math.max(1e-9, Math.min(...values)) * 100) / 100;
    }
    out.push(row);
  });
  return out;
}
const fmt = v => typeof v === "number" ? (Math.abs(v) >= 100 ? v.toFixed(0) : Math.abs(v) >= 10 ? v.toFixed(1) : v.toFixed(2)) : String(v ?? "");
function table(title, rows, cols) {
  const lines = [`**${title}**`, "", `| dim | value | ${cols.join(" | ")} |`, `| --- | ---: | ${cols.map(() => "---:").join(" | ")} |`];
  for (const r of rows) lines.push(`| ${r.dim} | ${r.value} | ${cols.map(c => fmt(r[c])).join(" | ")} |`);
  return lines.join("\n");
}

const args = process.argv.slice(2), opt = {};
for (let i = 0; i < args.length; i += 2) opt[args[i].slice(2)] = args[i + 1];
const refRuns = load(opt.ref), ref = average(refRuns);
const patched = opt.patched ? average(load(opt.patched)) : null;
const parts = [];
const sets = {
  parse: ["json_mb", "parse_ms", "prepare_ms", "heap_parse_mb", "heap_viewer_mb", "frame_lookup_ns", "snapshot_side_ms", "viewer_init_ms"],
  render: ["render_ms", "render_dom_nodes", "render_draw_calls", "draw_ms", "draw_calls", "draw_zoomed_calls", "zoom_event_ms", "pan_event_ms"],
  interact: ["click_ms", "hit_targets", "pick_loop_us", "referee_render_ms", "referee_draw_ms", "playback_frame_ms", "playback_p95_ms", "terrain_rebuild_ms"],
};
for (const name of (opt.tables || "parse,render,interact").split(",")) {
  if (sets[name]) parts.push(table(`${name} (reference viewer, mean of ${refRuns.length} runs)`, ref, sets[name]));
}
if (patched) {
  const cols = ["draw_ms", "zoom_event_ms", "click_ms", "referee_draw_ms", "render_ms", "playback_frame_ms"];
  const rows = ref.map((r, i) => ({ dim: r.dim, value: r.value, ...Object.fromEntries(cols.map(c => [c, `${fmt(r[c])} > ${fmt(patched[i][c])}`])) }));
  parts.push(table("reference > patched (ms, mean of runs)", rows.filter(r => ["platoons", "units_per_side"].includes(r.dim)), cols));
}
if (opt.json) {
  const compact = { environment: refRuns[0].environment, runs: refRuns.length, reference: ref, patched };
  const text = JSON.stringify(compact);
  if (text.length > 250000) throw new Error("summary exceeds bound");
  fs.writeFileSync(opt.json, text);
}
process.stdout.write(parts.join("\n\n") + "\n");
