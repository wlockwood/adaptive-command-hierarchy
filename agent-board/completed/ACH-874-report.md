# ACH-874 report: why the faster formation-232 candidate bunches in one close pass

Status: DONE read-only diagnosis, 2026-10-21. Owner: Claude sub-agent. No source edits, no builds, no new native episodes, no training, no Git writes, no other agent's run directory touched. Artifacts (small, regenerable) are in `runs/ach-874/`.

## Verdict (one paragraph)

The entire 2.8 s of two-main R37.5 exposure in the favorable seed-7 replay is ONE pair - Pawn 4294967296 (slot 0) and Blitz 4294967298 (slot 2) - during ticks 778-861, in the combat positioner's `surround` phase. It is not initial deployment, not formation waiting and not a navigation handoff. The Blitz, travelling at full speed (3.37 u/tick) along a perfectly straight issued chord to a far flank station, overtakes the slowly sliding Pawn (1.1-1.7 u/tick) whose station lies on that chord (chord passes 1.6 units from the Pawn's final station), and the two bodies physically lock at their collision-radius sum (11.0 + 15.5 = 26.5) for 47 ticks. The travel-separation guard did not fail to place: it was never run. `combat_positioning.rs` calls `steer_travel` only when `focus.is_none()`, and from tick 510 to 990 every one of the 33 logged decisions in this replay is `surround` with `travel_waypoints: []` and `blocked_units: []`. The proposed bounded fix is a surround-phase TRANSIT-ONLY crossing guard (details and RED test below). The faster result is mainly the removal of the formation-phase waits, which this fix does not touch.

## Receipts verified before use

- Formation: `runs/ach-870/06-raid-open-road-favorable-two-defenders-nominal-candidate-7` `replay.json` SHA-256 `ec586dddd77fdb84d6217d5354556c1a23596c88439393a8fd7aa9d4dd14ca08`, `decisions.jsonl` `7145a237...ff315`. Recomputed here; both equal the hashes recorded in `runs/ach-873/formation-audit-0-997.json` provenance.
- fa41: `runs/ach-872/06-raid-open-road-favorable-two-defenders-nominal-fa41-7` `replay.json` `5dad4909...347e00`, `decisions.jsonl` `484620d1...ac0293`. Recomputed; equal to `runs/ach-873/fa41-audit-0-997.json`.
- `manifest.json` configuration read: side 0 `travel_prediction nominal`, `travel_formation assigned`, `station_ordering stable`, `raid_plan_mask all`, `combat_execution coordinated`, learned platoon policy. So the nominal straight-line predictor and the stable (not approach) slot allocator are in force; no Line, no Mask, no pacer (`coordinated`, not `synchronized`).
- All numbers below were re-derived from `replay.json` (per-tick referee frames, stride 1), `actions.jsonl` (issued moves) and `decisions.jsonl` (`combat_positioning` events). Scripts: `runs/ach-874/trace.py`, `pair_audit.py`, `counterfactual_steer.py`, `counterfactual_transit_only.py`.

## Measured (replay data)

Unit key (id suffix): 296 = Pawn1 (armpw, slot 0, max speed 87 u/s = 2.9 u/tick), 297 = Pawn2 (slot 1), 298 = Blitz (armflash, slot 2, 101 u/s = 3.37 u/tick, turn rate 89.65 deg/s), 299 = Rocketeer (armrock, slot 3, 50.7 u/s), 301 = the enemy armflash that is the combat focus, 302 = the armlab objective.

