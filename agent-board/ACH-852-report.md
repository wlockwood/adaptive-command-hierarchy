# ACH-852 report: independent line / efficiency integration review

Status: DONE (read-only; no builds, no source/test/config/doc edits, no Git writes, `runs/` untouched).
Reviewer: fresh Claude sub-agent. Reviewed the uncommitted working tree on top of `13e149a`
(2026-10-21 about 05:15 Pacific, including the final ACH-853 `reward.rs` patch and `ACH-853-report.md`).

## Verdict

No Critical or High finding. The reward profile, typed clocks, identities and defaults are consistent and
Legacy/Assigned stay byte- and RNG-identical by construction. Two Medium findings concern the physical
`Line` rule (both are reasoning-based, unverified natively, and neither is a safety/authority defect):
the lane replaces the raw goal's lateral component with a hand-over that only fires on in-range contact,
and cached lanes are never released across a combat interlude. Everything else is Low/Info or a validation gap.
Consistent with the recorded native evidence (no universal promotion), the M1 mechanism is a plausible
explanation for the 6-percent slower standard-frontage line result; that link is a hypothesis, not measured.

## Findings by severity

### Critical / High

None found.

### Medium (potential defects, unverified)

**M1. Line lane replaces the raw goal's lateral coordinate; the only release is a nearby in-range contact.**
`crates/ach-core/src/combat_positioning.rs:404-439` (per-unit rewrite) with the gate at `:224-247`.
`shift = lane - project(preferred)` and `candidate = preferred + lateral * shift` set the goal's lateral
coordinate to the cached lane. The lane is the unit's own (compressed, AoE-spaced) lateral coordinate
relative to the rally-to-region-center axis, not the goal's. Hand-over to normal assignment happens only when
`focus` exists or a legal armed/unknown/target contact is within `max(u.range, contact range) + 48 + error`
of some mover (`:230-246`).
Trigger by reasoning: pre-combat Raid, a visible enemy or last-known target whose lateral offset from every
lane exceeds that range. Raw goals aimed at it keep their forward coordinate, so units advance parallel to
the axis, reach the goal's forward coordinate with an out-of-range lateral gap, become "stopped"
(`:649-663`, `CancelOrders`) and stay parked while `line_staging` remains true until the deadline. Even when no
stall occurs, convergence toward an off-axis enemy starts only once it is in range, which delays engagement
versus Assigned. Current examples (region radius 2100, untargeted Attrition raids, enemies near the axis) hide
this, so passing native cases do not exclude it.
Existing test: none covers an off-axis enemy beyond range (`advance_line_*`/`screen_line_*` tests at
`:823-1000` use near-axis contacts).
Bounded recommendation: keep the lane only while the unit still has meaningful forward distance to the raw
goal (for example release the lane for a unit once its remaining forward distance to `raw` is below about
`u.range + 48`), or only apply the lane shift when the raw goal's lateral offset from the lane is below the
front width. Add a paired test: off-axis contact outside range must not leave members parked at their lanes.

**(none other Medium.)**

### Low

**L1. Cached lanes survive combat interlude and are re-imposed when staging resumes.**
`combat_positioning.rs:91-92` retains lanes only for units still in `movers`; `:267-271` prunes owner/epoch
mismatches only while `line_staging` is true; clears happen only on mission change (`:65`), reconfigure
(`:43`) and revision change. After a fight (gate false, units in surround stations) with the same owner/epoch,
the pre-combat lanes are reused, so survivors are pulled laterally back to old coordinates, possibly crossing
the cohort that the lanes were meant to prevent. Travel separation and the allocator still bound legality.
This also matches the spec phrase "cached survivor lanes stable" only if stability across combat is intended.
Recommendation: `if allowed && !line_staging { self.lanes.clear(); }` (reseed from the observed natural order
afterwards) or document that stale lanes are intentional; add a test through false-then-true gate transitions.

**L2. No hysteresis on the contact gate.** A contact oscillating at `range + 48 + error` flips `line_staging`
each execution tick, changing `preferred`/`requested` by more than the 12-unit station cache tolerance
(`:441-454`) and churning stations. Low; use a latched hand-over per focus episode or a small margin.

**L3. Lane spacing is fixed at seeding.** `line_spacing = spacing + 0.02` (`:251`) is read when lanes are
(re)seeded (`:272-281`) or a new member is added (`:283-299`). If a larger-splash contact is observed later,
the allocator spacing grows past the lane spacing; the allocator keeps legality but may shuffle the line.
No safety issue; note for interpretation of the "AoE front".

**L4. Casualty-ordering blind spot when survivors are fewer than the roster minus losses minus one.**
`crates/ach-train/src/reward.rs:200-204` and `:339-355`: `credit = min(surviving, initial - losses)`. If
`surviving_units < initial_combat - losses - 1` (units that are neither alive-and-active nor counted as
combat losses, for example inactive/transferred units), consecutive loss counts give equal credit and the
faster extra-loss result can still win by up to `3.75/N`. ACH-853 residual (a) names only the zero-survivor
case; the general condition is the same blind spot (Legacy shares it). Not reachable with normal reinforcement
(`surviving >= initial - losses`). Recommendation: add the condition to the documented limits; no code change
required unless native outcomes can show such gaps.

