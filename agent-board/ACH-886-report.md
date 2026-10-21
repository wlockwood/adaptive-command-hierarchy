# ACH-886 report: why v1 `surround_transit: separated` added a casualty on C1 ringed-nest seed 43

Status: DIAGNOSIS ONLY (scope changed mid-task; root owns main at 619163c). No source, test, Git, build, native run, or runs/ach-882 mutation. All evidence is parsed in place from existing outputs. Helper scripts and an illustrative pseudocode note are under `runs/ach-886/` (about 113 KB: `load.py`, `pred.py`, `illustrative-guards.txt`, and the v1 source extracted from the frozen archive in `runs/ach-886/v1src/`).

## Verdict (short)

1. The extra casualty is a Blitz (4294967297) that died at tick 1350. The Blitz was never given a transit detour. Pawn 300 died earlier (1188 vs 1376) and Pawn 296 died earlier (1259 vs 1299).
2. Root's hypothesis, as worded, is FALSIFIED here. In all 16 transit-steered unit-ticks (11 platoon decisions) no steered unit had a different enemy inside its own firing range. The one exception is the Rocketeer at tick 945, whose in-range contact was the unarmed factory focus itself (473 vs range 475). No useful firing unit was steered.
3. The predictor's "every non-eligible ally is stationary" assumption is implicated, but not as a source of spurious detours. The partner in 9 of 16 unit-ticks is the Rocketeer, modelled stationary while it was really sliding 53-60 units per 37 ticks toward the steered Pawn's chord. The real conflict was worse than modelled.
4. The measured amplifier is not transit code. It is the defenders' recall decision at tick 1020. In Off the defenders lost sight of the Blitz at about tick 1017 and recalled home (`focus: null`, phase `formation`). In v1 the Blitz was still inside the enemy Flash's sight at tick 1020 (margin -14), so the defenders kept `focus` on it and advanced. The fight then happened piecemeal, away from the defenders' home and ahead of our Pawns.
5. The Blitz's stall came from a north/south waypoint flip in the ordinary no-focus (`formation`) steering. That code path is identical in Off and v1 (line 611 `focus.is_none() || transit_mode`). The flip has v1 upstream only through a small position perturbation (the Centurion 18 units off at tick 990) that v1 started at tick 930.
6. No bounded repair is source- and evidence-proven. Recommended next step is a pre-registered probe set P1-P3, with predictions that can fail (section 7).

## 1. Receipts verified

| Item | Value |
| --- | --- |
| v1 source archive | `runs/ach-882/ach-source.zip` sha256 `ee98440f...e1e944` (matches `source-receipt.json`); HEAD `1bc9f12` |
| v1 `combat_positioning.rs` | `00a1b7e8a1de1c8eea9cf706228f1dc66d01f9b6e5b7082ff4eccb1a5264faf0` (extracted from the archive; the on-disk file is now `a91c95fa...8564`, so analysis uses the archive copy) |
| v1 `travel_separation.rs` / `ground_forecast.rs` | `37560b60...d476` / `c06b5061...2b9` (archive); the on-disk travel_separation.rs has since grown `may_steer`, `station_progress` and `firing_yields` |
| v1 runner (full replay) | `runs/ach-882/frozen/ach-runner.exe` sha256 `ac3d4cf67439f7b62f161dd75eca3ed0b65274d260315df9a001b60287355100` (invocation JSON, execution receipt; frozen hashes before == after) |
| Off baseline runner | `runs/ach-872/frozen/ach-runner.exe` `a6b9e037...9556`, C1 policy `c1f4d116...f859`; `off-vs-old-parity.json`: all 20 Off controls have equal summary and final_state_hash; the C1-43 Off metrics hash is 17595162357405404184 |
| Off vs v1 scenarios | `01-raid-ringed-nest-nominal-off.json` `b32d9adeaf...` vs `...-separated.json` `05c2d2cb...`: differ only in `"surround_transit"` |
| Off full run | `runs/ach-872/01-raid-ringed-nest-nominal-C1-43`, 1513 ticks, 3 losses, 320 actions; `replay.json` sha256 `38cbe26d...74049`, `actions.jsonl` `93d477e2...`, `decisions.jsonl` `4451e208...` |
| v1 full run | `runs/ach-882/full/01-raid-ringed-nest-nominal-separated-C1-43`, 1681 ticks, 4 losses, 348 actions, 0 rejected; `replay.json` `e24e67bb...b011`, `actions.jsonl` `6fe729ad...`, `decisions.jsonl` `571604ee...` |

