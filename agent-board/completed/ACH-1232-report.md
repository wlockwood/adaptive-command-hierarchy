# ACH-1232 report: a Raid unit holding a factory release lane

Offline analysis of the frozen V3 resource-stress event run. No source edits, Cargo, native or preview calls, optimizer, budget or rerun. The extractor only reads `result.json` and `replay.json`.

## Answer in one paragraph

The Raid Armwar is not engaged, not firing and not constrained by its mission. It is parked by the **terrain navigator's own spacing hold** (`spacing_wait`), which fires when every candidate step fails the retained-body chord rule. The product Armrock (touching, gap -1.9e-5) forbids stepping toward it, a platoon-1 Armpw 53 units away forbids stepping toward it, and the directions that satisfy both form a **7.8 degree wedge (27.0-34.8 degrees)**. The escape ring has 16 directions (22.5 degree spacing), so none falls in the wedge. The Raid never launched: 2,082 ticks (69 s) of no movement, no shots, and the mission ended `Failed / evidence_unavailable`. The factory product waited 1,500 ticks. The hold ended at 8955 only because the route mask flipped (ETA no longer fits the remaining time), which bypasses the spacing step. That release is accidental, not a lane-aware release.

## Inputs (all within one run; no cross-run raw-ID joins)

| File | sha256 (first 16) |
| --- | --- |
| `runs/ach-refill-20261103/comparison-v3/resource-stress-event/result/result.json` | b3df438cb1e5ce44 |
| same dir, `replay.json` | 8072eb7f61a67cbc |
| `runs/ach-1232/lane_blocker_witness.py` | 08690d404be75503 |
| `runs/ach-1232/test_lane_blocker_witness.py` | 1fe43e9fd6191686 |

Source cited is the live crate, which is byte-identical (`cmp`) to `runs/ach-refill-20261103/frozen-source-v3` for `terrain_navigation.rs` and `runtime.rs`; `combat_positioning.rs` and `factory_release_ingress.rs` are cited from frozen V3.

## Joined witness (side 1, job 1000011, project 28, frame 4294967325)

| Tick | Fact (source) |
| --- | --- |
| 4890 | Armwar 4294967317 placed at (2375.0, 1120.0), inactive, being built (replay frames) |
| 6576 | Armwar becomes active; enters reserve under owner 1024 and is moved by 4 reserve `combat_intent`s (replay issued) |
| 6600 | Platoon 3 (Raid, mission 3 rev 1) takes it: owner 1033, epoch 2. `cancel_orders` + `set_fire_target null` issued, reset acknowledged at 6601 |
| 6615 | `combat_intent` to (2368.11, 1136.41), which is the unit's own pose; terrain entry status `spacing_wait`, waypoint = own pose |
| 6870 | Product placed (release trace `placed_tick`). Armwar at 4e-5 from the product body (replay) |
| 6876 | Armwar at (2365.8835, 1140.1671) and **never moves again until 8958**. Gap to product -1.9073486e-05 |
| 6885 | Last hold re-issue: `combat_intent` to (2365.8835, 1140.1671), the same pose |
| 7471 | Product reaches full progress (1.0); first release-trace row, blocker = this Armwar |
| 7501-8941 | 49 periodic rows: same blocker, same gap, ingress witness `not_ingress_unit`, `issued_final = []` |
| 8940 | Terrain entry changes to `no_admissible_candidate`, `action_mask [false,false]`; remaining ticks to deadline 60 |
| 8955 | Fresh `combat_intent` to (2516.5, 1315.3), terrain `waypoint: null`, goal changed from (2556.7, 1270.3) |
| 8958 | First realized displacement; 8964 gap 0.635; 8971 `EngineFactoryReleased`, completed, activated |

Controller at every row: owner 1033 / epoch 2 / platoon 3 / mission 3 rev 1, kind raid, status active. No second movement owner appears anywhere in the window.

## Separating the causes