1. Only one pair is ever under 80 units apart in the formation run (all 87 frames of d<80 are 296/298, 776-862). The 84 frames with d<=75 (== two centres in one R37.5 disk) are the contiguous run 778-861. No other main pair ever reaches 75: per-pair minima over 0-997 are 296/297 99.0 (tick 992), 297/298 86.3 (947), 297/299 187.9, 298/299 175.0, 296/299 260.6; only 296/298 is 26.5 (tick 847).
2. Minimum separation by phase for the formation run: 0-120: 153.0; 121-450: 97.6; 451-700: 100.6; 701-775: 80.3; 776-862: 26.50 (tick 829 and many others); 863-997: 83.4. So initial deployment and the whole formation phase (0-510) hold the 96-unit spacing. The exposure begins only after the positioner switches to `surround` at tick 510.
3. Pinned contact: d = 26.5 for 47 ticks (801-847, 1.57 s). 26.5 is exactly the catalog collision-radius sum (armpw 11.0 + armflash 15.5). Both bodies `blocks_movement`. So the realized minimum is physics-limited, not a chosen separation.
4. Realized motion (per tick, `closest_pass_trace.json`): from tick 735 the Blitz closes on the Pawn from the rear (southwest) at about 2.3 u/tick relative speed (distance 173 at 738, 96 at 768, 67 at 780, 26.9 at 800). Blitz hull heading is constant at -0.47 to -0.54 rad. Its cross-track error from its own tick-780 issued chord is 0.0 (786, 792), 0.2 (798), 1.2 (804), 2.9 (810), 4.7 (816): it follows the issued command straight; there is no navigation anomaly or handoff glitch. The Pawn creeps east at 1.1-1.7 u/tick (it is tracking a station that slides about 20 units every 15-tick decision), reaches within 8 of its tick-795 station (2356.1, 520.2) at about tick 804, is then pushed by the Blitz to a maximum 37.5 units from that station by tick ~836 and its hull swings from -0.05 to 2.77 rad while pinned. Between 804 and 844 the Blitz's mean step falls to 1.36 u/tick versus 3.37 nominal: about 25 ticks (0.8 s) of Blitz progress lost to the collision. The pair separates at 848-864 (d 26.7 -> 87.8) when the Blitz clears the Pawn.
5. Issued commands (`actions.jsonl`, side 0): the Blitz's command at 750 is move to (2459.0, 447.2), at 765 (2479.1, 440.7), at 780 (2501.7, 439.6), at 795 (2513.9, 439.5). The Pawn's: 750 (2301.5, 527.9), 765 (2321.2, 521.4), 780 (2343.9, 520.3), 795 (2356.1, 520.2). Every decision at 735, 750, 765, 780, 795 issued exactly the logged station as the destination. Decisions 810 and 840 issued nothing (4 proposed / 4 suppressed, identical destinations); 825 issued one `cancel_orders` for Pawn2 (slot 1); 855 issued the post-kill retreat/consolidation stations. The Blitz's tick-780 chord from its tick-780 position to its destination passes 1.6 units from the Pawn's tick-795 station. The chord therefore crosses the Pawn's station track.
6. Positioner reports (`decisions.jsonl`): 33 `combat_positioning` events in phase `surround` (ticks 510-990), 33/33 with `travel_waypoints: []`, 0 with `blocked_units`, minimum pairwise station distance 98.6 (tick 510, Pawn1/Blitz) against `minimum_spacing 96`. So the allocator placed everything at legal, spaced stations; stations were never the problem. In the formation phase (ticks 255-495) the same run DID emit travel waypoints (16 non-empty reports, Pawn1 once, Pawn2 15 times), i.e. the guard works in the phase where it is enabled.
7. fa41 contrast (same fixture, seed 7): `formation` phase until 915, `surround` 915-1335. Its two near passes (tick 936-949, d 78.5 Pawn1/Blitz; 975-988, d 78.3 Blitz/Rocketeer) are parallel co-movement in a staggered column from the stations where the units had waited at roughly 96-100 spacing (e.g. 296/298 d = 100 at 900-918, 92 at 924, 79 at 942, back to 105 at 978). They are NOT chord crossings and never close below the formation spacing by more than ~20. They sit 3.3 units above the 75 threshold, so the "0 s versus 2.8 s" headline is a threshold edge plus a mechanism difference: fa41's units were already spaced because they waited in formation for 14-16 s; the candidate skips that wait.
8. Enemy weapons in this fixture have `area_of_effect` 4 (armpw and armflash catalog entries). The R37.5 disk is the observer's exposure proxy. This fixture therefore carries essentially zero real splash cost from the pass (the Pawn lost 120 -> 86 health during 834-846 to direct fire). The proxy matters for fixtures with real splash weapons; the user's spacing goal is unaffected.

## Cross-fixture context (measured, all existing replays, `pair_audit.json`)

Frames with any side-0 combat pair at d<=75, with phase at the episode start:

| Set | Frames, 10 cases | Formation | Surround | Notes |
| --- | ---: | ---: | ---: | --- |
| formation-232 (ACH-870 nominal) | 1,151 | 787 | 364 | Withdraw (357 x 2 seeds) is model-independent: identical in C1 |
| C1 (ACH-872) | 2,141 | 1,461 | 680 | Includes the same 26.5 contact on favorable seed 19 |
| fa41, four raid cases only | 527 | - | - | formation-232 on those four: 377; C1: 554 |

- Favorable seeds 7 and 19 give identical formation-232 audit statistics (84 frames, min 26.5, 778-861); ringed-nest 31/43, defend 31/43 and withdraw 31/43 are identical too. Only the moderate crossfire pair (7: 8 frames; 19: 201 frames) differs by seed.
- C1 on favorable seed 19 reproduces the same pair (Pawn1/Blitz), the same 26.5 contact (tick 819) and the same phase (surround, 777-839) with the same empty waypoints. So the pass is a geometric trap of this fixture's `surround` transit and is not caused by the new weights or by the candidate's speed. C1 seed 7 passes the same pair too, but only to 61.9 (ticks 918-953, formation phase).
- Formation-232 is not worse than C1 in aggregate (1,151 vs 2,141 frames) and is better than fa41 on the four raid cases overall (377 vs 527); the favorable case is its single bad contrast. The moderate seed-7 extra casualty is NOT explained by this exposure measure (formation-232 has 8 frames there against C1's 115). Exposure frames and casualties are different quantities here; this report does not diagnose that casualty.
- Independent evidence is thin. The mechanism is traced at per-tick level on exactly one geometry (favorable open road: one formation trace plus its identical twin seed, and one C1 trace of the same pair). The moderate-19 surround episodes (tick 958-1071 min 32.5 and 1175-1248 min 24.3) share the same phase and empty-waypoint condition but were not traced here.

## Mechanism from source (read, not guessed)

- `crates/ach-core/src/combat_positioning.rs` lines 569-578: `let mut travel_waypoints = if focus.is_none() && !terminal { steer_travel(...) } else { BTreeMap::new() }`. Once a focus contact exists the report phase is `surround` (or `screen_superior`) and no travel waypoint is ever produced. The same gate is documented as deliberate in `agent-board/completed/ACH-837-transient-spacing-audit.md`, which also warns that simply removing it is unsafe because the temporary-waypoint validity check lacks the firing-limit and minimum-firing-distance checks used for terminal stations.
- `formation_slots.rs` `allocate_slots_ordered`: `legal()` checks a moving unit's endpoint against fixed units' preferred points and against exclusion disks (with a segment test only for the exclusion disks), and `separated()` checks station-to-station spacing. There is no swept-path check against other friendly moving units' stations or tracks, so two spaced stations can be joined by chords that cross.
- `travel_separation.rs` is that missing swept-path check (1.25 s nominal straight-line look-ahead, +/-15..75 degree candidates, forward-progress retained, id-ordered reservations, `fixed` units reserve their position). It is correct in the formation phase and inert in `surround`.
- Station geometry (inferred from logged stations, not an engine fact): both stations lie on the same flank arc of the focus (Pawn1 at 148.4 from the focus, about 35 degrees off the focus-to-rally axis, i.e. the 0.82 x range inner slot; Blitz displaced outward to 158.9 because the 65-degree slot would be only ~76 from Pawn1, under the 96 spacing). The unit assigned the outer slot starts behind the unit assigned the inner slot and is faster, so its chord to the outer slot runs through the inner unit's station track. That is a general overtake pattern, not specific to these two ids.

## Inferred counterfactual (Python port, NOT the engine)

`runs/ach-874/counterfactual_steer.py` is a faithful nominal-mode port of `steer_travel` (speeds from the catalog `max_speed`, which is what `ach-minibar/src/observation.rs` supplies as `OwnUnit.speed`; spacing 96; logged stations as goals; replay positions at each logged decision tick). It asks only whether the guard could place a waypoint had it been run in `surround`.

- Ticks 525-720: baseline minimum approach ratio is 1.0 for every unit; the guard is inert for 14 consecutive surround decisions (so it does not touch the long, uneventful advance).
- Ticks 735, 750, 765: with the Pawn treated as a fixed reservation (it is inside its firing envelope), the Blitz baseline ratio is 0.715, 0.34, 0.173 and a single candidate restores 1.0 at bearings of 15, 45 and 60 degrees off the station bearing. The first predicted conflict is tick 735, 43 ticks (1.4 s) before the first d<=75 frame and 66 ticks before the contact pin. At 780 and 795 only partial relief remains (0.61-0.67 and 0.34-0.38).
- Constraining waypoints to stay out of the focus's 0.75 x range minimum-firing ring (the ACH-837 caveat) changes only ticks 765 (75-degree southward detour, ratio still 1.0), 780 and 795 (75-degree northward detours, partial). The ring constraint is satisfiable at the three decisive ticks.
- The "could not place" question is therefore answered "it could place, three replans early, under the nominal model"; this ignores turning cost (Blitz needs 0.5-0.8 s to turn 45-75 degrees in place), collisions and terrain, and the Pawn's real station slide. Native qualification is required.

## Proposed ONE bounded fix: surround-phase transit-only crossing guard

In `CombatPositioner::process`, keep `focus.is_none()` behaviour exactly as today, and additionally run `steer_travel` when `focus.is_some() && !terminal && !superior` on a TRANSIT-ONLY request set:

1. Fixed reservations (never steered, static in the predictor): any unit already inside its firing envelope of the focus (`distance(unit, focus) <= firing_limit reach`, the same 0.98 x range used for stations), any unit within 8 of its station, held units, and non-engaged units keep their existing classification. Only a unit still closing from outside its envelope (and farther than the 96 spacing from its station) may receive an override.
2. Add one exclusion disk (focus position, `minimum_firing_distance` = 0.75 x range) to the steered request and to the post-selection `retain` validity, so a detour never enters or cuts through the standoff ring (closes the ACH-837 gap), plus the existing authority, map, movement-limit and forward-limit checks.
3. Stations, flank table, `allocation`, ownership and epochs are untouched. Only the issued destination of an in-transit unit may differ from its station, and only while a predicted 1.25 s closest approach is under the clearance (max(96, radius sum + 8)). `screen_superior` stays exactly as today.

Why this preserves what must be preserved:

- Finite progress: candidates are limited to +/-75 degrees of the station bearing (cos >= 0.26), an override requires a strictly better score, there is no side memory (ACH-839's rejected design), and the override reverts to the station whenever the conflict clears, the unit enters its envelope or stops within 8. The existing travel-separation unit test `repeated_head_on_replanning_keeps_progress_and_passes` is the model; the proposed closed-loop test adds a bound on Blitz arrival delay.
- Authority: the same region, map, leash and forward-limit validity as the formation phase, plus the new standoff ring; no station is ever relocated by the guard.
- Superior wall: not entered when `superior`; its exclusion disks and screen stations are unchanged. A test control asserts byte-identical commands.
- Pacing: held (paced) units stay fixed reservations and the approach pacer runs before the positioner, so its holds are unchanged. No wait is added; nothing in the formation phase changes.
- Goal and timing gains: the 14-16 s front-unit pauses removed by the candidate are formation-phase waits and are not touched. The guard is inert in the port for all 14 uneventful surround decisions and active only in the 735-795 conflict window. In this fixture the measured collision already costs the Blitz about 25 ticks; a 45-60 degree detour for two replans should cost the same order or less (inferred, not measured).
- Default source and frozen training stay immutable; the change would be an opt-in experiment (new config flag and identity) exactly like `travel_prediction`/`station_ordering`.

## RED test idea (public core, `crates/ach-core/tests/surround_transit_separation.rs`, not written here)

Use the `coordinated_engagement.rs` style (`HierarchyBot::new(BotConfig{ mission: Raid, target, region center (1536,768) radius 2100, rally (360,768), ...})`, `bot.step(&ActorSnapshot, &AdapterFeedback::default())`, read `step.commands` CombatIntent destinations and the `combat_positioning` event detail).

Fixture (state at tick 735 and 750 of the replay, own units with `speed` = catalog max speed, `range` 180/180/475, profile `combat.radius` 11.0 / 15.5 / 12.0, `splash_radius` 0 so spacing = 96):

- 735: Pawn1 (2258.9, 512.7) hp 188, Pawn2 (2298.3, 756.7), Blitz (2135.4, 648.1), Rocketeer (1706.1, 635.3); enemy armflash contact 301 (2408.2, 605.7), hp fraction 0.89 line_of_sight; objective armlab 302 at (2368, 768). 750: Pawn1 (2272.6, 524.1), Pawn2 (2320.9, 743.6), Blitz (2177.7, 620.4), Rocketeer (1726.7, 620.4), focus (2428.7, 602.6). Step the bot at 735 (to seed the focus and flanks), 750, 765 (cadence 15), advancing units kinematically toward their issued destinations.

RED assertions (fail today because the issued Blitz destination is its station and `travel_waypoints` is empty):

1. At tick 750 the Blitz's issued destination differs from its logged station, is within 75 degrees of the station bearing, and is strictly closer to the station than the Blitz is.
2. The nominal 1.25 s closest approach between the Blitz (unit position to issued destination at 101 u/s) and the Pawn (static, inside envelope) is >= 0.95 x 96 at ticks 735/750/765 (today ~0.34 x 96 at 750).
3. Closed loop (kinematic, no collisions, stepping the bot every 15 ticks to tick 900): minimum Pawn1-Blitz centre distance >= 75 (today the straight chord drives it far below 75).

GREEN guards that must stay green (these encode "do not undo the gains"):

4. The stations in the report are identical with and without the guard, each pair >= 96 apart.
5. Blitz at x = 1700 (no predicted conflict): issued destination == station exactly (guard inert).
6. A superior-force variant (enemy power ratio > 2): all destinations equal stations and `travel_waypoints` is empty (superior wall unchanged).
7. A unit inside its firing envelope never receives an override, and no override waypoint is closer to the focus than 0.75 x range.
8. Closed-loop arrival: the Blitz reaches within 8 of its station within the straight-line ETA plus a bound the author fixes after observing it (suggest +60 ticks), and the final destinations are the unmodified stations.
9. Formation-phase and no-focus behaviour byte-identical to the current output.

## Approximations and what root must qualify

- Nothing here uses the engine for the counterfactual. The detour benefit assumes the nominal 1.25 s straight-line predictor matches realized motion; ACH-837/840 already showed it can mismatch (turn-in-place, braking). The measured part (cause, tick window, pair, gate) does not depend on that.
- The 26.5 contact is collision-limited: with the bodies blocking each other the 84-frame exposure is about 2.5x the ~33 ticks a free pass at the 2.3 u/tick closing speed would take through a 75-wide window (inferred arithmetic). A detour only helps if the Blitz really clears the Pawn; the engine collision response and pathing around a Pawn still being pushed are unmodelled.
- Root should qualify, at minimum: the 10 ordinary cases (defend, ringed nest, withdraw, favorable, moderate) against formation-232 baseline outcomes with zero rejected actions; the favorable seed-7 pair distance and 2.8 s exposure; the moderate seed-7 extra-loss case (unexplained here); action counts (detour waypoints add a few issued moves per conflict); and the effect on win time (997). The fixture count is the main weakness: effectively one traced geometry (two identical seeds) plus the C1 twin; five to six independent ordinary scenarios exist in total.
- Not repeated: full-width Line and blanket no-Screen (already failed safety); no change to Screen, the plan mask or any default.

## Artifacts (`runs/ach-874/`)

- `closest_pass_trace.json` per-tick Pawn1/Blitz positions, steps, headings, active destinations 730-870 and summary measures.
- `pair_audit.json` / `pair_audit.py` all d<=75 episodes with phase for formation-232, C1 and fa41 replays.
- `counterfactual_steer.json|py`, `counterfactual_transit_only.json|py`, `counterfactual_transit_only_minfd.json` nominal-mode port results and scripts (inference only).
- Source references: `crates/ach-core/src/combat_positioning.rs` 569-578 (gate), 323-343 and 363-414 (exclusion zones and flank stations), `formation_slots.rs` 99-133 (`legal`), `travel_separation.rs` 23-119 (`steer_travel`), `runtime.rs` 1125-1158 (engagement/held units passed to the positioner). Prior facts: `agent-board/completed/ACH-837-transient-spacing-audit.md`, `agent-board/completed/ACH-870-formation-selection-current.md`, `ACH-872-production-contrast.md`, `ACH-873-formation-playback.md`, `ACH-848-campaign-results.md`, `ACH-858-matched-reward-results.md`, `design-docs/ACH-Motion-Learning-Results.md`.
