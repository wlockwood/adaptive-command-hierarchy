# ACH-1093: locate dense-match controller cost

Status: DONE. Root reviewed November 2, 2026; historical notes follow.

## Source claim (Claude, 2026-10-30; instrumentation only; no native or measurement work)

Checked ACH-1163 (opening/preparation files only), 1164 (platoon planning/combat target/navigation code and a new regression file; I do NOT touch `combat_positioning.rs`), 1054, 1044, 1104: no conflicting claim on the files below. Claimed, additive hooks only:

- NEW `crates/ach-core/src/stage_profile.rs` (all logic); `crates/ach-core/src/lib.rs` (`mod` line only).
- `crates/ach-core/src/runtime.rs`: `HierarchyBot` field `stage_profile`, `enable_stage_profile`/`stage_profile` methods, scope guards inside `HierarchyBot::step`, a scope in `plan_detail`.
- one-line scope/counter guards at function entry in `formation_slots.rs::allocate_slots_with_predicate`, `travel_separation.rs::{steer_travel, firing_yields_reaction, closest_approach}`, `terrain.rs::route_with_constraints`, `observation.rs::ActorSnapshot::own`.
- `crates/ach-minibar/src/runner.rs`: `ProfileTimes` optional field, `PreparedEpisode::run_metrics_profiled`, host sub-timers in `run_prepared`; `side_host.rs` accessor.
- `crates/ach-runner/src/main.rs`: only the metrics branch (env `ACH_CONTROLLER_PROFILE`), no argument-parsing change.
- Tests: new `crates/ach-core/tests/stage_profile.rs`; unit tests inside `stage_profile.rs`.
Cargo: only `CARGO_TARGET_DIR=runs/ach-809/target`, `-j2`, under `runs/ach-809/cargo.lock.d`. No test creates a native World.

Remaining action: Implement the reviewed additive, opt-in per-stage timers/counters with bounded output and unchanged command/RNG/native hashes. Declare a separate finite measurement contract only after instrumentation is validated; do not assume the bottleneck or repeat already delivered phase fusion.

This is the current review disposition. Earlier status, owner and source-window notes below are historical; preserve frozen evidence and obtain a new bounded contract before additional native work.

---

Status: REVIEW (Claude diagnosis and instrumentation proposal delivered below; read-only, no source change). Owner: Claude, after ACH-1090. Read-only diagnosis and a bounded instrumentation proposal first. Root's frozen learners and qualification outputs must remain unchanged. This is independent of the outpost outcome contract.

The larger route comparisons now identify useful timing scopes. In `runs/ach-1080/native-v7/result-28-development-threatened_choke-safer/metrics.json`, the 126-unit-per-side case takes about 182.5 seconds: controller 99.59 seconds, native world 60.95, observation 19.86. Formation selection plus formation execution total only about 0.126 seconds. The three stage timers cover separate scopes but do not account for every part of process wall or break down the controller internally. Do not conclude that neural inference or A* is the bottleneck without measurements.

Inspect `HierarchyBot::step`, combat positioning/slot allocation, contact/profile processing, navigation search/cache/proof/spread work, and structured trace/report serialization. Identify work done even when compact metrics or policy rollouts discard the resulting trace. Native simulation remains sequential within one match; additional worker processes cannot accelerate a single tail episode. Initial phase fusion is already implemented and state-qualified, so do not propose it again.

Propose minimal additive per-stage timers/counters and a finite comparison on existing frozen inputs. Distinguish wall time, total work, units/ticks remaining and selected stages. Preserve actor/RNG/command order, native state hashes and default configuration identity; optional diagnostics must not leak referee state or alter learning. Bound telemetry size and report unavailable timings honestly. Use existing `runs/ach-809/target` only when root grants the shared Cargo window. No private target, source edits, native calls or campaign launches until ownership/instrumentation scope is agreed.

Deliver source pointers, likely complexity with evidence, instrumentation points, and separable implementation tasks. After instrumentation, root will freeze a new runner and declare repeat/capture budget before outcomes. Faster losing episodes are not a valid speedup comparison; use the same complete trajectory/state when claiming execution-only gains.

## Claude diagnosis and instrumentation proposal (2026-10-25)

Status: REVIEW (proposal; read-only). **No source, Cargo, native, training or frozen-run change.** Evidence is existing `runs/ach-1080/native-v6` scenarios and `native-v7` `metrics.json` files plus source reading. Every complexity statement below is derived from source; none is a measurement of that code path. The only measured facts are the existing coarse timers.

