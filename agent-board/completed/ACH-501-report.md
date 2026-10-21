# ACH-501 report: complete coordinated platoon plans

Status: COMPLETE within the owned files. Base `65d1f70` plus other agents' uncommitted work. Nothing committed.

Owned files (only these were written):

- `crates/ach-core/src/brains/platoon_plan.rs` (new)
- `crates/ach-core/tests/platoon_plans.rs` (new)
- `agent-board/completed/ACH-501-report.md` (this file)

No Cargo or re-export change is needed (serde is already a dependency; everything is reached as `ach_core::brains::platoon_plan::*`). While I worked, root added `pub mod platoon_plan;` to `brains/mod.rs` and wired `runtime.rs` against the API below; the module therefore compiles in the crate and my tests import it from the crate (no `#[path]` include is used any more).

## Public API (all in `ach_core::brains::platoon_plan`)

Constants: `MIN_PLAN_TICKS = 60`, `STAGE_DWELL_TICKS = 30`, `STAGING_TIMEOUT_TICKS = 240`, `URGENT_TICKS = 150`, `REANCHOR_DISTANCE = 48.0`, `ARRIVED_DISTANCE = 80.0`, `WEAK_ENTER = 0.35`, `WEAK_EXIT = 0.50`.

```rust
#[serde(rename_all = "snake_case")] pub enum PlatoonPlanKind { Direct, Screen, Pincer, Regroup }
impl PlatoonPlanKind { pub const ALL: [Self; 4] /* stable action order */ }
#[serde(rename_all = "snake_case")] pub enum PlanStage { Approach, Staging, Commit, Screen, Engaged, Assemble, Assembled, Withdraw, Expired }
#[serde(rename_all = "snake_case")] pub enum SquadRole { Spearhead, Support, FlankLeft, FlankRight, Fix, Screen, CoverLeft, CoverRight, Assemble, Withdraw }
#[serde(rename_all = "snake_case")] pub enum PlanTargetState { None, ProtectedAsset, Live, LiveUnidentified, Hidden }

pub struct SquadPlanReport { pub squad: SquadId, pub role: SquadRole, pub anchor: Point2,
    pub target: Option<UnitId>, pub target_state: PlanTargetState, pub mode: FormationMode, pub units: usize }   // Serialize, Deserialize
pub struct PlatoonPlanReport { pub mission: MissionKey, pub plan: PlatoonPlanKind, pub stage: PlanStage,
    pub started: Tick, pub stage_started: Tick, pub requested: Option<PlatoonPlanKind>,
    pub pending: Option<PlatoonPlanKind>, pub squads: Vec<SquadPlanReport>, pub rationale: String }          // Serialize, Deserialize
pub struct SquadDirective { pub assignment: SquadAssignment, pub mode: FormationMode }                       // Clone, Debug, PartialEq
pub struct PlatoonPlanOutput { pub directives: Vec<SquadDirective>, pub report: PlatoonPlanReport, pub changed: bool }

#[derive(Clone, Debug, Default)] pub struct PlatoonPlanner { /* private persistent state */ }
impl PlatoonPlanner {
    pub fn new() -> Self;
    pub fn plan(&self) -> Option<PlatoonPlanKind>;
    pub fn stage(&self) -> Option<PlanStage>;
    pub fn reset(&mut self);
    pub fn update(&mut self, order: &MissionOrder, snapshot: &ActorSnapshot,
        members: &BTreeMap<SquadId, Vec<UnitId>>, requested: Option<PlatoonPlanKind>) -> PlatoonPlanOutput;
}
```

Deviations from the suggested API (additions only): `PlanTargetState`, `SquadRole`, `PlanStage` as the typed stage/role/target vocabulary; `report.pending` (a different plan wanted but held back by the 60-tick hold); `PlatoonPlanOutput.changed` (plan, stage or mission changed this update); `plan()`/`stage()`/`reset()` accessors. `PlatoonPlanOutput` and `SquadDirective` are not serde types (the report is). Nothing in the suggested signature changed.