**L5. Preparer: `--travel-formation` has no test and no documentation.**
`tools/prepare-motion-experiment.py:35-96,141-148`; `examples/bar-motion-experiments/README.md` documents only
`--mode`. Behavior reads correct (learner bot only, opposition/goals/resources untouched, `assigned` pops the
key, omitted preserves scenario values, Historical+Line rejected, receipt records override and per-scenario
value). Add a README line and a smoke test; note the receipt's `effective_flags` omits `travel_formation`
(it is in `travel_formation_override` and per-scenario `travel_formation`).

### Info

- I1. The time bonus is subordinate to casualties by design: `B = 3/N`; PPO divides the score by 1000, so a
  100-tick saving in an 1800-tick window moves the PPO reward by about 4e-5 (N=4). Advantage standardization
  may make it visible only in near-uniform batches. This is a signal-strength expectation, not a defect (also
  disclosed in ACH-849). Do not claim efficiency learning before matched measurements.
- I2. `success_time_v1` `stats.successes` uses the credited Withdraw gate, so success rates are not comparable
  with Legacy reports (disclosed in ACH-853). Reports tag the profile; keep comparisons within a profile.
- I3. `executor_version` uses "any bot" for flags (`artifacts.rs:30-72`), so Line on side 0 plus synchronized
  on side 1 is labeled synchronized-advance-line-v21; the side-specific `configuration_fingerprint` is what
  distinguishes it (and swapped sides). Labels are compatibility names, not per-side declarations.
- I4. `models/platoon/geometric-headroom-candidate-2026-10-21.json`, `examples/bar-efficiency/`,
  `crates/ach-train/src/reward.rs` and the new tests are untracked; they must be committed together or the
  example and `reward` module are not reproducible from the repository.
- I5. Pre-change PPO/ES checkpoints cannot resume (build identity differs); new manifests always carry
  `travel_formation` in `configuration` (matches the existing treatment of the other motion flags; old
  binaries with `deny_unknown_fields` cannot read new manifests, old manifests read fine via `serde(default)`).

## Validation gaps (not defects)

1. No native Raid episode asserts `time_status == Awarded` end-to-end. The only native reward test is a
   Withdraw fixture (`reward.rs` `es_and_ppo_paths_share_one_reward_for_the_same_native_episode`). Raid
   bonuses depend on `outcome.actor_completed`, which for Attrition/Destroy requires `destruction_evidence:
   "witnessed"` and legal witnessing of the kills. The example Raid scenarios set it, and ACH-848 reports zero
   actor/referee disagreements, but root should inspect the first diagnostic rows (`reward_components.time_status`)
   of the success-time campaign and confirm raids are `awarded` before relying on the signal.
2. `PolicyEpisode`/`EpisodeMetrics`/`EpisodeResult` clock parity is tested by `success_clocks.rs` and the
   extended compact/policy tests, but I could not run them.
3. The 8 default-parity native cases / state-hash parity for Assigned must be re-run by root after these
   edits; by inspection the default path is inert (see below), not proven.
4. Line physical behavior is covered only by single-call positioner tests; no multi-tick native test for
   gate transitions, off-axis enemies, reinforcements entering the cohort, or held-unit release.
5. Python preparer: no test (see L5).

## Verified correct (by code reading)

Reward profile (`crates/ach-train`):
- One reward function: `ScenarioCase::reward` (`lib.rs:248-277`) is the only caller of
  `reward::score_components`; used by `accumulate` (ES candidate/center train+dev, PPO greedy train/dev, and
  `evaluate_baselines`, `lib.rs:692-753,764-795`) and PPO sampled rollouts (`gradient_training.rs:~755-835`);
  diagnostics reuse the same `RewardComponents`; `as_parent_config` carries `reward_profile`
  (`gradient_training.rs:190-194`).
- Resume by profile: field is `skip_serializing_if is_legacy`, enters `bundle_fingerprint` (serialized config,
  `lib.rs:881-921`) and `gradient_fingerprint` (`gradient_training.rs:475-483`); a differing profile fails
  with "config changed since checkpoint". Unknown profile names are rejected by `deny_unknown_fields`/enum.
- Legacy: the Legacy branch returns `score_outcome(...)` unchanged (`reward.rs:315-338`); `score_outcome` and
  `goal_qualified` in `lib.rs` are untouched; no RNG consumed; new report/history/checkpoint fields are
  omitted for Legacy (`reward_components: Option` + skip, `center_development_reward_components` skip, history
  rows add keys only for non-Legacy, `reward_contract` strings identical).
- Time bonus gates (`reward.rs:246-292`): requested Raid/Withdraw only, final mission == requested, profile-
  qualified goal (Withdraw gate on credited survivors), actor completed and `actor_status == Completed`,
  per-side clock present and valid, `issue <= tick <= episode ticks`, `tick <= min(deadline, expires)`;
  Hold/Defend/Delay get `MissionIneligible`. Not tied to opposition termination: the clock is per side.