`summary.json` of the Off run equals the Off metrics summary in `runs/ach-882/metrics` field for field. The first state/position divergence between the two replays is tick 931, directly after the first v1 waypoints at tick 930, which agrees with root's native hash note.

## 2. What the units are

Side 0 slots: 0 Pawn296, 1 Blitz297, 2 Rocketeer298 (range 475, 50.7 u/s), 3 Centurion299 (325, 45), 4 Pawn300, 5 Fido301 (armart, 710, 54), 7 flea (died 155 in both). Side 1: armart302, armwar303, armflash304, armpw305, armlab306 (unarmed factory, range 0). Catalog sight: Flash 350, Pawn 429, Warrior 380, armart 364. The catalog says radii 11/15.5/12/15/17.5.

## 3. The eleven transit decisions (16 steered unit-ticks), reconstructed

I re-implemented v1 `steer_travel` scoring in Python (`pred.py`: straight nominal chord at catalog speed, 1.25 s horizon, clearance `max(spacing, ra+rb+8)`, partners in the v1 `fixed` class stationary) and fed it the replay positions and the logged stations. It reproduces the logged detours' partner and direction at every tick.

| Tick | Focus | Unit steered (station dist) | Partner and modelled min/clearance | Enemies inside this unit's range |
| --- | --- | --- | --- | --- |
| 930, 945 | armlab (unarmed, range 0) | Rocketeer (271 / 259) and Centurion (484 / 463) | stationary Fido301, 0.52-0.56 and 0.86-0.89 (true distance 60 vs spacing 96) | none (Rocketeer 473 vs 475 to the factory itself at 945) |
| 960 | armflash | Centurion (380) | Fido301, 0.88 | none |
| 1035, 1050 | armflash | Pawn300 (366, 353) | Rocketeer, 0.84 and 0.48 | none |
| 1065, 1080 | armflash | Pawn296, Pawn300 | Rocketeer, 0.67/0.26 and 0.50/0.37 | none |
| 1095, 1110 | armflash | Pawn296, Pawn300 | Rocketeer, 0.55/0.72 and 0.93 | none |
| 1170 | armflash | Pawn296 (157) | dying Pawn300 (fixed), 0.25 | none (nearest 221-243 vs range 180, closing) |
| 1200 | armpw | Centurion (163) | Blitz (fixed), 0.89 | none (327 vs 325) |

The Rocketeer is "fixed" in these ticks because it is inside 0.98 x its 475 range of the flash focus (438), so the v1 code (lines 546-557, 569-575) marks it as a fixed reservation. After the chosen waypoint the modelled minimum is 0.90, 0.63, 0.57, 0.72 for Pawn300 (ticks 1050, 1065, 1080, 1095): the detour improves the score but never clears the spacing, and it is replanned every 15 ticks.

Counterfactual with the true partner motion (steered unit follows its station chord; partners follow their actual Sep trajectories): Pawn300's chord comes within 38, 9, 4.3, 34 and 80 units of the Rocketeer at ticks 1035/1050/1065/1080/1095, and Pawn296's within 18, 31 and 64 (clearance 96-111). So the detours were not spurious: a real crossing existed, and the stationary model understated it. The Rocketeer moved 53-60 units toward the corridor in each 37-tick window.

## 4. Measured causal chain

All numbers are replay-native.

A. Tick 930-960 (v1 only). Rocketeer and Centurion get small lateral waypoints around the stationary Fido. First divergence is 931. The Rocketeer fires at 945 instead of 960. That shell hits the factory at tick 1020 instead of 1034 (flight 75 vs 74 ticks).

