# ACH-802 report: why zero-loss withdrawal arrival fails, and what could create headroom

Status: COMPLETE (diagnosis plus isolated probes; no product, MiniBAR, fixture, curriculum, frozen-run or other agent's file was edited). Written 2026-10-20 against HEAD `a619860` (root's concurrent ACH-801/804 commit, read fresh) and MiniBAR `12c6356` (unchanged). All probes live in ignored `runs/ach-802/` and were built with separate `CARGO_TARGET_DIR`s (`runs/ach-802/target`, `target-head`). No workspace suite was run.

## Verdict

1. **The arrival failures are not a controller or decision failure. They are a footprint-capacity failure of the fixed arrival gate.** `Reach` needs every living combat unit's centre inside one 24-unit circle at the same tick (`crates/ach-core/src/brains/operations.rs:40,69`, `crates/ach-minibar/src/evaluation.rs:126-142`, `Region::contains` `contracts.rs:90-92`). MiniBAR units are rigid discs that cannot overlap (`D:\code\BAR\minibar\src\engine.rs:2794-2900`). With the source collision radii in `examples/bar-platoon-curriculum/inputs/catalog.json` (Pawn 11, Rocketeer 12, Centurion 15, Blitz 15.5, Shellshocker 17.5), six or eight such units do not fit inside a centre-circle of radius 24 under any arrangement I could find. No plan, formation mode, mask or weight can change that. Four units fit; five are at the boundary.
2. **Do not unmask more Withdraw plans.** All plans already move identically: the planner forces `Regroup` for a Withdraw order (`platoon_plan.rs:643-647`, mask `[F,F,F,T]` at `platoon_policy.rs:202-207`), and the executor sends every unit to `assignment.rally` regardless of mode (`formations.rs:178-179`). Measured: coordinated, direct, screen, pincer, regroup (and learned) give identical per-unit results on every withdraw case I ran.
3. **There is currently no *decision* headroom in the training/development withdraw families.** With the arrival circle made large enough (diagnostic only), the default Regroup path already succeeds 16/16 on `withdraw-north-flank`, 16/16 on `withdraw-southwest-column` and 14/16 on `withdraw-west-rally` (2 failures are a separate MiniBAR wreck trap, below). Survivor fractions are 6/6, 5/6 and 3.56/4 average, all above the 75% gate. Nothing is left for a selector to win on the existing training/development set.
4. **One bounded scripted alternative gives a measurable gain on the original gates**: ETA-paced departure (fast units wait as a rear screen; slow units leave first). It fixes `withdraw-west-rally` (12/16 -> 16/16 seeds, units lost 7 -> 0 over 16 seeds) and does not hurt the other two families. Its `southwest-column` gain is a knife-edge packing accident and must not be relied on. Evidence strength: weak to moderate (details and caveats below). It is a scripted improvement that weakly dominates the default on the three fixtures, so it is not evidence for a learnable plan choice.

## 1. Cause of the zero-loss arrival failure

### 1.1 Known failure (`runs/bar-gradient-failed-withdrawal`, assessment `withdraw-double-pursuit`, seed 53; used only to explain, not to pick anything)

Eight units, zero losses, `deadline_exceeded`. Per-unit first entry into the circle happens between tick 383 and 1080 (`runs/ach-802/arrival.py`), so time and routes are adequate (slowest unit has about 580 ticks of slack). But the units never sit inside the circle together: the best tick-wise maximum distance of any unit from the rally is **42.2 at tick 1255** (`need.py`). Final distances are 5 to 58. Speeds and survival are fine; the circle is simply too small for eight discs.

### 1.2 Source-backed training/development families (my own native runs, production path)

Baseline `--platoon-policy coordinated`, the default (threat-aware) approach, original radius 24. `need` = smallest circle radius that would have been satisfied at some tick before the deadline (min over ticks of the maximum unit distance to the rally; read from `replay.json`).

| Family | Units | Survivors | Success at R=24 (16 seeds) | `need` (min over runs) |
| --- | ---: | ---: | --- | --- |
| `training/withdraw-north-flank` | 6 | 6/6 (zero loss) | 0/16 | 25.8 |
| `development/withdraw-southwest-column` | 6 | 5/6 (artillery lost tick ~375) | 0/16 | 25.1 |
| `training/withdraw-west-rally` | 4 | 3.56/4 avg | 12/16 | 18.2 to 20.3 (non-trapped seeds) |

Two direct tests of the cause:

* **Radius sweep (diagnostic only, not a comparable success):** `north-flank` seed 7 fails at R=24 and succeeds at 28, 32, 36, 48 with the identical trajectory. The only thing that changes is the circle (`PROBE_REACH_R`, scratch operations.rs).
* **Disc packing bound.** Minimum centre-circle radius found by two independent randomized non-overlap relaxations (`runs/ach-802/pack.py`, `pack2.py`; the search is heuristic, not a proof): 4 units 18.6 to 19.5; the 5 survivors of `southwest-column` 24.1 to 25.1; the 6-unit force 25.5 to 26.7 (still 24.6 even with every radius shrunk 8%); the 8-unit force 32 to 33. The engine's own best over more than 100 runs of ten different controllers agrees: 25.1 (5), 25.4 to 25.8 (6), 42.2 in the known 8-unit failure. 24.01 is the gate.

So: 4 units fit (and succeed), the 5-unit survivor set sits on the boundary, 6 and 8 do not fit. This matches ACH-505's observation that a different failure ("same two units die") was not a controller problem, but this one is independent of survival.

Why the shared rally coordinate looks like "twitching": every unit is sent to the same point; `UnitWaypointSettler` cancels at 18 and resumes at 24 (`brains/unit.rs:53-55,99-111`), the arrivals push earlier arrivals out (50/50 separation, `engine.rs:2844-2900`), so settled units are re-ordered. In the `north-flank` seed 7 baseline: 36 move and 32 cancel actions, the two most-crowded units (slots 3 and 4) get 9 and 12 each. This is crowding, not a navigation or route-choice defect. Direct vs threat-aware approach is irrelevant here: the navigator emitted **zero** `withdrawal_navigation` events in the one seed I inspected for each family (north-flank 7, west-rally 37, southwest-column 31), and the production `--withdrawal-approach direct` gives identical outcomes in 18 of 18 matched runs (6 seeds x 3 families, HEAD binary).

### 1.3 A second, separate failure: wreck trap in `withdraw-west-rally` (4 of 16 seeds)

When the trailing leader dies next to a follower, the follower is permanently immobile.
Evidence: seeds 31, 37, 71, 101 (all lose one unit; official seeds 7 and 19 are not affected). Seed 37: Rocketeer dies tick 667 at (413,481); the Centurion jumps 4.3 units (separation from the new wreck) to (384.1,465.4) and never moves again (stationary to tick 1170, 89 from the rally; `need` 89.5). No further actions are issued (the order is already marked executed). A fresh scratch `move` to a point away from the wreck, issued at tick 720, leaves the unit still and its heading unchanged. The likely mechanism (code reading, not proven): the new wreck blocks occupancy cells around the unit, and `GridRouter::search_astar` returns an empty "unreachable" route if the *start* cell is blocked (`minibar/src/routing.rs:371-380`; orders rebuilt in `world.rs:2494-2540` with partial routes allowed), so no ACH command can free it. This is a MiniBAR behavior (fixed at 12c6356); ACH can only avoid it (do not let followers sit within about wreck radius + own radius + a cell of an at-risk leader).

## 2. Scripted alternatives I tested

All are scratch variants (`runs/ach-802/probe.patch`, env switches, default = production; I verified the unmodified HEAD build reproduces the scratch baseline exactly for 18 of 18 runs). Matched seeds 7, 19, 23, 29, 31, 37, 41, 43, 47, 59, 61, 71, 73, 83, 89, 101 (none from assessment/transfer 53, 67, 79, 97). Official partitions are 7 and 19 (training), 31 and 43 (development). Combat seeds only perturb weapon spread, so the three fixtures are close to deterministic and 16 seeds are dependent evidence, not 16 independent trials.

| Variant (original R=24 unless noted) | north-flank (6) | west-rally (4) | southwest-column (6, 5 survive) |
| --- | --- | --- | --- |
| Production (same rally point, all units leave at once) | 0/16, 6.00/6, need 25.8 | **12/16**, 3.56/4, 4 trapped seeds | 0/16, 5.00/6, need 25.1 |
| Spread hex slots, spacing 30 | 0/16, need 39.5 | 0/16, 3.31/4, need 36 | 0/16, need 32.8 |
| Spread hex slots 34 / 48 (R=72, diagnostic) | succeeds, need 41.5 / 63.3 | 15/16 / 16/16 | succeeds, need 51 / 64 |
| Source-radius "oracle" packed slots (0.92 / 0.96 / 1.0 x radii), default settle | 0/16, need 32 to 33 | 1/16 to 0/16 | 0/16, need 33 to 39 |
| Same packed slots plus tight settle (arrive 4, resume 10) | 0/16 | 16/16 at 0.92 / 0.96, 0/16 at 1.0 | 0/16 (16 stuck) |
| **ETA-paced departure, gamma 0.5** (see 3) | 0/16, 6.00/6, need 25.9 to 26.7 | **16/16, 4.00/4 (0 losses)**, need 20.0 | 16/16, 5.00/6, need **23.7** (knife-edge) |
| Paced gamma 0.25 / 0.75 / 1.0 | 0/16 / 0/16 / (R=72) 5.38/6 | 14/16 3.81 / 16/16 4.00 / 16/16 4.00 | 16/16 / 13/16 / (R=72) 4.62/6 |
| Paced 0.5 plus abort when contact within 300 / 500 | 0/16 / 0/16 | 11/16 3.81 / 16/16 4.00 | 0/16 (need 39.8) / 16/16 (need 24.0) |
| Stall escape waypoint (post-stall `move` sidestep) | n/a | seeds 37, 101 unchanged (unit does not move) | n/a |
| Paced plus packed slots | 0/16 | 16/16 | 0/16 |

