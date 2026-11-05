# ACH-889: residual favorable clearance diagnosis

Status: DONE read-only diagnosis, 2026-10-21. Owner: Codex campaign-results helper. No new native cases, builds or source changes.

The 43.17-unit residual is a different pair and a later phase than the original crossing. V1 fixes the original Pawn/Blitz pass: their full-run minimum becomes 106.87 at tick 835, versus 26.50 off. The remaining exposure is the two Pawns, IDs 4294967296/4294967297, during ticks 948..984; minimum 43.17 at 966. Thus the premise “the same kinematic 99-unit pass becomes 43 natively” is false.

## Measured trajectories and gate changes

Traced original Pawn/Blitz motion, headings, issued commands, stations and focus every tick through 700..880, then traced the actual residual Pawn pair through 850..997. All measurements use existing per-tick referee frames and actual issued actions, not preferred stations alone.

During the original pass, Blitz remains outside the focus envelope and farther than spacing from its station through tick 840. It receives detours at 735, 750, 765, 780, 795, 810, 825 and 840. There is real turning mismatch/churn: the tick-765 issued bearing is 129.2 degrees from the hull and actual step falls from 3.37 to 1.33 units by 780. Nevertheless the original pair never gets below 106.87. Those turn transients do not explain the reported 43.17 minimum.

The residual follows the factory focus change at tick 870:

| Tick | Pawn 296 distance to focus / station | Eligibility and actual command |
| --- | ---: | --- |
| 870 | 252.9 / 387.6 | Outside envelope; moving to new station (2305.62, 901.77) |
| 900 | 185.0 / 321.1 | Eligible; receives avoidance destination (2093.92, 776.93) |
| 904 | crosses <=176.4 envelope | No decision until next cadence |
| 915 | 161.5 / 288.5 | Becomes fixed by envelope test; issued destination reverts to station |
| 930 | 127.2 / 247.5 | Still moving at 2.9 units/tick, no detour |
| 960 | 64.8 / 160.5 | Still moving at 2.9 units/tick, no detour |
| 966 | 60.1 / 143.1 | Pawn pair reaches 43.17 clearance |

Pawn 297 is already inside the factory envelope at 870 while still 234.7 units from its own station (2199.09, 769.51). It retains that crossing Move, stalls/turns near the factory collision boundary, then advances west at full speed by 960. At the closest pass both Pawns are still over 142 units from their stations and both fire: cumulative launches at 966 are 107/115. Their terminal stations remain separated; their transit chords are the issue.

Both requests are classified fixed from 915 onward because their focus distances are inside 0.98*180. In nominal `travel_separation::trajectory`, fixed means a stationary point. Yet the positioner continues issuing the old station Moves. This mismatch between an assumed stationary reservation and an actual moving unit disables avoidance before the later crossing. No focus change occurs during the 948..984 exposure; it remains the factory. This is a concrete gating/reservation problem, not evidence that the original detour simply needed a larger angular threshold.

## One falsifiable repair direction

Make an in-envelope fixed reservation physically true when its continuing station chord is unsafe: yield one already useful firing unit at a legal firing position with a bounded cancel/hold, reserve its braking trajectory, and let the other member clear. Keep terminal stations, authority, target and learned plan unchanged. Release the yield when the continuing chord is clear. This uses the existing mechanical path rather than adding another flag or broad in-range detour. Root must choose and validate the deterministic yielding/progress rule; this report does not implement it.

A small counterfactual illustrates why this is testable. At tick 915, Pawn 296 has 124.1 units of pair separation and remains in firing range. Porting only the existing legal `GroundMotion` None-goal braking branch from its adjacent observed velocity and catalog facts predicts 4.70 units of stopping displacement. Holding there against the other Pawn's recorded subsequent path yields minimum 107.10 through 997. Holding at 930 would yield only 68.62, so waiting until the existing 96-unit static-point test notices the pair is too late. These are inference-only geometry/braking calculations: they keep the other recorded path fixed and do not establish actual engine/controller behavior, firing continuity or goal timing.

Existing own kinematics and catalog facts can supply that local stopping forecast without changing global Nominal or no-focus behavior. Simply enabling `ground_forecast` for current transit requests is insufficient: both residual requests are already unsteerable/fixed at 915, and forecasting a None-goal stop while still issuing Move would preserve the fundamental mismatch. Forecast the command actually sent and its bounded braking/turning path; do not infer native collision behavior from the collision-free forecast.

## Falsification and native gates

Use a public-core regression from tick 915: two Pawns, factory focus, both inside 176.4 range but over 200 units from crossing station goals, with exact observed heading/adjacent velocity and normal 96 spacing. Assert they are not both treated as stationary while continuing conflicting Moves. A chosen hold must stay in authority and effective firing range, preserve station ownership, and allow bounded release/progress. Include an inert separated/in-range case with no crossing and preserve held/terminal/superior/no-focus controls.

Root's native gate must cover both the original Pawn/Blitz pass and the later Pawn/Pawn pass, each >=75, with favorable seed-7 goal/time/loss and actual firing preserved; repeat C1 favorable 19 and the unchanged ten-case/two-model plus negative controls. Keep ACH-886's ringed-nest casualty mechanism separate until the combined repair is qualified. No threshold was tuned and no repair success is claimed here.

Evidence: [per-tick original pair](../../runs/ach-889/trajectory-700-880.json), [per-tick residual pair](../../runs/ach-889/pawnpair-850-997.json), [all-pair minima, exposure and explicit counterfactual](../../runs/ach-889/residual-summary.json), [input hashes](../../runs/ach-889/hash-receipt.json), [trace script](../../runs/ach-889/trace.py), [residual/braking script](../../runs/ach-889/residual.py). Source analysis is anchored to the frozen ACH-882 archive `ee98440f...`, with exact relevant source and catalog hashes retained in the residual artifact. Original off/v1 replay and action hashes were recomputed; no evidence was overwritten outside this task's owned files.