B. Ticks 975-1020 (identical code in Off and v1: phase `formation`, `focus: null`, the whole platoon is retreating west to station 1711,828). Because the Centurion is 18 units elsewhere at tick 990 ((1890,956) Off vs (1884,974) v1) and has a different goal, the Blitz's regroup waypoint changes side:

| Tick | Off Blitz waypoint | v1 Blitz waypoint |
| --- | --- | --- |
| 975 | (1785,1237) S | (1785,1237) S |
| 990 | (1754,1158) S | (1872,668) N |
| 1005 | (1752,1163) S | (1811,1253) S |
| 1020 | (1991,652) N | (1886,685) N |

The v1 Blitz therefore reverses its commanded bearing by about 180 degrees twice in 30 ticks. Native hull turn is in place (limit 90 degrees, 89.65 deg/s), and speed drops to 0 at ticks 1000-1005 in v1; in Off the Blitz is still creeping SE at 36-77 u/s while it turns.

C. Defender vision. The only contact side 1 ever has in this window is our Blitz (replay `contacts`, both runs). Distance minus Flash sight (350): Off crosses 0 at tick 1017 (+8 at 1020, +19 at 1025). v1 stays inside (-21 at 1005, -14 at 1020, -12 at 1025). Side 1's 1020 decision: Off `focus: null`, phase `formation`, defenders ordered home (armwar to (2624,768), armpw to (2598,904)); v1 `focus: 4294967297`, phase `surround`, so the defenders keep their advance (armpw to (2239,915) at 1020, all three advance at 1035). The margin is 10-30 units.

D. Piecemeal fight. First damage to an own unit is tick 1153 in Off and 1105 in v1. In v1 the enemy Flash is hit at 1080 (Centurion at 317 range) and dies at 1172; the max pairwise spread of the five mobile units at first damage is 425 in v1 and 327 in Off. The Pawns arrive from the north-west while the defenders are 150-220 units forward: Pawn300 first fires at (2228,755), 205 from the Warrior (range 325), and dies at 1188 with the Warrior at 47 and the armpw at 63. Pawn296 first fires at 1195 (Off 1165), after a north bump (z 614 vs 695 at tick 1110) and a 1170 waypoint that stalls its x for about 15 ticks.

E. Blitz death at 1350 with the Warrior 185 away (range 325), the Centurion 148 away, the Rocketeer 393 away. Enemy Warrior is fought and killed in v1 (1437) but not in Off, where the factory dies at 1508; v1 kills the factory at 1678.

Participation, measured not blanket: first shots Off to v1: Rocketeer 960->945, Centurion 1149->1080, Pawn296 1165->1195, Pawn300 1148->1144, Blitz 1147->1099.

## 5. Native cause versus inference

Measured (replay/decisions): sections 3-4 tables; the Blitz waypoints and speed/heading trace; the sight margins; the defenders' 1020 decision; enemy positions; shots; deaths; the partner identity and normalized scores from the reconstruction.

Inference (not proven):
- The Centurion's 18-unit offset at tick 990 is the cause of the Blitz's side flip. The flip is in unchanged code and I did not re-run it with the Centurion pinned; other perturbed units (Rocketeer, Pawns) also differ at 990.
- The 20-unit sight margin is "the" reason for the defenders' divergence. Side 1 may also respond to the factory hit at 1020; the lab damage coincides with the 1020 decision (Off: hit at 1034, after recall) and I cannot separate the two with this evidence.
- The late/piecemeal Pawn arrival is caused by the 1035-1110 detours rather than by the changed enemy positions. Path lengths in 1035-1110 are about equal (Pawn300 164 vs 179; Pawn296 182 vs 179); the arrival differences are mostly different geometry (the enemy came forward).
- Sensitive dependence: with a single full pair of replays this is one trajectory, not a distribution.

## 6. Hypothesis tests

