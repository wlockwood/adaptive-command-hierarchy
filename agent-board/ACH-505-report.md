# ACH-505 report: is >= 75% survival achievable in `withdraw-southwest-column` (seed 31)?

Status: COMPLETE (read-only diagnosis plus throwaway probes). Run on the system clock 2026-10-19, 22:36 to about 22:47 PDT. No tracked file, test, fixture, scenario or MiniBAR file was edited. Only this report and ignored files under `runs/` and `target/` were written. Nothing was committed.

## Verdict

NOT ACHIEVABLE as a supported, repeatable control under the five frozen formation executors and native MiniBAR mechanics. This is an evidence-based finding, not a proof (see Limitations).

- The baseline loses exactly the same two units on all six seeds tried (31, 7, 19, 41, 53, 67): the artillery at tick 106 to 127 and the guard at tick 350 to 387. It is not seed luck.
- Across 41 throwaway runs, only one hand-tuned open-loop script reached 5/6, and only on seed 31. The same script scored 4/6 on five other seeds. That is a seed-specific accident, not a control improvement, and I do not recommend it.
- The executors cannot express any of these probes anyway. For `kind == Withdraw` every unit's destination is the rally point regardless of mode (`crates/ach-core/src/formations.rs:165-166`). The probes needed per-unit waypoints, which only a new planner or executor behavior could produce.
- The WITHDRAW lifecycle being Regroup-only is not the limiter. The planner forces Regroup for a Withdraw order (`crates/ach-core/src/brains/platoon_plan.rs:663-664`), and even a different requested plan would still end in `rally` for every unit (`formations.rs:165`). Unmasking Direct, Screen or Pincer cannot change movement.

## What actually kills the two units (replay evidence)

Method: I reproduced the run. `target/withdrawal-diagnosis/release/ach-runner.exe --scenario examples/platoon-curriculum/development/withdraw-southwest-column.json --seed 31 --out runs/claude-505-probe/base/run` gives `actions.jsonl` byte-identical to `runs/platoon-withdraw-diagnosis/actions.jsonl` and the same summary (4 survivors, 2 losses, side-1 survivors 1). `replay.json` differs only by non-deterministic fields (not diffed in detail). Then I read per-tick health deltas from `replay.json`. Every weapon in `examples/platoon-curriculum/inputs/catalog.json` has a unique damage value (line 34, raider 28, skirmisher 26, guard 38, artillery 42), so each hit on a side-0 unit identifies the attacker type. Speeds in the catalog are units/s (tick = 1/30 s); reload 0.7 s = 21 ticks.

Units (side 0 at start / side 1 at start): own line (470,95), raider (500,150), guard (520,205), skirmisher (485,260), artillery (530,315), line (460,370). Enemy guard (680,85), artillery (710,145), raider (740,210), line (710,290), skirmisher (680,355).

| unit | hp | speed | range |
|---|---|---|---|
| line | 180 | 52 | 110 |
| raider | 135 | 64 | 82 |
| skirmisher | 155 | 48 | 155 |
| guard | 260 | 43 | 95 |
| artillery | 145 | 38 | 220 |

The enemy fields the same five types.

### Artillery (dies t106 at (427,260))

- Hits taken: 26 at t4, t25, t46 (enemy skirmisher, 78 total); 42 at t85 (enemy artillery); 25 left at t106, killed by another artillery hit.
- The enemy skirmisher is in range at tick 0: it is 155.2 from our artillery against range 155. It is faster than our artillery (48 vs 38), so it cannot be outrun. Our artillery killed it at t64 with four hits (t1, 22, 43, 64) and took three skirmisher hits first.
- The enemy artillery (EA) is the real killer. It has our artillery's exact speed (38) and range (220) and is never damaged: it has 145 hp at tick 450. It hit at t1, 43, 64, 85, 106 (21-tick period, no hit in the t22 slot; miss or no target, not determined).
- Gap between our artillery and EA in the baseline (positions from the replay): 248 (t0), 220 (t30), 199 (t70), 188 (t100). Equal speeds mean it cannot open the gap; it only closes through the diagonal geometry.
- EA fire goes to whoever is nearest in range. The guard is nearest at t1 (199 vs 247 to the artillery), so it takes shots t1, t43, t64. At t85 our artillery becomes nearest (193 vs guard 207), so it takes t85 and t106. The attribution cites `D:\code\BAR\minibar\src\world.rs:4101-4143` (`automatic_target`: nearest in-range current contact by observed position, ties by id). Contacts carry sensor error 8 (scenario sensors), so ordering can flip near ties.
- Lifetime budget: 145 hp, 78 from the skirmisher, 42+42 needed from EA. To live it must avoid at least one EA hit and still not take any other hit.

