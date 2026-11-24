# ACH-1309: Explicit Raid target-focus execution mode vs screening defenders

Status: DONE. Owner: Claude board_1309. Priority: P1.

## Root review, November 18

Integrated as shared_fire_target=raid_strike_target_first, default off and separately disclosed in the manifest. During Commit or a current screen engagement (which can precede Commit), eligible Direct spearhead/Pincer flank shooters can prefer the named observed living Destroy objective at their own conservative nominal range even if they cannot reach the screen. This reuses existing fire lifecycle and leaves movement and pursuit unchanged. Review found an off-cadence stale target; the new regression proves immediate clear on lost range. All 27 shared-fire tests pass, including unchanged legacy decision bytes. Original multiple-focus draft is retained for history, not enabled.

## Root review, November 18

The only delivery is the preserved [test draft](ACH-1309-raid-target-focus.rs.draft), which references three absent APIs. It was moved out of Cargo discovery byte-for-byte so unrelated targets can compile. Next: compare its Commit/Spearhead semantics to existing `SharedFireTarget::MissionTargetFirst`; extend the existing actor-visible cohort path only for a demonstrated gap. The planned new option, patch and report have not landed.

Worker status (2026-11-18, coordinator): the board_1309 sub-agent was stopped by the user after about 34 hours
without delivering a report. Left behind, unreviewed: scratch under `runs/ach-1309/` including
`ach-1309-target-focus.patch` (16 KB, written 2026-11-17 05:24; `git apply --check` passes against the live tree
today, but it was never compiled, never accompanied by a report, and has not been compared to
`SharedFireTarget::MissionTargetFirst` as Root asks), `apply_edits.py`, mutation result files and build scripts.
No worker is running on this row; the claim is stale, not active. Treat the leftover patch as an unreviewed
draft. A new owner should start from Root's note above (check the existing `MissionTargetFirst` path first).

Claim (new test/patch/report files only): `crates/ach-core/tests/raid_target_focus.rs`,
`agent-board/ACH-1309-target-focus.patch`, `agent-board/ACH-1309-report.md`.
Do not edit shared `crates/ach-core/src/` files directly in place; supply a narrow
integration patch for Root. Follow [parallel boundaries](../ready-work-2026-11-12.md).

Next action: design and test opt-in Raid target-focus execution when the named
Destroy target is in range during `Commit` stage, delivering standalone tests
and a narrow host patch.

Blocking dependency: none.

## Context and findings

Re-evaluation with [probe_raid_plan_masks.py](../../tools/probe_raid_plan_masks.py)
showed how `initial-actor.json` won several small or outnumbered Raids (`lane-01 c10`,
`lane-01 c12`, `lane-02 c06`, `lane-03 c00`) prior to remediation:

- `initial-actor.json` picked `PlatoonPlanKind::Regroup` (`79%` Raid weight).
- In [execution.rs](../../crates/ach-core/src/runtime/execution.rs), `Regroup`
  sets `ExecutionIntent::Regroup`, skipping `combat_positioner` engagement logic,
  while [platoon_plan.rs](../../crates/ach-core/src/brains/platoon_plan.rs) steered
  `Assemble` to `g.asset.unwrap_or(g.rally)` (which was set to the enemy target).
- That accident acted as a "press past screening defenders onto the named Destroy
  target". When `assault_only` forced `Direct` (`ExecutionIntent::Assault`) on
  those un-remediated scenarios, units stopped to fight screening defenders and
  lost at `0.93–0.96` target damage (`lost_force`).

Now that [prepare-procedural-battles.py](../../tools/prepare-procedural-battles.py)
places Raid `rally` at the friendly spawn center (so `Regroup` legitimately means
assemble home) and defaults `differential_terrain=True` Raids to `assault_only`,
the planner needs an intentional, opt-in target-focus mode rather than accidental
`Regroup`-at-target abuse.

## Scope and required behavior

- Design an explicit opt-in configuration flag (off/default-compatible,
  serialization-neutral when default, identity-bound when enabled) for Raid
  `Commit` behavior when targeting `SuccessCondition::Destroy { target }`.
- In `Commit` stage when the named target is legally observed (`Live` within
  weapon/strike approach distance and permitted by `order`), allow `Spearhead`
  / strike units to prioritize or hold fire focus on `target` without bypassing
  route/refusal safety guards.
- Default behavior (`Off`) must remain byte-for-byte identical for all existing
  configurations and tests.

## Delivery

- Supply `agent-board/ACH-1309-target-focus.patch`,
  `crates/ach-core/tests/raid_target_focus.rs`, and
  `agent-board/ACH-1309-report.md` with standalone verification results (`rustc --test`
  or clean patch review ready for Root Cargo integration).
