# ACH-861 report: why the retained geom6479 Raid stops on the favorable fixture

Status: DONE (read-only diagnosis plus matched controls). Owner: Claude sub-agent. No source, controller, reward, native, fixture, config or model file was edited; no Git write was run. Artifacts are under `runs/ach-861/` only. No transfer/assessment data was read.

## Verdict

The learned platoon selector (selected geometric6479 model, SHA `8b744f4c...1995`) stops the raid because it **alternates Screen and Pincer every 60 ticks for the whole episode**. Screen and Pincer-Staging anchors pull the force in opposite directions, so the two short-range Pawns net about zero progress, almost never come within weapon range (0 to 102 ticks in range of 1800), and Pincer never lasts long enough to reach Commit. It is not a missed shot: when a unit is in range it fires. The objective survives because only the Rocketeer (reload-limited) and the early Flea/Flash damage it.

Fixed Direct and fixed Pincer, through the same frozen runner on the same scenario, seed and geometry, win all four geometry/seed cells in 889 to 985 ticks (the learned run never wins). The cause is therefore the learned plan sequence (a learned-choice cause, executed faithfully by the planner), not the scenario, deadline, Line travel, or a firing/range mechanic.

Evidence strength: strong for the mechanism on this fixture (state-hash-verified reproduction, logits traced, four learned runs and ten controls, all consistent). Weak for generality: the fixtures are few and near-deterministic (see Limits).

## Method and provenance

- Runner: the frozen `runs/ach-855/bounded-line/ach-runner.exe`, SHA-256 `4e098e0da62b7d24eac74f304501f940177c784bc31b5a8dc6dbf0e7a28b77e1` (equals `matrix.json`). Scenario files: the `raid-open-road-favorable-two-defenders-line{0,1}.json` copies from that directory, read in place (line1 differs only by `travel_formation: line`). Learned runs add `--platoon-model models/platoon/geometric-headroom-candidate-2026-10-21.json` (SHA verified `8b744f4c...`). Controls replace it with `--platoon-policy direct|pincer|screen --learner-side 0`, nothing else changed. At most two native jobs at once; `df` stayed above 4 GB.
- Reproduction check: re-ran learned `line0 seed7` and `line1 seed19`. All 1800 per-tick state hashes, `summary.json`, `actions.jsonl` and `decisions.jsonl` are byte-identical to root's `matrix.json` runs.
- Policy trace: `bots[0].policy_trace=true` (an existing serde field) in a copy of the scenario, `runs/ach-861/scenario-trace-line{0,1}.json`. State hashes of both traced runs equal the originals, so tracing does not perturb play. The trace gives the 43 inputs, four logits, mask and action per decision. My offline reimplementation of the 43x8x4 tanh MLP reproduces the logged logits to 1e-6.
- Range and launch evidence: per-tick `replay.json` frames (true positions, health, native cumulative `shots_fired` per unit). "In range" is conservative center-to-center distance at or below the unit's weapon range; "idle in range" is in range with no launch in the next 30 ticks (Pawn/Flash fire every 3 to 4 ticks when engaged) or 200 ticks (Rocketeer, reload about 115 ticks).
- Source reading note: the exe (05:44:23) predates the last edits of `combat_positioning.rs` (05:47:41) and `runtime.rs` (05:46:51) in the working tree; `platoon_plan.rs`, `platoon_policy.rs` and `policy.rs`, where the cause lives, have not changed since 2026-10-20. Line-specific code was read as it now stands and is not load-bearing for this finding.

## Measured facts

### 1. Outcomes: learned versus fixed controls (same frozen runner, scenario and seed)

| Run | Line | Seed | Ticks | Raid success | Raid losses | Lab HP left (of 2900) at end |
| --- | --- | ---: | ---: | --- | ---: | ---: |
| learned | 0 | 7 | 1800 | no | 2 | 971 |
| learned | 0 | 19 | 1800 | no | 1 | 1387 |
| learned | 1 | 7 | 1800 | no | 1 | 1491 |
| learned | 1 | 19 | 1800 | no | 0 | 2217 |
| Direct | 0 | 7 | 889 | yes | 1 | 0 |
| Direct | 0 | 19 | 889 | yes | 1 | 0 |
| Direct | 1 | 7 | 937 | yes | 2 | 0 |
| Direct | 1 | 19 | 967 | yes | 1 | 0 |
| Pincer | 0 | 7 | 985 | yes | 2 | 0 |
| Pincer | 0 | 19 | 943 | yes | 2 | 0 |
| Pincer | 1 | 7 | 913 | yes | 2 | 0 |
| Pincer | 1 | 19 | 907 | yes | 2 | 0 |
| Screen (extra) | 0 / 1 | 7 / 19 | 1800 | no | 1 | 2820 / 2815 |

