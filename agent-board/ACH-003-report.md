# ACH-003 report: MiniBAR bridge feasibility review

Reviewer: Claude. 2026-10-19 America/Los_Angeles. Read-only static audit. Nothing was built, run or edited in MiniBAR, so every behavior below comes from reading source and has not been executed. The "probe" items say what needs executing.

**MiniBAR baseline:** `D:/code/BAR/minibar`, branch `main`, HEAD `8994234ef8ec954c729a3d4fb72664337949964b`, the SHA the spec cites. Remote `origin` is `https://github.com/wlockwood/minibar.git`; I did not check whether this SHA is pushed. Working tree: 8 staged deletions (`D  ach/...`) and no untracked files. The spec's mention of an untracked `.claude/` no longer matches `git status --untracked-files=all`. Package `visigoth-simulator` 0.1.0, edition 2024. Local toolchain: rustc/cargo 1.95.0. Reviewed `design-docs/ACH-First-Milestone.md` and checked each of its §6 claims.

## Verdict

**Feasible, with the spec's approach.** ACH can implement `strategy::Strategy`, drive `World` with filtered observations, and read acknowledgements and events from public `World` fields, all without patching MiniBAR. The spec's table of source entry points is accurate. Findings below correct two of its statements and add hazards it does not list. Of these, **B1–B3 should be settled in the plan before the adapter is written**; the rest are guidance for the adapter and runner.

## Spec §6 claims checked

| Spec claim | Result | Source |
| --- | --- | --- |
| `Strategy::update(observation, emitter)` is the stateful interface | Confirmed. The trait requires `Send`. | `strategy.rs:798` |
| One controller owns cadence and sequence allocation | Confirmed. | `StrategyController` `strategy.rs:838-884`, `ActionEmitter::emit` `:820` |
| Configure `Filtered` on the world so observation and validation agree | Confirmed, and the default is `Omniscient`. | `WorldConfig::default` `world.rs:308`; `set_observation_policy` `:1548`; `is_observed` `:4548-4586` returns `true` when not `Filtered` |
| Events and decisions are replaced each step | Confirmed. | `events.clear()` `world.rs:2239`; `self.action_decisions = decisions` `:2365` |
| `Move(Replace)` removes attack orders, `Attack(Replace)` removes movement orders | Confirmed, with extra detail in B1. | `world.rs:2376-2394` |
| Auto targeting with no destination "can generate pursuit outside weapon range" | **Partly wrong.** See B1. | `world.rs:4018-4081`, `:4101-4147` |
| Delivery needs completion/activation evidence | Confirmed. See H5 for which event applies when. | `world.rs:3425`, `:3118`, `:4294` |
| `EntityId::{to_raw,from_raw}` preserve generation | Confirmed: raw is `generation << 32 \| slot`. | `entity.rs:30-36` |
| Own-unit build progress/queue/cooldowns are missing from the observation | Confirmed, plus heading, velocity and orders. See H3. | `ObservedEntity` `strategy.rs:721-739` |

## Blockers for the plan

### B1. Strict HOLD/KITE needs an order discipline, and the spec's pursuit description is slightly off

What the code does (`World::prepare_combat_commands`, `world.rs:3918-4098`):
- Automatic target acquisition (`automatic_target`, `:4101`) only picks current LOS/radar/sonar contacts **already inside weapon range** (`:4133`). It does not by itself make a unit chase.
- Pursuit comes from an **explicit attack order** when the unit has **no movement waypoint**. In that case the destination becomes the target position if the target is beyond the longest weapon range (`:4066-4075`), with throttle 1.0. Attack orders on `Entity` contacts, `Ground` positions, ghosts, and an unseen target's last-known memory position (`:4058-4064`) all qualify.
- When a Move route finishes, the waypoint is removed (`:4244-4250`). A unit that still holds an Attack order then starts pursuing. So `Move` followed by `Attack(Append)` holds only until arrival.
- Units with non-turreted weapons get a destination equal to the target position even in range, with throttle 0, which turns the hull (`:4077-4079`).
- A unit with **no orders** auto-acquires in-range targets and stays put. There is no stance or hold-fire setting in the API (`StrategyAction`, `strategy.rs:70-118`).

Order mechanics (`execute_action`, `world.rs:2368-2471`; order is `(side, sequence)`, `strategy.rs:164`):
- `Move(Replace)` clears the attack order, sets goals and compiles routes. `Move(Append)` leaves attack orders alone.
- `Attack(Replace)` clears movement orders, goals and route epochs. `Attack(Append)` keeps movement but **always overwrites any previous attack target**: there is no attack queue (`:2393`).
- So "move to anchor, then focus fire" is `Move(Replace)` then `Attack(Append)` with consecutive sequences, and it decays into pursuit on arrival unless the target is in range.

