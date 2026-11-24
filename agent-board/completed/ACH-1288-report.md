# ACH-1288 report: replay viewer scale measurements

Status: REVIEW (measured diagnosis plus one verified, unapplied patch). Worker: Claude board_1288.
Nothing under `crates/ach-runner/viewer/` was edited (sha256 prefixes at finish: app.js `11bca4750550c587`,
viewport.js `cb29a5f6e6458837`, model.js `af13a0417af95ac1`, identical to the baseline).

## What was measured, and what the numbers are not

The benchmark loads the real `model.js`, `viewport.js`, `icons.js` and `app.js` in a node `vm` context against a
**stub DOM** and a **call-counting stub canvas** (no rasteriser, no GPU, no layout/style/paint). Timings are node CPU time of
the viewer JavaScript only. Draw-call and DOM-node counts are exact for the executed code. No statement here is a GPU or
real-browser performance claim. Timing noise is large below about 3 ms (identical runs differ by up to about 1.6x, see
`*__spread` keys in the results file), so only large effects and exact counts are conclusions.

Environment: node v22.18.0 (V8 12.4.254.21-node.27), win32 10.0.26300 x64, AMD Ryzen 9 9950X 16-Core (32 logical CPUs), 93.6 GB RAM,
`--expose-gc` for heap figures (heap figures are +/-1 MB noise). Date 2026-11-13.

## Files

- `tools/replay_scale_bench/workload.js` seeded, bounded synthetic payload generator (viewer payload shape).
- `tools/replay_scale_bench/viewer_harness.js` stub DOM + stub canvas; runs the real viewer scripts read-only.
- `tools/replay_scale_bench/bench.js`, `fixtures/profiles.json`, `summarize.js` the sweep, its profiles and the table builder.
- `tools/replay_scale_bench/equivalence.js`, `patched_app.js`, `make_patch.js` reference-vs-candidate checker, the candidate as exact in-memory edits, patch emitter.
- `tools/replay_scale_bench/results_2026-11-13.json` mean of 2 full sweeps for the reference viewer and for the patched variant (136 KB).
- `tools/test_replay_scale_bench.py` 9 unittest cases. `agent-board/ACH-1288-viewer.patch` the proposed app.js change (not applied).

## Repeatable workloads

`workload.js` takes independent integer parameters: `units_per_side` (mobile units per side), `buildings` (extra static structures per side),
`contacts` (legal contacts per side per frame), `launches` (units per side per frame whose `shots_fired` counter increases and an
opposing unit loses HP; the payload has no projectile entities, so this is the launch-halo and damage-pulse load), `frames` and
`stride` (capture length), `terrain` (terrain x terrain height samples), `features`, `platoons` (0 = legacy records, N = team records with
N platoon missions), `events_per_decision`, `operations_per_decision`, `decision_every`, `metal_nodes`, `map`, `seed`.
Output is a pure function of the parameters (mulberry32). About 8 percent of mobile units are destroyed at seeded frames and unit 0 always dies mid-capture
(so the "protect target absent now" path runs); missions move and change revision. Bounds: per-parameter caps (units 2000, contacts 2000,
frames 5000, terrain 1024) plus an up-front estimate refused above 2.5M unit samples or 48 MB; the estimate was conservative (equal to or above the actual size) in every point run.
Generator and benchmark output are printed bounded (sweep report 70 KB per run).

Sweep (`fixtures/profiles.json`, profile `sweep`): base 50 units + 10 buildings per side, 20 contacts, 5 launches, 100 frames, 128x128 terrain.
Each dimension varied alone: units_per_side 1,10,50,100,200,400,800; buildings 0..400; contacts 0..800; launches 0..100; terrain 8..512 per edge
(64 to 262,144 samples); frames 2..2000; features 0..800; platoons 0,2,8,32 (200 units per side). The units, buildings and platoons rows use 30 frames and the
frames row uses 10 units, so that no point exceeds the size bound; the table shows which. Operations per point: JSON.parse, `ACHModel.prepare`, frame lookup,
snapshot, viewer init (parse + prepare + first render + cold terrain), full `render()` over 12 ticks, draw-only redraw (a no-op wheel event), a 32x zoomed
redraw, 24 zoom-in / 24 pan / 24 zoom-out events, a click end to end and the picker loop alone, referee-mode render/redraw, 150 playback frames at 4x speed, terrain
rebuild by mask change, heap retention and 1000-render heap growth.