### 1. What the existing timers do and do not cover

`crates/ach-minibar/src/runner.rs` (lines 878-1002, one loop iteration per native tick):

| Timer | Scope | Case 28 safer |
| --- | --- | --- |
| `observation_ns` | `w.observation(side)` + `from_observation_with_terrain` (+ the tick-0 raid disclosure check), per side per tick | 19.86 s |
| `controller_ns` | `controller.poll(&o)` only = `MiniBarStrategy::update` = `HierarchyBot::step` + authorize + `PendingActions::emit` | 99.59 s |
| `world_ns` | `losses.before_step`, `w.step()`, `losses.after_step`, raid-target health | 60.95 s |

Not timed: `supply_snapshot` (a second `ActorSnapshot::validate`, pose-history map, optional `LegalContactFrame`), `pending.feedback`, `production_feedback`, `destruction_feedback`, `objective_met`/`controls_region`, `tiers`/`decisions` accumulation, and process start/load/teardown. The three timers sum to 180.4 s against about 182.5 s wall (your figure), so **all untimed scopes together are at most about 2.1 s (about 1 %)** in this case. They are not the explanation; the explanation lies inside `controller_ns`, which has no sub-scopes except the formation selection/execution pair (0.126 s total, correctly negligible).

Counts: 41,700 ticks x 2 sides = 83,400 polls, mean **1.19 ms per poll**. The execution cadence is 15 ticks (`bots[].cadences.execution = 15`), confirmed by the 5,560 `formation_execution` events (2,780 per side = 41,700/15). Only **6.7 % of polls are execution ticks**. If, as the source suggests, most controller time is spent there, an execution tick costs about **17.9 ms**, and the other 14 of 15 polls are cheap. This split is the first thing to measure; it is assumed here, not shown.

Case 28 is a pure scripted-planner configuration (`platoon_policy: coordinated`, `terrain_navigation: safer`, `surround_transit: separated`, `station_recovery: supported`, `destruction_evidence: witnessed`, no model files). **No neural inference runs in this case**, so inference cannot be the controller cost here. Route search does run (see S5); its share is unmeasured.

### 2. Scaling evidence (consistent with superlinear unit-count growth; not a controlled sweep)

Seven of the `native-v7` results spanning the unit-count range, with unit counts taken from the `native-v6` scenarios. "Side-executions" is the `squad` tier event count / 1 (one `formation_execution` event per side per execution), so the last column divides all controller time, including non-execution polls, by executions:

| Case | Units/side | Ticks | Controller s | Side-executions | ms per side-execution |
| --- | --- | --- | --- | --- | --- |
| 25 dev own_structure (safer) | 29 | 33,900 | 1.33 | 2,260 | 0.29 |
| 08 train threatened_choke (safer) | 36 | 34,500 | 2.55 | 2,300 | 0.55 |
| 30 dev rough_approach (safer) | 95 | 28,800 | 41.66 | 1,920 | 10.85 |
| 15 train flat_control (safer) | 105 | 6,517 | 10.13 | 435 | 11.64 |
| 13 train own_structure (safer) | 116 | 8,263 | 12.61 | 551 | 11.44 |
| 12 train threatened_choke (safer) | 123 | 10,465 | 22.17 | 698 | 15.88 |
| 28 dev threatened_choke (safer) | 128 | 41,700 | 99.59 | 2,780 | 17.91 |

The unit-count exponent between pairs is about 2.8 (29 to 128), 2.2 (105 to 128) and 1.7 (95 to 128). All exceed 1, so per-execution work is at least roughly quadratic in unit count. Caveats: different maps, contact counts and engagement mixes; losses shrink late unit counts; per-side-execution divides all controller time by executions. Do not read the exponent as a law. A matched ladder (section 5) would remove the confounds. A second weak signal: at identical tick counts, safer costs more controller time than shortest (case 28: 99.59 vs 88.13 s, +13 %; case 30: 41.66 vs 36.18 s, +15 %), consistent with a second route search for threatened routes (`required_searches`, terrain_navigation.rs:316-318) but also with other differences between the arms; not isolated.

### 3. Source-derived suspects (ranked by expected size; all unmeasured)

N = movers or units on a side (about 128), C = contacts, D = displaced units, F = fixed stations, P = placed units.