**Recommended discipline:** squad executors keep units order-free of Attack except for explicit focus fire at targets within weapon range. Rely on auto-acquire for HOLD, KITE and ORBIT. Re-issue `Move(Replace)` to clear a stale attack order, or `Cancel{Orders}`, which clears everything (`:2450-2458`), when the target leaves range or the contact is lost. Executors cannot tell whether a unit still has a movement waypoint, because `movement_orders` is private. The adapter must record what it issued and infer arrival from position (the arrival test is squared distance below 0.25, i.e. within 0.5 elmo, `:4205`, `:4213`).

This probably lets HOLD and KITE pass without patching MiniBAR, but it is a source-reading hypothesis. The spec's executable probe should cover: explicit Move + Attack, completed route + lingering Attack, idle auto-acquire, a non-turret unit, and target leaving range. If it fails, the spec's opt-in pursuit control remains the fallback.

### B2. A rejected hostile-target command leaks whether a hidden enemy is alive

`validate_target` returns `InvalidTarget` (12) when the entity is missing or dead (`strategy.rs:528-537`). `validate_action` then returns `FriendlyTarget` or, for a live enemy that is not currently sensed, `TargetNotObserved` (14) (`:358-374`). A stale target ID, which is exactly the case when a contact is lost, therefore returns different codes depending on whether the unseen enemy still exists. Feeding raw rejection codes back to the actor leaks hidden state.

**Fix:** the adapter maps codes 12 and 14 for hostile entity targets to one `target_unavailable` outcome before the core sees it. Also add this to the observation twin tests: submit an attack on a contact that has just left sensing, once with the enemy alive and once with it killed out of sight, and assert identical actor-visible feedback.

Related: `Attack{Ground}` has no observation check (`strategy.rs:363`), so legality of ground targets rests entirely on the core's discipline and the twin tests.

### B3. The `Strategy` trait is observation-only, and the cadence is one clock

- `Strategy::update` receives only `StrategyObservation` and an emitter. It never receives `action_decisions`, `WorldEvent`s, or rejections. Acknowledgements and events reach ACH only through the runner, via `StrategyController::strategy_mut()` (`strategy.rs:865`). The spec's runner description is consistent with this; the plan should state the pattern: step, read `world.action_decisions` and `world.events`, redact, push into the strategy, then poll.
- `StrategyController` has **one** `StrategyCadence` (`:838-884`), and `ActionEmitter` can only be used inside `update` (`ActionEmitter::new` is private). The spec wants separate selection and execution clocks plus emergency overrides between selections (§5). Use `StrategyCadence::EVERY_TICK` and run ACH's own tick-interval scheduling inside `update`. Do not run two controllers for one side: sequences are validated per side, so the second controller's actions would be rejected `SequenceAlreadySeen`.
- The runner tracks its own due-ticks. `next_update_tick` has no accessor, so with a coarser cadence the runner still computes `observation()` every tick unless it keeps its own schedule.
- Sequence handling: a sequence is consumed even when its action is rejected (`:337-339`), so a retry needs a new sequence. The controller's allocator handles this.

## Hazards the adapter and runner must handle

### H1. Acknowledgement access and what "accepted" means

`world.action_decisions: Vec<ActionDecision>` is public, replaced each `step()`, and holds every decision for actions that became ready that tick, for both sides. Each carries `queued.{side, sequence}` and `Result<(), ActionRejection>` with stable numeric codes (`strategy.rs:171-220`). Capture after each native step.

Acceptance is only validation. `execute_action` discards later outcomes:
- `Build` ignores the `issue_build` result (`world.rs:2407`); a later placement problem appears only as `WorldEvent::PlacementRejected`.
- `Assist` silently does nothing if the target has no project (`:2413`).
- A `Move` to an unreachable goal is accepted. Routes compile with `allow_partial(true)` (`:2537`) and no event reports a partial or failed route.
So "executing effectively" must come from observed position and health, never from the decision log. This supports the spec's requested/accepted/executing split.

### H2. Filtered observation semantics (verified)