## Results (reference viewer, mean of 2 sweeps; ms unless stated; stub DOM and stub canvas)

Scaling summary, one dimension at a time, other parameters at base:

| Operation | Behaviour measured |
| --- | --- |
| JSON parse | about 4.7 ms per MB of payload: 1.8 ms (0.6 MB), 26 ms (5.8 MB, 200 units), 103 ms (21.8 MB, 800 units), 118 ms (29 MB, 2000 frames) |
| `prepare` | about 0.7 ms per MB: 5 ms at 5.8 MB, 16 ms at 21.8 MB, 35 ms at 29 MB; 21 ms at 512x512 terrain (validation of 262k samples) |
| Frame lookup (`before`) | 20 to 100 ns per lookup at every size; not a cost |
| Snapshot | 0.03 ms (1 unit) to 2.8 ms (800 units per side); about 3.4 microseconds per unit; unaffected by capture length (0.01 to 0.08 ms from 2 to 2000 frames) |
| Heap | parsed object about 1.5x payload; viewer total about 1.8x: 39 MB at 800 units per side, 54 MB at 2000 frames. No retention across 1000 renders beyond noise (+/-0.3 MB) |
| Full `render()` (everything incl. panels) | 0.7 ms (1 unit) to 11.6 ms (800 units per side), 6.0 ms (800 contacts), 6.2 ms (400 buildings); 1.4 ms at 2000 frames (event list) |
| Canvas redraw (`draw()`) = every zoom, pan, toggle and hit | 0.16 ms (1 unit) to about 3 ms (800 per side); 3.0 ms at 800 contacts; 12 stub canvas calls per unit; 19,031 calls at 800 per side plus 10 buildings |
| Terrain | no per-frame cost (cached raster). Cold build on load or on toggling shading, contours or mask: 3 ms (32x32), 47 ms (128x128), 129 ms (256x256), 500 ms (512x512 = 262,144 samples; viewer init 705 ms), roughly 1.9 microseconds per sample in stub, 572k canvas calls at 512x512 |
| Capture length | only parse, prepare and heap grow (about linear). Redraw is flat; render grows slightly with the event list |
| Launches | 0 to 100 per side per frame changes render by under noise (halos are one `arc` each) |
| Neutral features (referee only) | 11 calls per feature: referee redraw 1.5 ms (0) to 3.2 ms (800 features), 12,007 calls |
| Hit test, picker loop | 0.4 microseconds (15 targets), 13 to 19 microseconds (800 targets). A click costs 8 ms at 800 units per side only because `choose()` rebuilds the hierarchy, selection panel and redraws; the pick itself is under 0.3 percent |
| Zoom / pan events | each = one `draw()`; equal to draw time. Draw-call count at 32x zoom is identical to fit zoom at every size (`draw_zoomed_calls` = `draw_calls`): off-screen units are still drawn |
| DOM nodes created per render | about 4.3 per unit (hierarchy buttons): 3,470 per render at 800 units per side, 1,650 at 32 platoons. Cost in a real DOM is **not measured** |
| Sustained playback (4x, per tick change) | mean 9.4 ms, p95 12.4 ms at 800 units per side; 4.3 ms at 400; 0.3 to 1 ms below 100 |

Worst scaling, in order:

