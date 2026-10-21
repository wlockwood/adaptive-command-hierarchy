# ACH-808 report: combined combat execution review (ACH-806 + ACH-807)

Reviewer: fresh read-only Claude sub-agent. I did not write any of the code reviewed.
State reviewed: checkpoint `6ae7625` plus the unstaged working tree as observed 2026-10-20 ~16:40-17:05 Pacific. Root was editing concurrently (README, TODO, `contested_fixtures.rs`, `coordinated_combat.rs`, ACH-809 appeared during the review); the only change I noticed in the reviewed product files was cosmetic (`let target = f.order.target?;` in `select_engagement`). Line numbers are from the files as read.

Verdict: **no Critical or High defects. No authority or observation leak found. The Historical path is byte-identical to the checkpoint.** The Coordinated path loses the narrow-raid goal 4/4 seeds (honest report below), the ACH-807 leash does not hold for non-default selectors, and the default flip is not visible in config identity.

## Findings

### M1 (Medium) - Coordinated combat loses the synthetic narrow-raid goal, with no viability or abort gate

- Where: `crates/ach-core/src/brains/platoon_plan.rs` `select_engagement` (lines ~718-785) and the `mode()` Engaged arm (~1113); runtime mapping `runtime.rs:768`.
- Evidence (probe `runs/ach-808/probe`, `examples/platoon-curriculum/assessment/raid-narrow-center`, seeds 53/67/79/97): Historical on both sides: blue success 4/4, target damage 1.0, 1 loss each. Coordinated/Coordinated: success 0/4, target damage 0.0, blue 3 losses and 1 survivor on every seed. Coordinated blue vs Historical red: identical failure (blue 3 losses, 1 survivor; red lost 4 and "succeeded" at defense). The original goal is therefore genuinely lost under Coordinated, as the task warned; `platoon_behavior.rs` correctly pins Historical on both bots and passes.
- Trace (seed 53, probe4): `Engaged` at tick 246 (6 ticks after Commit), Kite for both squads, focus switches 300 -> 302 -> 303 -> 301, force reduced 4 -> 2 units by tick 360 and 1 by 540; the factory is never reached.
- Cause (from code, not proven by ablation): the trigger is "any one member within `max(own range, enemy range)` of any eligible contact", so a single unit entering an enemy's weapon envelope commits the entire platoon to close to 0.85 of each unit's own range. There is no force-ratio, health, or "is this winnable" gate, no disengage condition other than losing the contact, and `weak`/Regroup only applies with `EmergencyRetreat` and after `MIN_PLAN_TICKS`.
- Recommendation: report the regression as a documented tradeoff (casualty/time vs participation), and consider a bounded gate: engage only if combat-weighted own strength (current health of identified-in-range members) is not clearly below identified enemy strength in scope, or allow the existing Regroup/withdraw rule to preempt `Engaged`. Keep any gate Coordinated-only. Also ACH-806 metrics already show +3 blue losses in the two-lane raid and a failed contested raid; the narrow-raid result is consistent.

### M2 (Medium) - The ACH-807 "no chasing" leash holds only under the default `Heuristic`/`Hold` selectors

- Where: `crates/ach-core/src/brains/squad.rs` `requested_mode` (205-223), `tactical_mode` (133-197); `crates/ach-core/src/formations.rs:142-153` (contact choice) and 178-200 (Charge/Kite/Orbit/Encircle goals). The ACH-807 report flagged this; I verified and quantified it.
- Mechanism: `assignment_observed` only moves `anchor`. For Defend, `assignment.target` is the own asset, so `FormationExecutor::execute` falls back to the current contact nearest the anchor (any distance, any identification) and, in Charge/Kite/Orbit/Encircle, sends units to `contact.position.toward(unit, range*0.65 or 0.85)`, limited only by the region guard (radius 2100 in the BAR fixtures).
- Reproduction (probe5, `raid-two-lane-breach`, seed 53, blue Direct/Coordinated, red legacy Defend/Coordinated, only `bots[1].selector` varied): max red `CombatIntent` destination distance from the asset (2560,768): Heuristic 286, Hold 286, Tactical 893 (16 destinations over 420), Kite 1027 (13), Charge 1254 (107). Under Heuristic the leash held (max 286-294 over seeds 53/31/43; leash 256 plus spacing/slot offsets).
- Impact: `baselines.rs` runs all 7 selectors (`SELECTORS`, line 14) and any config using `tactical`/fixed selectors for a Defend bot chases. Default-selector opponents are safe.
- Recommendation: Coordinated-only, bounded: for `MissionKind::Defend` whose `target` is a live own asset, restrict the executor's contact choice to contacts within the asset leash (and their reach) and clamp the final destination to a circle of `ASSET_LEASH` (+ slot allowance) around the asset. Add a test with `SelectorPolicy::Charge`/`Tactical` and a contact 800 away asserting destination within the leash. Historical must stay untouched.

