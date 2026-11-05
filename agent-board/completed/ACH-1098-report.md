# ACH-1098 report: multi-platoon design, fixtures and acceptance review (Claude, 2026-10-25)

Independent read-only review of [the spec](../../design-docs/ACH-Multiple-Platoons-Spec.md), [the plan](../../design-docs/ACH-Multiple-Platoons-Plan.md) and [ACH-1097](ACH-1097-multiple-platoons.md) against the source I could read. **No source edit, scenario generation, Cargo, native episode, executable replacement, campaign change or training launch.** Source line numbers below are from my reading on 2026-10-25 and root's `runtime.rs` and `runtime_team.rs` were changing during the review; several findings may already be addressed, which is noted where I saw it. Nothing here is runtime qualification.

## 1. Architecture review

No second competing architecture is proposed. Findings are ranked; B = blocks a safe native run unless fixed or explicitly pinned by a test, R = risk to pin, V = verified consistent in source.

### Authority and ownership

- **V** `Roster::authorize` checks `(owner, epoch)` per unit (`roster.rs:85-96`), `transfer` increments the epoch and checks the expected source token (`:56-82`), and a duplicate insert is `Duplicate`. Stale tokens cannot authorize after a transfer, so the plan's transfer-then-reset ordering is supported by existing primitives.
- **V (in flight)** Root's `PlatoonBinding` and `step_subordinate` (`runtime_team.rs`) already gate the legacy enrolment of every unseen own combat unit (`binding.is_none()` guards at `runtime.rs:922,1073,1101,1130`), skip the context's private quartermaster (`:933,1191`) and swap in the single authoritative roster and a shared proposal counter, restoring both on success and error. This closes the largest hazard I found in the legacy code (a context fed the full snapshot enrolling every combat unit into its own squads).
- **B1 Controller identity collisions must be impossible, not just unlikely.** The legacy code derives squad owners as `ControllerId(10 + squad.0)` (`runtime_team.rs:15` for the unbound fallback, and earlier call sites); `ControllerId(2)` is the parent, `3` the quartermaster (also hard-coded in `Roster::insert`/`transfer`, `roster.rs:36,67`) and `4` the scout owner (`runtime.rs:438`). Two platoon contexts that both create `SquadId(1)` would both be `ControllerId(11)` under the legacy path. The binding replaces this with an explicit `owners` map, but `squad_owner` falls back to `ControllerId(0)` for a squad missing from the map (`runtime_team.rs:16`). In `reconcile_members` that fallback makes every member fail the owner check and **silently drops the whole squad from `members`** (`runtime.rs:990-1006`). Require `squad_owner` to return an error (or the context to refuse to step) when a bound squad has no owner, and test it: bound platoon with a squad missing from `owners` must fail loudly.
- **R `update_binding` resets every movement cache of the receiving context when its assigned set changes** (`runtime_team.rs:~44-70`: waypoint settler, combat positioner, withdrawal/assault/terrain navigators, approach pacer are all reset). Consequence for a reserve unit joining an engaged platoon: station reservations, flank slots and lane assignments of the existing members are discarded at the transfer tick, which can cause a visible re-formation hiccup that the fixed-allocation control never has. Pin with a fixture event ("transfer into an engaged platoon") and compare per-member movement continuity versus the fixed arm; if it thrashes, reset only the joined unit's entries.
- **R Assignment history must be recorded before any context's reconcile pass.** `reconcile_members` removes roster records for any unit missing from the snapshot (`runtime.rs:990-1006`, including units owned by siblings through the shared roster). Loss attribution must therefore come from `TeamAssignments` history captured at the previous decision boundary, never from the roster at loss time.
- **R Transfer reset obligation.** `CancelOrders` maps to `CancelTarget::Orders` and `SetFireTarget{None}` clears only the fire preference (`commands.rs`, `contracts.rs:502-505`); accepted means the native engine accepted the action, reported one tick later through `PendingActions::feedback`. The plan correctly keeps the unit transferring until both acceptances arrive. Pin: an off-cadence transfer, a rejected reset (unit stays blocked), a delayed acknowledgment arriving after a second transfer (must route to the originating context and never restore authority), and a death during the reset window.

### Feedback, evidence and shared channels