Reading the table:

* **Compact packed formation does not help the six-unit cases.** Every packed or slotted variant is worse or equal on `north-flank` and `southwest-column`. The best six-unit `need` anywhere is 25.4 versus the 24.01 gate. The slots lose to the baseline because the settler stops units up to 18 from their slot and re-slotting on a death moves goals; tight settle just makes the already marginal packing chaotic. The eight-unit circle is infeasible as predicted.
* **Paced departure is the only variant that improves the original gate.** It works on `west-rally` for a physical reason: in all 16 seeds the two fast units (Pawn 87, Blitz 101) wait about 6 s while the slow Centurion (45) and Rocketeer (50.7) depart immediately, so the fast units plausibly act as a rear screen for the slow ones (I did not instrument fire attribution). Losses fall from 7 units to 0 over 16 seeds, which also removes every wreck-trap seed. On `north-flank` it neither helps nor harms (the circle is infeasible). On `southwest-column` it turns a 25.1 packing into 23.7 and so passes at 24.01, but with only 0.3 of margin; gamma 0.75 gives 13/16, an abort radius of 300 gives 0/16 (need 39.8) while 500 gives 16/16. Treat that outcome as luck of the settling order, not a control gain.
* **Gamma = 1.0 (full synchronization) hurts when pursuit is close:** 0.62 units lost on average on `north-flank`, and southwest-column 4.62/6 survivors. A partial gamma is needed, which is a tuning parameter chosen from a four-point grid.