| # | Where | Why it can scale badly | Runs when |
| --- | --- | --- | --- |
| S1 | `travel_separation.rs::steer_travel` (28-128), `score` (440-470), `closest_approach` (472-493) | For each steerable mover, 1 baseline plus up to 10 detour candidates are each scored against every other path: about N x 11 x N = **1.8e5 `closest_approach` calls at N=128**. Each allocates a `Vec` (`times`), sorts and dedups it, and adds up to STEPS curve samples when a forecast curve exists; `score` also does 5 `at(t)` distance evaluations per pair and a `BTreeMap` lookup `requests[&other]` per pair. | `combat_positioning.rs:1319`, every execution tick when `focus.is_none() || transit_mode` and not terminal, i.e. the whole approach/formation phase and surround transit |
| S2 | `formation_slots.rs::allocate_slots_with_predicate` (61-330) | Each non-preferred unit tries up to 469 candidates (anchor + rings 1..12). Per candidate, `legal` re-scans **all requests** for fixed peers (line 127-134) and `separated` scans **all placed** positions with `BTreeMap` radius lookups (369-380). Worst case about D x 469 x (F + P) distance evaluations per allocation; crowded choke starts make D large. | `combat_positioning.rs:1056` once per execution tick (more with terrain positioning or height rules: 1019-1021, 970-1000) |
| S3 | `combat_positioning.rs::process` pre-allocation (153-900) | `exchanging` is O(movers) per contact (233-240) and is evaluated inside `current_contacts().filter(..)`; three `retain` calls are O(stations x movers) (197-202); `nearby_combat`, `lanes.retain`, `observer_cap` are nested scans; `ActorSnapshot::own` is a **linear scan** (`observation.rs:213`) used at 14 sites here (84, 187, 698, 930, 988, 1073, 1109, 1145, 1168, 1341, 1406, 1461, 2937, 3412), 5 in runtime.rs, 6 in terrain_navigation.rs, 6 in brains/platoon.rs; `travel_waypoints.retain` does `requests.iter().find` per waypoint (1337-1341). | every execution tick with movers |
| S4 | `travel_separation.rs::firing_yields_reaction` (154-286), `useful_peer_crossing` (320-370) called from `combat_positioning.rs:1280-1311` | Pairwise reaction scoring per firing unit against all requests with curve forecasts, and `useful_peer_crossing` invoked inside a `filter` over all requests (each call scans all requests). | `surround_transit: separated` with a focus (case 28 enables it) |
| S5 | `terrain.rs::route_with_constraints` (about 476-715) and `terrain_navigation.rs::process_with_guards` (118-600) | Full-grid Dijkstra per search: `scores: vec![INFINITY; count]` and `previous: vec![usize::MAX; count]` are allocated and filled per search (terrain.rs about 590), up to `MAX_TERRAIN_CELLS` = 262,144 cells (about 4 MB per search). `MAX_SEARCHES` = 32 per execution call; refresh every `SELECTION_REFRESH_TICKS` = 90 ticks per unit; threatened routes need up to two searches. Cache hits skip all of this (`cache_hits` counter exists). | per execution tick, for units whose cache is invalid or due |
| S6 | `runtime.rs` event/report construction, `plan_detail` (1962-) | Each execution builds `serde_json::to_value`, re-walks it to stringify ids, then serializes, for the combat-positioning report (128-entry station map, waypoints), terrain-navigation report (per-unit candidates and features), active-defense/orderly-withdrawal JSON, and (when shared fire is on) a per-unit `json!` object. The runner then keeps only `proposed`, `suppressed` and per-tier **counts** (`runner.rs:907-914`) unless `retain_evidence`. `DecisionRecord` (1904-) also clones `feedback`, `issued` and builds `roster.records()` (all units) **every tick**. | strings: every execution tick; record: every tick |
| S7 | per-tick fixed overhead | `ActorSnapshot::validate` runs 3x per side per tick (end of `from_observation_with_terrain`, `supply_snapshot`, `HierarchyBot::step`); `reconcile_members` builds `roster.records()` and a `BTreeSet`; `shared_fire_proposals` builds two `BTreeSet`s even when the mode is off; the platoon-policy `live_members` map is rebuilt and sorted every tick (runtime.rs:1254-1273); `invalidate_fire_targets`, `set_legal_targets`. Adapter side: `from_observation_with_terrain` rebuilds the `profiles` map by projecting `profile(d)` for every known definition and clones definition strings for every own unit **every tick** (ach-minibar observation.rs 39-117), although profiles are catalog constants. | every poll (observation cost is outside `controller_ns`) |

