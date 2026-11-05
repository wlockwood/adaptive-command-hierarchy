# ACH-1038 report: base radar coverage and defensive fire

Owner: Claude, 2026-10-23. Status: **fixture, classification fix, tests and paired native check complete.** No change to historical scenarios, the frozen catalog's seven entries, goals or rewards. E3 untouched; no training.

## Findings

1. **A radar tower was treated as a combat unit.** `ach_minibar::observation::role` returned Combat for every unit that was not a factory or builder. On the frozen HEAD runtime, adding a BAR Radar Tower (armrad) to the Defend case made it join a squad: 380 engine actions against 155 and **120 rejected orders** (it was ordered to move) in the same 1,800 ticks. It would also have counted in combat rosters and loss counts. The radar was not given builder or factory capability to hide this.
2. **Fix: a new `UnitRole::Structure`** ([ach-core observation.rs](../../crates/ach-core/src/observation.rs), [ach-minibar observation.rs](../../crates/ach-minibar/src/observation.rs)): stationary (`!is_mobile`, speed 0), not a factory or builder. (Widened later the same day by ACH-1041 from unarmed-only to any immobile unit, so armed static defenses are Structures too; the radar results here are unaffected and default parity was rerun exact.) Roster building and the evaluation counts already admit only Combat, so a Structure is never a platoon member or a combat loss. No existing catalog (all five bundles under `examples/` scanned) contains such a unit, so existing inputs are unaffected. With the fix the same radar run has **0 rejected orders**.
3. **With a radar source the defenders get real early contact and the artillery fires.** On the retained model (learner side 0, seeds 313 and 317):

| | Control (new catalog, no tower) | With radar tower |
| --- | --- | --- |
| Radar-only contacts | none | 5 distinct unidentified contacts from tick 0 (8,497 contact-ticks) |
| First line-of-sight contact | tick 42 (scout) | tick 0 (the scout is inside the tower's 680 sight) |
| Artillery (armart) launches | **0** | **9**, first at tick 428 (seed 313) / 452 (seed 317) |
| Rocketeer launches | 1 (tick 62; 0 in seed 317) | 1 (tick 60; 0 in seed 317) |
| Defender losses / protected asset | 0 / full health | 0 / full health |
| Enemy losses | 1 | 2 |
| Engine actions / rejected | 155 / 0 | 372 / 0 |

   The user's expectation of artillery pressure by about tick 450 holds in this geometry. At each first artillery launch the defenders hold **no line-of-sight contact on any enemy**; all five contacts are radar blips, so the shot is on radar-only knowledge. A frame check at tick 428 shows the nearest true enemy 705 from the artillery against its nominal 710 range (referee-only diagnosis); the launch follows the weapon turning onto the bearing, so range, aim and reload are all part of the gate. A launch counter proves launches, not hits.
4. **No hidden-information leak.** Every radar contact record has `identity = None` and `health_fraction = None`; positions carry the sensor error (max 8.0 here). The radar adds no profile lookup, no global omniscience and no visual range: sight stays per definition.

## Deliverables

- Fixture bundle [examples/bar-radar-defense](../../examples/bar-radar-defense/manifest.json): `inputs/catalog.json` (source-exported through MiniBAR's exporter; the seven existing unit entries are byte-identical to the ACH-1022 catalog, armrad added), the unchanged `map.json`, exporter manifest and unit-DB records (health 180, 60 metal, 630 energy, radar radius 2100, sight 680, no weapons, upkeep 0), plus the pair `defend-offset-yard-radar.json` / `defend-offset-yard-radar-control.json`. They differ only by the `home-radar` spawn at (2470, 900), 96.7 units clear of any spawn and inside the Defend authority region. Generator [prepare-radar-defense.py](../../tools/prepare-radar-defense.py) (refuses overwrite and refuses if any frozen entry would change) with [5 tests](../../tools/test_prepare_radar_defense.py). Line endings pinned by a `.gitattributes` entry like the other frozen bundles.
- Tests [radar_structure.rs](../../crates/ach-minibar/tests/radar_structure.rs): role, roster and obligation count, no rejected orders in a 300-tick episode, unidentified blips, no radar contacts without a source, and no radar contacts after the tower is destroyed. Two of the three fail if the classification fix is reverted.
- Receipt [pair-summary.json](../../design-docs/experiments/ach-1038/pair-summary.json); full captures with `replay.html` for the radar and control cases at seed 313 in `runs/ach-1038/pair-radar-313` and `pair-radar-control-313`; frozen runner `runs/ach-1038/frozen/ach-runner.exe` (SHA in the receipt).

## Verification

763 workspace tests pass (1 ignored), `fmt`, strict Clippy, release build. **Default parity exact:** on the 68 exposed cases the new build matches the frozen HEAD runtime in all 98,060 per-tick state hashes, summaries and engine actions.

## Limits

- One tower placement; coverage is geometric. Radar reach of 2100 covers all six enemy spawns and the whole approach avenue from tick 0 in this 3072 by 1536 map, so early detection is by construction. The research question is whether defenders use it, not whether it sees.
- Seeds 313 and 317 give identical engine-action counts, so they are not independent replicates of one another.
- Radar-only contacts have no concrete type or range, and the existing Defend logic simply reacts to them. Whether the defense is *good* (orientation, patrol, avoiding decoys) is ACH-1039. Control-vs-radar differences here also include knock-on effects on every other unit's behavior, so the 9 launches are not attributable to a single mechanism.
- The Operations/neural side sees `Structure` only as an extra own unit; v2 policy features were not retrained or audited for it. The viewer draws it with the default marker.
- Radar jamming, source loss mid-episode in a native run, and a second tower were not exercised natively (source loss is covered at the snapshot level).
