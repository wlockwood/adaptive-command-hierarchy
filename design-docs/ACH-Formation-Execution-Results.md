# Formation and combat execution repairs

ACH-824 through834 repairs the near-goal orbiting, artillery turn-away, incorrect rearward Shellshocker pose, overlapping destinations and missing physical firing evidence identified in the user's replay. ACH-818's missing handoff was taken over after Claude exhausted credits; its already-committed velocity correction remains unchanged. The current milestone is lower-level platoon execution and credible training headroom; higher hierarchy learning and full BAR hosting remain later work.

The shared native mover now brakes for endpoints instead of circling an unchanged nearby point. The recorded Rocketeer reproduction falls from1886 to157 degrees of total turning and then rests, preserving the original0.5 arrival tolerance and physical coast. Source-backed weapon facts give Pawn/Blitz180, Rocketeer475, Centurion325 and Shellshocker710 range. Shellshocker's BOS AimWeapon guard rejects headings beyond+/-16384 Spring heading units (+/-90 degrees); an explicit optional weapon yaw property now constrains its actual barrel pose as its hull turns. Existing firing cones remain distinct. The catalog diff adds only that90-degree property:29 source scenario/config/map/role files remain byte-identical.

Coordinated execution now uses persistent platoon-wide stations, buffered physical/AoE clearance, range-appropriate flanks and support holds, bounded predictive travel avoidance, and a local superior-force screen. Regroup/navigation and synchronized wait authority survive this pass. A stationary support unit in a useful firing position stays there. Missing placement is reported, not replaced with a shared point. The allocator also fixes f32 radial rounding that had silently starved a sixth withdrawal unit. The single fresh [review and resolutions](../agent-board/completed/ACH-828-resolution.md) retain authority, casualty-stability, path, cancellation and objective-contract regressions.

The original radius24 simultaneous Reach objective cannot fit a widely spaced platoon. Original goals remain unchanged and fail honestly under current spaced execution. [Separate radius128 withdrawal probes](../examples/bar-formation-arrival/README.md) are explicitly new objectives. All six training/development probes now complete with zero losses; this is not retroactive success on radius24. A native clear-map test observes all six centers inside the declared area with at least80 actual pair spacing after settling. Historical compact-executor controls remain explicit.

## Current ordinary evidence

The [receipt](qualification/2026-10-20-formation-execution.json) contains34 ordinary episodes using training seeds7/19 and development31/43, no assessment/transfer tuning, zero rejected actions and unchanged selected weights. The script/model raid rows below each cover six encounters; defense covers two; withdrawal uses the six new128-area encounters.

| Side0 control | Goals | Losses |
|---|---:|---:|
| Selected model, Coordinated raids |2/6|22|
| Selected model, Synchronized raids |2/6|20|
| Direct, Coordinated raids |2/6|22|
| Direct, Synchronized raids |2/6|23|
| Selected model, defense |2/2|0|
| Direct, defense |2/2|0|
| Selected model, formation128 withdrawal |6/6|0|

Both original hard training raids remain failures. Synchronized arrival helps ringed-nest but worsens hard-raid damage/survival tradeoffs, so Coordinated remains default. No model is promoted.

The [current default playback](../runs/ach-834/final/raid-ringed-nest-31-learned-coordinated/replay.html) is hash-verified through1441 ticks. It wins with three losses, versus1903 ticks and one loss in the older recorded execution. New native/barrel behavior and the opponent's improved execution change the fight; faster completion is not an overall tactical win. On the matched0..1441 horizon, median **minimum pair distance per frame** rises31.20->96.47, a37.5-radius AoE disk covers at most2 blue centers versus4, and multi-unit disk exposure falls38.40->12.93 seconds. This is measured reduction, not a zero-overlap guarantee. Population and attrition differences remain part of the comparison.

All six main units and the recon Tick record native launches (128 launch events total). Shellshocker's1442 sampled barrel poses have zero yaw violations and maximum relative yaw89.92 degrees. Launch counters count emitted events, which can contain multiple projectiles; barrel direction is not used to infer firing. The viewer shows cumulative/per-weapon counts and a short recorded-increase halo. Chromium checks verify before/at/after-launch timing, backward seeks and actor/referee disclosure; [screenshot](../runs/ach-823/launch-ui-final/recorded-launch-102.png). Enemy contacts receive no counter data. Older captures without telemetry say Not recorded.

## Validation and continuation

Final checks:431 Rust workspace tests,547 native library tests (plus two binary tests after the physics repairs),23 viewer model tests, four catalog and two curriculum Python tests, strict Clippy, formatting and release builds. The seven portable patches reconstruct from the pinned base; strict bootstrap scratch preflight rejects unknown affected-source edits and preserves unrelated local changes. [Native arrival](../agent-board/completed/ACH-824-report.md), [turret source audit](../agent-board/completed/ACH-825-report.md), [facts](../agent-board/completed/ACH-826-report.md), [replay measurements](../agent-board/completed/ACH-828-report.md), [formation arrival audit](../agent-board/completed/ACH-832-formation-arrival-audit.md) and [launch UI](../agent-board/completed/ACH-833-replay-launch-ui.md) provide narrower evidence and original intermediate failures.

A frozen pre-repair1024-iteration control completed29,236,936 native ticks without improving the initial model. The repaired probe1 campaign stopped after3162 of8192 planned iterations when superseded; its checkpoints and logs remain preserved. A matched128-iteration gamma=lambda=1 terminal-credit experiment ended at3/4 development goals versus2/4 for the corresponding discounted control, but neither selected-best result establishes a mission gain over the initial4/4 policy. The [PPO diagnosis](../agent-board/completed/ACH-831-ppo-health.md) found short terminal credit and disruptive plan changes, without a reversed-gradient bug. It motivates diagnostics and better training headroom rather than assuming more iterations solve tactics.

A fresh frozen4096-iteration campaign is active at `runs/formation-arrival-ppo-2026-10-20`, using current execution, explicit128 withdrawal objectives, source archive and hashes. [Current training instructions](../examples/bar-formation-combat/README.md) are runnable from the repository. The next bounded step is adding separately authored, competent training Raid controls while retaining original failures, then logging per-family learning outcomes/credit. The force estimate and local steering remain approximations; arbitrary terrain routes, full script scheduling, universal AoE avoidance and competitive BAR performance are not established.