1. **Team replays: redraw cost multiplies by the number of platoon missions.** `drawMission()` calls `M.snapshot(prepared, 0, side)` for every mission on every
   `draw()`, so zoom, pan, toggle, hit and playback each pay `platoons` extra snapshots (200 units per side, 30 frames):

   | platoons | 0 | 2 | 8 | 32 |
   | --- | ---: | ---: | ---: | ---: |
   | draw / zoom event (ms) | 1.4 / 0.9 | 4.4 / 5.6 | 13.6 / 13.5 | 72 / 75 |
   | click (ms) | 1.6 | 7.1 | 15.0 | 85 |
   | playback frame mean / p95 (ms) | 1.7 / 2.7 | 5.8 / 8.8 | 13.7 / 20 | 75 / 101 |
   | referee redraw (ms) | 2.8 | 8.3 | 19.3 | 147 |

   Confirmed by exact snapshot counts per draw (2, 8, 32 for P = 2, 8, 32; referee mode adds 2). Larger forces compound it: 800 units per side and 4 platoons,
   render 53 to 70 ms and redraw 46 to 48 ms (over a 16.7 ms frame); 400 units and 8 platoons, render 52 to 62 ms.
2. **Referee-mode redraw rebuilds two full snapshots per `draw()`** when "Missions & rally" is checked (default): 14.4 ms redraw at 800 units per side
   versus about 3 to 5 ms in side mode. Cost is two O(units) snapshots, 2.8 ms each at 800 per side.
3. Per-render DOM rebuild of the unit hierarchy (about 4.3 nodes per unit, whole tree replaced on every tick change), cold terrain build (linear in samples), and
   per-unit draw calls with no viewport culling. These are the unmeasured or deferred candidates below.
4. Parse and prepare are linear in payload size (about 100 ms and 16 ms at 22 MB); fine except at the largest sizes.

## Candidate improvement (verified, not applied): `agent-board/ACH-1288-viewer.patch`

Three memoisations in `app.js`, +20 lines, no new file and no Rust or index change: (1) the tick-0 snapshot used by `drawMission` is built lazily and once per side;
(2) the two referee context snapshots are cached for the current tick; (3) the per-unit `state.team.assignments.find` becomes a first-match Map built once per `draw()`.
It leaves `seek`, `animate`, `step`, sampling, actor knowledge, event lists and every drawing call untouched.

Measured effect (reference > patched, mean of 2 sweeps, ms):

| Case | draw / zoom event | click | referee redraw | render | playback mean |
| --- | --- | --- | --- | --- | --- |
| 200 units, 2 platoons | 4.4 > 1.3 / 5.6 > 1.0 | 7.1 > 2.2 | 8.3 > 2.0 | 8.5 > 3.9 | 5.8 > 2.4 |
| 200 units, 8 platoons | 13.6 > 1.1 / 13.5 > 1.1 | 15.0 > 2.5 | 19.3 > 1.8 | 16.9 > 3.6 | 13.7 > 2.5 |
| 200 units, 32 platoons | 72 > 1.3 / 75 > 1.3 | 85 > 2.7 | 147 > 2.2 | 88 > 5.7 | 75 > 4.2 |
| 800 units, 4 platoons (2 runs) | 46 to 48 > 5 to 6 | 54 to 58 > 9 to 12 | 73 to 71 > 6.6 to 7.0 | 53 to 70 > 15 to 17 | 66 to 57 > 14 to 12 |
| 400 units, 8 platoons (2 runs) | 41 > 2.1 to 3.3 | 30 to 37 > 6 | 62 to 52 > 6 | 33 to 51 > 6.6 to 8 | 36 to 42 > 8 |
| 300 units, 1 platoon (2 runs) | 9 to 13 > 2.6 to 2.7 | 12 to 15 > 3 to 5 | 11 to 19 > 2.4 to 4.7 | 10.5 to 19 > 7 to 8 | 14 to 18 > 5 to 6 |

Non-team, side-mode rows (units, frames, contacts, ...) are unchanged within noise, and the patch should not be sold as helping them. Referee redraw without teams improves
about 2x (14.4 > 7.4 ms at 800 units per side).

### Equivalence evidence (`equivalence.js`, in the unit test)