- LOS contacts are exact: definition, health fraction, position (`exact_entity_observation`, `world.rs:1741-1761`).
- Radar or sonar contacts have `health_fraction: None` and position error equal to the radar error. `definition` and `kind` are present **only if** an earlier LOS sighting is still in contact memory; otherwise `definition: None` and `kind: Unknown` (`:1870-1894`). The core must treat identity as optional and never look it up by entity ID or catalog position.
- Buildings seen in LOS leave a `Ghost` that persists with exact position and no health (`:1897-1902`); mobile contacts are remembered only if `remember_last_seen` is set, and then marked stale with growing `position_error` (`:1920-1990`).
- `Feature` entities (wrecks and rocks) are **globally disclosed** regardless of sensors (`:1842-1852`, matching BAR `featureVisibility=3`). A wreck appearing therefore reveals that something died out of sight. This is a legitimate BAR disclosure but a channel the twin tests must account for: vary hidden enemy positions and types without changing deaths, or compare the observation with features excluded and then included.
- Features have a neutral owner (side ≥ 2). Exclude them from enemy contact lists.
- `is_observed` for attack validation uses current sensors, not memory (`:4548-4586`), so stale remembered contacts are correctly rejected as targets. Ghost positions can be fired at only via the ground-target path (`:4016-4021`).
- Radar blips can be targeted as entities; the tactical kernel treats them as inexact (`exact: false`, `:3966-3975`).

### H3. What the observation lacks, and where supplements exist

`ObservedEntity` has id, side, definition, kind, position, health fraction, visibility, age and position error. It lacks heading, velocity, orders, weapon cooldowns, build progress and factory queue. Adapter-only supplements that avoid patching MiniBAR:
- Own heading and health: `world.entities` is a public `EntityStore<WorldEntity>` (`world.rs:462`). Filter strictly by owner; the same store holds the enemy's entities, so the supplement must be adapter-private and never exposed.
- Factory current item: `World::factory_state(factory)` returns `FactoryState` (`Idle/Starting/Constructing/Releasing/ExitBlocked`, `construction.rs:448-465`). Queue length is available through `ActionWorld::factory_queue_len` (`world.rs:4623`); queue contents are not exposed. `World::attack_order(entity)` is public (`:1366`); movement orders are not.
- Economy: `ResourceObservation{stored, capacity, income_per_second, expense_per_second}` is already in the observation.

### H4. Determinism and the observation call

- `World::observation(&self)` is `&self` but mutates `RefCell` contact memory for filtered policies (`world.rs:481`, `:1824-1836`). `state_hash` includes that memory (`:2645-2653`). Extra `observation()` calls from tracing or an evaluator could change memory evolution and the hash. **Probe:** same seed with and without an extra `observation()` per tick, and compare hashes for many ticks.
- For the evaluator view, use `observation_with_policy(side, Omniscient)` (`:1565`). It does not touch contact memory and does not change the world's validation policy. Truth can then be obtained without a back door into the actor.
- Changing the policy mid-run clears contact memory (`:1549-1555`); set it once at construction (the scenario compiler does, `scenario_compile.rs:632-639`).
- Existing replay machinery can be reused: `live::ReplayLog`, `replay_and_verify` (`live.rs:683-750`) and `World::state_hash` (`:2641`). It logs `QueuedAction`s and replays them without any controller, which isolates world determinism from ACH determinism and suits the spec's acceptance check 8. The state hash excludes transient events (comment at `:2639`), so hash the ACH decision trace separately. I did not read the whole hash function, so I cannot say whether pending movement or attack orders are included.

### H5. Delivery evidence and factory correlation

- Factory output: `WorldEvent::FactoryReleased{factory, entity}` (`world.rs:3425`) marks the unit active; the entity appears as `Own` in the next observation. `FactoryExitBlocked` (`:3401`) is the blocker signal. Structures and builder-made units go through `ProjectCompleted` then `EntityActivated` (`:4294`, `:3118`).
- Events carry no request tag. The Quartermaster must correlate by factory ID and queue order. To keep that deterministic: append one item per request, avoid `Prepend`, `Replace` and `SetRepeat` on ACH-managed factories, and prefer a queue depth of one per factory.
- MiniBAR does not reserve resources. Construction draws metal and energy as progress advances (`refresh_team_economies`/`spend`, `:3434`, `:3838-3847`), so ACH reservations are bookkeeping in ACH alone. A reservation should cover the remaining cost of queued items, not a one-time debit, and the ledger must tolerate real stock falling for other reasons.
- Raw `world.events` includes both sides' `CombatDamage`, `EntityDestroyed` and `FactoryReleased` (`world.rs:345-389`), with no side tag. Redact by owner and current visibility before any actor feedback.

### H6. Command cost and coalescing

