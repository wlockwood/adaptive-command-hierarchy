# ACH-837: remaining transient spacing in the current raid replay

Status: read-only audit complete. No product edits, training/model selection, new simulations, extra agents, or dense replay copies. Examined `runs/ach-834/final/raid-ringed-nest-31-learned-coordinated`, its existing `../default-raid31-audit.json`, `tools/audit-combat-replay.py`, and current formation/positioning/travel source.

The remaining close passes are real movement convergence. They are not inherited spawn clumps or evidence that the native collision solver permits substantial physical interpenetration. The strongest bounded next repair is to choose a newly assigned combat flank from the unit's observed lateral side of the focus-to-rally axis, then retain that assignment. Current alternating-ID assignment repeatedly sends four of five moving combat units across that axis. This should be qualified before expanding the nominal-velocity travel steering into combat.

## Measurement and identity

The recorded manifest identifies ACH fingerprint `033b187e5b93ebfb`, MiniBAR `6425aad742f1fb46`, at `cargo-build`; current concurrent working-tree changes are not automatically represented by that recording. The episode ends at1441 with Raid success, target damage1.0, three own losses and four survivors. Those outcomes do not establish safe movement.

The existing audit reports maximum two own combat centers in one radius37.5 disk for388 sampled frame intervals, or12.933333 seconds at30 ticks/second. This is a geometric exposure measure, not damage prediction. For two units, inclusion in the same such disk is equivalent to center separation at most75. The audit's exact disk method also establishes that none of these sampled formations fits three centers in the same disk; this is stronger than merely counting connected short-distance pairs.

I independently enumerated all own living-combat pairs from every recorded frame. Minimum initial separation is187.949461, so none of this exposure is unavoidable initial clumping. The union of intervals is416–514,694–757,785–809,824–839,952–1012,1075–1162,1248–1282, reproducing388 intervals. Endpoints below are inclusive sampled ticks, with the final frame state held to the next tick as in the existing audit.

## Pair witnesses

Unit IDs in this table omit the shared prefix429496; for example7297 means4294967297.

| Pair | Ticks at distance at most75 | Closest distance / tick | Mechanism |
| --- | --- | --- | --- |
| 7297 armflash /7301 armart | 416–514 | 42.990228 /468 | Moving artillery passes a parked Flash while travel steering is active |
| 7296 armpw /7298 armrock | 694–755;785–809;824–839 | 55.806391 /715;64.343427 /796;69.026852 /830 | Rocketeer passes a parked/then moving Peewee; nominal avoidance and native turning differ |
| 7298 armrock /7300 armpw | 713–757 | 62.341157 /733 | Rocketeer threads between two parked Peewees |
| 7298 armrock /7301 armart | 952–1012 | 41.763649 /979 | New surrounding goal sends Rocketeer toward parked artillery; later focus loss restores travel steering |
| 7299 armwar /7301 armart | 1075–1159 | 38.912552 /1117 | Warrior crosses the parked artillery's vicinity while moving to its opposite-side combat station |
| 7297 armflash /7298 armrock | 1080–1123 | 27.499908 /1099 | Opposing diagonal combat routes meet at their collision clearance |
| 7297 armflash /7300 armpw | 1116–1162 | 26.499793 /1140 | Flash and Peewee traverse opposite diagonal routes to separated combat stations |
| 7297 armflash /7299 armwar | 1248–1282 | 49.208774 /1262 | New moving focus changes stations; Flash turns across Warrior's approach |

Catalog collision radii are Peewee11, Flash15.5, Rocketeer12, Warrior15, artillery17.5. The worst gap relative to the sum of the relevant discs is only−0.0002067 at1140, consistent with coordinate/collision precision. No sampled own pair penetrates its summed collision discs by0.01. The Flash/Peewee minimum is essentially15.5+11, and Flash/Rocketeer is essentially15.5+12. Thus collision avoidance preserves physical bodies while allowing severe AoE exposure. Large collision discs do not force these centers within75: every relevant summed radius is much smaller than75.

## The main avoidable combat crossing

`CombatPositioner::flank` allocates a persistent `(side,ordinal)` by balancing counts in UnitId order, without consulting the unit's position. For the first five movers it allocates IDs7296:negative,7297:positive,7298:negative,7299:positive,7300:negative. The useful front-limited artillery is held and does not consume one of these flank slots. A focus change clears this table, so the same ID alternation is reapplied to the new geometry.

This is already wrong when the first focus is selected at930, and it recurs at1035 after focus loss/reacquisition. At1035 the focus is the factory at `(2400,768)`, rally `(300,768)`, so the axis points west. Peewees7296 and7300 are below that axis but receive goals above it. Flash7297 and Warrior7299 are above it but receive goals below it. Only Rocketeer7298 is naturally assigned to its current side. Their final stations are separated; their approach paths are crossed.

At1080 focus changes from factory4294967306 `(2400,768)` to Flash4294967304 `(2447.2470703125,892.012939453125)`. The assigned signs are regenerated in the same ID pattern. Exact recorded positions and goals include:

| Unit | Position at1080 | Goal through1065 | New goal issued1080 |
| --- | --- | --- | --- |
| Flash7297 | `(2052.01416015625,943.3777465820312)` | `(2279.09326171875,683.340087890625)` | `(2331.422607421875,800.5225830078125)` |
| Rocketeer7298 | `(2059.066162109375,869.4310302734375)` | `(2235.39013671875,1121.0068359375)` | `(2262.557373046875,1234.94140625)` |
| Warrior7299 | `(1913.5142822265625,920.0492553710938)` | `(2287.372314453125,526.468994140625)` | `(2348.73291015625,644.3897705078125)` |
| Peewee7300 | `(2072.856689453125,769.6948852539062)` | `(2412.8642578125,915.038330078125)` | `(2451.61181640625,1039.54833984375)` |

The Flash begins above the Peewee and is sent below it; the Peewee begins below and is sent above. At1140 they reach `(2197.190673828125,868.5839233398438)` and `(2223.316162109375,864.1456909179688)` respectively,26.499793 apart. This ordering inversion predates1080; the focus change is another issuance of the same flawed allocation pattern, not its first cause.

For normalized axis `a=(rally-focus)/distance`, signed lateral position is `L=a.x*(own.z-focus.z)-a.z*(own.x-focus.x)`. At1080 `a=(-0.9983363761,-0.0576583060)`. Current versus goal L values are7296:+83.974→−84.660;7297:−74.068→+84.660;7298:+0.162→−353.007;7299:−58.764→+241.531;7300:+100.528→−147.038. Four nonambiguous units are sent to the opposite side. Rocketeer's tiny+0.162 is effectively on-axis and needs a deadband rather than an unstable literal-sign classification.

All surround-phase reports contain no travel waypoints: `combat_positioning.rs` deliberately calls `steer_travel` only when `focus.is_none() && !terminal`. Of the388 close frame intervals,146 occur in surround and242 in formation, including38 formation ticks after the952 crossing begins in surround. Removing the gate would address only part of the problem and would expose combat to the predictor mismatch below.

## Why existing travel steering does not eliminate the earlier passes

`travel_separation.rs` explicitly models instantaneous nominal maximum speed toward a goal over1.25 seconds, not current velocity, acceleration, or heading. `OwnUnit` supplies position and nominal speed but no measured heading/velocity. The static station allocator checks endpoint spacing and threat/authority legality, not all friendly swept paths. The caller extends steering waypoints beyond the prediction horizon, then replans every15 ticks. These facts explain why separated final goals are not a trajectory guarantee.

At415, Flash7297 has been canceled since300 and remains at `(1503.5062255859375,993.8699340820312)`. Artillery7301 is at `(1428.0731201171875,996.0528564453125)`, approaching from the west. Its avoidance destination bearings at375,390,405,420,435,450 are approximately+58.23,+56.80,−52.15,+49.60,−104.75,+42.42 degrees. Its measured hull headings alternate through343.23,15.68,48.13,15.68,48.13,15.68 degrees. The artillery's nominal turn rate is only64.9 degrees/second, so the rapidly changing straight-line prediction cannot be followed instantly. It keeps advancing near the parked tank instead of realizing the predicted separated path. At468 it is42.99 away. This is observable command/turn mismatch, not proof that no local turn-aware repair could help.

The Rocketeer similarly reaches a parked Peewee at715 despite a temporary avoidance waypoint. At690 it is at `(1509.45556640625,764.4976806640625)`, heading86.7 degrees, but the nominal goal is east at `(1648,768)`; its short-term native motion initially heads toward the obstacle while the predictor assumes immediate eastward travel. At979 the artillery is still turning/stationary after receiving a retreating goal, while a nominal predictor can treat it as already moving out of the Rocketeer's way.

## Recommendation and bounded qualification

First repair new flank assignment locally in `CombatPositioner`: prefer the unit's current signed lateral side for a clear nonzero L, use deterministic balancing for near-axis/otherwise ambiguous new slots, and retain the choice until the existing lifecycle invalidates it. Preserve firing-distance/authority constraints and stable IDs. Do not force a clearly positioned unit across the axis merely to achieve exact numerical balance. The1035 geometry naturally gives three negative and two positive flank members, so preserving current sides already yields balance in this witness.

This has a credible safety benefit without changing the native observation contract or extending the imperfect nominal predictor into active combat. It removes the policy-independent opposite-side assignment driving the worst Flash/Peewee crossing. It does not guarantee collision-free routes: units on the same flank can still cross if their ordinals/ranges reverse lateral ordering, the held artillery can still obstruct a path, and focus changes can still cause turning transients. In particular, preserving Flash/Rocketeer side alone does not necessarily preserve their within-side ordering. Consider nearest feasible ordinal or lateral-order allocation only after measuring the first bounded change.

Regression suggestions: a mirrored two-side setup must preserve nonambiguous lateral sign regardless of UnitId ordering; near-axis cases must be deterministic with a deadband; repeated calls must retain assigned sides; focus change must reassign from current geometry; held/front-limited firing units must stay protected; and all allocated endpoints must continue to satisfy strict separation and firing/authority bounds. Then replay the existing matched raid seed and report all exposure intervals, casualty/goal outcome, firing counters, turning and progress. A lower disk maximum alone would miss these residual two-unit collisions. No behavioral improvement has been established by this audit.

For the242 formation intervals, treat turn-aware travel prediction or short-lived detour-side retention as a separate measured experiment. Do not simply enable the present predictor during surround: the current temporary-waypoint validity check also lacks the firing-limit/minimum-firing-distance checks used for terminal stations, so that expansion requires additional constraint work and actual firing validation.