### Guard (dies t387 at (115,106))

- It takes 42 at t1, 43, 64 from EA (126 total; it is nearest to EA at t0). It is left with 134 hp.
- It is the slowest survivor (43). The enemy raider (64) catches it before it reaches the rally: 28 at t282 at (149,112). It is hit again by the enemy line at t329 (34) and t350 (34) and by the enemy guard at t387 (38). That is 28+34+34+38 = 134, exactly its hp.
- The reach rule is `all_reached` over active combat units inside a radius-24 region at the rally (`crates/ach-minibar/src/evaluation.rs:106-108,122-137`, radius from `crates/ach-core/src/brains/operations.rs`). The slowest alive unit therefore triggers the Reach when it crosses the circle edge. The mission goes terminal at that moment and units are frozen (runtime terminal handling at `runtime.rs:579-721`, `mission: None`). Observed: the guard sits at (116,105), 16.8 from the centre and the outermost unit toward the enemy from tick ~320 until death. Every piecemeal arrival (raider, line, line, guard) targets it as nearest.
- The other four units take no damage until t408 (skirmisher, 38). The enemy arrives piecemeal (raider t262 to 283, line to t357, guard to t431) and dies to the concentrated cluster, but only after concentrating fire on the one outermost unit.

### Why geometry or order cannot fix both

Both losses are the two slowest units (38 and 43) against pursuers that are the same speed or faster with equal or longer range. EA targets the unit nearest to the enemy squad anchors, which sit at the region centre (512,256..336) (`brains/platoon.rs:117-141`, targeted via the legacy raid `Charge` executor, `formations.rs:142-153,167-168`). The trailing slow unit is the pursuit target. The two units can only be saved if the fire they attract lands on a decoy that then also survives, and nothing here can supply one: total opening damage is 288 (5 x 42 + 3 x 26) and the only high-hp decoy is the guard, which the scenario also needs.

## Probes (all throwaway, all ignored directories)

Harness: `runs/claude-505-probe/ws` is a scratch copy of `crates/ach-core`, `ach-minibar`, `ach-runner` (build.rs and Cargo paths pointed to `D:/code/BAR/minibar`). In the copy only, `formations.rs` has a `probe_goal()` that, for `kind == Withdraw`, replaces the rally destination with a scripted per-unit waypoint list read from env `PROBE_GOAL` (`{"uN":[[from_tick,x,z],...]}`; u0 line, u1 raider, u2 guard, u3 skirmisher, u4 artillery, u5 second line). Built with `cargo build -p ach-runner --release --target-dir .../target/withdrawal-diagnosis-probe` in about 6 to 10 s incremental (first unmodified build of the real tree, `target/withdrawal-diagnosis`: 44 s). Scripts: `runs/claude-505-probe/run.sh`, `runs.sh`, `summ.py`, `dmg.py`. Results: `runs/claude-505-probe/out/*` (41 directories). The control run with no `PROBE_GOAL` reproduces the baseline exactly (4/6, deaths 106 and 387).

| probe (seed 31 unless noted) | result |
|---|---|
| control (no change), seeds 31, 7, 19, 41, 53, 67 | 4/6 on all six; artillery 106 to 127, guard 350 to 387 |
| guard hold at start 20/40/60/80/100 ticks (covering) | 3/6 each; guard dies 85 to 127, artillery 127 to 170, a line at ~430 |
| guard destination moved to rear of rally (84,100) | 3/6 (the unit is stopped at the circle edge by the terminal Reach) |
| second line intercepts skirmisher then retreats (30/60/90) | 4/6 each; artillery still dies (127, 169, 143) |
| artillery detour west/south (4 variants) | 4/6 each; artillery dies 143 to 166 (EA at gap ~220, or enemy line 34 dmg at t133/154), guard dies 329 to 358 |
| raider as bait, delayed 15/30/45/60/75/90 ticks | 4,5,5,4,4,4 of 6 |
| raider as bait, repeated on seeds 7,19,41,53,67 (T=45) | 4/6 each; artillery 127 to 143, guard 431 to 433 |
| raider kite loops (4 variants), second line bait | 3 to 4 of 6 |
| convoy: everyone paced to the artillery's 38 u/s (3 variants) | 3, 4, 3 of 6 |