- **B2 One drain, one routing table.** `World::take_witnessed_destructions(side)` is destructive (`evidence.rs`), and `MiniBarStrategy` holds a single `feedback`, `snapshot`, `pre_step_los` and `previous_own_poses` (`ach-minibar/src/lib.rs:37-48,64-113`). `supply_feedback` replaces the command results and appends destructions. For a team host this needs: one drain per tick per side, one `LegalContactFrame`, and a routing table `ProposalId -> originating context` so a delayed result for an old proposal reaches the context that issued it and is ignored (not reassigned) if that context no longer owns the unit.
- **R Kill evidence is team knowledge.** A Raid platoon's `Destroy` confirmation depends on a `WitnessedDestruction` at line of sight (`brains/platoon.rs`, see ACH-1095 for how a kill without sight stays unconfirmed). With a team snapshot, a **sibling's** sight at the death step confirms the Raid platoon's target. This is consistent with the spec's "knowledge is not authority", but the fixtures must record which unit's sight produced each confirmation, and a control must not credit a Raid platoon whose kill no team member saw.
- **R Policy streams.** If any platoon uses a learned or sampled policy later, per-platoon RNG seeds must derive from the episode seed and `PlatoonId`, not from a shared advancing stream, or results depend on platoon step order. Team mode rejects sampling today; state the derivation anyway so permutation tests exist from the start.

### Cohort and transfer accounting

- **B3 Losses must be attributed by assignment at the step in which the death occurs.** The referee ledger is keyed by entity only (`evaluation.rs:22-107`; `count/resources` are per side, `combat_count` and `minimum_combat_value` at `:163` and `:187` are whole-side). Required rule, to be pinned before any outcome: the owner is the assignment recorded at the last controller decision before `World::step`; a unit that dies while `transferring` (reset not yet acknowledged) is charged to the **destination** platoon; one death is charged exactly once; reserve losses are charged to the reserve; the sum over platoons plus reserve equals the side total in every test. A same-tick transfer-and-death case needs an explicit test.
- **R Reward/outcome side totals.** `SideOutcome.combat_value.minimum_initial_unit_value` and `surviving`/`lost` are side-level; keep exactly one side-level total and add per-objective rows (as the spec says). Do not reuse the single-mission `SideOutcome.success`/`actor_completed` for a team side: they cannot represent two objectives.

### Simultaneous deadlines and termination

- **B4 The runner loop assumes one mission per side.** In `runner.rs` the horizon is the maximum `c.bots[i].deadline` (`:870-876`), success latches and violation counters are per side (`:866-868`), the latch reads `host.bot.mission()` (`:971-990`), and the loop breaks when every controller's bot status is terminal (`:995-1001`). For a team side the horizon must come from the **maximum over the team's platoon deadlines and the opponent's**, latches must be keyed `(side, platoon, MissionKey)`, and early termination must require every required objective on both sides to be terminal. Pin: Raid completes at tick 1,800 while Defend runs to 6,000; the episode must not end at 1,800 and the Raid latch must not reset.
- **V** `objective_met` is a pure per-tick predicate (`evaluation.rs:110-140`): `ProtectUntil` is true only at `w.tick == tick`, `Destroy` is `losses.contains(target, issued, deadline)`. Evaluating each objective every tick (as the runner already does for one) works for several, provided the latch is per objective.
- **R After a platoon's mission is terminal, its units get fallback behavior** (a terminal Raid becomes a Withdraw toward the rally, a terminal Defend a Hold: `runtime.rs` execution block). The first policy allocates only from the reserve, so survivors of a completed Raid are idle while another objective may still need force. Decide and pin one of: leave them (simple, state it), or release them to the reserve through the same atomic transfer and reset. Do not leave it implicit; fixture A includes the early-Raid case that exposes it.

### Boundaries

- **V** Team mode is rejected for PPO; replay reconstruction from actions plus hash verification is retained; omitted team fields keep legacy serialization. Fingerprints must include the team scenario, policy settings and assignment settings (plan Task 4 covers it); add a test that changing only `allocation` (Fixed versus ReserveByShortfall) changes the configuration fingerprint.
- **R `request_reinforcement` deviation.** Orders carry `PermittedDeviation::RequestReinforcement` by default (visible in captured missions); team config forbids the setting. Confirm team orders omit the deviation, or document that the deviation without a configured request is inert.

## 2. Two reachable battle layouts

Both reuse the existing procedural generator family and its inspected maps rather than new terrain. Coordinates below come from the frozen fresh-review cases (`runs/ach-1094/fresh-review`: flat `train/0018`, choke `development/0002`); every new coordinate is a **proposal that root must validate with the body-clear and TerrainService checks** before freezing. Both sides are teams (so pressure on the home asset is real), side 1 always uses a fixed allocation, and only side 0 varies allocation between arms.

### Layout A: flat crossroads race (about 20 v 20)

