# ACH-507 report: is native bounded focus the missing capability for `raid-narrow-center`?

Status: COMPLETE (read-only diagnosis plus three scratch probes). Run on the system clock 2026-10-19, 23:04 to about 23:20 PDT. No tracked file, test, fixture, scenario, gate or MiniBAR file was edited; nothing was committed. Only this report and ignored files under `runs/claude-507-probe/` and `target/focus-diagnosis/` were written.

## Verdict: FEASIBLE-BUT-NOT-HELPFUL

1. A safe adapter-level lease interface exists and works without any engine patch. In 48 probe runs plus 2 determinism reruns it produced 0 engine rejections, never issued an order on anything but a current identified line-of-sight contact inside a conservative range, and cleared every lease on the tick the condition failed. The unmodified-behaviour run (probe code present, env var unset) is byte-identical to the baseline.
2. Target priority does NOT improve `raid-narrow-center`. Two different priority rules (finish-weakest, highest-damage-first) produced a trajectory that is identical to the baseline in health and position of every unit on all 601 frames (seeds 53 and 97). The leases never changed a single shot, because at each moment a lease was legal the unit had one eligible target or the same target automatic fire would pick.
3. Blindly enabling Attack (the unbounded control) is actively harmful: a standing out-of-range focus suppresses all automatic fire. On the narrow raid the control dealt zero damage to the defenders; on three other raids that the baseline wins it turned success into total loss.
4. The narrow-raid failure is attrition before engagement plus too little sustained fire at the factory, not target selection (numbers in "Why priority cannot help here"). Do not spend more effort on a focus control for this case.

## Setup (what exactly was run)

