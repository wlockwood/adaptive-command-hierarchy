# ACH-1001: early unsupported engagement after annulus recovery

One authorized fresh full capture reproduced ACH-1000 safe-incumbent Ringed31: losses1→5, first objective success1096→1173, termination1099→1177. The owned native child exited0. Full summary, build identity and final referee hash12922672981232099405 exactly match the failed compact1000 cell. Runner/source/model identities and original invocation are retained in `runs/ach-1001/native-capture-receipt.json` and `capture-verification.json`. The embedded old/new safe actor is identical; the normalized scenario configuration is identical (catalog/map copies have equal hashes).

This is **earlier unsupported engagement and force fragmentation**, not demonstrated collision or an annulus endpoint crossing through the enemy. The earliest recovery changes the trajectory well before the formerly zero-shot pawn's960 exclusion. One replay pair locates the causal entry point and observed cascade; it does not prove a single-action counterfactual or validate a repair.

## Earliest divergence and observed cascade

- All world frames agree through345. At decision345, own flash4294967297 is the sole changed station: old allocator leaves it unplaced and issues CancelOrders; new gives(1983.103,652.279). Other five stations are exact. Focus is enemy artillery4294967302 at(2138.746,594.418), ratio0.1083, spacing111. The new endpoint remains west/on the approach side of the enemy; the direct path does not cross that focus. First physical divergence is flash position/heading346.
- At345 flash is339.76 from the artillery, beyond its180 weapon range. No own unit is yet within its own firing range of that focus. Own artillery is932.45 away versus710 range. The favorable ratio describes currently observed forces, not the full unseen defensive group.
- First side1 issued-command difference360; first enemy-artillery world difference362. First own contact difference362 is initially position detail; by375 old loses current artillery LOS while new retains it. Both sides had seen flash since331, so this is **not** a claim of newly revealing flash for the first time.
- At375 new enemy artillery launches (old first launch943). Own screen plan has no assault focus in both, but new still sees artillery and uses111 spacing/exclusions; old uses96 and rallies normally. New commits Direct426; old remains Screen until708. This follows sensor/actor-state feedback; there is no evidence of a stale-focus software defect.
- At552 all six surviving core units still have full health, but new spread diameter610.2 versus old278.4. New flash is atx2136.98 while rock/war remainx1532.19/1590.41. At600 spread686.1 versus294.5. The screenshot sequence visibly shows separate front and rear groups.
- New flash first takes damage564, first launches579, and dies664. Only flash and own artillery(first660) have fired when it dies; the other four core units have not. Enemy defenders engage the front before the slower cohort contributes. Old flash first launches933, takes damage956, and survives.
- Later new focus changes: artillery345→none375→war7303 at555→none690→pawn7305 at750→flash7304 at870→war7303 at1140. Old: artillery345→none375→factory7306 at885→flash7304 at900. This is a different engagement history, not simply adding a late pawn to the old attack.

## Actual participation and deaths

Suffixes disambiguate full unit IDs beginning4294967. Counts are maxima of native shot counters across **all2278 world frames** (old1100,new1178), not final survivor-only counts.

| Own unit | Old shots / first launch | New shots / first launch | New death tick |
|---|---:|---:|---:|
| armpw7296 |27 /1012|34 /669|833|
| armflash7297 |51 /933|26 /579|664|
| armrock7298 |2 /889|3 /793|1072|
| armwar7299 |16 /944|28 /898|survives,1590 health|
| armpw7300 |0 /none|75 /801|1049|
| armart7301 |2 /924|4 /660|survives,620 health|
| armflea7307 |2 /102|2 /102|140, shared old/new|

The new pawn does participate, but four additional combatants die. New enemy artillery launches6 versus2, war32 versus3, flash54 versus46, pawn52 versus15. Two enemy combatants die(new pawn867/flash1140 versus none old), but factory completion is77 ticks later. New force has2210 health remaining versus old3962.37 at its finish. More firing/earlier target damage does not satisfy the casualty/time objective.

Actual shot-victim identities are not present in this replay telemetry. All own issued command target fields are null; native actions are311 moves and9 cancels across both sides. Reported focuses are positioning/assignment choices, not asserted projectile targets. Damage events, unit positions, health, nearest enemies, shot/death times and focus changes are preserved in analysis.json.

## Spacing and visual review

Minimum live own combat center distance **improves**45.106→93.514. Pair-frames below48 fall13→0; below96 fall431→20; below111 fall1586→217. Thus these frames do not support clumping as the regression mechanism. These are center-distance metrics, not collision validation.

Actual old and new replay.html files were loaded in installed headless Chrome with direct CDP, referee view, real8x speed and Play controls. Both played0 through their exact final tick; errors=[]. Nine actual screenshots per replay cover345,375,426,552,690,850,975,1096,and final. I inspected the filmstrip and full-size old552/new375/new552/new690 frames. `runs/ach-1001/screenshots/filmstrip.png` and readable individual originals show the fragmented advance and attrition. Browser temporal receipts are in browser-receipt.json.

## Bounded next contract to test

Frozen1000 `formation_slots.rs` adds geometry recovery after all old results; its unchanged legality predicates do not impose a currently useful firing cohort. Frozen `combat_positioning.rs` chooses an exchange focus when own distance is within max(own range,enemy range)+48, allowing artillery reach to classify an unsupported short-range approach as engagement. Its power ratio uses current contacts, which are incomplete here. Direct/Pincer Engaged squads all map to Engage even if their displayed role is Support/Hold; gating only the displayed role would miss345.

A narrow caller-owned recovery eligibility test can distinguish this observed345 failure from the useful late960 case: require current legal evidence that an existing peer already has useful own-range firing support at the same focus before authorizing extra recovered stations, while leaving old successful stations exact. At345 there is no such peer; the diagnosed old960 group already contains useful flash, rocket and artillery support. Keep geometry legality, map/authority guards, stationary reservations and bounded same-side search intact. This is an evidence-backed discriminating hypothesis, **not a validated fix**; define and test precisely whether useful support means range/arc feasibility versus an actual recent launch, including front-limited artillery. Do not hide this regression with a loss allowance or ratio-only permission.

Require the same strict original policy/case matrix and actual full participation replay after any bounded contract change. This diagnostic made no source edits, no training, no broad captures and no additional native launches.