- **Map** procedural flat, 6,272 x 3,712, heights all 0 (checked in `map-train-0018.json`), so reachability is not terrain-limited; the movement mask is the catalog's ground class.
- **Existing anchors**: side-1 protected factory at (4784, 1856); side-0 start cluster near (1660, 1815); side-1 start cluster near (4032, 1823); authority region radius about 3,700 around (3136, 1856).
- **New**: side-0 `home-asset` (an own radar tower, a stationary non-combat own asset as `missions.rs` requires) at about (1536, 3008); side-1 mirrored home asset is not needed. Side 0: Platoon R (Raid on the factory, assembly region near (3328, 1856)), Platoon D (Defend `home-asset` until tick 6,000, assembly near (1536, 2816), radius 160), reserve staged near (1920, 2432). Side 1: a fixed Raid platoon against `home-asset` and a fixed Defend platoon on its factory.
- **Disclosure**: the factory is disclosed exactly as in the family (the supplied own radar tower beside it, `radar-0` at ±320), or by side sensors; I did not verify the semantics of the sensor fields beyond the existing defaults `{error 8, radar 0, sight 0}`, so this needs root's choice. The enemy's Raid target is disclosed because it is a named own asset.
- **Roles and budget** (ground subset of the existing pools, mixed factions: side 0 Armada, side 1 Cortex): side 0 about 6 skirmishers (armpw/armflash class), 4 rocket, 6 assault (armwar class), 4 artillery (armart), split R 8 / D 6 / reserve 6; side 1 matching source-value total within ±10 % using `metal + energy/60`, split Raid 8 / Defend 12. Weapons funded as in the family (energy storage large, metal 1,000, no income, no construction).
- **Horizon**: Raid deadline and Defend `ProtectUntil` at tick 6,000, `max_ticks` 6,030. Straight-line travel to the factory is about 3,100 units, well inside the deadline at the catalog speeds (the same straight-line lower bound used in ACH-1095).
- **Pressure design**: enemy Raid group starts about 3,100 units from `home-asset`, so it arrives well after the Defend platoon staged but while the reserve is still a decision away; the shortfall appears when the enemy group's legal contacts and Platoon D's losses reduce its health-adjusted assigned value below desired.

### Layout B: choke with a wall (about 12 v 18)

- **Map** procedural choke, 4,864 x 2,688: a wall of height 355 at columns about x 2,304 to 2,560 (visible in `map-development-0002.json` heights, step 128) with a gap; passability is the corrected slope mask. Verify the gap rows and the body clearance for each platoon's largest unit before freezing.
- **Existing anchors**: side-1 factory at (3424, 1344), side-0 cluster near (1485, 1306), side-1 cluster near (2945, 1344).
- **New**: side-0 `home-asset` west of the wall near (700, 1900); reserve staged west of the gap near (1500, 1900); Platoon R must pass the gap to reach the factory; the enemy Raid group must pass the same gap to reach `home-asset`. The shared lane is the point: concurrent crossing, spacing and the reserve's route-ETA qualification are exercised.
- **Forces**: side 0 Legion mix, 4 R / 4 D / 4 reserve; side 1 Armada mix, 8 Raid / 10 Defend; value ratio between 1.0 and 1.5 against side 0 so some requests are legitimately unfulfillable (explicit unmet requests are an acceptance item).
- **Horizon**: Raid deadline 4,800, Defend `ProtectUntil` 4,800; `max_ticks` 4,830.

Both layouts: one default target-disclosure path, no fog tricks, and a negative twin (below) with the reserve's assembly region made unreachable by body clearance so the allocator must record a blocker.

### Event-aligned playback checkpoints

1. tick 0 (initial assignment, all labels and rallies);
2. first legal threat: first tick a side-0 contact is within weapon range plus margin of `home-asset`;
3. first `AssignmentTransfer` (or first recorded unmet request in fixed arm);
4. reset acknowledgments complete for the transferred unit;
5. first transferred unit inside the receiving platoon's assembly region;
6. first damage to `home-asset` and first damage to the Raid target;
7. Raid objective tick (physical and actor-confirmed ticks separately);
8. Defend deadline tick;
9. final horizon.

## 3. Allocation of the 32-episode ceiling and pre-declared outcomes