### M3 (Medium) - Silent default flip: older configs, frozen inputs and trained models now run Coordinated with no change in config identity

- Where: `runtime.rs:113-117,153` (`combat_execution` defaults to Coordinated and is `skip_serializing_if = is_coordinated`); `crates/ach-runner/src/artifacts.rs:126-130` (`configuration_fingerprint` is computed from the serialized config); `crates/ach-core/src/platoon_policy.rs:344-348` (stage one-hot as a model input).
- Triggering case: any existing config JSON (examples, training campaigns, a frozen PPO control) without `combat_execution` deserializes as Coordinated. Because Coordinated is skipped on serialization, its configuration bytes and `configuration_fingerprint` are identical to a pre-change run that behaved Historically. Only the manifest `bundle`/`executor_version` strings distinguish them, and `inspector.rs:233` re-encodes the parsed config, so an old artifact validates as if it were Coordinated. The inverse also holds: an explicit `historical` config serializes `"combat_execution":"historical"`, so its fingerprint differs from an old run with identical behavior. I verified (see "Verified correct") that the *behavior* is identical; the *fingerprint* is not.
- Model distribution shift: the learned head's inputs include the stage one-hot (index 4 = Engaged) and time-in-stage. Models trained under Historical never saw `Engaged` for Direct/Pincer; Coordinated evaluation feeds them that combination (and resets `stage_started` on every engage/release).
- Recommendation: keep the default if intended, but (a) make the fingerprint/identity carry the execution version, e.g. always serialize `combat_execution` in the manifest `configuration` view or include `executor_version` in the fingerprint input, (b) require frozen training/evaluation configs to pin `combat_execution` explicitly, and (c) either retrain/relabel the learned head under Coordinated or evaluate it as an out-of-distribution transfer. Add a runner test asserting the bundle/executor labels for the four (policy x execution) combinations.

### L1 (Low) - Historical controls can still run Coordinated planner code through the teacher

- Where: `crates/ach-core/src/runtime.rs:698` calls `self.planner.clone().update(...)`, and `PlatoonPlanner::update` (`platoon_plan.rs:449-463`) now hard-codes `CombatExecution::Coordinated`.
- Impact: today this is harmless because the plan kind is chosen by `heuristic()` before engagement selection and the clone is discarded, so teacher labels are unchanged (and no model path was exercised in my identity check). It is fragile: any future change that lets engagement affect plan choice would silently contaminate Historical teacher labels. It also means any external caller of `update()` silently gets new behavior.
- Recommendation: call `update_with_execution(..., self.config.combat_execution)` at 698, and consider making the `update()` default explicit in its doc.

### L2 (Low) - Engagement release has no time grace; contact visibility flicker flaps the whole platoon

- Where: `platoon_plan.rs` `select_engagement` (~757-785) and the release branch at ~576-581.
- Hysteresis is spatial only (`REANCHOR_DISTANCE*2` range margin, and a `margin*own.len()` near-tie rule). If the focus drops out of LOS for one planner tick it is released immediately, stage returns to Commit, every squad's `assignment.target` flips back to the factory, and `FormationExecutor::select` resets slots/phase/dwell (`formations.rs:50-72`); reacquisition repeats the reset. ACH-806 review item 2 asked for explicit grace; the test `engagement_releases_stale_contacts_and_obeys_lifecycle_and_authority` asserts immediate release.
- Recommendation: keep a released focus for a short bounded grace (for example 2 planner intervals) as search-only, never as a live claim, then release.