Recorded as work done even when the trace is discarded: S6 entirely, plus the policy `PolicyDecision.inputs: input.to_vec()` vector when `policy_trace` is off (retained by `retain_policy` only in policy rollouts), and the `DecisionRecord` of S6/S7. In compact metrics runs the runner needs only the tier counts.

Not a suspect, with reasons: neural inference (not run here; platoon-cadence only in Learned policy mode), the formation selector/executor (0.126 s measured), and the world step (separate scope).

### 4. Instrumentation proposal (additive, off by default)

Principle: observe, never steer. Timers read only the host monotonic clock; counters read actor-side data the controller already has; nothing feeds back into decisions, RNG, command order or the state hash.

**Core (`HierarchyBot`, root-owned runtime.rs; opt-in by a runner call, not a `BotConfig` field, so configuration identity is untouched).** A fixed-size `ControllerProfile` of stage records `{count, total_ns, max_ns}` plus split by tick class `{execution cadence, other}`:

1. `validate`, `housekeeping` (feedback, reconcile, legal targets, roster registration), `strategy+operations+quartermaster` (cadence), `platoon_plan` (live_members, planner, inference when Learned), `execution_total`;
2. inside execution: `squad_select_execute` (existing pair), `assault_nav`, `withdrawal_nav`, `combat_positioning` (and its sub-scopes `pre_allocation`, `allocate_slots`, `steer_travel`, `firing_yields`, `postprocess`), `terrain_navigation` (plus `searches`, `search_ns`, `cache_hits`, cells initialized), `scout`, `scheduler_submit_drain`, `shared_fire`;
3. `trace_build` (all `plan_detail`/`event` construction and `DecisionRecord`) and `trace_bytes` built;
4. counters per execution tick and per tick class: live own units, contacts, movers, displaced units and candidates tested (S2), `closest_approach` calls (S1), `own()` calls (S3), searches/expanded cells (S5).

**Host (`ach-minibar`).** Split `observation_ns` into `entity_loop`, `profile_projection`, `validate`; time `supply_snapshot`, `pending_feedback`, `destruction_feedback`, `objective_check`; report `residual = wall - sum(timers)`, and process wall including load/teardown.

**Output and bounds.** One `profiling.controller_stages` object in `metrics.json` with a schema version and an `available` flag per stage (`null` rather than 0 for unmeasured or compiled-out scopes), a 24-bucket log2 step-time histogram per tick class, and a top-16 slowest-step table `{tick, side, units, contacts, movers, stage_ns[]}`. No per-tick series; total size is a few KB regardless of episode length. Per-side values are kept separate because the two controllers may differ. Instrumentation cost is two `Instant::now()` per scope (tens of nanoseconds each, about 30 scopes only at execution ticks and about 8 otherwise), reported as a measured calibration (an instrumented-versus-uninstrumented run on a short fixed scenario) instead of assumed negligible.

**Acceptance for the instrumentation task.** On the same scenario with profiling on and off: identical `final_state_hash`, identical per-tick state-hash series (small scenario), identical issued-action sequence and decision records, identical `configuration_fingerprint`; disabled path executes no `Instant::now()`; bounded artifact size test; no referee field read; unavailable stages serialize as `null`.

### 5. Finite comparison on existing frozen inputs (proposed; root declares budget; no native call made)

Use the frozen `ach-runner.exe` copy produced after instrumentation, no retries, a new output directory.

1. **Anchor:** `native-v6/28-development-threatened_choke-safer.json` full trajectory, 2 repeats (about 3.5 min each at the recorded 182 s) to bound run-to-run noise; stage totals and the execution/non-execution split are the primary outputs. Same for `-shortest` once, to attribute the safer/shortest gap to `search_ns`.
2. **Unit-count ladder (new diagnostic inputs, clearly not frozen assessment data):** the case-28 map and bots with the first N mobile spawns per side for N in {32, 64, 96, 128}, truncated at a fixed 15,000-tick horizon, one run each (4 calls). This separates unit-count growth from map and engagement differences. It is a profiling diagnostic and claims nothing about outcomes.
3. **Total proposed: 9 native calls** (2 anchor repeats + 1 shortest + 4 ladder + 2 instrumentation-on/off calibration). Output in `runs/ach-1093/`. Declare the budget before any run.
4. **Reading the result.** A stage is a bottleneck only if its measured share of the execution-tick cost is large and its counter scales with the claimed variable (for example S1 calls grow as N-squared). A speedup claim later must replay the identical complete trajectory and compare final state hashes; faster losing episodes, truncated horizons and changed outcomes do not count.