For three seeded cases (14 units + features, 18 units with 3 platoons and operations, 1 unit and 1 platoon; 130 to 868 steps each) the reference viewer and the candidate
run the same scripted session: all four perspectives, ticks including off-sample ticks and the final tick, wheel zoom, pan, fit, a hit-test grid of five offsets around every
unit, contact and feature (range 30 px, i.e. beyond the 18 px pick radius), overlay toggles, platoon selection, terrain mask, 40 playback frames at 4x. At every step the SHA-256 of
every canvas call (method and arguments, property sets included, all contexts) matches, as do the app tick, the sampled frame tick, the announcement text and a hash of every
rendered panel. `native_tick_selection` was true: the sampled frame tick is always the latest recorded frame at or before the tick. Equal call streams mean equal pixels on any
canvas; this is a call-stream proof, not a pixel diff. Negative control: replacing the cache invalidation with a never-expiring cache (`--mutate`) is detected in all three cases at the
first seek in referee mode.

`git apply --check` of the patch against a scratch copy of the baseline `app.js` (CRLF working-tree text): OK; the applied file equals `patched_app.transform(app.js)` byte for byte
(unit test). The patch is bound to baseline app.js sha256 prefix `11bca4750550c587`; the test skips if app.js changes.

## Not implemented, and why

- **Picker spatial index:** not justified. The picker loop is 13 to 19 microseconds at about 800 targets.
- **Viewport culling of units/contacts:** draw calls do not shrink when zoomed, but the stub redraw is 3 to 5 ms at 800 per side, below the 16.7 ms budget. Any cull needs a margin covering
  labels, health bars, error circles and halos and must keep selected units drawn, and its benefit depends on real canvas costs I cannot measure here. Left as a candidate for a browser measurement.
- **Hierarchy DOM rebuild:** about 4.3 nodes per unit on every tick change is the largest unmeasured risk (style/layout cost in a real DOM). Keyed diffing, or rebuilding only when membership or
  selection changed, must not hide units or events. Needs a browser measurement first.
- **Terrain cold build:** linear in samples (500 ms at 262k stub, more on a real canvas), paid on load and on terrain toggles only. Candidate is pixel-buffer fill, which needs a pixel-equivalence test in a real browser.
- Nothing reduces actor knowledge, hides events, changes replay sampling or simulation ticks.

## Commands and results

- `cd tools && python -B -m unittest test_replay_scale_bench` : Ran 9 tests, OK (about 8.3 s). Covers byte-identical seeded generation, independent dimensions, size bounds and refusal of oversized or unknown
  parameters, bounded finite smoke benchmark (4 points, about 1 s), untouched viewer sources, exact count assertions, equivalence on three cases, mutation detection, patch `git apply --check` and byte equality.
- `node --expose-gc tools/replay_scale_bench/bench.js --profile sweep --out R.json` run twice for the reference viewer and twice with `--patched` (about 2 minutes each, 36 points); averaged with
  `node tools/replay_scale_bench/summarize.js --ref a.json,b.json --patched c.json,d.json --json tools/replay_scale_bench/results_2026-11-13.json`. The 800-unit team rows came from `measurePoint` with
  `{units_per_side:800,buildings:10,frames:30,platoons:4,contacts:20,terrain:128}` and the analogous 400/8 and 300/1 configurations (4 runs each, reference and patched interleaved; raw rows are quoted above, not stored).
- `node tools/replay_scale_bench/equivalence.js` (exit 0, all equal) and `... --mutate` (exit 0, mutation detected).
- Patch regenerated by `node tools/replay_scale_bench/make_patch.js > agent-board/ACH-1288-viewer.patch`.

## Not run / limitations

- No real browser, GPU, layout or paint; no Playwright; the stub canvas does not rasterise and the stub DOM is far cheaper than a real DOM. Real-browser DOM and canvas cost at hundreds of units is unmeasured.
- Synthetic data only: no real campaign capture or replay was read; icon art is a 1x1 stub PNG, so image decode and tint cost is not represented. The `opening.js` panel is not loaded.
- Timings are single-process, JIT-warmed medians of 3 to 15 repetitions, +/-50 percent noise below about 3 ms. Heap figures are +/-1 MB.
- No Cargo, native or World run, no training, no network or npm install, no stage, commit or push, no edit to shared viewer files, the index or the task page.
- Integration (root): apply `agent-board/ACH-1288-viewer.patch` with `git apply` inside the repo after the viewer window is free; rerun `tools/test_replay_scale_bench.py`, and consider adding
  `model.test.js`/browser checks. The patch affects only `app.js`.