- Bounds: casualty gap `12/N` exceeds `B + B/4 = 3.75/N`. ACH-853 patch (final, visible):
  `excess_loss_debt = (12/N) * max(losses - initial_combat, 0)` is subtracted inside `survival`, sums
  identity holds, tests cover N in {1,2,4,12}, loss counts N-1..N+4, 1e6 and `usize::MAX`, `initial_combat = 0`,
  Legacy bit identity and contract strings. Math re-derived: below the roster each extra loss reduces credit by
  one when `surviving >= initial - losses` (see L4), past it the debt adds exactly `12/N`.

Typed clocks (`crates/ach-minibar/src/runner.rs`):
- `objective_success_ticks` exists only on `EpisodeResult`/`EpisodeMetrics`/`PolicyEpisode`/`PreparedRun`
  (none derive Serialize); `EpisodeSummary`, `SideOutcome`, referee.json and actor snapshots are unchanged and
  a test asserts the summary JSON lacks the key. `record_success_tick` takes the existing sticky latch
  (`objective_success[side]`, `:806-812`), resets beside the latch on revision change (`:796-800`), never
  overwrites the first tick, and the final fallback (`:852-856`) uses the same latch and tick. Full, metrics and
  policy paths share `run_prepared`, so parity is structural.

Line (`ach-core`, `ach-runner`):
- Defaults: `TravelFormation::Assigned` is `#[default]`, skipped on serialization (`runtime.rs:130-142,189`), so
  old configs/fingerprints/scenarios are byte-identical; with Assigned `advance_line=false`, `line_staging` is
  false, `lanes` stays empty, and `configure` adds only a comparison; default combat output is untouched.
- Line is enabled only for coordinated/synchronized execution (Historical + Line is `InvalidInput`,
  `runtime.rs:289-294`; also rejected before artifacts by the runner, `line_identity.rs`) and not when
  `plan_context.plan == Some(3)` (index 3 = `PlatoonPlanKind::Regroup`, `platoon_plan.rs:96`); terminal/expired
  orders are excluded by `allowed`; non-Raid missions by `order.kind == Raid`; held units, non-combat or
  immobile units and units farther than `max(range,1000)` from the median are outside the cohort and per-unit
  rewrite (`:256-265,409-416`).
- Lanes: sorted by `total_cmp` then `UnitId`, stored in a `BTreeMap`, so no hash-order or float-order
  nondeterminism; initial seeding preserves the observed lateral order at one AoE spacing + 0.02; survivors
  keep lanes through casualties; an owner or epoch mismatch removes only that unit's lane and a changed order
  key (mission/revision) or reconfigure clears all (`:43,65,267-271`); no teleport, stat, referee or reward
  input is read (`snapshot` and `order` only).
- Geometry: `candidate = preferred + lateral * shift` changes only the lateral component, so the raw
  forward projection is preserved (diagonal axes included); everything downstream is unchanged and the
  allocator, authority/map/leash bounds, exclusion zones, `forward_limit` and travel avoidance still decide
  the final station; the firing branches run first and the rewrite is skipped whenever `focus` exists.
- ACH-851 P2 (Screen jobs with empty engagement set) is addressed: the gate at `:227-247` independently
  checks legal nearby combat/unknown/target contacts within weapon range (`+48 + position_error`), and
  `screen_line_does_not_override_in_range_combat_with_empty_engagement_members` pairs it with the no-contact case.
- Identity (`artifacts.rs:30-72`): `line` selects v20-v27 over (synchronized, turn_aware, approach) with the
  published names; the else-branch is the unchanged v10-v19 table; the unit test for the eight old versions is
  unaffected; `configuration_fingerprint` hashes `(executor, config)` where the config includes nondefault
  `travel_formation`, so line variants and swapped sides differ (nine distinct fingerprints and the swapped
  case are asserted in `line_identity.rs`); manifest `configuration` writes the explicit flag per bot.
- Preparer: only `bots[side]` is modified, scenario content (opposition, goals, resources, catalogs) is
  re-encoded unchanged, `line` is an explicit option, not part of any mode, and `combined`/other modes do
  not imply Line.

## Could not verify (no builds, read-only)

- Compilation and the test suites (reward, success_clocks, compact/policy parity, motion_config,
  line_identity, positioner tests); expected values in the geometry tests were re-derived by hand
  (midpoint 912.5/847.5/867.5 and spacing 96.02) and agree.
- Native default-parity state hashes, and any real-raid behavior of M1/L1/L2.
- The `runs/ach-851` pilot data and the contents of the untracked model.
- Exactly what "detached" jobs map to in the cohort filter: detached units that carry a `CombatIntent` with a
  destination, are Combat role and mobile, are treated like any other mover; non-combat or idle units are
  excluded by role/speed. I found no separate detach flag consulted by the rule.

## Ownership

Returned to root. No file other than this report and my ACH-852 index row was changed.
