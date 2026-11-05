# ACH-1100 report: multiple-platoon qualification fixtures (Claude, 2026-10-25)

Static fixture generation only. **No Rust source, shared viewer, Cargo, native episode, campaign file, older example or run evidence was touched, and no outcome was read.** Delivered (all new): `tools/prepare-multiple-platoons.py`, `tools/test_prepare_multiple_platoons.py`, `examples/bar-multiple-platoons/` (1.9 MB: 20 scenarios, maps, catalog and pools copies, `legacy/`, `manifest.json`, `README.md`, and a `.gitattributes` with `*.json -text`), and this report.

## Verification

- Tests were written first (RED: generator absent), then the generator. `python -I tools/test_prepare_multiple_platoons.py` runs **25 tests, all pass** (5 pure-geometry, 20 on the generated real-source bundle). A mutation that makes the adaptive arm identical to the fixed arm fails 2 of them, so the pair and negative checks are not vacuous.
- The bundle in `examples/` was produced by the shipped CLI (it refuses to overwrite) and regenerates byte-identically (tested).
- **Not verified:** deserialization by the Rust `EpisodeConfig` / `TeamScenario` types and `EpisodeConfig::validate`. I matched field names against `team.rs`, `team/config.rs`, `runner.rs` and the BotConfig serde defaults, and the tests pin the exact key sets, but I did not run Rust. Root's first load is the real check.

## Invocation and provenance

```
python -B tools/prepare-multiple-platoons.py --catalog runs/ach-1059/export-qualified/catalog.json --out examples/bar-multiple-platoons
```

The only mixed-faction source-backed catalog available is the qualified 43-unit export under `runs/` (untracked); it and `tools/fixtures/faction-pools-v1.json` (also untracked) are copied into the bundle and their SHA-256 recorded in the manifest, so the bundle is self-contained and runs with relative paths. The generator reuses `prepare-procedural-battles.py` (input validation, budgeted rosters, the flat/choke terrain builder, weapon-energy allowance) and `movement_terrain.py` rather than reimplementing them; their hashes are in the manifest. Generation fails (tested) for a missing catalog, a missing pool unit, an existing output directory, an impassable spawn, body overlap, insufficient radar coverage or staging capacity, or no static route.

## What was built

Both sides are teams (as instructed). Each has one Raid platoon on the opposing lab and one Defend platoon on its own lab (a stationary non-combat asset); side 0 also has an armed reserve. Side 0 differs between arms **only** in `teams[0].allocation` (`fixed` versus `reserve_by_shortfall`); side 1 is always `fixed`. Every mobile spawn is named `mobile-<side>-<i>` and appears in exactly one platoon or the reserve; assets are `home-<side>` and `radar-<side>`. Child budget is zero, `request_reinforcement` false, no sampling, `platoon_policy` coordinated, `destruction_evidence` witnessed; assembly regions override rally; the broad authority circle covers all four map corners; `mission_targets` and `scout_assignments` are absent. Priorities: Defend 6, Raid 4 (the reserve serves Defend first). `operations_interval` is 60 ticks. `desired_combat_value` equals each platoon's initial source value (`metal + energy/60`, a sizing heuristic only).

