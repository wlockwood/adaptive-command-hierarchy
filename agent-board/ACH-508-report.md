# ACH-508 report: route-fix review and narrow-RAID assault feasibility

Status: COMPLETE (both jobs done; probes are throwaway). Work window by system clock: 2026-10-19 23:37 to 2026-10-20 00:56 PDT. Nothing tracked, no fixture, scenario, gate, `target/native-route-fix/`, `agent-board/index.md` or real MiniBAR file was edited by me. Only this report and ignored files under `runs/claude-508-probe/` and `target/route-review/` were written. Nothing was committed.

## Engine variants used (names are mine)

| name | what | where |
|---|---|---|
| orig | real MiniBAR copied at about 23:41, before any fix (diff vs `D:\code\BAR\minibar` shows only the fix) | `runs/claude-508-probe/minibar-orig` |
| v1 | `target/native-route-fix/minibar` as first seen (23:37): exact endpoint bits in the cache key, `skip_while(distance_squared < 0.25)` in World | `runs/claude-508-probe/minibar` |
| v2 | same copy after the root edited it again at 23:46: skip uses exact equality (`*p == segment_start`, `*p == start`) and adds `movement_queue_keeps_a_distinct_destination_close_to_start`. The real `D:\code\BAR\minibar` (routing.rs mtime 23:42:53, world.rs 23:46:46) is now byte-equal to v2 apart from CRLF. I did not touch it. | `runs/claude-508-probe/minibar-v2` |
| v3 | v2 plus my scratch change for the third bug found below (capture radius). Not proposed as already-reviewed product code | `runs/claude-508-probe/minibar-v3` |

Reviewed diff: `routing.rs` +2 fields (`exact_start`, `exact_goal`, as `to_bits` pairs) in `RouteCacheKey` (real file lines 115-122) and in the two key constructions in `RouteCache::get`/`insert` (148-153, 176-181) plus one routing test; `world.rs` skips leading waypoints equal to the request start in `rebuild_movement_order` (2539-2546, per goal segment) and `route_task` (2770), plus tests. `Cargo.toml` differs only by `[workspace]` in the copy.

---

# PART 1: routing review

## Judgement

The two named fixes are correct and close to minimal for the two bugs they name. Keying the cache on exact endpoint bits is the smallest correct cache fix: a cached Complete route ends at the cached request's exact `goal` (`routing.rs:541`) and starts at its exact `start` (`:543`), so a same-cell alias also hands the mover the wrong destination, not just the wrong start. Rewriting `waypoints[0]/last` on a hit would be more fragile. Skipping the leading start waypoint in World is the right consumer-side fix for bug 2.

But the patch does not remove "units circle a waypoint forever". I found and reproduced a third, independent, pre-existing mover bug (Issue 1, Important) that survives v2 and affects any route with an interior waypoint for units faster than 30 u/s. I recommend adding it to the upstream change.

## Issues

### Issue 1 (Important, reproduced): a waypoint is only consumed within 0.5 units, which is smaller than one tick of travel above 30 u/s, so units orbit waypoints forever

- Where: `world.rs:4208-4212` (combat `apply_combat_state`: front waypoint consumed only if `distance_squared < 0.25` after the step) and `:4216-4219` (goal pop, same 0.25). The stepper (`engine.rs:2698-2700`) neither brakes nor slows before a waypoint. At 30 Hz a unit at speed s moves s/30 per tick, so a capture disc of diameter 1.0 can be stepped over; the unit then orbits (turn-limited limit cycle). No collision partner is needed.
- Reproduction (scratch unit tests, ACH-like mover: radius 7, accel/brake 180, turn rate 270 deg/s; `probe508_capture_miss` in `runs/claude-508-probe/minibar-v2/src/world.rs` test module; a 512x512 map whose route has one forced interior waypoint at (392,120); single unit; 8 slightly different start phases; 1800 ticks; "completed" means the planned route emptied):