All runs: 0 rejected actions, 0 actor/referee disagreements. Learned `Line19` zero losses is real (0 losses, 5 survivors) but it comes from not engaging: its first Pawn is in weapon range of any enemy for 0 ticks and launches 0 times in 1800 ticks.

Objective health over time (lab HP at ticks 300/600/900/1200/1500/1800): learned line0 s7 2850/2499/2034/1583/971/971; learned line1 s19 2850/2850/2850/2217/2217/2217; Direct line0 s7 2796/2103/0. The lab was a current, identified, error-0 line-of-sight contact for 1432 of 1801 ticks (line0 s7) and 1801 of 1801 (line1 s19), so the target was always legally known.

### 2. The learned selector alternates Screen and Pincer on a 60-tick cycle

- Every learned run I tabulated (the 4 favorable, all 4 moderate-three-defenders, three ringed-nest, and one each open-road and crossfire from root's matrix) shows the same sequence: Direct at tick 0, Screen at tick 60, then strict Screen, Pincer, Screen, Pincer... (`runs/ach-861/results.json`, `seq.py`). Favorable line0 s7 has 28 plan switches in 1800 ticks; time split Direct 60, Screen 939, Pincer 801. The longest uninterrupted Pincer run in any favorable learned run is 60 to 66 ticks; the planner's Staging timeout is 240.
- Traced logits (`policy-decisions.json`): in the two traced runs, 108 decisions are free (mask all true, plan age 60 or more). When the current plan is Pincer, the model chose Pincer 0 of 25 times and Screen 25 of 25 times (13 + 12). Direct was chosen once, at tick 0, and never again. Typical Pincer-state logits: Screen 4.45, Pincer 3.66, Direct 2.08, Regroup 1.54.
- Commit is almost never reached: first Commit tick is 1662 (line0 s7, the `URGENT_TICKS = 150` deadline escape) and `None` in the other three learned runs, versus tick 155 to 182 for Direct and 159 to 177 for Pincer.
- Counterfactual (hypothesis, offline model on those same 108 real feature vectors with only the current-plan and stage inputs overridden): from any Pincer stage the model picks Screen in 81 to 97 percent of the vectors (87 to 105 of 108), including stage Commit (100/108); from Direct/Approach it picks Screen 107/108. So the 2-cycle is a property of the weights acting on the current-plan inputs, not of one noisy state.
- The earlier turn-aware iteration-520 model, read from existing ACH-862 outputs (different weights and an older runtime, so context only, not a controlled comparison), wins the same favorable seeds in 949/979 ticks with plan sequence Direct, Screen at 60, Direct at 120, Pincer at 180 held to 426, Direct. It holds Pincer for 246 ticks.

### 3. Why the cycle produces no progress: the two plans have opposite anchors

From the logged `platoon_plan` events (line0 s7): Pincer-Staging anchors are 219 from the lab (flanks at lateral 200, back 88); Screen anchors are 470 (front squad) and 553 (cover) from the lab. Both follow from `platoon_plan.rs` (`stand = 1.2 * reach`, `reach` = longest weapon in the platoon = Rocketeer 475, so 570; Pincer lateral 200 and back 0.4*220). Pawn and Flash range is 180, so Screen anchors are 2.6 to 3 times outside their reach and Screen holds there (`mode` is Hold; Screen only kites or charges against a longer or much shorter threat range). The fixed-Screen control confirms it: Pawns and Flash 0 launches and 0 ticks in range in 1800 ticks.

Pawn-centroid x displacement per tick while each plan is active, ticks 600 to 1800:

| Run | During Pincer | During Screen | Net |
| --- | ---: | ---: | ---: |
| learned line0 s7 | +864 over 558 ticks | -937 over 642 ticks | -73 |
| learned line1 s19 | +1157 over 600 ticks | -1058 over 600 ticks | +99 |

The 120-tick period explains why 120-tick-sampled position tables look parked (for example line1 s19 positions repeat at ticks 1440, 1560, 1680, 1800); a 6-tick trace (`cyc.py`) shows the units pacing 1856 to 1990 and back each cycle, never closing. Staging needs all squads within 80 of anchors; from a Screen anchor about 250 to 330 away at the measured 1.5 to 1.9 units/tick, arrival needs roughly 130 to 210 ticks (estimate), more than the 60-tick Pincer window, so the arrival exit cannot fire.

### 4. Range and launch evidence: not a missed shot

| Unit (learned) | In range of any enemy, ticks | Launch ticks | Idle in range |
| --- | ---: | ---: | ---: |
| line0 s7 Pawn A / B | 40 / 71 | 12 / 21 | 1 / 0 |
| line0 s19 Pawn A / B | 0 / 0 | 0 / 0 | 0 / 0 |
| line1 s7 Pawn A / B | 102 / 79 | 26 / 22 | 7 / 4 |
| line1 s19 Pawn A / B | 0 / 23 | 0 / 6 | 0 / 5 |
| Direct line0 s7 Pawn A / B | 319 / 361 | 81 / 107 | 7 / 6 |
| Pincer line0 s7 Pawn A / B | 439 / 256 | 132 / 71 | 0 / 3 |

When a Pawn is within range it launches (idle-in-range 0 to 7 ticks in the learned runs). The deficit is exposure: learned Pawns are in range 0 to 102 ticks versus 250 to 440 for the controls. The Rocketeer is the only unit in range for hundreds of ticks (958 to 974 of 1800 in range of the lab) and launches every about 115 ticks (9 launches line0 s7, 8 line1 s19); lab damage from it is only three 305-hp hits in line0 s7 and none after tick 1048 in line1 s19, so its launches are reload-limited and not all damaging. I did not attribute hits to targets (no projectile data in the logs), so no claim about why later rockets did not hurt the lab.

Stall dynamics are therefore: Flash/Flea and early fights erode the enemy escort and the lab a little (lab 100 percent to 33 to 76 percent), the Pawns oscillate at 350 to 550 from the lab, and the objective is not killed before 1800.

### 5. Contrast: how the moderate-three-defenders runs win anyway

The moderate winners (1603 to 1819 ticks, episode cap 1980) run the same Screen/Pincer cycle. In the two I measured (line0 s7 and line1 s19), the Flash, both Pawns and the Rocketeer are in range 0 to 165 ticks while the Artillery (`armart`, in range 805 to 1016 ticks) and Centurion (`armwar`, 376 to 596 ticks) do the killing from range. `raid-crossfire-moderate-three-defenders line0 s7` finishes at 1819 of 1980 with only 96 lab HP left at tick 1800, a thin margin. So the 6/6 development wins also pass through the cycle and succeed because long-range units carry it. This is a measured pattern on two runs, not proof that all development wins are armed that way.

## Cause classification

- **Learned choice (primary).** The model, not the planner, requests Screen/Pincer alternation; Pincer is abandoned at the first permitted moment (0/25), Direct never again. Supported by logits, 8 learned runs, and the fixed-plan controls.
- **Planner/mechanical interaction (necessary condition).** `MIN_PLAN_TICKS = 60` is both the minimum and effective dwell here, and Screen (a Hold-at-570 plan for cover/asset missions) is a legal Raid action whose anchors cannot bring 180-range units on target. The planner's own heuristic never selects Screen for a Raid without a protected asset (`platoon_plan.rs` rule 4). The executor and navigation behaved as specified: stations were followed, units fired in range, no rejected actions.
- **Not supported:** missed shots or a firing gate (idle-in-range near zero); Line lanes or off-axis parking (nominal Assigned shows the identical cycle and the Line/Assigned difference is in degree only; the ACH-852 M1 hand-over concern is not the limiting factor here); a legal-knowledge problem (target visible, error 0); a deadline problem (fixed Direct finishes at about half the deadline).

## Proposed next step (root owns implementation)

**Experiment A (smallest, inference-only, opt-in):** an opt-in per-bot setting, for example `raid_plan_mask: no_screen`, default off and skipped in serialization, that makes `platoon_policy::action_mask` exclude Screen when `order.kind == Raid` and there is no protected asset, outside lifecycle overrides. Prediction (hypothesis): the existing weights then keep Pincer (106/108 of the real traced states; Direct otherwise), and since fixed Pincer and fixed Direct win in 889 to 985 ticks, favorable seeds 7/19 should win in both geometries. It aligns the learned action set with the planner's own documented Raid rule. It also changes what the weights were trained for, so this is a qualification probe, not a promotion; if it works, the principled follow-up is a campaign trained with the same mask (or a plan-switch cost), because the current reward gave no gradient against a cycle that still wins the development fixtures.

**Variant B (if A is rejected):** a Pincer commit latch, extending the dwell mask until Commit or the 240-tick staging timeout. Weaker: from Commit the model chooses Screen again 93 percent of the time in the counterfactual, so B alone may only delay the flip.

**Preservation gates** (all must hold before any wider use):

1. With the flag absent, all rows of root's bounded-line and ordinary matrices (including Defend and Withdraw) reproduce byte-identical state hashes and configuration fingerprint.
2. Flag applies to Raid with no protected asset only; Defend, Withdraw, Hold, Delay unchanged.
3. Favorable seeds 7/19, both geometries: success within the original 1800-tick deadline with losses no worse than the Direct/Pincer controls (about 1 to 2); expected within a few percent of 889 to 985 ticks. Mechanism check: longest Pincer run at least 240 ticks, first Commit before about tick 250 of Pincer start, Pawns in range at least 200 ticks.
4. Retained development set (ringed nest 31/43, defend 31/43, withdraw 31/43) and moderate-three-defenders 7/19 still win 6/6 development plus moderate, no tick or loss regression beyond ACH-848's geometric numbers (ringed nest 1435/1405 ticks, 1 loss each), 0 rejected, 0 disagreements, actor/referee agree.
5. No change to deadline, objective, units or opposition; resolved opposition configuration identical per pair; recorded executable/model hashes; at most two native jobs concurrently.
6. No transfer or assessment inspection until the selection is locked; geom6479 stays unpromoted; any claim limited to development fixtures and flagged as inference-time masking.

## Limits and honesty

- The favorable fixture is near-deterministic: fixed Direct seeds 7 and 19 on line0 issue byte-identical actions and end at the same 889 ticks (state hashes differ, so the seed does enter the engine, but nothing outcome-relevant changes); learned seeds 7 and 19 differ only in details of the same cycle. Treat the 4 learned and 8 control cells as roughly two independent trajectories (one per geometry), not 12 samples.
- The offline model counterfactuals use 108 correlated states from two runs and overwrite only plan and stage inputs; they are hypotheses about the weights, not simulations. Experiment A is untested.
- Distances are center-to-center truth positions; real weapon reach includes target size, so in-range counts are conservative (under-counts), which could understate firing opportunities slightly but does not explain a near-zero total.
- The Rocketeer reload and lab-hit accounting is from health deltas only.
- The moderate-three contrast covers two runs; the turn-aware contrast is a different runtime.
- The exe slightly predates the last working-tree edits to two source files (see Method); I did not rebuild.

## Artifacts (`runs/ach-861/`)

`results.json` (per-run outcome, plan, range, launch and lab-HP summary), `measure-out.json`, `policy-decisions.json` (traced inputs-derived plan/stage/logits/actions for the two traced runs), `timelines-30tick.json`, `scenario-trace-line{0,1}.json`, per-run dirs `direct-*`, `pincer-*`, `screen-*`, `repro-*`, `trace-*` with `summary.json`, `referee.json` (state hashes), `actions.jsonl`, `manifest.json`, `decisions.jsonl.gz` and logs, plus the analysis scripts (`summarize.py`, `measure.py`, `policy_stats.py`, `seq.py`, `phases.py`, `cyc.py`, `timeline.py`, `plans.py`, `trace.py`) and `run-controls.sh`, `run-extra.sh`. Large `replay.json/html` files were deleted to save disk (about 420 MB to 3 MB); runs are byte-deterministic, so rerunning the logged commands regenerates them, after which the scripts that read `replay.json` work again (gunzip `decisions.jsonl.gz` first for `plans.py`, `seq.py`, `trace.py`, `cyc.py`, `policy_stats.py`).