Output contract: `directives` has one entry per squad with at least one live unit, ascending `SquadId`; `assignment.units` holds only live, de-duplicated units (dead, inactive, missing and double-listed units are dropped; the lower `SquadId` keeps a duplicate). A squad that lost every unit gets no directive and no report row but keeps its reserved role. `assignment.preset_revision` is always 1, `assignment.kind` is `order.kind` (except stage `Expired`, below), `region/rally/deadline/expires` come from the order, `may_retreat` is `EmergencyRetreat` in `deviations`.

## Planner rule

Plan kinds, stable order Direct, Screen, Pincer, Regroup. A plan gives each squad a role (slot), an anchor and a requested `FormationMode` for the five frozen executors; nothing moves a unit.

Selection each `update`:

1. Invalid geometry (non-finite region, rally or map) returns no directives (state untouched). A new `MissionKey` (any id or revision change) resets all planner state (plan, stage, slots, anchors, focus, peak health, weak flag). A test proves the revised planner output equals a fresh planner's output, so nothing leaks.
2. Lifecycle wins over everything, including the 60 tick hold and `requested`: order kind `Withdraw` forces Regroup/stage `Withdraw`; `tick >= min(deadline, expires)` forces Regroup/stage `Expired` (assignment kind becomes `Withdraw` for Raid/Delay/Withdraw orders and `Hold` otherwise, mirroring the runtime's terminal handling; mode Hold); a lost protected asset forces Regroup/stage `Assemble` (it may then reach `Assembled` and stays there).
3. `requested == Some(kind)` is a fixed choice; `None` runs the heuristic:
   - Protecting a live asset: `Direct` if at least two squads, at least one current contact within the asset leash, every such contact identified, and own combat health at least 2x their profile health (weighted by `health_fraction`); otherwise `Screen`.
   - Otherwise, weak force (live health below 35% of its per-mission peak, until it is back at 50%) with at least one current contact and `EmergencyRetreat` permitted: `Regroup`.
   - Raid: `Pincer` if at least two live squads and the target is a CURRENT, IDENTIFIED contact with `position_error <= 48`; else `Direct`.
   - Hold, Delay and other kinds: `Screen`.
4. A plan, once chosen, is kept at least `MIN_PLAN_TICKS = 60` ticks. Inside the window a different desire (request or heuristic) is only reported as `report.pending`; on the first update at `started + 60` it takes effect and `started` becomes that tick.
5. Same-plan continuation keeps stage, `started`, `stage_started`, slots and anchors.

Roles (slot index per squad, assigned once per plan, strongest combat health first, ties by `SquadId`; slots of squads that lose all units stay reserved, a new squad takes the lowest free slot):

- Direct: slot 0 `Spearhead`, others `Support`.
- Screen: slot 0 `Screen`, then `CoverLeft`, `CoverRight`, `CoverLeft`...
- Pincer: `FlankLeft`, `FlankRight`, `Fix`, then repeating with wider spacing.
- Regroup: all `Assemble` (reported as `Withdraw` in stages `Withdraw` and `Expired`), spaced 48 apart.

Geometry and stages (all numbers are in code; `reach` = longest live combat range, minimum 60):

- Objective: asset mission: the asset position `A`; the intruder side point is `A + dir(A->nearest current contact in region) * min(distance, leash)`, `leash = max(90, reach)`. Otherwise: the ordered target if it is a current contact; else a sticky focus contact (nearest current contact inside the region to the goal centre, kept while it stays current and in region) when the order carries no target; else the goal-region centre (success region, or the order region). Ordered targets that are only remembered/ghost/absent report `Hidden`, are still carried in `assignment.target`, and do NOT move the objective.
- Direct: stage `Approach` (Spearhead anchor = objective, Charge; Support anchors `trail = clamp(1.2*reach, 80, 160)` behind the objective toward the rally/asset, lateral 48*k, Hold) then `Commit` when the Spearhead centroid is within `max(1.5*reach, 120)` of the objective, or the stage is 240 ticks old, or the deadline is within 150 ticks (Support moves to 40 behind, Charge). Commit never regresses.
- Pincer: stage `Staging` on opposite flanks of the attack axis (`L = clamp(clamp(1.5*reach,90,220), 80, 200)` lateral, 0.4*D back; `Fix` D back), Hold; `Commit` when every live squad centroid is within 80 of its held anchor, or after 240 ticks, or deadline within 150 ticks: flanks close to 40 lateral, all Charge (each squad arrives from its own side).
- Screen: built on `A` (asset) or a standoff point 1.2*reach before the objective: `Screen` squad 0.6*reach (40..100) toward the threat side, covers 60 to each side. Stage `Screen` holds. Stage `Engaged` when a current contact is within the asset leash (asset mission) or inside the region (otherwise); leaving `Engaged` needs 30 ticks in the stage. In `Engaged` only the `Screen` squad changes mode: Delay orders Kite; otherwise if every in-scope contact is identified: Kite if its shortest range > 1.15x threat range, Charge if threat range > 1.15x its longest range, else Hold. Any unidentified in-scope contact gives Hold (range never guessed). A Charge request can therefore only occur against a contact inside the asset leash.
- Regroup: anchors on the asset when one is live, else on the rally; stage `Assemble` then `Assembled` when every live squad centroid is within 80 of its anchor. Under Defend, regroup assembles on the asset, not at the rally.
- Anchors: every anchor is clamped into the asset leash circle (`max(leash,120)`, asset missions), into the order region shrunk by 64 (`max(r-64, r/2)`), and the map; always finite. Held anchors do not move unless the plan or stage changes, or any squad's fresh anchor is more than 48 from its held one, in which case all anchors move together (no per-tick jitter; new squads simply adopt theirs).
- Authority: without `Reposition` in `deviations` the anchors are the order's own baseline (`region.center`, z + 40*(squad-1), clamped) except in lifecycle stages; without `ChangeFormation` modes are the order default (Charge for Raid, otherwise Hold) except in lifecycle stages (Hold); `may_retreat` mirrors `EmergencyRetreat`; heuristic Regroup needs `EmergencyRetreat` (a requested Regroup is honored regardless, anchored inside the region).

Missing information: only `LineOfSight`, `Radar` and `Sonar` contacts are live. Remembered and ghost contacts never become objective, focus, threat or engagement trigger. A current contact without a catalog profile is a legal position (it can be a focus target, reported `LiveUnidentified`) but its strength and range are never guessed: it blocks Pincer, Direct-in-defense and every range-based Kite or Charge decision. The unrelated-contact rule for protection: asset anchors never leave the leash circle around the asset whatever plan is requested, and `assignment.target` stays the asset.

## Tests (`tests/platoon_plans.rs`, 25 tests, focused scenarios on one 2-4 squad fixture)

- `fixtures_are_legal_inputs`: fixture orders/snapshot validate, so other tests exercise legal inputs.
- `plan_stage_and_role_names_are_stable_and_the_report_round_trips`: snake_case names, `ALL` order, report JSON round trip.
- `two_squads_get_distinct_jobs_in_every_plan`: distinct roles and >= 40 anchor separation for Direct/Screen/Pincer on raid and defend; Regroup anchors separate.
- `default_heuristic_chooses_a_plan_that_fits_the_goal`: pincer on identified target, direct on radar blip / hidden / single squad, screen for defend and hold.
- `a_requested_plan_is_a_fixed_choice_that_overrides_the_heuristic`.
- `a_chosen_plan_is_kept_for_sixty_ticks_then_the_request_applies`: 59 vs 60 ticks for a request and for the heuristic; `pending`, `started`, `changed`.
- `a_new_order_revision_resets_everything_and_only_that`: same key keeps stage state; revision and mission-id change equal a fresh planner.
- `withdrawal_and_expiry_win_over_a_plan_and_its_hold_time`, `losing_the_asset_assembles_once_and_stays_assembled`.
- `only_current_contacts_are_live_targets`: remembered/ghost target stays `Hidden` with unchanged anchors; ghost intruder does not engage the screen.
- `an_unknown_radar_contact_is_a_position_not_a_strength`.
- `dead_missing_and_duplicate_units_are_dropped`, `surviving_squads_keep_their_roles_through_losses_and_reinforcements` (a returning, now strongest, squad does not swap roles).
- `screening_protects_the_asset_instead_of_excluding_a_circle` (geometry on both sides, all plans stay in the leash, far contact does not pull), `the_screen_only_fights_what_is_inside_its_leash`, `the_screen_stage_dwells_before_standing_down`.
- `direct_attack_closes_then_commits_and_never_regresses`, `pincer_stages_on_opposite_flanks_then_commits`, `staging_gives_up_waiting_by_timeout_or_deadline_pressure`, `an_attack_is_never_a_permanent_hold`.
- `a_weak_force_regroups_only_with_authority_and_enemies_in_sight`.
- `held_anchors_do_not_jitter_with_every_tick` (static: zero changes in 200 ticks; creeping target: 1-2 changes in 150 ticks).
- `the_same_inputs_give_the_same_outputs_and_planners_are_isolated`.
- `authority_and_finite_bounded_anchors_hold_for_every_plan` (5 regions incl. radius 0 and map edge, 3 orders, 4 plans, NaN and far contacts; NaN region returns no directives), `deviations_gate_repositioning_formation_changes_and_retreat`.

## RED evidence

Skeleton first (full API, stateless "every squad Charge at the legacy anchor" stub), then `cargo test -p ach-core --test platoon_plans --target-dir target/platoon-verification` at about 22:22 on 2026-10-19 with 24 tests: `3 passed; 21 failed`. The tests compiled and failed on behavior (for example `left: Direct right: Pincer`, `left: Spearhead right: Support`, roles equal for two squads, `0 anchor changes`, `Approach` vs `Staging`, 3 vs 2 units kept, withdrawal not producing Regroup). The 3 that passed against the stub were `fixtures_are_legal_inputs`, `a_requested_plan_is_a_fixed_choice_that_overrides_the_heuristic` (the stub echoes the request) and `the_same_inputs_give_the_same_outputs_and_planners_are_isolated` (a stateless stub is deterministic). Full RED output kept at `scratchpad/plan501/red.txt` (session scratch).

Honesty note: I wrote the first implementation before running RED, set it aside (`scratchpad/plan501/impl.rs`), restored the skeleton for the RED run, then restored the implementation. The test file was not changed between RED and the first GREEN attempt except for one weak assertion I strengthened.

## GREEN evidence

First GREEN attempt: 21 passed, 3 failed. Causes were test mistakes, not planner bugs: the default heuristic correctly picks Direct (not Screen) for a defended asset against an outmatched identified intruder, so screen-specific tests now request Screen; a pincer-vs-lone-survivor expectation (one live squad cannot flank, so Direct); a CoverRight role needs a third squad (tests now add one). Code review then found a stage flap (asset-lost Regroup forced back to `Assemble` every tick) fixed together with a new test (`losing_the_asset_assembles_once_and_stays_assembled`), which is the 25th test (written with the fix, not before it; the break-check below proves it catches the fault). Final:

- `cargo test -p ach-core --test platoon_plans --target-dir target/platoon-verification`: `25 passed; 0 failed`.
- `cargo test -p ach-core --target-dir target/platoon-verification`: every suite ok (lib 1, authority 3, budget 2, contracts 6, formations 7, hierarchy 10, observation 3, platoon_plans 25, platoon_policy 4, policy 5, production_planner 37, protection 9, scheduler 4, selectors 16, tactical 32), no failures.
- `cargo clippy -p ach-core --all-targets --target-dir target/platoon-verification -- -D warnings`: clean (this compiles my module through the crate; two clippy lints were fixed on the way).
- `rustfmt --edition 2024 --check` on my two files only: clean (they were formatted with `rustfmt --edition 2024` on those two paths only, never `cargo fmt`).

## Break checks

Done on a scratch workspace copy (`scratchpad/plan501/ws`, so root's concurrent builds never saw a broken file). 18 deliberate faults, each applied alone, all CAUGHT (failing tests in parentheses):

remembered/ghost contacts treated as live (only_current_contacts_are_live_targets); anchors reset every tick (held_anchors_do_not_jitter_with_every_tick); 60 tick hold ignored (2: hold test, weak-force test); all squads the same job (6 tests); withdrawal ignored (withdrawal_and_expiry...); expiry ignored (same); revision keeps state (a_new_order_revision_resets...); dead units kept (3); reinforcement reshuffles roles (surviving_squads_keep... , after I strengthened it: the first version of that test MISSED this fault because of symmetric squads, so it now reinforces the returning squad to make it the strongest); screen ignores the asset leash (3); spearhead holds instead of charging (2); unknown identity treated as known (3); anchors not bounded (2); screen stage with no dwell; Reposition authority ignored; pincer never commits (3); weak regroup ignoring `EmergencyRetreat`; asset-lost stage re-forced every tick (losing_the_asset...). The real file's SHA-256 is `83ff9208a8c6cc245272420105fb647410da6586e5ec2ca5ac5e4c4abf9e39de` before and after the break checks (they never touched it); the test file is `964dd35017044ac33e81e15840eba23171fb9b06f21d5cd1b040af32e27cd2dd`.

## Commands run (all from `D:\code\BAR\adaptive-command-hierarchy`)

- RED: `cargo test -p ach-core --test platoon_plans --target-dir target/platoon-verification` (3 passed, 21 failed).
- GREEN: same command (25 passed); `cargo test -p ach-core --target-dir target/platoon-verification` (all ok); `cargo clippy -p ach-core --all-targets --target-dir target/platoon-verification -- -D warnings` (clean).
- `rustfmt --edition 2024 --check crates/ach-core/src/brains/platoon_plan.rs crates/ach-core/tests/platoon_plans.rs` (clean).
- Break checks: `python scratchpad/plan501/mutate.py` on the scratch workspace (18 of 18 caught).
- Not run: workspace-wide tests, release qualification, native scenarios (not requested).

## Limitations

- Strength is crude: health sums of combat units against profile health; no damage, speed or terrain. The weak-force test uses live health over the per-mission peak, so a squad that was never full looks full.
- `NoPursuit` is only honored through bounds (anchors and focus contacts must be inside the region); there is no separate logic.
- The focus contact has no loss grace: a flickering radar contact may re-pick the focus and, via `assignment.target`, reset the executor.
- Anchor changes (stage change or 48-unit drift) reset the formation executor's slots by its own rule (`select` resets on anchor/target change); the planner minimizes how often it happens but cannot avoid it.
- Commit stages rely on the executors: Charge ignores the anchor while a current contact exists, and flanks reach the target from their own side only because Charge approaches along the unit-to-contact line.
- Units of role Factory/Builder that sit in a squad are passed through as live units; roles and strength use Combat units only.
- Heuristic thresholds (35%/50% weak, 2x outmatch, 48 position error, 15% range margin) are reasonable defaults, not tuned or evaluated against the native scenarios.

## What the coordinator must do (files I do not own)

1. Module export: already present in `brains/mod.rs` (`pub mod platoon_plan;`) as seen at the time of my last build. No other export or Cargo change is needed.
2. Runtime wiring: root's `runtime.rs` already calls the planner and maps `directive.mode` onto the squad selector (seen at lines ~575-640). One thing to check there: the "members changed" test compares `plan_directives` to `self.members` (length and `assignment.units != *units`). My directives list only squads with a live unit and only live, sorted, de-duplicated units, so a roster that still lists dead or missing units, or a wiped squad, compares as changed on every cycle and re-runs the planner each time. That is harmless for correctness (anchors and stage are held) but defeats any cadence saving; compare against live membership instead if that matters.
3. Keep passing a fresh `members` map every update; do not cache directives across missions (a new `MissionKey` resets the planner by design). If the runtime calls `update` faster than the squad selection cadence, nothing breaks (anchors are held), but stage ages are counted in snapshot ticks.
4. Config: expose `requested` (None = heuristic) per root's `PlatoonPolicy`; `requested` changes inside 60 ticks of a plan start are deferred and show up in `report.pending`.
5. Evidence: record `PlatoonPlanReport` as JSON (it round trips). `rationale` is human-readable and not stable API.
