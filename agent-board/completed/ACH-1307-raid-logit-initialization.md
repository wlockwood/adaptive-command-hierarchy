# ACH-1307: Re-initialize Raid and Defend platoon policy logits and margin audit

Status: DONE. Owner: Claude board_1307. Priority: P1.

## Root action follow-up, November 18

Accepted the offline synthetic calibration scope. Added --max-control-logit-drift, which also refuses Hold/Withdraw/Delay greedy-action changes before publishing any candidate. All 28 tests pass; a 0.1 cap refuses the retained lane-01 initializer. Coordinated source picks Pincer for two or more squads with an identified precise target, Direct without that knowledge, and can Regroup under authorized emergency retreat. Defend can Direct against a known outmatched intruder and otherwise Screens. Synthetic labels do not cover this decision table; collect matching actor-visible traces and Rust f32 evidence before any package uses a candidate.

## Root review, November 18

Offline calibration passed 27 tests. Synthetic teacher labels and complementary Hold/Withdraw/Delay drift prevent promotion into a package. Next check: derive or confirm the teacher labels from actor-visible Coordinated traces and test the Rust float32 policy, then compare the unrequested mission controls.

Claim (new files only): `tools/calibrate_platoon_initial_actor.py`,
`tools/test_calibrate_platoon_initial_actor.py`, `agent-board/ACH-1307-report.md`.
Follow [parallel boundaries](../ready-work-2026-11-12.md).

Next action: implement offline initial-actor logit/margin calibration and
teacher-alignment audit in `tools/calibrate_platoon_initial_actor.py` with
unit tests.

Blocking dependency: none. Awaiting Root review.

Delivered 2026-11-16 (see [report](ACH-1307-report.md)): `tools/calibrate_platoon_initial_actor.py` and
`tools/test_calibrate_platoon_initial_actor.py`. Coordinator reran
`python -B -m unittest tools.test_calibrate_platoon_initial_actor`: 27 tests OK. Worker's read-only trial on
the frozen lane-00 `initial-actor.json` (input hash unchanged) met the Raid/Defend contracts, changing
36 of 652 parameters; the coordinator did not repeat that trial. Not run: Cargo, Native, tactical
evaluation, whole tools suite, `first_update_gate` campaign CLI.
Limits for Root: the Defend teacher labels (`direct` for Raid, `screen` for both Defend probes, intended set
{direct, screen}) are the worker's own synthetic spec, not Coordinated-planner traces; confirm or pass
`--teacher-spec`. Hold/Withdraw/Delay controls drift up to 0.45 centered logit (greedy becomes `screen`)
despite anchoring. Evaluation is float64 on binary32-rounded parameters, not the f32 runtime. Passing
is an initialization check, not tactical evidence. Not wired into package preparation.
Next action: Root review of teacher spec and control drift.

## Context and findings

Diagnostics in [first_update_gate.py](../../tools/first_update_gate.py) and
[probe_raid_plan_masks.py](../../tools/probe_raid_plan_masks.py) against
`runs/resilient-20261113T230211899618Z` showed two initial-policy defects in the
frozen `ach-platoon-features-v3` (652-parameter) actor:

1. **Raid non-assault bias (`79.0%` mass):** On canonical Raid probes
   (`raid_multi_squad`, `raid_single_squad`, `raid_weak_force`), `initial-actor.json`
   assigns `Regroup` logits of `+0.93` to `+1.16` and `Screen` logits of `+0.13` to
   `+0.31`, compared to `Direct` logits of `-0.84` to `-0.96`. Once Raid `rally` is
   placed at the friendly spawn center in
   [prepare-procedural-battles.py](../../tools/prepare-procedural-battles.py), an
   unmasked actor that favors `Regroup` retreats toward home spawn instead of
   attacking.
2. **Near-tied Defend logits (`0.000286`–`0.006899` margin):** On `defend_single_squad`
   and `defend_multi_squad`, the top two logits (`pincer` and `regroup`) are
   separated by less than `0.007`. One gradient update flips greedy Defend choices
   across entire episodes.

## Scope and required behavior

- Read any `DensePolicy` JSON (`ach-platoon-features-v1`/`v2`/`v3`, schema in
  [policy.rs](../../crates/ach-core/src/policy.rs)) without mutating input artifacts.
- Fit or project only a new candidate initial actor JSON using synthetic or
  source-controlled `Coordinated` teacher probes (no held-out/campaign exposure).
- Enforce explicit initialization contracts verifiable by
  [first_update_gate.py](../../tools/first_update_gate.py):
  - On canonical Raid probes under the unmasked `all` action set, combined
    assault mass (`P(direct) + P(pincer)`) is at least `0.85` and top-1 vs top-2
    margin is at least `0.25`.
  - On canonical Defend probes, `greedy` selects an intended defensive plan with
    top-1 vs top-2 margin at least `0.20`.
- Emit a structured JSON/Markdown calibration audit comparing initial vs calibrated
  logits, probabilities, and margins across all probe states.

## Boundaries

- Do not alter existing frozen campaign policies, checkpoints, or manifests.
- Leave shared trainer/runtime files untouched; keep existing tools and schema
  definitions intact.