- Scratch workspace copy `runs/claude-507-probe/ws/` (copied from `crates/ach-core`, `ach-minibar`, `ach-runner`; `ach-train` omitted; MiniBAR path dependency and `build.rs` MiniBAR fingerprint path pointed at `D:/code/BAR/minibar`, HEAD `8994234ef8ec954c729a3d4fb72664337949964b`, unchanged). Snapshot taken about 23:05. Root has since edited `runtime.rs` (withdrawal-navigation events) and `formations.rs`; neither affects the raid-narrow-center movement path as far as I read, but I did not re-run on the newer tree.
- Probe-only change, in the copy only: new file `crates/ach-minibar/src/focus_probe.rs` (about 170 lines), hooked from `MiniBarStrategy::update` in the copy's `lib.rs` after the bot's proposals are emitted, plus a rejection logger in the copy's `runner.rs`. Enabled only by env var `PROBE_FOCUS`; side log path in `PROBE_LOG`. With the variable unset the output `actions.jsonl` is byte-identical to the pre-patch binary (`cmp` on seed 53).
- Build: `cd runs/claude-507-probe/ws && cargo build -p ach-runner --release --target-dir D:/code/BAR/adaptive-command-hierarchy/target/focus-diagnosis` (38.7 s first build, a few seconds incremental). No workspace test suite, clippy or qualification was run.
- Run: `target/focus-diagnosis/release/ach-runner.exe --scenario examples/platoon-curriculum/assessment/raid-narrow-center.json --seed N --out runs/claude-507-probe/out/NAME` via `runs/claude-507-probe/tools/run.sh NAME SEED MODE` (about 0.3 s per run). Forces, deadline (600), region, sensors and scenario are untouched. Summaries by `tools/summ.py`, frame comparison by `tools/cmpf.py`, rates by `tools/agg.py`; results in `runs/claude-507-probe/results1.txt` and `results2.txt`.
- Seeds: assessment seeds 53, 67, 79, 97 plus 47 (the scenario's own), 7, 19, 31. Seeds only change weapon-spread RNG, and the outcome barely depends on it (identical summaries for 7 of 8 seeds, see below), so these are not independent evidence.

### The three probes (hard limit of three; no others were run)

All share the lease rules below. Applies only to a side whose mission is RAID (the legacy opponent is untouched).

Lease rules (probes 1 and 2): per tick, for every active own combat unit:
- eligible target = current LINE_OF_SIGHT contact, identity present (so profile known), contact and unit both inside the mission region, own distance to contact at most 0.85 times own max weapon range to acquire, at most 0.92 to keep. Remembered, ghost and identity-less radar contacts are never eligible.
- Action: `Attack(Append)` on the chosen contact (never `Replace`, which would clear movement). A lease is issued only when the desired target differs from the current lease.
- Clear (when the held target is lost, dead, out of 0.92 range or outside the region): `Move(Replace)` to the unit's last bot-issued destination, or `Cancel{Orders}` if it has no destination or is within 2 elmo of it. The adapter records every bot `CombatIntent`/`CancelOrders` to know that destination and to know when the bot's own `Move(Replace)` or `Cancel` has already wiped the engine's attack order (then the lease is re-issued after it in the same tick).
- All lease actions are emitted after the bot's actions in the same `update`, so they get higher sequence numbers.

| # | `PROBE_FOCUS` | Role | Target choice |
|---|---|---|---|
| 1 | `weakest` | candidate | lowest remaining HP (health fraction times profile health), ties by id |
| 2 | `threat` | candidate | highest profile weapon damage first, then lowest remaining HP, ties by id |
| 3 | `control_factory` | UNBOUNDED CONTROL, not a candidate | `Attack(Append)` on the mission target (the factory) whenever it is a current LOS contact, from tick 0, no range bound, never cleared except when the contact vanishes |

## Results on `raid-narrow-center`

Baseline, identical in every seed except seed 97 (spread RNG): mission failed, learner survivors 1/4 (losses 3), factory health fraction 0.484 at tick 600 (368 of 760 HP), not destroyed, enemy losses 0 (seed 97: 1 enemy lost, factory still 0.484). Zero engine rejections, 12 engine actions.

| Probe | Seeds | Mission | Learner survivors | Factory HP at 600 | Frames differing from baseline (health+position, all units, 601 frames) | Lease actions per run |
|---|---|---|---|---|---|---|
| baseline | 53 67 79 97 47 7 19 31 | fail | 1/4 | 0.484 | n/a | 0 |
| 1 weakest | same 8 | fail | 1/4 | 0.484 | none (checked seeds 53, 97) | 4 issues, 0 clears (6 issues on seed 97) |
| 2 threat | same 8 | fail | 1/4 | 0.484 | none (checked seeds 53, 97) | 4 issues, 0 clears |
| 3 control (unbounded) | same 8 | fail | 1/4 | 0.484 | differs; enemies took zero damage | 8 issues, 0 clears |

Notes:
- Probes 1 and 2 on seed 53: four leases in 600 ticks: skirmisher on the artillery at tick 125 (distance 130.4 of range 155), guard on the line infantry at 215 and again at 240 (after the bot's own `Move(Replace)` at tick 240 wiped it), raider on the factory at 314 (distance 68.2 of range 82). Each coincides with the automatic nearest-in-range choice.
- Control: the learner's 4 units each took a standing order to attack the factory from tick 0 (6 to 8 `Attack(Append)` actions, accepted). They still followed their staged routes (positions identical to baseline until contact, confirming Append preserves movement), but they never fired at the defenders, who stayed at 100% (sum of visible enemy health fraction 4.00 versus 2.46 baseline). Final factory HP and survivors are identical to the baseline only because the raider arrives and fires at the factory either way.

### Auxiliary runs (same three probe modes, no new designs), seeds 53 and 97

Purpose: the narrow raid never exercises the clear path (0 clears), so I ran the identical probe modes on four other raid families to exercise clears, ordering and rejections and to see whether priority helps elsewhere. These include one assessment, one development and two training families; no transfer family was touched. Results were identical for seeds 53 and 97 except where noted.

| Scenario | Baseline | weakest | threat | control (unbounded) |
|---|---|---|---|---|
| training/raid-open-road | success, factory destroyed ~tick 488, 2 survivors | success, ~504, 2 survivors | success, ~504, 2 survivors | success, ~483, 2 survivors |
| development/raid-ringed-nest | success, ~415, 5 survivors | success, ~416, 5 | success, ~406, 5 | FAIL, 1 survivor, factory at 28.4% |
| assessment/raid-two-lane-breach | success, ~489, 4 survivors | success, ~495 (seed 97: ~479), 4 | success, ~495, 4 | FAIL, 0 survivors, factory at 100% |
| training/raid-crossfire | success, ~535, 3 survivors | success, ~545, 3 | success, ~548, 3 | FAIL, 0 survivors, factory at 100% |

Destroyed-tick is the first frame the factory contact vanishes with final health 0.000 (valid only for those rows). Priority is neutral to a few ticks later (range minus 12 to plus 16 ticks) on scenarios that are already won. The control wiped out the force on two scenarios the baseline wins, with the defenders untouched.

### Action and rejection rates (lease scheme)

Aggregated over the 16 runs per mode (8 narrow-center seeds + 8 auxiliary runs; 10,080 ticks per mode; `tools/agg.py`):

| Mode | Lease issues | Lease clears | Distinct ticks with lease actions | Max lease actions in one tick | Engine rejections |
|---|---|---|---|---|---|
| weakest | 166 | 55 | 162 | 5 | 0 |
| threat | 178 | 54 | 174 | 5 | 0 |
| control (unbounded) | 132 | 6 | 44 | 6 | 0 |

Narrow-center alone: 34 issues and 0 clears over 4,800 ticks (0.007 lease actions per tick) for each candidate; total engine actions per run 12 baseline versus 16 (weakest/threat) and 20 (control). Clear reasons observed (all in auxiliary runs): weakest 51 `lost_or_dead` (target destroyed or no longer LOS) and 4 `out_of_range`; threat 50 and 4; control 6 `lost_or_dead`; no `region` or `not_los` events. 0 rejections in every run: zero `reject` lines in all 48 logs, and all 68 `summary.json` files in `out/` (baselines, probes, determinism reruns) report `rejected: 0`.

Upper bound for a scheme of this shape: at most one action per own combat unit per tick for a lease change, plus one re-issue after any bot `Move(Replace)`/`Cancel` (2 per unit per tick worst case, measured maximum 5 for 4 to 6 units). Oscillating geometry (a target hovering at 0.85 to 0.92 times range) is damped by the hysteresis, but I did not stress-test it.

Determinism: the same probe on the same seed twice gave byte-identical `actions.jsonl`, identical log, and 0 differing frames of 661 (`det_a` versus `det_b`, crossfire, threat, seed 53).

## Why priority cannot help here (arithmetic from the baseline trace)

Catalog (`examples/platoon-curriculum/inputs/catalog.json`): artillery 145 HP, range 220, 42 per shot; guard 260/95/38; line 180/110/34; raider 135/82/28; skirmisher 155/155/26; factory 760 HP; reload 0.7 s (21 ticks).

- Seed 53 baseline, from `replay.json` frames: the learner's units walk through the defenders (they sit near (510..540, 255..300) and never move). The line infantry dies about tick 130 to 140 to 42-damage artillery shots while 119 away, outside its own 110 range, so it never had a lease opportunity. The skirmisher fires at the artillery from 130 away (artillery to 28%), the guard reaches the line (to 18%) and dies at about tick 243 under four enemies, all enemies survive. Total damage dealt by the three dead units is about 252 HP against 720 HP of defenders.
- The only survivor, the raider, reaches the factory at about tick 314 and fires continuously: the factory goes 100% to 48.4% in 286 ticks, 392 HP, about 1.37 HP per tick. Destroying 760 HP in the same window needs 2.66 HP per tick, about 1.9 raider-equivalents arriving at that time. Priority rules reorder shots among targets already in range; they cannot create a second survivor or an earlier arrival, and no enemy was in range of the raider at the factory, so factory-first is already what automatic fire does.
- The route variants in ACH-506 and the probes here agree: the bottleneck is the approach through the artillery's 220 envelope and arrival timing. This is a conclusion about target priority, not about route or force design, which I did not test.

## Re-verified source semantics (MiniBAR `8994234`, current files)

Order and cadence
- `StrategyController::poll` creates the emitter with `apply_at_tick = observation.tick` and a per-side monotonic sequence (`strategy.rs:869-873`, emit `:820-835`). The ACH runner polls `EVERY_TICK` (`runner.rs` controller construction) and calls `w.observation` at `runner.rs:617`, `controller.poll` at `:633`, `w.enqueue_actions` at `:652`, `w.step()` at `:656`.
- Ready actions are sorted `(side, sequence)` (`strategy.rs:153-165`). `World::step_seconds` runs `process_actions` (`world.rs:2241`) before any movement or combat (`advance_combat` `:2262` area, per-tick `prepare_combat_commands` at `:3788`). `process_actions` (`:2354-2366`) validates ALL ready actions first against the pre-execution state, then executes the accepted ones in order. So an action emitted from the tick-t observation executes before the engine's tick-t target and chase decisions, and sees the same positions (movement happens later in `advance_combat`). A clear issued on a tick therefore always lands before the engine could chase on that tick.
- A sequence is consumed even when its action is rejected (`strategy.rs:339`), so a retry needs a new sequence.

Order interaction (`world.rs:2368-2395`, `:2450-2458`)
- `Move(Replace)` removes the unit's attack order and rebuilds its movement (`:2374-2380`). `Move(Append)` leaves the attack order alone.
- `Attack(Replace)` removes the movement orders, goals and route epochs, then sets the attack order (`:2384-2393`). `Attack(Append)` keeps movement and overwrites the single previous attack target (there is no attack queue).
- `Cancel{Orders}` clears movement, goals, route epochs, attack, repair, reclaim and builder tasks (`:2450-2458`).
- Attack orders are removed only at those two places (`:2377`, `:2454`). `destroy_entity` (`:1244-1300`) clears movement state but not `attack_orders`, so an order on a dead target (or held by a dead unit) persists until the next `Move(Replace)` or `Cancel`.
- Verified empirically: tick-0 `Move(Replace)` seq 1..6 followed by `Attack(Append)` seq 7..12 (control, two-lane-breach) executed in that order, and the units followed their routes. In the weakest narrow probe the bot's own `Move(Replace)` at tick 240 (seq 9, 10) wiped the guard's lease and the adapter re-issued `Attack(Append)` at seq 11 in the same tick.

What the engine does with a standing attack order (`prepare_combat_commands`, `world.rs:3918-4098`; observations are the unit's side's filtered contact map, `:3919-3950`)
- Current identified contact in LOS, radar or sonar: `ordered_target = that entity` (`:4022-4031`). Automatic acquisition is disabled while any attack order exists on a still-existing target (`should_acquire`, `:4034-4037`), so the unit stops choosing its own targets. Weapons then fire only at the ordered target and only when in range (`engine.rs` `update_weapons`: out-of-range is `AimState::Tracking`, no shot). This is the mechanism behind the control's zero damage.
- Target dead and its death observed: the observation memory entry is dropped at `destroy_entity` (`forget_observed_removal`, `world.rs:1212-1243`), `ordered_contact` is none, `should_acquire` becomes true, automatic fire resumes, no chase.
- Target alive but not currently sensed (left LOS, remembered mobile unit): `ordered_contact` is a Remembered entry, `ordered_target` is none and `should_acquire` is false, so the unit neither fires nor reacquires. If its movement queue is empty and the remembered position is farther than its longest weapon range, `destination = that position, throttle 1.0` (`:4053-4075`): chase. If the queue is non-empty it keeps walking its waypoints but is silent.
- Target is a ghost (structure last seen, now out of LOS): `ground_target = ghost position` (`:4016-4021`): position fire plus the same chase rule.
- Target dead but unobserved: the memory entry survives, same silent-and-chase behaviour as the remembered case.
- A current-LOS ordered target beyond range with an empty movement queue is chased (`:4074-4076`; the range test is `distance^2 > range^2` with no margin). The queue empties when its last waypoint is reached (`world.rs:4244-4250`, goal pop with a 0.5 elmo arrival test at about `:4205-4213`, per ACH-003).
- Non-turret weapons turn the hull toward the target even in range with throttle 0 (`:4077-4079`); all catalog units here have turrets, so this is untested.
- Engine double check: `sanitize_command` in `engine.rs` (`:~507-530`) drops a target that is not in the side's current disclosed contacts and converts a ghost to ground fire.
- Chase itself was not exercised empirically: no unit in any run reached an empty movement queue while holding an out-of-range order. This part is source-reading only.

Validator (`strategy.rs:358-374`, `:528-548`)
- `Attack` on an entity: owned shooter with attack capability, then `validate_target`: missing or dead gives `InvalidTarget` (12); friendly gives `FriendlyTarget` (13); not currently sensed (`world.rs:4548-4586`, current sensors, not memory) gives `TargetNotObserved` (14). A stale ID for a live hidden enemy and for a dead one therefore return different codes: the ACH-003 B2 leak. `Attack{Ground}` has no observation check (`strategy.rs:363`).
- Current mitigation in the product adapter: `redacted_rejection` maps codes 12 and 14 to `target_unavailable` (`crates/ach-minibar/src/commands.rs:6-13`), and `PendingActions::emit` pre-checks the target against `current_contacts()` and returns `target_unavailable` without emitting (`commands.rs:50-53`). It also rejects any target without pursuit authority (`commands.rs:36-40`) before the Move is even pushed, so simply populating `target` in `UnitExecutor::propose` would silently drop each unit's movement as well.
- `pursuit: true` through the same function emits `Move(Replace)` + `Attack(Append)` with no range or LOS bound, and with no destination emits `Attack(Replace)`, which clears movement: that is the unbounded path that must not be used as bounded focus.

Facts you gave, confirmed
- `UnitExecutor::propose` always sets `target: None, pursuit: false` (`crates/ach-core/src/brains/unit.rs:32-37`), dropping `FormationIntent.target`. `FormationExecutor::execute` fills it with the assigned or nearest-to-anchor contact (`formations.rs:~213`), which is a geometry default, not a priority rule.
- The scheduler suppresses re-proposals of unchanged moves, so the raid issues only 12 engine actions in 600 ticks; standing attack orders survive between them, which is why per-tick lease maintenance rather than per-cadence is required.

## Interface proposal for root (not implemented; none of these files were changed)

Given the verdict, implement this only if you want focus control for other purposes; it does not fix `raid-narrow-center`.

1. `crates/ach-core/src/brains/unit.rs`, `UnitExecutor::propose` (lines 13-40): carry `FormationIntent.target` into `CoreCommand::CombatIntent { target: Some(Entity), pursuit: false }` only when a new opt-in bot/config flag (for example `BotConfig.focus_leases`, serde-skipped when false so old configs and fingerprints do not change) is set. `pursuit` stays false: it keeps its meaning of unbounded pursuit and remains rejected.
2. `crates/ach-minibar/src/commands.rs`, `PendingActions::emit` (lines 21-76): replace the early error at `:36-40` with a hand-off. Still emit the `Move(Replace)` for the destination and record `(unit, requested_target, destination)` in a new `FocusLeases` table; do not build the `Attack` here. Report the proposal as accepted without a target-dependent code.
3. New `crates/ach-minibar/src/focus.rs` with `FocusLeases` (the logic in `runs/claude-507-probe/ws/crates/ach-minibar/src/focus_probe.rs`, without the env var and logging), called from `MiniBarStrategy::update` in `crates/ach-minibar/src/lib.rs:69+` after the proposal loop so lease actions have higher sequence numbers than the bot's actions in the same tick:
   - ingest this tick's emitted proposals: `CombatIntent` with a destination sets that unit's remembered destination and drops its lease (the engine's `Move(Replace)` wiped the attack order); `CancelOrders` (including the waypoint settler's) clears destination and lease;
   - for each active own combat unit compute the legal target (LOS + identity + inside mission region + at most 0.85 range to acquire, 0.92 to keep, using the same `OwnUnit.range` the engine uses, which is the maximum weapon range) and emit `Attack(Append)` on change only;
   - clear whenever a held target fails any condition, by `Move(Replace)` to the remembered destination (or `Cancel{Orders}` when there is none or the unit is within 2 elmo of it). Never use `Attack(Replace)`, and never clear with a different `Attack`.
4. Cadence requirement: the strategy must be polled every tick (`runner.rs` already uses `StrategyCadence::EVERY_TICK`); evaluating leases only on the 15-tick execution cadence would allow up to 14 ticks of native chase or silence. Keep the existing `snapshot.tick == observation.tick` check in `update`.
5. Evidence: add a `Tier::Unit` decision event (for example `focus_lease` / `focus_clear`) per issue and clear so `decisions.jsonl` and the inspector show them; in the probe they appear only in `actions.jsonl` and a side log. `EpisodeSummary.issued_actions` already counts them via `commands.len()`. No change to `run_prepared` is otherwise needed; `replay_actions` (`runner.rs:336`) replays logged `QueuedAction`s without a controller, so lease actions replay as ordinary Move/Attack/Cancel.
6. Target-priority policy (not tested beyond the two rules above) would live in `FormationExecutor::execute` (`formations.rs`, the `intents.push` with `target:`) or in a platoon-plan directive; the lease layer only bounds what the policy may request.

## Risks

- Rejection-code leak: lease actions bypass `PendingActions.sequences`, so raw codes never reach the actor in the probe. In the product, lease results must go through `redacted_rejection` or be dropped. Leases are safe only because they require a current LOS contact seen in the same tick the engine validates it; any relaxation (radar blips, ghosts, remembered contacts) reopens the `InvalidTarget`/`TargetNotObserved` channel and the chase paths above.
- Stale IDs and orders: `EntityId` carries a generation, so IDs do not alias, but the engine never clears an attack order on target death. The lease table must be pruned every tick and an unobserved death still needs the clear rule (silent-and-chase otherwise).
- Automatic-fire suppression: while a lease exists the unit ignores nearer or deadlier enemies (`should_acquire` false). That is inherent to a focus control; the 0.85/0.92 bounds only guarantee the focus is shootable, not that it is the best target.
- Determinism and replay: probe leases depend only on the tick snapshot and the bot's output, units are iterated in id order; reruns are byte-identical. Old runs are unaffected if the flag is off (baseline binary with the env var unset reproduced the baseline actions byte for byte). The inspector and viewer have not been checked for `attack` actions in `actions.jsonl`.
- Route churn: each clear by `Move(Replace)` rebuilds a route (`world.rs:2473-2552`); at the observed rate (a few dozen clears across hundreds of ticks) this is cheap, but a destination at or near the unit position can jitter, hence the 2 elmo `Cancel` rule.
- Region bound: the mission region here has radius 700 on a 1024 by 512 map, so it constrains nothing in these scenarios; the bound was implemented but not exercised.

## Limitations and what I did not check

- Only two priority rules were tested; both are legal and conservative. A rule that needs the lease outside 0.85/0.92 range is unsafe by construction. I did not search other rules and the verdict covers target priority on this movement plan, not route or force changes.
- Chase and silent-stale behaviour are from source reading; no run produced an empty queue with an out-of-range order. The clear path was exercised only on the auxiliary scenarios (`lost_or_dead` and `out_of_range`); `not_los` and `region` never fired.
- Radar-only contacts, terrain obstruction of fire lines, non-turret weapons and ghost structures were not exercised (all scenarios have radar 0, sight 850 and turret weapons).
- Seeds only vary weapon spread (the same outcome for 7 of 8 seeds), so 8 seeds are not 8 independent samples. Auxiliary scenarios used seeds 53 and 97 only.
- The enemy remaining-health numbers are from the learner's last-frame visible contacts, not referee state.
- The scratch tree is a snapshot from about 23:05; root's later edits to `runtime.rs` and `formations.rs` were not retested. The probe code is a diagnostic scratch change, not product-quality code.
- Per-tick actions and rejection rates are measured only on these 20 raid configurations; a stress case with oscillating ranges, many units, or radar-only contacts could produce more actions.
- Commit state: untouched; I did not run any state-changing git command.

## Files (all ignored scratch)

- `runs/claude-507-probe/ws/crates/ach-minibar/src/focus_probe.rs` (the lease logic), plus small hooks in the copy's `lib.rs`, `runner.rs`, and `build.rs` path.
- `runs/claude-507-probe/out/*` (run directories, `*.log` lease/reject logs, `*.stdout`), `results1.txt`, `results2.txt`, `tools/*.py|sh`.
- Binary: `target/focus-diagnosis/release/ach-runner.exe`.
