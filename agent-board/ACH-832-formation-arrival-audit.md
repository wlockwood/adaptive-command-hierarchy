# ACH-832: southwest withdrawal loses its sixth formation station

Status: read-only diagnosis complete. No core, runtime, native, or scenario files changed by this audit. No Cargo commands, evaluations, assessment/transfer reads, or additional agents were used.

The southwest formation128 failure is a deterministic slot-search rounding defect. The bounded candidate generator constructs a nominal 80-unit hexagonal ring in f64, converts its points to f32, and then applies a strict f64 separation check. Around rally `(300,300)`, the southwest and southeast candidates round slightly inside the 80-unit spacing requirement. The first five units reserve the center, east, northeast, northwest, and west stations; the sixth has no acceptable remaining sampled point inside the 128-unit arrival circle. It receives `CancelOrders`, remains far from the rally, and correctly prevents Reach completion. This is not evidence that the arrival region needs widening or the deadline needs extending.

## Evidence and source identity

Examined `runs/ach-830/probe-2/withdraw-southwest-column-formation128-{31,43}-learned/{replay.json,decisions.jsonl,summary.json,manifest.json}`, plus existing west7 and north7 probe-2 artifacts for comparison. The southwest31 manifest identifies ACH fingerprint `fb1368b926d33e0c`, MiniBAR fingerprint `6425aad742f1fb46`, source identity stage `cargo-build`. These are the recorded artifact identities, not a claim that the concurrently edited working tree or a subsequently built binary has the same contents. Current source inspection included the map-margin changes being made by root; the observed southwest defect occurs hundreds of units from the map edges and does not depend on those changes.

The explicitly authored development scenario uses rally `(300,300)`, Reach radius128, deadline1350, six withdrawal units, coordinated execution, and the original mission authority. Original radius24 curriculum history was not changed by this audit.

## Exact failure mechanism

`crates/ach-core/src/formation_slots.rs:156` computes the radial step from the requested minimum separation and physical radii. `:175` generates six ring-one candidates with f64 trigonometry; `:176` casts coordinates to f32. `:230` tests the resulting representable points with f64 distance and strict `>= minimum`.

With preferred point `(300,300)`, step80, and minimum80, the first ring is:

| Candidate | Representable point | f64 distance to center | Result after the first five reservations |
| --- | --- | --- | --- |
| East | `(380,300)` | `80` | Occupied |
| Northeast | `(340,369.28204345703125)` | `80.00000965988671` | Occupied |
| Northwest | `(260,369.28204345703125)` | `80.00000965988671` | Occupied |
| West | `(220,300)` | `80` | Occupied |
| Southwest | `(260,230.7179718017578)` | `79.99999644538758` | Rejected: below80 |
| Southeast | `(340,230.7179718017578)` | `79.99999644538758` | Rejected: below80 |

All later ring centers are at least160 from the rally and therefore violate the radius128 movement limit. The circle physically accommodates the desired formation; the fixed sampled points fail representability-aware clearance. An independent arithmetic-only Python transcription of these candidate and separation calculations places five units at step80 and six at step80.0001, preserving the strict80 check. This was a numerical reproduction, not a native or hierarchy evaluation.

`combat_positioning.rs:212` supplies the withdrawal Reach circle as the movement limit when the raw goal is near the rally. `:451` handles a missing allocated position by replacing the movement command with `CancelOrders` and deleting the previous station. This is the immediate hard block; the unit is not being held by neural policy, synchronized pacing, or native arrival braking.

## Recorded unit positions and command history

Both southwest seeds end at1350 with zero losses and exactly the same six final own-unit positions:

| Unit | Definition | Final position | Distance from rally |
| --- | --- | --- | --- |
| 4294967296 | armpw | `(299.75982666015625,299.1318359375)` | 0.900773 |
| 4294967297 | armflash | `(380.66015625,300.2543640136719)` | 80.660557 |
| 4294967298 | armwar | `(339.08770751953125,374.83380126953125)` | 84.427168 |
| 4294967299 | armrock | `(257.0111389160156,370.3160095214844)` | 82.415917 |
| 4294967300 | armart | `(220.51170349121094,300.21240234375)` | 79.488580 |
| 4294967301 | armpw | `(806.3120727539062,944.5894775390625)` | 819.663046 |