| speed (u/s) | per tick | v2 completed | orig completed | v3 (capture radius = max(0.5, max_speed*DT)) completed |
|---|---|---|---|---|
| 24 | 0.80 | 8/8 | 8/8 | 8/8 |
| 30 | 1.00 | 8/8 | 8/8 | 8/8 |
| 36 | 1.20 | 0/8 | 0/8 | 8/8 |
| 43 | 1.43 | 0/8 | 0/8 | 8/8 |
| 52 | 1.73 | 0/8 | 0/8 | 8/8 |
| 64 | 2.13 | 3/8 | 3/8 | 8/8 |

  In the stuck runs the unit orbits at radius about 3 to 5 around the waypoint (trajectory dump `probe508_traj`: position (395.7,120.0) at tick 200, then (390.8,115.8), (394.3,122.7), (389.9,116.5), (393.5,124.3) ... to the end). Because the synthetic ACH catalog has speeds 38 to 64 u/s, every ACH unit is in the affected regime. A 4-unit and 8-unit stack in the same scratch map showed the v2 effect directly: orig left all units on the start ring (bug 2), v2 left no unit finished, with units orbiting the first interior waypoint (bug 3; 8-unit run: one unit hovering 0.9 from the final goal). The patch fixed bug 2 and exposed bug 3 as the next blocker, it did not cause it (orig has identical numbers in the table).
- Why ACH scenarios mostly hide it: open maps route as `[goal]` only and ACH re-issues Move every cadence from the unit's current position, which re-aims at short range at low speed.
- Evidence it matters for ACH: with the part-2 standoff probe, v3 gave 4/4 learner survivors on `raid-narrow-center` versus 3/4 on v2 (details in Part 2). Control (no probe) is unchanged by v3 on that scenario.
- Severity: Important for upstream correctness. Not severe for current ACH scenarios.
- Suggested fix (scratch-validated only, not proposed as reviewed): replace the two `0.25` constants at `world.rs:4210` and `:4218` with `capture_sq = max(0.25, (definition.movement.max_speed * DT)^2)`. The non-combat path (`advance_ordered_movement`, `:2827-2840`) snaps exactly onto waypoints and does not need it. `world.rs:2856` needs no change.

### Issue 2 (Minor, v1 only, resolved in v2): the 0.5-distance skip could swallow a real goal near the start

v1's `skip_while(distance_squared < 0.25)` also dropped a goal within 0.5 of the start (my probe `probe508_append_queue` on v1: an appended goal (100.2,100.1) after (100,100) vanished from the route; `probe508_goal_within_half_unit_of_start` gave an empty route). The leftover is harmless for combat movement because the goal is popped by the same 0.5 test, but the order is empty and a zero-length `movement_orders` entry is never removed on the combat path. v2's exact-equality skip fixes this. I did not re-run my small queue probes on v2; I rely on the root's new test for it.

### Issue 3 (Minor): `Route.waypoints[0]` is `start` for Complete/Partial but `goal` for AlreadyAtGoal

`routing.rs:238` returns `[request.goal]` for same-cell requests (`AlreadyAtGoal`), while Complete/Partial begin with `request.start` (`:543`). The new routing test asserts `first() == start` only for a Complete route. The v2 `skip_while(*p == start)` handles both correctly (it keeps the goal unless goal == start bit for bit), so there is no bug, but the contract is undocumented. Add a doc comment on `Route::waypoints`.

### Issue 4 (Minor, not reproduced): remaining cache aliasing dimensions

The key still omits `allow_partial`, `max_search_nodes`, and uses `unit_radius.round()` (`routing.rs:150,178`). A Partial route cached for an `allow_partial=true` caller can be returned to an `allow_partial=false` caller with identical exact endpoints. No current caller mixes them in one router (World always passes true; `learn/strategic.rs:729` passes false on its own router). Reasoning only, no test.

### Issue 5 (Minor): `route_task` hunk is not needed for the named bug

Builder movement (`advance_builders`, `world.rs:2930`) pops waypoints by exact snapping, not by a 0.5 test, so it does not circle. The v2 skip at `:2770` is harmless (fallback `push_back(destination)` at `:2773` is intact) but not required. Keep it for symmetry or drop it for minimality.

### Not an issue: checked and fine