- Every `Move` compiles a route per entity immediately (`set_movement_order` → `rebuild_movement_order`, `:2473-2552`), so there is no group planning. Enemy walls add a second counterfactual route per order (`record_wall_route_delay`, `:2554-2586`).
- All entities with goals are re-routed whenever the occupancy movement epoch changes (`replan_stale_movement_orders`, `:2494-2505`), for example when buildings are placed. Sparse orders reduce per-order cost but do not remove replans.
- Goal completion needs the unit within 0.5 elmo of the destination (`:4205`, `:4213`), so continuously drifting ORBIT destinations should be coalesced with a tolerance much larger than that, or every update becomes a new route.
- Filtered observation builds sensor snapshots for all entities on each call (`:1799-1804`), and combat already calls it for both sides every tactical tick (`:3919-3950`). Extra observation calls are not free.

### H7. World setup

- `compile_declarative_scenario_json` / `compile_declarative_scenario` (`scenario_compile.rs:584`, `:596`) builds a `DeclarativeScenarioRuntime{world, sides, ...}` and applies the observation policy from scenario rules (`:632-639`). It does not enable combat. The existing test does so explicitly: `world.enable_combat(seed, "BOT", 16.0)` (`tests/map_cli.rs:311-318`). Without combat, movement uses a different path (`advance_ordered_movement`, `world.rs:2244-2246`) and units have no weapons.
- `DeclarativeScenarioRuntime::step` polls its own scripted controllers (`scenario_compile.rs:184-195`). The ACH runner should use `runtime.world` directly, with its own loop, and not call the runtime's `step`.
- Do not reuse `experiment::run_strategic_experiment` for ACH: it aborts a trial as `FailureReason::InvalidCommand` on the first rejected action (`experiment.rs:423-430`), which ordinary play legitimately produces.
- There are exactly two sides (`is_valid_side`: `side < 2`, `world.rs:4518`; `teams: [WorldTeam; 2]`), consistent with the spec excluding team games.

## Recommended minimal playable runner

Mirror the loop in `experiment.rs:403-432`, extended for ACH:

1. Build the world from a scenario fixture (`pawn-hello.json`, `pawn-envelopment.json` and `pawn-raid.json` exist in `examples/`) with `Filtered` policy, then `enable_combat(seed, "BOT", 16.0)`.
2. For each ACH side: `world.observation(side)` → adapter converts to core facts (own supplements per H3) → `controller.poll(&obs)` with `EVERY_TICK` → `world.enqueue_actions(...)`.
3. `world.step()` once.
4. Immediately read `world.action_decisions` and `world.events`; map rejection codes (B2); redact events by owner and visibility; record the actor-visible trace; push feedback via `strategy_mut()`.
5. Separately, an evaluator reads `observation_with_policy(side, Omniscient)` and `state_hash()`, with output kept in a separate artifact.
6. Log every `QueuedAction` so the run can be replayed with `replay_and_verify`.

## Reproducible dependency policy

- **Now (this machine):** sibling path dependency with `package = "visigoth-simulator"` aliased as `minibar` in the adapter crate's manifest, exactly as the spec describes. The package builds as library crate `visigoth_simulator` with transitive dependencies `rayon`, `serde`, `serde_json`, `tungstenite`. MiniBAR's `Cargo.lock` is not used by dependents; ACH's own `Cargo.lock` governs. Rust 1.95 is installed, which satisfies edition 2024.
- **Standalone users:** a bootstrap script that clones the recorded revision into a caller-chosen sibling folder and refuses to reset a dirty one, as the spec says. First confirm the recorded SHA exists on `origin`.
- **Later:** a pinned git dependency (`rev = "<sha>"`) once the revision is pushed and any bridge patch is merged. Until then, record the path dependency's HEAD and a diff hash when the checkout is dirty (spec §6 already requires this).

## Summary of what the plan should add

1. Order discipline for HOLD/KITE/ORBIT and the matching probe cases (B1).
2. Code-collapsing of hostile-target rejections plus a twin test for it (B2).
3. Runner pattern: EVERY_TICK controller with internal clocks, feedback via `strategy_mut()`, one sequence allocator per side (B3).
4. A probe for observation-call determinism and use of the Omniscient policy for the evaluator only (H4).
5. A Quartermaster rule for factory correlation: one append per request, no Prepend/Replace/SetRepeat (H5).
6. A note that wrecks are globally visible and need handling in observation twin tests (H2).

## Not verified

- Anything by execution: no build, test or run was performed.
- Whether the HOLD/KITE order discipline holds in practice (needs the probe).
- Hash coverage of pending orders; the `mechanics_probe` example; `Factory` queue-index semantics for `Cancel{index}` (validated against `factory_queue_len`, not checked whether it counts the in-progress item).
- Whether the recorded MiniBAR SHA is on `origin`.