### L3 (Low) - Defense anchor has no hysteresis on the threat boundary

- Where: `crates/ach-core/src/brains/platoon.rs` `assignment_observed` threat test (line ~196) with `THREAT_MARGIN` 64 and `age <= 2.0`.
- A contact straddling `range + 64` of the asset toggles the anchor between the asset and a forward point up to 256 away on successive execution ticks; every toggle resets the formation (`formations.rs:50-56`). Measured in probe3 under Coordinated pressure: 27-33 red destination changes greater than 64 units per 2160-tick run (versus 4 with no pressure). Bounded and not harmful in the runs observed, but it is command churn.
- Recommendation: a release margin (for example enter at `range+64`, leave at `range+128`) or a minimum anchor dwell.

### L4 (Low) - Executor contact choice and stale directive ignore the planner's eligibility; directive can lag a tick interval

- Where: `formations.rs:142-153`; `runtime.rs:763-840` (planner cadence 6 vs execution cadence 3 or 15).
- When the directive's `target` id is no longer a current contact (dead, lost, or an out-of-region/unidentified/radar-blip case the planner would have rejected), the executor silently substitutes the nearest current contact to the anchor. The planner's eligibility (identified, in region, `position_error <= 48`) is therefore not an invariant of what units move toward; it only governs the planner's own shared focus. `UnitExecutor` always emits `target: None, pursuit: false` (`unit.rs:32-37`), so no entity target or lock is ever claimed (verified), but destinations can still follow an ineligible contact. Pre-existing and independent of Coordinated; noted because ACH-806 describes eligibility as a safety property.
- Recommendation: when a directive carries a contact id that is not current, hold the anchor rather than falling back to any contact, for Coordinated only.

### L5 (Low) - Artifact `known_limits` text changed for Historical manifests; version labels untested

- Where: `crates/ach-runner/src/artifacts.rs:130` (`known_limits`: "no team coordination" became "no allied-platoon strategy"). `bundle`/`executor_version` for all-Historical configs are unchanged (`scripted-poc-v1`, `complete-platoon-v2`, `deterministic-five-modes-v2`, `...-coordinated-execution-v3`), which I confirmed by reading, but the manifest bytes still differ. No test in `crates/ach-runner/tests` asserts any of these labels.
- Recommendation: restore the old string for Historical (or mark the change as cosmetic), and add a label test for Historical/Coordinated x Legacy/non-Legacy. `baselines.rs:253` still hard-codes `deterministic-five-modes-v1` even though baseline runs now default to Coordinated.

### I1 (Info) - Behavioral notes for qualification

- A single squad, including a detached scout, can trigger a whole-platoon engagement (by design; the code comment calls this out). Eligible contacts include any identified `Combat`-role contact with `damage > 0`, so defensive structures with weapons are valid focus.
- When `ChangeFormation` is not permitted, `mode()` returns Charge before the Engaged arm (`platoon_plan.rs:1101-1111`), so the engaged force uses Charge (0.65 range) rather than Kite (0.85, artillery standoff). The tests only cover the Kite case.
- A recorded stationary-factory search position persists until the mission key changes; if the factory dies out of sight, the force keeps searching that position until the deadline, as it previously searched the region center. This is consistent with "no destruction evidence" but means a destroyed factory is not detectable by this path. Radar contacts that carry an identity and `position_error <= 48` can also update the cache; no `age_seconds` check applies.
- Stage after a lost engagement jumps to Commit, which skips Pincer `Staging`/Direct `Approach` if engagement began early.
- `contested_fixtures.rs` was relaxed by root during the review to tolerate a decisive pre-deadline factory loss. The added assertions (final frame before deadline, terminated and not truncated, original asset absent, not successful) look bounded and correct.

## Verified correct