| Group | Calls | Detail |
| --- | ---: | --- |
| Legacy parity controls | 8 | 4 representative legacy scenarios (Raid, Defend, Withdraw, scouted/final-observation Raid) x 2 binaries (frozen old versus new) comparing final state hash, action stream and decision stream. If the intent is 8 distinct scenarios on the new binary only, say so; this assumes parity means old versus new. |
| Team comparisons | 16 | Layout A: 2 faction mixes x 2 seeds x 2 arms (Fixed, ReserveByShortfall) = 8; Layout B: the same = 8. |
| Negative / blocked | 4 | (N1) reserve route unreachable by body clearance; (N2) deadline shorter than the reserve ETA; (N3) empty reserve; (N4) early Raid with a continuing Defend. Configuration refusals (duplicate or foreign assignment, unsupported mission kinds, missing initial disclosure) need no episode. |
| Full captures / reconstruction | 4 | A adaptive, A fixed (same seed and mix), B adaptive, and N4. Each re-runs a case already counted above and must match its compact final hash. |
| **Total** | **32** | No retry, no extra search; every failure stays on record. |

**Success criteria (adaptive arm, declared before collection)**
1. Two objectives are simultaneously active for at least 300 consecutive ticks with distinct mission keys and disjoint membership at every tick.
2. At least one reserve transfer occurs, only after a legal shortfall report for the receiving platoon, exactly once per unchanged request, never from a Defend platoon, with both reset acknowledgments before the unit's first tactical order.
3. Zero rejected native actions; zero completion disagreements except those pre-declared as evidence limits; native state hash of every capture reconstructs exactly from actions.
4. Per-objective outcomes are reported separately: physical result, actor confirmation, success tick, assigned losses; the per-platoon assigned losses plus reserve losses equal the side total.
5. Every unmet request is listed with a reason (no qualified route, insufficient time, empty reserve). A path failure is never counted as arrival.

**Comparative rule (adaptive versus fixed, same seed, mix, forces and settings)**: adaptive is called better only if (a) no objective that the fixed arm completes is lost, and (b) at least one objective improves in physical result, or all outcomes tie and pooled assigned loss value is lower by at least 10 percent of the fixed arm's. Anything else is reported as a tie or a tradeoff with both numbers. A tradeoff is never called a win by dropping an objective or omitting a lost unit. With two seeds per cell this supports a demonstration, not a statistical claim.

**Failure conditions (stop and report, no relabeling)**: any hash mismatch between compact and capture; a transfer from a Defend platoon; a repeated transfer on an unchanged request; a command accepted for a unit whose epoch changed; a unit counted in two platoons at any tick; a Raid platoon credited with a kill that no team member saw; early termination while any required objective is pending.

## 4. Reusable public APIs and fixtures

- Core: `Roster`, `OwnershipToken`, `MissionBook::with_recipient`, `MissionKey`, `CommandProposal`/`CommandResult`, `Scheduler`, `TerrainKnowledge` and the route service used by `terrain_navigation`, `ActorSnapshot::{own, current_contacts, profile_for_contact}`, `DecisionRecord`, `PermittedDeviation`.
- Adapter: `PendingActions`, `destruction_feedback`, `LegalContactFrame`, `actor_snapshot`, `run_prepared`/`run_policy_episode` (single-controller entry), `LossLedger`, `objective_met`, `controls_region`, `combat_count`.
- Fixtures: the procedural generator family and its frozen maps/catalog (`runs/ach-1094/fresh-review`, `tools/prepare-procedural-battles.py`, faction pools via `tools/export-faction-pools.py`), `examples/bar-radar-defense` (an explicit own radar Defend fixture), `examples/bar-extended-platoons` (small hand-checked maps), `crates/ach-minibar/src/fixtures.rs::synthetic_unit` for unit tests, the Python `prepare-*` tools' refusal-to-overwrite and hash-binding conventions.
- Playback: the existing inspector and capture bundles (`replay.json`, `decisions.jsonl`, `referee.json`, `manifest.json`) from the ACH-1094 review, which already show per-side frames and decision streams.

## 5. What the available source cannot establish

- Whether MiniBAR accepts reset commands on a unit mid-move and mid-fire without side effects beyond the cancelled order (needs the native transfer regression the plan assigns to Task 6).
- Whether the inspector handles two missions per side or several local `SquadId`s without collision; Task 5 pins it, and I did not read the inspector code.
- The semantics of the scenario `sensors` fields beyond their defaults, and exact target-disclosure behavior for a named enemy factory when only own radar towers are supplied (the existing family relies on placing a tower beside the target).
- Whether the proposed home-asset and staging coordinates are body-clear for every unit class and whether estimated reserve ETAs match native steering; the spec itself says public geometry does not prove native steering or future occupancy.
- Whether the one-quarter of the budget spent on legacy parity is the right split; I assumed old-versus-new pairs, which needs root's confirmation.