- (a) Cache validity. Epoch invalidation is unchanged (`get` still requires `epoch == current_movement_epoch`, `routing.rs:156-157`), partial routes are still only inserted when `allow_partial` (`:268-269`), and a changed goal changes the key. Memory is bounded: the cache is wiped at the 512-entry cap (`:171-173`); my stress test (`probe508_cache_perf_and_memory`, 5000 distinct exact starts) peaked at 512 entries in v1 (cap 512), 429 in orig. Cost: with distinct starts and goals sharing cells, 3000 requests took 66 ms on v1 (440 uncached A* runs, about 0.15 ms each on a 128x128 grid with the 2048-node cap) versus 0.4 ms on orig (4 entries). Hit rate falls from "same cell" to "same bits"; identical-start requests (units that leave a factory at the same exit point) still hit (shared-exact-start: 1 entry, 0.37 ms for 3000). The loss is a performance trade, not a correctness issue.
- (b) Consumers. Only `World::rebuild_movement_order` and `World::route_task` use waypoint lists; `record_wall_route_delay` uses `path_length`/status on a fresh counterfactual router; `learn/strategic.rs:729` uses status only on its own router; the live viewer draws `planned_route` from the unit position (`viewer.html`), so a route without its start is fine. Multi-goal queue: segment k+1 starts at the exact previous goal, so skipping its first waypoint removes the old duplicate (orig route for Replace+Append+Append: `[(100,24),(100,24),(100,100),(100.2,100.1)]`, v1 drops the first duplicate). Partial first segment still `break`s and leaves later goals in `movement_goals` (unchanged). `replan_stale_movement_orders` rebuilds from the current position, so it now always gets a fresh exact-start route (more A* calls per epoch bump, bounded by moving-unit count).
- (c) Determinism/replay. MiniBAR `--lib` suite on v1: 496 passed, 0 failed (`runs/claude-508-probe/mb-lib-test.log`). The patch changes ACH behavior everywhere (expected for a movement fix): comparing orig and v1 on all 21 curriculum scenarios at seed 53, 21/21 action streams differ and 5 change survivor counts or protected health materially: assessment `defend-inner-crossing` (learner survivors 0 to 1), `withdraw-double-pursuit` (opponent survivors 1 to 2), training `defend-central-factory` (0 to 3), training `raid-open-road` (2 to 1), transfer `defend-southwest-yard` (health 0.282 to 0.337). Any stored replay, baseline, qualification artifact, or trained model produced on the old engine must be regenerated; the ACH engine fingerprint should change.
- (d) Edge cases. start == goal cell: `AlreadyAtGoal` path unchanged. Zero-length: handled by exact equality in v2. Equal waypoint mid-route: only the leading run is skipped, as intended. Float: `Vec2` `==` is exact; the router returns copies of the request endpoints so bitwise equality holds; `-0.0` versus `0.0` get different cache keys (an extra miss only).

### Recommended changes

1. Add the capture-radius change (Issue 1) with a regression test like `probe508_capture_miss` before relying on interior waypoints at speeds above 30 u/s.
2. Document the `Route.waypoints` start/goal contract (Issue 3).
3. Optional: drop the `route_task` hunk, or keep it; factor the duplicated key construction in `get`/`insert` into one `RouteCacheKey::new`.
4. Regenerate ACH baselines and artifacts after the engine change; re-run MiniBAR integration tests (I only ran `--lib`).

---

# PART 2: assault feasibility on `raid-narrow-center`

## Verdict

SUPPORTED RESULT (probe level, conditional), with a different mechanism than the question assumed. A direct "approach to the covering artillery" is not what helps. What helps is a generic, sensor-driven standoff route: aim each unit's destination at the shorter-side lateral point outside the weapon envelope (range + 20) of every identified current non-target contact whose range does not exceed the squad's own longest weapon range. The unit accepts the outranging artillery's fire and the 155-range skirmisher kills it in passing. On the patched movement this keeps force and destroys the ordered target on the narrow raid (3 survivors, factory destroyed at tick 509; 4 survivors at tick 510 on v3), and it improves or matches the learner on every training and development raid. It does not work on the unpatched engine, so routing correctness is a precondition, and the baseline failure is combat geometry, not routing.

Caveats up front: the narrow scenario is exposed, my formulation was written after I read the ACH-507 trace, so its success is not independent evidence; independent evidence is training and development (open-road 1 to 4 survivors, crossfire 3 to 5, ringed-nest 5 to 5 but 95 ticks slower). The probe is not product code and has no planner integration.