1. "A unit outside the global focus range is already engaging a different contact, so focus-only eligibility steers a useful firing unit." Falsified for this case. 15 of 16 steered unit-ticks had no enemy in range; the 16th (Rocketeer, tick 945) was at range of the focus factory. A guard of "any current target in range" would not have changed any of the 16 steering events. It could only matter for Rocketeer-class standoff units, and none was steered while firing.
2. "Treating every non-eligible ally as stationary is implicated." Partly. It is the model used for the partner in 9/16 unit-ticks, and a moving Rocketeer would have made the conflict larger, not smaller. The consequence is not a spurious detour but a detour computed with a frozen obstacle: the chosen north bearing never clears (0.57-0.90), and is replanned each 15 ticks. Fixed-reservation semantics also conflate "stationary and unsteerable" (`fixed`) with "unsteerable but moving to its station"; v1 has only one bit.
3. Root's unarmed-factory hypothesis (focus = armlab at ticks 930/945). Supported as the origin of the perturbation: the ring and conflict test run for an unarmed structure that cannot shoot, and the only conflict resolved was against a stationary friend whose true distance was already 60 (collision-safe). Not shown to be the cause of the loss: the Off/v1 divergence after that point goes through the `formation`-phase flip and defender vision.

## 7. Next falsifiable probes (no source diff to the tree)

Pre-register before running; do not tune against case outcomes. Run on C1 ringed-43, both favorable full runs, and moderate formation 7.

P1 (root's, cheap): transit only when the focus is armed (`role == Combat && range > 0 && damage > 0`), pseudocode in `runs/ach-886/illustrative-guards.txt`. Predictions: (a) the C1-43 first divergence moves from 931 to 961 (the tick-960 Centurion detour still occurs because the focus is the armed Flash); (b) the favorable formation 7 minimum separation stays at about 43.17/106.87 and 997/1 (its focus is the Blitz until tick 855, per root). Falsified if C1-43 still loses 4, or if favorable 7 loses its improvement. If (a) holds and C1-43 is still 4/1681 the unarmed-focus gate is not sufficient and the cascade is not driven by 930-960.

P2: keep a moving in-envelope unit (distance to station > spacing/8) in the predictor as a mover along its station chord, but still unsteerable (needs a "reserve motion, do not steer" bit; v1 `TravelRequest.fixed` can't express it; the current on-disk `may_steer` field can). Prediction: Pawn300/Pawn296 detours at 1035-1110 choose a side that is cleared by the moving Rocketeer or are dropped; falsified if the same north bearing persists.

P3: drop a waypoint that doesn't clear the spacing (modelled minimum < 1.0 after the waypoint) when its improvement over the nominal path is below a fixed fraction of spacing, or release after N consecutive unresolved replans. Prediction: Pawn300 loses its 1050-1095 north detour and Pawn296 its 1065-1110 north bump; falsified if first shots stay later than Off.

Cheapest diagnostic with no repair: re-run C1-43 with Off but the Blitz's tick-990 waypoint forced to the v1 side (north). If the defenders still recall at about tick 1020 the sight-margin account is wrong; if they advance and the fight reproduces the v1 chain, the cause is the formation-phase flip and not the transit guard itself. This needs a native run, so it is root's call.

Bounded repair recommended only if P1+P2 both survive their predictions; none is justified by this single case. P3 alone would not have changed the Blitz stall.

## 8. Unmodeled and out of scope

- I did not reconstruct side 1's decision logic beyond its visible contacts and orders; sight is catalog `sight_distance` against replay positions (line of sight/terrain is not modelled).
- The reconstruction uses nominal prediction (as the scenario names say) and assumes all six units are engaged and unheld; held/engagement sets are not in the logs. Predicted partners and directions match the logged waypoints, which is the validation.
- Only this one full pair was available. Formation232 ringed-43 (2->3 losses, +30 ticks) and C1 ringed-31 (+204 ticks) have metrics only, so I did not diagnose them.
- Turn-in-place and collisions are visible in the headings and speeds but not separately simulated.

## 9. What root should do

1. Keep v1 frozen and non-default. Treat this case as sensitive: a 10-30 unit margin separated Off from v1.
2. Decide whether to run P1, P2, P3 and the Blitz-forced diagnostic under ACH-900/ACH-913 with the predictions above, using the full-replay harness for the three regressed cases and the favorable ones.
3. If P1 is implemented, bump the contract to `surround-transit-v2` and update `motion_overrides` scope text, per ACH-886's identity note.