For seed31, 72 of90 preterminal positioning reports mark only4294967301 blocked. The other18 give it intermediate navigation stations outside the arrival area. Its entire issued movement history is:

| Tick | Issued command / allocated station |
| --- | --- |
| 0 | CancelOrders: sixth arrival station unavailable |
| 300 | Move to withdrawal detour `(1259.0770263671875,1102.0958251953125)` |
| 315 | Move to replacement detour `(1117.277099609375,1231.96728515625)` |
| 420 | CancelOrders: back to arrival allocation, sixth station unavailable |
| 480 | Move to detour `(803.6807861328125,942.1875)` |
| 630 | CancelOrders: back to arrival allocation, sixth station unavailable |

It remains at the final position above through1350. The first five complete their actual movement by approximately1000. The terminal actor report has progress5/6, blocker `no_route`, status `failed`, reason `deadline_exceeded`. The referee independently agrees: every surviving combat unit must be inside Reach, so zero casualties alone does not establish withdrawal success.

## Navigation, pacing, latches, and terminal behavior

- Runtime ordering is per-squad executor, withdrawal navigator (`runtime.rs:974`), optional approach pacer (`:1027`), then platoon-wide positioner (`:1081`). Thus the global formation allocator can cancel a valid rally approach produced earlier in the same execution pass.
- The approach pacer requires Synchronized execution and a Raid/Destroy mission. This run uses Coordinated execution and Withdraw, so pacing is disabled. There is no `approach_pacing` explanation for the stationary sixth unit.
- Withdrawal's stable threat detours explain its temporary movement. The detour raw goals are far from the rally, so the arrival-circle movement limit does not apply while they are active. Once a detour is reached/cleared, navigation returns the rally goal and the defective six-way arrival allocation cancels it again. `brains/withdrawal.rs` permits post-arrival escape latching only after `completed`; this mission never completes.
- Coordinated engagement bypasses `UnitWaypointSettler`. The positioner's own 8-unit stop /20-unit retained-stop behavior explains the first five settling near their reserved stations. The sixth does not retain a successful arrival station: the unplaced fallback explicitly removes it.
- The last regular positioning report is1335. At1350 the actor fails the incomplete Reach mission. The stalled state predates terminal status by720 ticks; terminal fallback is not the cause.
- `objective_conflict` stays null because the diagnostic checks only whether the arrival diameter can contain a pair at minimum spacing. It does not certify full-roster slot search success. The explicit `blocked_units` field is the useful evidence here.

Working comparisons are narrower than their success labels suggest. West7 has four units and never requires a southwest/southeast sixth station. North7 begins with the same sixth-unit block;4294967301 disappears from the replay at711, and the run completes at715 with five survivors and one loss. Its success therefore does not demonstrate that six living units can obtain arrival stations.

## Minimal repair and regression

Repair candidate construction at `formation_slots.rs:156-180`: add a small conservative outward representability margin to the sampled radial step, scaled for f32 coordinate precision, then retain strict geometric legality and separation checks on the generated representable points. Keep the same bounded ring/spoke work, mission radius, mission authority, physical clearances, stable ordering, and explicit unplaced fallback. Do not relax the actual80-unit separation requirement. Root is implementing and qualifying that repair separately.

Add a pure allocator regression with six distinct stable IDs, all preferred at `(300,300)`, radius16, authority centered `(1536,768)` radius2100, map `(3072,1536)`, movement limit `(300,300),128`, no threats/fixed units, minimum separation80. Require all six placed, no unplaced units, every point inside radius128, and every pair's f64 distance at least80. The recorded old candidate arithmetic must reproduce five before the repair. Preserve deterministic repeat allocation, and also check translated rallies / map scales so the margin is not a coordinate-specific epsilon.

A positioner regression should feed the same six near-rally raw goals and far-away own positions, then require no unplaced-unit CancelOrders and six retained stations. After the allocator regression passes, rerun the existing southwest31/43 qualification to establish real arrival and survival; this audit has not run those evaluations or claimed a behavioral fix. North qualification should also require explicit survival counts, because its prior success followed loss of the blocked unit.