Best result: raider holds near (512,290) for 30 or 45 ticks then runs to the rally: 5/6 on seed 31. It only works because the raider soaks three EA shots (reaching 9 hp) and the guard ends with 8 hp at tick 450 (damage ledger in `out/braidT45`). On the other five seeds the same script leaves the guard dead at ticks 431 to 433, 17 to 19 ticks before the end. It is a knife-edge on spread RNG and I do not recommend it.

Explicitly not recommended: the three transient experiments already rejected by the coordinator (whole-force assembly, shared waypoints, a rear-guard squad holding 75 ticks). My guard-hold, bait and convoy probes are single-unit or paced variants of related ideas and were also worse than or equal to baseline.

## What the coordinator should do

1. Treat this case as infeasible for the 75% survival gate under the current frozen executors. Do not spend selector or optimizer effort on it: plan choice does not change movement (`formations.rs:165-166`), and the lifecycle override is correct.
2. No product file change is recommended from this task, because no tested intervention is robust. Files that would need to change for a real covering retreat are `crates/ach-core/src/brains/platoon_plan.rs` (a new decoy or covering role with non-Withdraw assignments) and `crates/ach-core/src/formations.rs` (an evasive mode); both are outside the frozen executor set and the coordinator's rejected-experiment list already shows how brittle that direction is.
3. If this fixture is meant to be a feasible development case, the infeasibility comes from its construction (a same-speed, same-range, undamaged artillery plus faster chasers against the two slowest units from tick 0), not from the gate. Changing the fixture is a coordinator decision; I did not test any fixture variant and did not alter anything.
4. Separately: the terminal-Reach freeze (units stop at the circle edge, the slowest alive unit becomes the outermost target) concentrates all endgame fire on one unit. That is a real, general weakness of withdrawal scoring, but I did not find a supported way to use it.

## Commands run (from `D:\code\BAR\adaptive-command-hierarchy`)

- `cargo build -p ach-runner --release --target-dir target/withdrawal-diagnosis` (44 s, exit 0); baseline run above; `cmp` of actions (identical) and replay (differs, not diffed).
- Probe harness: `cd runs/claude-505-probe/ws && cargo build -p ach-runner --release --target-dir D:/code/BAR/adaptive-command-hierarchy/target/withdrawal-diagnosis-probe`; `runs/claude-505-probe/run.sh NAME 'JSON'` / `runs.sh NAME SEED 'JSON'` (calls `ach-runner --scenario ...withdraw-southwest-column.json --seed N --out runs/claude-505-probe/out/NAME` with `PROBE_GOAL`); `python -I` for replay analysis.
- Not run: workspace tests, release qualification, clippy, any training or comparison command.

## Limitations and what I did not check

- Attacker attribution is from damage values and distances in the replay, not from engine trace logs.
- The search was small and open-loop (hand-written waypoint scripts), not exhaustive. A closed-loop covering policy (reacting to contacts) could in principle do better. I did not build one because the frozen executors cannot express it.
- I did not test the learned selector, non-Withdraw assignment kinds for part of the force beyond what is stated, scenario or fixture variants, or other development/assessment withdrawals.
- Seeds vary only the weapon-spread RNG (`--seed` overrides the file's seed 41); enemy behavior is the deterministic legacy controller.
- The probe harness is not behavior-compatible with product code (it bypasses the squad rally on purpose), so none of its numbers are product claims.
- Replay JSON differences versus the coordinator's `platoon-withdraw-diagnosis/replay.json` were not inspected.
- Squad membership (which two units are in each of the three squads) was not read; only squad sizes (2, 2, 2) from the tick-0 platoon plan event.