- **Layout A, flat crossroads** (6,400 x 3,840, all heights 0): labs at (1152, 1920) and (5248, 1920). Side 1 is the 180-degree rotation of side 0, so the two Raid platoons run offset diagonal lanes about 1,500 units apart in z instead of colliding. About 20 v 20, value ratio 0.9 to 1.1.
- **Layout B, choke** (4,864 x 2,688, the generator's choke wall near x = 2,432 with a gap and its open northern strip): labs at (896, 1280) and (3968, 1280), x-mirrored, so both Raid platoons use the same gap lane and the reserve routes through the same contested terrain. 12 v 18, value ratio 1.0 to 1.5.
- **Factions and seeds:** A: Armada v Cortex and Legion v Armada; B: Cortex v Legion and Armada v Legion; two derived seeds each. Rosters come from the generator's pools restricted to armed units at or below a demonstration cap of 700 (`metal + energy/60`) so 12 to 20 unit forces stay meaningful, then a deterministic value-share partition splits them into platoons.
- **Disclosure:** each side has a physical radar tower within 95 percent of its radar radius of the opposing lab (about 1,870 of 2,100 in A, 1,895 in B), so the named Raid target is a current legal contact at tick 0. Sensors are the family defaults `{sight 0, radar 0, error 8}`. The towers are exposed structures near the midfield; their cost is separate from the force budget.
- **Horizon:** `ceil((1.8 x farthest spawn-to-lab distance / slowest speed + 45) / 10) x 300` ticks, as in the procedural family; both objectives on a side share it, and `max_ticks` is it plus 30. Weapon energy is funded for the whole horizon on both sides (finite bank, no income, no construction).
- **Static admission checks (enforced at generation and again in the tests):** pairwise body clearance; inside the map; spawn cell passable for the unit's movement class; an eight-connected no-corner-cutting route from every member to its staging region; lattice staging capacity of every assembly and reserve region; radar coverage margin; value ratio inside the declared range.

### Cases

Fixed and adaptive arms share forces and map. Group columns are Raid/Defend/Reserve counts.

| id | factions (side 0 / side 1) | side 0 R/D/X | side 1 R/D/X | value ratio (side 1 / side 0) | deadlines |
| --- | --- | --- | --- | --- | --- |
| A-m1-s1-fixed | armada/cortex | 7/6/7 | 8/12/0 | 1.10 | 6600 |
| A-m1-s1-adaptive | armada/cortex | 7/6/7 | 8/12/0 | 1.10 | 6600 |
| A-m1-s2-fixed | armada/cortex | 8/6/6 | 9/11/0 | 0.94 | 6600 |
| A-m1-s2-adaptive | armada/cortex | 8/6/6 | 9/11/0 | 0.94 | 6600 |
| A-m2-s1-fixed | legion/armada | 7/7/6 | 9/11/0 | 0.94 | 6300 |
| A-m2-s1-adaptive | legion/armada | 7/7/6 | 9/11/0 | 0.94 | 6300 |
| A-m2-s2-fixed | legion/armada | 7/7/6 | 9/11/0 | 0.93 | 6300 |
| A-m2-s2-adaptive | legion/armada | 7/7/6 | 9/11/0 | 0.93 | 6300 |
| B-m1-s1-fixed | cortex/legion | 3/5/4 | 9/9/0 | 1.29 | 5100 |
| B-m1-s1-adaptive | cortex/legion | 3/5/4 | 9/9/0 | 1.29 | 5100 |
| B-m1-s2-fixed | cortex/legion | 4/4/4 | 9/9/0 | 1.39 | 5400 |
| B-m1-s2-adaptive | cortex/legion | 4/4/4 | 9/9/0 | 1.39 | 5400 |
| B-m2-s1-fixed | armada/legion | 4/4/4 | 7/11/0 | 1.37 | 5100 |
| B-m2-s1-adaptive | armada/legion | 4/4/4 | 7/11/0 | 1.37 | 5100 |
| B-m2-s2-fixed | armada/legion | 4/4/4 | 9/9/0 | 1.30 | 5100 |
| B-m2-s2-adaptive | armada/legion | 4/4/4 | 9/9/0 | 1.30 | 5100 |
| N1-blocked-route | armada/cortex | 7/6/7 | 8/12/0 | 1.10 | 6900 |
| N2-late-eta | armada/cortex | 7/6/7 | 8/12/0 | 1.10 | 1710 (Defend), 6600 |
| N3-empty-reserve | armada/cortex | 7/13/0 | 8/12/0 | 1.10 | 6600 |
| N4-early-raid | armada/cortex | 7/6/7 | 8/12/0 | 1.10 | 3300 (Raid), 6600 |

### Negatives (exact static conditions, no guaranteed wins)

- **N1-blocked-route:** the reserve (relocated to (1536, 3200)) is enclosed by a steep annular ring; the generator asserts no member of it has a static route to the Defend assembly. Expected: the request is recorded unmet with a no-qualified-route blocker and no transfer occurs.
- **N2-late-eta:** reserve staged far away at (3200, 3328) and the side-0 Defend deadline shortened to 1,710 ticks. Static facts: minimum straight-line reserve ETA 625.7 ticks, earliest plausible enemy-raid arrival 1,188.2 ticks, so the ETA exceeds the remaining 521.8 ticks. Expected: unmet for insufficient time.
- **N3-empty-reserve:** the reserve is merged into the Defend platoon (13 units); the reserve is empty. Expected: unmet with an empty-reserve blocker if a shortfall arises.
- **N4-early-raid:** side-0 Raid deadline 3,300 versus Defend 6,600 (3,300 ticks apart). Expected: the episode does not end while Defend is pending and the Raid latch does not reset; a failed early Raid is equally informative.

## Preregistered native budget (manifest `preregistration`)

32 calls, no retry or extra search.

- **Legacy parity (8):** four scenarios x two binaries (`frozen_v7`, `new`). Raid `examples/bar-retention-guards/scenarios/00-raid-westbound-stagger.json`, Defend `.../03-defend-reflected-yard.json`, Withdraw `.../07-withdraw-east-column.json` (all unmodified; SHA-256 recorded) and a new scout-final control `examples/bar-multiple-platoons/legacy/scout-final-raid.json`. The last is a copy of the 00 Raid control that gives its existing `recon-side-0` armflea an evasive reconnaissance job, with copies of that example's catalog and map under `legacy/inputs/`.
- **Team comparisons (16):** the eight fixed/adaptive pairs above, in manifest order.
- **Negatives (4):** N1 to N4.
- **Captures (4):** `A-m1-s1-fixed`, `A-m1-s1-adaptive`, `B-m1-s1-adaptive`, `N4-early-raid`, each a re-run of a case already counted and required to match its compact final state hash.

Each team record also carries the five acceptance criteria copied from ACH-1098 as `expected_conditions`. Root still freezes binary, config, model, map and catalog hashes and the acceptance text before collecting.

## Static limits and what root should check first

1. **Both sides as teams.** Root's `team_episodes.rs` exercises a team on side 0 with a legacy bot on side 1. These fixtures make side 1 a team as well, as the task text asks; confirm the runner and evaluation handle two team sides before the first call.
2. **`bots[side]` on team sides** is an inert placeholder copy of that side's Raid platoon settings (the runner validates only team platoons for team sides); confirm nothing else reads it.
3. **Sensor fields:** I used the family defaults plus physical radars; the semantics of the zeros were not verified in source.
4. **Choke map:** the reused generator keeps an open northern strip (z at or above size.z minus 1,024) in addition to its gap, so it is a two-passage choke. Its terrain is mirror-symmetric in x, not rotation-symmetric, hence the x-mirror for B.
5. **Static routes** are eight-connected binary slope-mask reachability, not native steering or occupancy; staging capacity is a hex-lattice bound with separation `2r + 24`. Reserve ETAs and the N2 threat tick are straight-line lower bounds.
6. **Catalog sources are untracked** (`runs/ach-1059/export-qualified/catalog.json`, `tools/fixtures/faction-pools-v1.json`); the bundle copies them, but regenerating needs them present.
7. Value ratios sit where the budgeted draw put them: A-m1-s1 at the top of its declared range (1.10) and B-m1-s2 at 1.39. They are reported per scenario in the manifest and none was tuned after the fact.