| Candidate cause | Finding |
| --- | --- |
| Active engagement | **No.** `shots_fired [0]` the whole run; `engagement_focus false`; `enemy_to_own_power 0.0`. The only contact is remembered, age 60-61 s (unit 4294967318, position_error 4212). Whether it is "stale" in the source's sense is not asserted; it is not a current contact. |
| Mission/assignment constraint | **No.** `parent_authority`: `reposition true`, `change_formation true`, `stay_within` radius 5792.6 around (2048, 2048) (whole map), deadline 9000. No explicit assignment. |
| Lane eligibility | The ingress path skips it by design: `lane_units` requires `MissionKind::Hold \| Defend` (`combat_positioning.rs` 1105-1123) and `eligible_checked` returns `MissionNotDefend` (`factory_release_ingress.rs` 129). The witness records `lane_unit false`, `source_lane_factory 4294967305` (the unit **is** inside that factory's lane), `final_leash` unknown. |
| Routing | Route exists: candidate 8 waypoints, length 392.4, `choice 0`, `status spacing_wait`. The route is not the blocker. |
| Numerical/geometric | **Yes, the direct cause.** See below. |

### Why the hold persists (`terrain_navigation.rs`, `spread_route_stations`)

1. `team_bodies` (773-784) contains every owned non-structure, non-factory, positive-health unit not commanded in this context. That includes the unreleased product (inactive combat body), platoon-1/2 units and the commander.
2. Each candidate must satisfy, per body, `segment_distance(pos, point, body) + 0.001 >= min(96, initial_clearance)` (920-942): the chord may not approach any body that is already inside the 96 spacing.
3. Ordinary candidates (raw waypoint, +-16..64 offsets, back-offs, 846-858) head along the route and approach platoon-1 Armpw 4294967312, so all fail.
4. `blocked_by_immovable` (867-878) is true (inactive product and the builder are in reach), so the 48-point ring is offered (879-893). Every ring point fails the same chord rule.
5. With no survivor the unit is appended a hold at its own pose, reported `spacing_wait` (975-983). `runtime.rs` 2273-2286 then adds it to `progress_held` for `recover_progress_v1` (only when that option is on; unknown here).

Recomputed on the recorded 7500 poses (`lane_blocker_witness.py`):

- near bodies within 96: 4; ring survivors: **0**.
- no-approach directions: **27.0 to 34.8 degrees** (product requires >= 27.0, Armpw 4294967312 requires <= 34.8); ring directions are at multiples of 22.5, so it misses.
- The body rule alone proves the ring is rejected. **Terrain legality and the movement guard are not modelled** here; the `spacing_wait` entries carry no `movement_guard` and the 8940/8955 entries show a default unfixed guard, so no guard rejection is evidenced.

### Why it finally moved

At 8940 the route `enabled` term requires `eta <= remaining` (`terrain_choice.rs` ~333-337). With 60 ticks left it fails, the mask goes false, and the entry becomes `no_admissible_candidate` (`terrain_navigation.rs` 575-594). By 8955 a shorter goal (2516.5, 1315.3) has a free direct segment, so `direct` is true, no replacement is inserted (585-591), and the original `combat_intent` is emitted untouched, **skipping the spacing step entirely**. Unknown: why the positioning goal changed between 8940 and 8955 (not recorded). The bypass also shows that a deadline-short unit can be commanded toward held neighbours, which is the opposite risk and is out of scope here.

## Cost recorded

- Armwar stationary 6876-8958 (2,082 ticks); Raid mission 3 never advanced and closed `Failed / evidence_unavailable` at 9000.
- Product full progress 7471, released 8971 (1,500 ticks). The economic value of that wait is **not** measured; the run diverges with any change.
- The factory placed the product at 6870 with an active unit already within 4e-5 of the body. Nothing coordinated production start with the occupied lane (`placed_tick 6870`, Armwar parked since ~6606). Whether that is a separate defect is not established.

## Proposal (smallest owner-preserving correction)

**P1 (recommended slice): complete the existing escape ring over the admissible wedge.** In `spread_route_stations`, when `blocked_by_immovable` and the ring yields no survivor, add up to three candidates (steps 16/32/48) on the bisector of the interval of directions `v` with `v . (pos - body) >= 0` for every body inside the spacing (prototype `wedge_candidates`, pure, deterministic, O(bodies)). Properties:

- Adds candidates only. Every candidate still passes `legal_point`, `guards`, `reserved`, the chord rule, passability. Same `CommandProposal`: only its `destination` is replaced, so owner/epoch/mission/id are untouched and no second mover appears.
- Empty wedge (surrounded) leaves the hold; nothing is forced.
- Skip when `engagement_focus` is set or the unit is in `engagement_units`/held/`guard.fixed`, so firing positions chosen by combat positioning are never overridden. The navigator already receives `set_engagement_focus` (`runtime.rs` ~2260).
- It also repairs any non-lane `spacing_wait` stall of the same shape; that breadth is a risk, see below.

**P2 (optional, only if P1 is not enough): lane preference.** Give the navigator read access to `FactoryReleaseLanes` and prefer wedge or ring candidates for which `lanes.allows_station(point, radius)` holds, using `source_lane` (`factory_release_ingress.rs` 204) as the trigger. This stays inside the unit's current owner. I do not recommend extending `lane_units`/ingress to Raid: that machinery assumes a defended asset and a 256-unit final leash, which a Raid has not got.

**P3 (not recommended now): parent coordination.** Emit a structured `lane_conflict` Operations event when `spacing_wait` persists beyond N ticks while `source_lane` is `Some`. Useful as a metric; acting on it needs a new parent decision type, which this evidence does not justify.

### Cases where moving must not happen

| Case | Required behaviour |
| --- | --- |
| Unit engaged or has `engagement_focus` | No wedge candidates; combat positioning keeps firing placement |
| Fixed, held or approach-paced unit | Untouched (`guard.fixed`, `held`) |
| Candidate outside `order.region` / `StayWithin` / `NoPursuit` | Rejected by `legal_point`; hold stays |
| Surrounded, empty wedge | Hold stays, still `spacing_wait` |
| Wedge exists but terrain/guard rejects every step | Hold stays |
| Explicit narrower assignment | Not touched |

### Test plan

Pure Core tests (names are proposals; no Cargo was run):

1. witness geometry: pose (2365.8835, 1140.1671) with the six recorded bodies selects a wedge candidate, status `spaced_waypoint`; the current code yields `spacing_wait`.
2. product-only half-plane: existing ring still escapes (regression of the Defend numerical repair).
3. surrounded by three bodies: hold retained.
4. engaged unit (focus set): no wedge candidate.
5. wedge point outside `StayWithin`: hold retained.
6. owner preservation: proposal id/owner/epoch/mission unchanged, only `destination` differs.
7. determinism: two runs give the same candidate; ties broken by existing ordering.
8. deadline-short unit with a free direct segment: characterize the current bypass.

### Minimal qualification (not run, needs a coordinated window)

One paired replay of the frozen stress scenario with P1 enabled behind an opt-in flag: expected observable is the Armwar displacing before 7471 plus release near full progress. Pre-declare failure accounting: any new native rejection, any Raid-unit move that deepens a contact, any change to engagement or fire outcome. Diverging runs cannot be joined by raw ID; compare same-run facts only. Registration and budget belong to root.

## Verification performed

- `python -B -m unittest test_lane_blocker_witness` in `runs/ach-1232`: 10 tests, OK.
- Extractor on the frozen run reproduced: ring survivors 0, wedge 27.0-34.8, prototype candidates 3/3 pass the body rule.
- Mutation checks on the Python model: ring directions 16 to 64 (2 tests fail), tolerance 0.001 to 50 (4 fail), wedge slack 0 to -1 (survives). The last survivor is equivalent for the bisector candidate; it only widens the wedge by about 1-2 degrees at each edge and would not change a centered pick.

## Not executed / limits

- No Cargo, no Rust tests, no World or native stepping, no source edit. The Rust claims above are from reading source and recorded data, not from running the navigator.
- Unknown: raw route waypoint at the hold ticks; whether the product body had `speed > 0` in the navigator's snapshot (needed for it to be a team body; the recorded gap and the unit's behaviour are consistent with that, not proof); terrain-service passability of ring points; why the positioning goal changed at 8955; whether `recover_progress_v1` was on.
- Single run, single unit. The wedge arithmetic generalizes only as a mechanism, not as a frequency.

## Next action

Root decides whether to take P1 under a separate source window. No blocking dependency for this analysis.