1. **Authority/observation:** `select_engagement`, `resolve_target`'s cache write, and `assignment_observed` read only `ActorSnapshot` (`own`, `current_contacts`, `profile_for_contact`, `profiles`) and the `MissionOrder`; no referee, world, or hidden state. Contacts are `current()` only (LOS/Radar/Sonar) in `Facts::new`; remembered/ghost contacts never become a focus, target, or threat. Unidentified contacts are never engaged or used as threats (range is not guessed).
2. **No invalid live target claims:** the engaged focus requires a current identified `Combat` contact distinct from the ordered target, inside the mission region, with `position_error <= 48`; the cache requires a current identified zero-speed `Factory` contact with `position_error <= 48`. Contacts are enemy contacts, and `assignment_observed` additionally rejects any contact whose id is an own unit. `UnitExecutor` emits `target: None, pursuit: false` for every command, so the focus never becomes an engine target lock.
3. **Cache scope/reset:** `ordered_search` is written only from a current identified stationary Factory that matches `order.target`, is consumed only by `geometry()` for the objective position, never touches `target_id`/`target_state` (stays `Hidden`/`Live` per the real contact), and is reset on any `MissionKey` (id or revision) change (`platoon_plan.rs:482-485` replaces the whole planner). The `engagement` focus is cleared in `start()` (plan change) and replaced when lifecycle (Expired/Withdraw/asset-lost), authority (no Reposition, non-Raid, non-Destroy) or plan (not Direct/Pincer) no longer permit it. No state is shared across missions.
4. **ACH-807 integration call site (`runtime.rs:829-839`):** `assignment_observed` is evaluated lazily only when there is no plan directive (Legacy policy, terminal, or a squad with no directive), and only under Coordinated; Historical keeps `assignment`. It reads the per-tick snapshot `s`. Missing/dead/inactive/mismatched assets fall back to the historical assignment (region-center anchor; no other unit substituted). Defend squads never leave the 256 leash under the default selector (probe3, max destination 273-294 from the asset on seeds 53/31/43).
5. **Historical independence (strong evidence):** I extracted checkpoint `6ae7625` with `git archive` into `runs/ach-808/base` (read-only git use), built the same probe against the checkpoint and against the working tree with every bot forced to `combat_execution = Historical`, and ran 108 episodes (both curricula, assessment plus development directories, platoon policy as-is/coordinated/direct overrides, seeds 53 and 31). The FNV hashes of state hashes, `decisions` JSON, `actions` and `summary` were **identical in all 108 rows** (`runs/ach-808/new-hist.txt` vs `runs/ach-808/base.txt`). The Historical code path only additionally executes the cache write in `resolve_target`, which is cleared every tick before use (`platoon_plan.rs:564`); there is no RNG use or ordering change. No model/teacher path was in the corpus.
6. **Serde/config:** `BotConfig` stays `#[serde(default, deny_unknown_fields)]`; the new field is optional on input, omitted when Coordinated, and `ExecutionIntent::Engage` is a new snake_case variant. `cargo check --workspace --all-targets` is clean. Old configs load (as Coordinated; see M3).
7. **Tests run (separate target dir `runs/ach-808/target`), all green:** `cargo test -p ach-core --test asset_defense --test coordinated_engagement` (12 + 6), `--test platoon_plans --test protection --lib` (9, 25, 7), and `cargo test -p ach-minibar --test platoon_behavior --test coordinated_combat` (3 + 2, including the Historical narrow-raid goal and the native participation/defense regressions).

## Could not verify

- The cause of the narrow-raid loss (M1) by ablation; the trigger/commit analysis is from code and a decision trace.
- Any learned-policy or teacher path (no model or sampling in my corpus), so M3's model-shift concern and L1 are from code reading only.
- Real BAR fidelity; all native results are MiniBAR approximations.
- The full workspace suite and root's runs (`runs/engagement-baseline-2026-10-20`) were intentionally not run or touched. I did not inspect root's `design-docs/ACH-Coordinated-Combat-Results.md`.

## Reproduction

Everything is scratch under ignored `runs/ach-808` (about 3.4 GB; `base/` is the extracted checkpoint, `target`/`target-base` are cargo dirs): `probe` (narrow-raid hist/coord matrix), `probe2` + `probe2b` (108-run identity comparison, outputs `new-hist.txt`/`base.txt`), `probe3` (defense leash and churn), `probe4` (engagement trace), `probe5` (selector sweep). Run e.g. `CARGO_TARGET_DIR=...\runs\ach-808\target cargo run --release --manifest-path runs\ach-808\probe5\Cargo.toml`. Test logs: `core-tests.log`, `minibar-tests.log`.
