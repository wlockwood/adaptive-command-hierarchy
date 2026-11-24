# ACH-1288: Keep replay interaction usable with hundreds of units

Status: DONE. Owner: Claude board_1288. Priority: P2.

## Root review, November 18

Accepted the live rendering caches after matching 1,841 scripted steps over legacy, team and single-unit evidence, including visible draw calls and native tick selection. Nine benchmark tests and the viewer suite passed. Synthetic team snap calls fell from 2/6 to 0/0 per redraw (actor/referee); no GPU or real-world speed claim.

Delivered (new files only): `tools/replay_scale_bench/` (seeded workload generator, node harness with stub DOM and
call-counting stub canvas, sweep, equivalence checker, results JSON), `tools/test_replay_scale_bench.py`,
`agent-board/ACH-1288-report.md` (measured diagnosis) and `agent-board/ACH-1288-viewer.patch` (proposed, unapplied
`app.js` change). The sub-agent hit the Claude usage limit (resets 2:30pm PT) before sending a final hand-back, so this
delivery was verified by the coordinator only: `python -B -m unittest test_replay_scale_bench` from `tools/`: 9 tests
OK (8 s); `git apply --check` accepts the patch; `crates/ach-runner/viewer/{app,viewport,model}.js` sha256 prefixes
unchanged (11bca475, cb29a5f6, af13a0417). The report's measurements, and the patch's equivalence claim beyond that
test, were not independently rerun. Limits stated by the report: stub canvas, not GPU or a real browser; timings
below about 3 ms are noise; DOM cost is not measured.

Next action: root review of the report and decision on applying the patch (needs a declared window for `app.js`).
Blocking dependency: root review.

Claim (new files only): `tools/replay_scale_bench/` (synthetic workload generator, node benchmark script, fixtures),
`tools/test_replay_scale_bench.py`, `agent-board/ACH-1288-report.md`. Shared viewer files (`crates/ach-runner/viewer/*`)
are read-only; any improvement is supplied as a patch.

Next action: create bounded synthetic viewer workloads and identify measured
render/picking costs before changing shared rendering code.

Blocking dependency: none. Follow the [wave boundaries](../ready-work-2026-11-12.md).

Read [viewer app](../../crates/ach-runner/viewer/app.js),
[viewport](../../crates/ach-runner/viewer/viewport.js), and
[model](../../crates/ach-runner/viewer/model.js). Own new performance fixtures,
benchmark script and any separate presentation-only optimization module. Shared
app/model changes need a declared exclusive window or a proposed patch.

Vary force size, contacts, projectiles, buildings, terrain samples and capture
length independently; include sizes from one to hundreds rather than two fixed
matchups. Measure parsing, frame lookup, visible-unit drawing, hit testing,
memory growth, zoom/pan and sustained playback. Bound fixture generation/output.
Do not reduce actor knowledge, hide relevant events, or change replay sampling
or simulation ticks to make rendering faster.

Acceptance: retain reference-render/hit-test equivalence and native-tick
selection. Report environment, repeatable workloads and actual measurements.
Implement only justified localized improvements; otherwise deliver a concrete
measured diagnosis. No real campaign capture or GPU performance claim from unit
tests alone.


## Peer review (Claude reviewer, 2026-11-16)

Verdict: ACCEPT WITH CHANGES (diagnosis accepted; patch needs rebase and a real-browser check before
applying). Read-only review. Reviewer ran `cd tools; python -B test_replay_scale_bench.py` (9 OK),
`node tools/replay_scale_bench/equivalence.js` (3 cases equal; `--mutate` detected in all 3), and bounded
bench reruns. Viewer sources confirmed unmodified. Status and owner left unchanged.

1. MEDIUM: patch conflicts with ACH-1285's at `app.js:8` (see composition note below).
2. MEDIUM: absolute timings differ on rerun (node v26.13.1 vs report's v22.18.0; e.g. platoons=32 draw
   reference 40.6 ms vs 72 ms reported; patched 1.43 vs 1.3). Snapshot counts match exactly (draw 0/2/8/32 for
   P=0/2/8/32 reference, 0 patched). Treat ms as machine/node-specific; snapshot counts and ratios are the
   durable evidence. 800 units / 4 platoons: reference draw 29 ms, referee draw 68, playback mean 54 ms,
   patched 2.2 / 3.3 / 5.1.
3. LOW: the 800/4, 400/8 and 300/1 team rows are "quoted, not stored"; reviewer reproduced 800/4 by hand.
4. LOW: stored non-team rows at 800 units read draw 3.17 to 5.20 ms with the patch; likely noise (below 3 ms
   is noisy; the patch adds no work on that path) but not rerun.
5. LOW: equivalence is a call-stream proof, not a pixel diff; shipped negative control covers only
   `refereeContexts`. Reviewer mutants: assignment-index reset removal detected 2 of 3, `initialSnapshot`
   ignoring side 1 of 3, last-match vs first-match assignment undetected. Add those mutants.
6. LOW: caches (`refereeContexts` keyed by tick, `initialSnapshot` assuming immutable `prepared`) are safe
   today but fragile; synthetic workload is unvalidated against a real replay; no real browser/GPU/DOM
   measurement (largest remaining uncertainty); full platoons sweep takes about 1m45s here.

Patch composition (coordinator-verified 2026-11-16 on scratch copies of `crates/ach-runner/{viewer,src}`, never the
live tree): `ACH-1285-viewer-hook.patch` and `ACH-1288-viewer.patch` each apply alone but conflict at
`app.js:8` in either order; `ACH-1286-viewer-hook.patch` applies after each of them and after 1285. Root must
compose or rebase 1285/1288 (all three viewer patches also need a three-way check together).