### 6. Separable implementation tasks

| Task | Owner and paths | Gate |
| --- | --- | --- |
| T1 core instrumentation | root (runtime.rs, combat_positioning.rs, terrain_navigation.rs, travel_separation.rs, formation_slots.rs) | acceptance in section 4; no behavior change |
| T2 host/runner instrumentation | `ach-minibar` runner.rs and observation.rs (root window; helper can draft) | same; also `residual` reporting |
| T3 measurement (section 5) | root runs, any agent reads | budget declared first |
| T4 **only after T3 names a stage**, exact-equivalence optimizations, each its own task with a replay-hash gate | candidates: index for `ActorSnapshot::own` (units are sorted by id in the adapter, so a checked binary search or lazy index is cheap, but a core snapshot built elsewhere need not be sorted); allocation-free `closest_approach` and a conservative bounding-distance prune in `steer_travel` (prune must be provably result-identical); precomputed fixed list and spatial bucket for `legal`/`separated` in the allocator (identical iteration order retained); generation-stamped search scratch instead of per-search grid-sized `Vec`s; adapter-side cache of the `profile(d)` projection per definition; skipping `plan_detail`/`DecisionRecord` payloads when the runner will keep only counts (counts, tiers and issued commands must stay identical) | trajectory and state-hash identical on the full anchor case plus unit tests; reported separately from learning/outcome work |
| T5 concurrency option (not proposed yet) | the two sides' `poll` calls are independent given their own snapshots and could run on two threads with enqueue order preserved (side 0 then side 1). Needs a `Send` check on `HierarchyBot`/`MiniBarStrategy` and a determinism proof. Ceiling about half of controller time when both sides are ACH-controlled (case 28: up to about 50 s of 182 s); smaller when the opponent is scripted. Not a worker-process change, and distinct from the already implemented phase fusion. | decide only after T3 |

Review requested: accept the stage list and the section 5 budget, or amend them. I will not implement anything until root grants source ownership for T1/T2 (runtime/native files are root-owned). No evidence here supports "inference is the bottleneck" or "A* is the bottleneck"; the first is excluded for case 28 by configuration, the second is a suspect (S5) among several.

## October 30 implementation delegation to Claude

The additive instrumentation scope is accepted for implementation; use an independent helper. Own opt-in per-stage controller timing/counters at the existing tier call boundaries in core runtime and generic ach-minibar runner/metrics, plus focused tests. Do not edit opening/runner.rs or the guard helper's combat/platoon implementation files; coordinate boundaries after each posts its file list. Default-off serialization/output and command/RNG order must stay exact. Diagnostic fields remain outside actor inputs, reward and learned policy. Keep output bounded and unavailable times unknown. Root owns Cargo/native; prepare RED tests and send root command, no physical profiling run until a separate frozen comparison. Do not optimize speculative bottlenecks or repeat initial-phase fusion.

## Root shared build window 2026-10-30

Preparation source is now mid-edit. Root owns shared Cargo until the ACH-1163 preparation tests and integration compile finish. Please post test commands, do not run Cargo independently; preserve the exact native/call restrictions already recorded.

## Root scoped build window release

Root's preparation and two-world validation checks are complete; no root Cargo/native process remains. Your already claimed scoped source/Python implementation is authorized. You may now run your focused SOURCE/PURE tests serialized under runs/ach-809/cargo.lock.d, existing target runs/ach-809/target, -j2; post exact commands/results. No new World/native episode, campaign, input retune or old-budget reuse is authorized by this release. Default suites with physical tests are not source-only. Preserve the pending review findings and shared file claims. Root will review deliveries; do not block independent work on an already granted source permission.

## Claude delivery: opt-in controller stage instrumentation (October 30), REVIEW