## Setup

- Scratch workspaces (copies of the root's `target/native-route-fix/ws`): `ws` (engine v1), `ws-orig` (orig), `ws-v2` (v2), `ws-v3` (v3), each under `runs/claude-508-probe/`; private release target dirs `target/route-review/{ws,ws-orig,ws-v2,ws-v3}`. The ACH sources are the root's snapshot, not re-synced with later root edits.
- Probe-only change in each copy's `crates/ach-core/src/formations.rs` (function `probe_lane` appended at the end, one call inserted after the `goal` match in `FormationExecutor::execute`). Enabled only by env `PROBE_LANE`; `PROBE_CAP=own|<number>` (default 120), `PROBE_MARGIN` (default 20), `PROBE_SIDE` (default 0, learner side), only for `MissionKind::Raid`. With the variable unset the narrow actions are byte-identical to the unmodified snapshot run (`cmp` identical); with it set, withdraw and defend scenarios were byte-identical to control (two checked: training `defend-central-factory`, `withdraw-west-rally`).
- Rule (stateless, recomputed every execution cadence from the actor snapshot): for each unit, if the straight segment from its position to the current goal passes within `range + margin` of an identified current (LOS/radar/sonar) contact that is not the ordered target and whose profile range is at most the cap, replace the destination by the lateral point at 1.1 times that radius on the cheaper side. `cap = own` means the largest weapon range among the actor's own active combat units. No ghost or remembered contacts, no unit identity guessing, no seed-specific waypoints, no Attack orders (Move only), no change to fixtures, objectives, gates or health.
- Runner: `runs/claude-508-probe/run.sh NAME SCENARIO SEED` with env `WSV` (default `ws`) and `PROBE_*`; summary by `sm.py`; traces `tr.py`, `dmg.py` (damage ledger from replay frames), `mind.py` (closest approach).
- Rejections: 0 in every run reported here. Learner action count rises (12-15 control; 71-126 probe) because the intermediate waypoint moves with the unit each cadence.

## Hypotheses (three, as allowed)

- H1: standoff routing around short-range cover (`cap = own`, margin 20).
- H2: the same but also avoid the covering artillery's envelope (`cap = 9999`).
- H3: sensitivity to the one free parameter, margin 0 and 40.

Selection discipline: margin 20 and `cap = own` were fixed before any run (the first runs used a numeric cap 120 which gives identical results to `own` on the narrow case; both equal on seeds 53, 67, 79, 97, 47, 7). I did not tune on the assessment scenario. Seeds only change spread RNG here (control and H1 narrow results were identical across the six seeds), so seeds are not independent evidence.

## Results (engine v1, seed 53; seed 67 gave the same survivor counts for the seven scenarios, and the same destroyed ticks except H1 on NW insertion (641 versus 644); format: learner survivors / first tick factory gone)

| scenario (role) | control | H1 (cap=own, m20) | H2 (cap=9999) | H3 m0 | H3 m40 |
|---|---|---|---|---|---|
| training raid-open-road | 1 / 487 | 4 / 471 | 4 / 471 | 4 / 447 | 4 / 465 |
| training raid-crossfire | 3 / 533 | 5 / 575 | 5 / 575 | 3 / 640 | 5 / 553 |
| development raid-ringed-nest | 5 / 414 | 5 / 509 | 5 / 509 | 4 / 508 | 5 / 524 |
| transfer raid-northwest-insertion (diagnostic) | 2 / 624 | 4 / 644 | 4 / 644 | 4 / 580 | 4 / 648 |
| transfer raid-southeast-approach (diagnostic) | 2 / 595 | 4 / 548 | 4 / 548 | 2 / 636 | 4 / 549 |
| assessment raid-two-lane-breach (diagnostic) | 4 / 474 | 5 / 541 | 5 / 541 | 2 / 681 | 2 / 694 |
| assessment raid-narrow-center (diagnostic only) | 1 / FAIL (factory 48.4% left) | 3 / 509 | 2 / FAIL (factory 19.2% left) | 2 / 497 | 4 / 540 |

Notes: H2 equals H1 on every scenario where no contact outranges the squad, so training and development cannot distinguish them; only the narrow raid does, and there avoiding the artillery's 220 envelope fails (the detour consumes the time budget). Margin 0 is worse on crossfire (3 survivors) and on three diagnostics; margin 20 and 40 tie on survivors on training and development, so margin 20 stays. `two-lane-breach` degrades at both 0 and 40 (2 survivors, factory gone at 681 and 694), so the rule is not margin-robust everywhere; I report it as a fragility, not as selected on. Destroyed ticks beyond 600 are as logged in the replay and are not reinterpreted against each scenario's own deadline.

### Routing correctness versus combat efficacy (narrow raid, seed 53)

| engine | control | H1 |
|---|---|---|
| orig | 1 survivor, factory 48.4% | 3 survivors, factory 17.6% left, FAIL |
| v1 / v2 | 1 survivor, factory 48.4% (368/760 HP), identical to orig | 3 survivors, factory destroyed tick 509, success |
| v3 (capture radius) | 1 survivor, factory 48.4% | 4 survivors, factory destroyed tick 510, success |

- Control fails identically on orig and v2: the baseline failure is combat geometry and attrition, not routing.
- The probe fails on orig because of the movement bugs: in `O_own_assessment_raid-narrow-center_53` the guard stays at (261 to 274, 255 to 270) from tick 90 until about tick 250 (positions every 20 ticks: (271,270), (262,258), (266,266), (265,258), (266,265), (264,259), (264,264)) while the same unit on v1 moves straight on ((280,280) at tick 110, (324,317) at 150, (413,388) at 230). That is about 140 ticks lost.
- On the other three raids tested on orig the probe also helps survivors (open-road 2 to 4, crossfire 3 to 4, ringed-nest 5 to 5) but is later (crossfire factory gone 625, ringed-nest 606), so the movement fix matters for timing.

## Why the baseline fails (numbers from the control trace, v2, seed 53)

Catalog: guard 260 HP, speed 43, range 95, 38 dmg; line 180, 52, 110, 34; raider 135, 64, 82, 28; skirmisher 155, 48, 155, 26; artillery 145, 38, 220, 42; reload 21 ticks; factory 760 HP.

- The four defenders walk to the region centre and stay: artillery (514,256), guard (540,257), line (512,296), raider (534,294), from tick about 90. The factory is at (808,264), 294 from the artillery, outside its 220 range. In the probe run they hold position until about tick 510 to 540.
- The planner's staging goals are lane points (717,463), (749,463), (722,63), (754,63) (actions 1 to 4 at tick 0). The straight routes to them from (160 to 210, 185 to 315) pass through the cluster: closest approaches to enemy short-range units in control are guard 34 from the enemy line at tick 254, line 97, skirmisher 94 to 107 (guard/line/raider ranges 95/110/82).
- Damage ledger (replay hp drops): the learner took 618 HP of damage: artillery 42-HP shots at ticks 68, 89, 110, 152, 173, 194, 215, 236, 257, 278 (10 hits, 420 HP, 68%; every shot observed hit, spacing exactly 21 ticks), the rest from enemy line (34, 38) and raider (28). Deaths: line tick 131, skirmisher 184, guard 255. Learner damage dealt before dying is about 252 HP against 720 HP of defenders, and no defender dies.
- The lone raider takes the north side at 64 u/s, suffers two artillery hits (135 to 51 HP) and reaches the factory at tick 307 (first factory damage); it deals 28 per 21 ticks = 1.33 HP/tick, 392 HP by tick 600. Destroying 760 HP needs 571 ticks of one raider, or at least two shooters from about tick 400.
- With all four units healthy and in range the learner's volley is 126 HP per 21 ticks (6.0 HP/tick), so 760 HP needs about 127 ticks of full fire. The per-unit arrival times are (path to within weapon range): raider about 265 ticks, skirmisher 277, line 283, guard 389 at best (straight, unobstructed). The budget therefore leaves roughly 160 ticks of detour slack, which is why a lane that costs little extra length is enough and avoiding the artillery's 220 radius (H2) is not.

## Why H1 works (trace of `n_lane120` = H1, v1, seed 53)

- Closest approaches stay outside the enemy short-range envelopes: every learner unit stays at least 117 from the enemy guard, line and raider (ranges 95, 110, 82) over ticks 0 to 500 (guard 117 from the enemy line at tick 297, line infantry 122, raider 117, skirmisher 118), compared with 34 in control. No enemy guard, line or raider fires before about tick 510.
- The artillery gets 8 shots (ticks 73, 94, 115, 136, 157, 178, 199, 220; line x2, raider x3, skirmisher x3, 336 HP in total, all hits) from 104 to 162 distance. Nobody dies. The skirmisher (range 155) hits it five times (ticks 123 to 207, 26 each) plus one more and it is gone by tick 228 (frame of disappearance).
- Factory damage: raider from tick 318, line and skirmisher after about 355 to 375; factory gone at 509. The guard arrives about tick 510 and contributes little. Slack to tick 600 is 91 ticks.
- The raider (9 HP) dies in the final frame 600 to defenders that start chasing after the factory dies; the mission was already successful at 509.

## What I did not do or check

- No product code change; no planner integration. The probe replaces destinations in the executor, so plan stages (`arrived()` uses anchors, not the actual route) are unchanged. A product version must keep existing formation formulas and legacy behavior frozen, i.e. be an opt-in new mode or plan, not an edit of the current executor.
- Defenders in these scenarios are static until the factory dies; a pursuing or re-positioning defender was not tested. The rule is sensitive to margin on `two-lane-breach`.
- Only the narrow-center, two-lane-breach and six other raid scenarios were run, mostly seed 53 and 67; no random-seed sweep (spread RNG barely matters here). No withdraw or defend scenario changes were attempted. I did not run `ach-train`, `cargo test` of the ACH workspace, clippy, or qualification. MiniBAR integration tests (`tests/*.rs`) were not run, only `--lib` on v1.
- v1 versus v2 outcome check: all seven raid scenarios were re-run on v2 with and without H1 and reproduce the v1 outcomes (survivor counts and destroyed ticks identical); control action streams differ on open-road and southeast-approach only (a death tick moves by 4 on open-road).
- The capture-radius fix (v3) is scratch-only and was validated by one unit test and the ACH raid matrix at seed 53 (control and H1; narrow control unchanged, H1 4 survivors; open-road control 2 survivors/569, H1 4/456; crossfire H1 5/565; ringed-nest H1 5/509; transfer and two-lane H1 4/644, 4/585, 5/580). I did not run the full MiniBAR lib suite on v3.
- Each hunk of the root's patch was not tested in isolation (cache only versus skip only). I rely on the root's statement that the two-unit no-alias reproduction fails without the skip.

## Commands run (all from `D:\code\BAR\adaptive-command-hierarchy`)

- Copies: `cp -r target/native-route-fix/{minibar,ws} runs/claude-508-probe/...`; real MiniBAR copied with `tar` (read only) into `runs/claude-508-probe/minibar-orig`; `[workspace]` appended to the scratch copies' `Cargo.toml` only.
- Release builds: `cargo build -p ach-runner --release --target-dir D:/code/BAR/adaptive-command-hierarchy/target/route-review/<ws|ws-orig|ws-v2|ws-v3>` (about 40-55 s each when the machine was quiet).
- MiniBAR scratch tests: `cargo test --lib --release --target-dir .../target/route-review/mb-<variant> probe508 -- --nocapture --test-threads=1`, and debug-profile `cargo test --lib --target-dir .../mb-v2-debug|mb-v3-debug|mb-orig-debug probe508_capture_miss -- --nocapture`; full lib on v1: `cargo test --lib --release` (496 passed). Probe tests live in the scratch `world.rs`/`routing.rs` test modules and as snippets under `runs/claude-508-probe/tests/*.inc`; logs `runs/claude-508-probe/probe*.log`.
- Runs: `runs/claude-508-probe/run.sh NAME SCENARIO SEED` with `WSV=<ws|ws-orig|ws-v2|ws-v3>` and `PROBE_LANE=1 PROBE_CAP=<own|120|9999> PROBE_MARGIN=<0|20|40>`; outputs `runs/claude-508-probe/out/*` and `det/*` (orig versus v1 on all 21 curriculum scenarios at seed 53); analysis scripts `tr.py`, `dmg.py`, `mind.py`, `sm.py` run with `python -I`.