Official seeds only (7, 19 training; 31, 43 development), original gates: production 2/6 retained goals (the same 2/6 root's matched comparison reports), paced gamma 0.5 4/6 (`west-rally` 2/2, `southwest-column` 2/2 by the knife-edge result above). `north-flank` stays 0/2 under every variant.

## 3. Recommendation

### 3.1 What I recommend, in order

1. **Record the gate/fixture finding and decide it above ACH-802.** The 24-unit circle was not scaled when the curriculum geometry and deadlines were scaled by three for real BAR ranges, and the real radii are larger than the synthetic ones the 24 was set for. Options, all root decisions that I did not evaluate: (a) keep the gate and treat the 6-unit and 8-unit withdraw fixtures as physically unattainable (retire them or shrink the forces so they fit); (b) derive the circle from the force's collision footprint (a deterministic function of source radii, for example about `0.9*sqrt(sum r^2) + margin`; requires exposing radius to the operations tier, since `OwnUnit` and `UnitProfile` do not carry it); (c) leave the Reach gate and add a separately named objective. Radius-changed runs in this report are diagnostics only and not comparable mission successes.
2. **Do not unmask Withdraw plans or change the 43-input/4-action schema.** There is no tested situation where any plan differs, and the only scripted alternative that helps weakly dominates the default on the available fixtures, so there is nothing for a learned choice to win. Keep the learned mask and weights as they are until a fixture exists where an alternative loses.
3. **If root wants the one tested gain, add paced departure as an opt-in executor control**, like the existing `withdrawal_approach` (runtime.rs `BotConfig`, `skip_serializing_if` default so old configs serialize unchanged). Do not make it default and do not claim `southwest-column` success from it.

### 3.2 Exact implementation seam (if root takes 3.1.3)

* **Config:** `BotConfig.withdrawal_departure: WithdrawalDeparture { Immediate (default), Paced { gamma } }` next to `withdrawal_approach` (`runtime.rs:111-113`), runner flag next to `--withdrawal-approach`. No model, feature-schema or action-mask change. Learned mask stays `[F,F,F,T]`.
* **Where departure times are computed:** at platoon level (`platoon_plan.rs`, the Withdraw directive build near lines 552-600), because the ETA reference (the slowest unit) spans squads and each `FormationExecutor` only sees its own squad. Compute once per mission revision from legal inputs only: the plan's own units' positions and `OwnUnit.speed` and the order's rally. Store `depart_at` per unit (stable; never recomputed when a unit dies; a dead unit's delay is simply dropped). Carry it in `SquadAssignment` as an optional, skip-if-empty field (new serde default, so existing artifacts and models load unchanged).
* **Where it is enforced:** the Withdraw branch of `FormationExecutor::execute` (`formations.rs:178-179`), by returning the unit's own position as its intent before `depart_at` (the existing `UnitWaypointSettler` then cancels, `unit.rs:53-111`). One writer per unit is preserved: the same executor tier and proposal path as today, no second command source. Authority: the held position is the unit's current location, already inside the order region; require `depart_at + 1.25 * ETA <= deadline - 60` per unit, otherwise depart immediately (so the delay can never consume the deadline).
* **Do not change** the `Reach` gate, the settler constants (shared with Raid/Hold executors and ACH-801's churn metrics) or the withdrawal navigator.

### 3.3 Named regression cases

* `withdraw-west-rally` seeds 31, 37, 71, 101: paced departure must give zero losses and success at the original 24 gate (baseline: wreck-trap failures); seeds 7 and 19 must stay successful with 4/4 survivors (baseline 19 loses one).
* `withdraw-north-flank` (training, 6 units): default and paced remain `deadline_exceeded` with 6/6 survivors; documents that the original gate is unattainable. Add a pure unit test that a force of the source radii of this composition cannot be placed non-overlapping inside radius 24.01 and that the west-rally composition can.
* `withdraw-southwest-column` seeds 31, 43: report only; paced must keep 5/6 survivors. Do not assert goal success (knife-edge).
* Config compatibility: default `BotConfig` serialization and `SquadAssignment` JSON without `depart_at` unchanged; old receipts still load (pattern of `crates/ach-core/tests/withdrawal_config.rs`).
* Authority: paced hold never leaves the region, never delays past the deadline guard, expires cleanly with the mission, and issues exactly one command per unit per cadence.
* Wreck trap, as a documented/ignored test: a follower within contact range of a fresh friendly wreck cannot be re-ordered (MiniBAR limitation); the paced control must not silently reintroduce followers inside that band.
* Production invariants: `--withdrawal-approach direct` still equals default on these three families (zero `withdrawal_navigation` events in training/development).

## 4. Evidence strength and assumptions

* **Capacity diagnosis: strong.** Deterministic; reproduced by theory (disc packing), by the engine's best over 100+ runs across ten controllers (25.1/25.4/42.2 versus 24.01), by a single-variable radius flip (24 fail, 28 pass, same trajectory), and consistent with the 4-unit family succeeding.
* **Packing bounds are heuristic:** my relaxations are not an exact solver, so "no packing at or below 24.01 exists for 6 units" is established empirically (best found 25.5, engine best 25.4), not proven. The engine tolerates a few percent of residual overlap, which is why a 5-unit set was seen at 23.3 to 23.7 once while the strict bound is about 25.
* **Wreck trap: moderate.** Four reproduced seeds with identical signature plus a failed escape probe; the occupancy-blocked-start mechanism is a code-reading inference I did not instrument (MiniBAR read-only).
* **Paced departure gain: weak to moderate.** One family robustly (16/16 seeds, zero loss, deterministic); the six-unit southwest-column gain is knife-edge; gamma and the ETA rule come from a four-point grid with no held-out family. It was measured only on training/development and was never run against assessment or transfer.
* **Unsupported assumptions:** that slow-first departure generalizes to pursuers that are not faster than the screen; that the `OwnUnit.speed` field equals max speed (it did in these runs); that dead units' wrecks are the only dynamic blockers.

## 5. Overlap with ACH-801 / ACH-804

* The move/cancel alternation ACH-801 measured on the failed replay (25 cancels, 48 per-unit alternations) is explained by the shared-destination crowding above, not by routing; ACH-801's own caveat that this does not establish a physical turn is consistent. Any change to settler radii (18/24) or slot goals would alter its metrics and affects Raid/Hold executors too, so I made none and recommend none.
* ACH-804's `withdrawal_approach` seam is the right pattern to copy; its direct-vs-threat-aware comparison cannot show headroom here because the navigator never triggers on these families.
* My scratch `unit.rs` and `withdrawal.rs` edits are probe-only (stall escape, settler overrides) and not part of any recommendation.

## 6. Reproduction

From `D:\code\BAR\adaptive-command-hierarchy\runs\ach-802` (see `REPRO.txt`):

```
python -I exp3.py   # base, slots, paced gamma 0.5/1.0, R=24/72, 3 families x 16 seeds (out/exp3.json)
python -I exp4.py   # paced gamma grid
python -I exp5.py   # paced + abort
python -I exp6.py ; python -I exp7.py   # packed slots, tight settle
python -I need.py out/<run> RX RZ DEADLINE ; python -I deaths.py out/<run>
```

Scratch builds: `ws/` (HEAD 2f67782 + `probe.patch`) and `ws-head/` (unmodified a619860), each `cargo build -p ach-runner --release --offline` with its own `CARGO_TARGET_DIR`. Not run: workspace tests, clippy, release qualification, any training.