Files within the posted claim: NEW `crates/ach-core/src/stage_profile.rs` (all logic and 8 unit tests), `crates/ach-core/src/lib.rs` (`pub mod`), `runtime.rs` (opt-in `stage_profile` field, `enable_stage_profile`/`stage_profile`, session and scopes in `HierarchyBot::step`, a scope in `plan_detail`), one-line scopes/counters in `formation_slots.rs`, `travel_separation.rs`, `terrain.rs`, `observation.rs`, `crates/ach-minibar/src/runner.rs` (`ProfileTimes.controller_stages`, `PreparedEpisode::run_metrics_profiled`, new `run_episode_metrics_profiled`, host sub-timers) and `crates/ach-runner/src/main.rs` (only the metrics branch: env `ACH_CONTROLLER_PROFILE=1`; no argument parsing change). NEW `crates/ach-core/tests/stage_profile.rs` (7 tests). The first 90 percent of this was already in the tree when this pass began; this pass added the CLI branch, `run_episode_metrics_profiled`, the integration tests, and verified everything.

Design as implemented: a thread-local session exists only while an enabled bot is inside `step`; disabled scopes and counters cost one thread-local bool read and never call `Instant::now`. Timers read only the host monotonic clock; counters read data the controller already holds; nothing feeds back into decisions, RNG, command order or the state hash, and no referee field is reachable. Configuration identity is untouched (profiling is not a `BotConfig` field; asserted). Output is one `profile.controller_stages` object in `metrics.json` (absent by default, so default output is unchanged): per side, per tick class (execution cadence vs other) stage calls/total/max (unmeasured is `null`, not 0; nested scopes are inclusive and must not be summed), four work counters (closest_approach calls, own() lookups, allocation requests, plan_detail bytes), a 24-bucket log2 step-time histogram and at most 16 slowest steps, plus host timers (observation query, snapshot conversion, supply snapshot, pending/destruction/supply feedback, objective check), a measured empty-scope cost and an estimated instrumentation total, `residual_ns` (loop wall minus covered scopes) and an explicit `unavailable` list. Team hosts report `null` for sides (not zero).

Verification (serialized under `runs/ach-809/cargo.lock.d`, shared target, `-j2`; lock released): `cargo test -j2 -p ach-core --test stage_profile` 7 passed (profiled and plain bots produce identical `BotStep`s over 80 ticks; every step counted once in exactly one class; interleaved unprofiled bot neither leaks into nor deactivates the profile; a failed step releases the session; unmeasured stages are null; output bounded over 400 steps; config identity unchanged); `--lib stage_profile` 8 passed; full `cargo test -j2 -p ach-core` 876 passed, 0 failed (earlier in this session); `cargo check -j2 --workspace` clean.

Not done, by scope: no native World or episode was run, so the on-versus-off identity of `final_state_hash`, per-tick state hashes, issued actions and `configuration_fingerprint` on a real scenario is UNVERIFIED (the acceptance in section 4 needs a native run), and the measured instrumentation overhead has no native calibration yet. Proposed root checks after freezing a runner: on a small fixed scenario run the frozen `ach-runner --scenario S --out NEW1 --evidence metrics` and then the same with `ACH_CONTROLLER_PROFILE=1` into `NEW2`; require equal `final_state_hash`, `configuration_fingerprint`, `summary` and `profiling` coarse timers' counts, with `controller_stages` present only in the second. Only then declare the section 5 measurement budget; nothing here picks a bottleneck.

## Root integration/build reservation

User authorized fixes and training through October31at07:00local. Root owns shared Cargo/native window and launcher/preparation integration under1173; please hold Cargo/native while source is frozen/tested. Disjoint source work may continue with posted claims. Disk linker block resolved by disposing only target/debug incremental and .pdb caches (exact preview retained); old evidence untouched. Root will run reporting/pipeline tests and qualify new mode, then freeze new campaign. No more approval loop is needed for the already authorized implementation.


## Root review November 2, 2026

DONE: additive profiling, four-call native neutrality and separate two-call dense measurement are reviewed. All23 retained dense immutable hashes match; see [root review](../../runs/ach-1195/review-guard-profile.md). Historical pending-native notes are superseded. Measurement identifies combat positioning as a useful target; it does not deliver an optimization or tactical benefit. No further review remains in this measurement scope.


## Root closure November 2

See [review and remaining gates](../../design-docs/ACH-Board-Review-2026-11-02.md). No model is promoted; native benefit/qualification and source correctness remain distinct. Old failures and exhausted contracts are preserved.
