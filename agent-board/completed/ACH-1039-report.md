# ACH-1039 report: active defense implementation

Root integration update (2026-10-23): module registration, omitted-default configuration and runtime hooks are implemented. Current revision 4 supplies the parent's rally-to-asset direction as the no-contact avenue. This resolves the earlier no-radar regression: the old and both radar Defend cells preserve full base health with zero defender losses. The complete current workspace passes 793 Rust tests (1 ignored), strict Clippy and formatting. See [current integration results](ACH-1042-integration-report.md) and [browser-reviewed replays](ACH-1042-replay-review.md). Patrol stays default off; useful sensing/armed participation and broad robustness remain unqualified. Earlier qualification analysis below describes earlier frozen builds where explicitly identified.

Status: implemented as an opt-in movement adapter; integration and qualification remain with root. No native runs, replay, build, Cargo command, training, E3, or commit was performed by this owner.

Owned files:

- `crates/ach-core/src/brains/active_defense.rs`
- `crates/ach-core/tests/active_defense.rs`
- This report.

The adapter assigns persistent per-unit Support, Cover, or Patrol jobs from legal own range, speed and durability. It does not treat squad enumeration as tactical roles or match unit names. Range at least 400 selects support (covering armart/armrock); otherwise speed at least 65 and max health below 1200 selects patrol; remaining armed mobile units cover. Missing speed/range capabilities keep existing commands. These thresholds are a bounded heuristic requiring native qualification, not a learned tactical classification.

Support stations sit up to 160 world units toward observed avenues, cover up to 230, and patrol at 85% of the asset leash. The leash is at most 256 (matching the existing downstream active-Defend safety boundary) and shrinks to fit the mission region and map. Defenders cannot be redirected to a distant contact. Contacts within leash plus 900 contribute direction only, including unidentified current radar; no enemy type, range, force or referee information is inferred. Positions older than 3 seconds or with uncertainty over 160 are ignored. Up to four distinct avenues are sampled every 150 ticks. Parent-supplied legal approach positions supplement contacts. The documented no-information fallback is map +X. On source/contact loss the last legal axis persists without extrapolation.

Stations reserve at least 70 units, increased by own disclosed body/splash facts; infeasible crowded placements settle rather than converge. Survivors retain job and slot across casualties and retain feasible stationary goals when the avenue remains stable. Fast patrols advance a stable phase only after waypoint arrival, rather than rotating targets continuously on a timer. Same-tick plans are cached, so per-squad command batches share one phase and station plan when every call supplies the full assigned roster. No arbitrary motion reward is introduced.

Support uses a short rear approach then a final movement along the avenue toward its station, and settles within 14 units. This expresses orientation intent through native movement; it does not prove hull orientation, weapon facing feasibility, or a launch. A unit already at its station settles without forcing an alignment loop. Cover settles within 18; native auto fire and independent shared fire preferences remain responsible for firing. No explicit target is placed in movement commands, because the current MiniBAR adapter rejects explicit combat targets without pursuit authority. Unknown radar supplies a legal axis, never an aiming or movement authority bypass.

`ActiveDefense::redirect(order, snapshot, assigned, approach_sectors, mode, commands)` preserves proposal ID, owner, epoch, mission and validity. It changes only current-mission, unexpired CombatIntent/CancelOrders for explicitly assigned live armed mobile combat units. Other commands, including SetFireTarget, remain unchanged. Off is an exact identity. Defend, live protected target, valid snapshot/order, pre-deadline timing and Reposition permission are required. Root must skip terminal missions and retain authority validation, coordinated/native spacing, emergency handling and mission lifecycle after this adapter. This layer does not independently possess a roster ownership table or override authority checks.

Root integration contract:

- Add `pub mod active_defense;` in brains/mod.rs.
- Add `active_defense: ActiveDefenseMode` to BotConfig, default Off, with `#[serde(default, skip_serializing_if = "crate::brains::active_defense::ActiveDefenseMode::is_off")]`.
- Store one `ActiveDefense::default()` in runtime.
- For active Defend only, redirect ordinary squad proposal batches before emergency/drift and coordinated spacing safety paths. Pass the full explicitly assigned combat roster every call, and `&[]` if no parent sectors exist.
- Keep option default off and unpromoted until the bounded native comparison proves useful coverage/firing without asset abandonment or loss regressions.

Validation performed by this owner: scoped rustfmt succeeded; scoped `git diff --check` reported no whitespace problems (new files remain untracked and therefore need explicit inclusion in root review). Thirteen focused tests were authored for default identity, capability jobs, metadata/leash/spacing, batch parity, unknown radar, distant decoy/memory, settled support, casualties, foreign/expired proposals, lost asset/deadline/permission, multiple avenues/source loss, missing capabilities, and arrival-driven patrol. No claim is made that these tests compile or pass; root owns shared-target execution. Suggested command: `cargo test -p ach-core --test active_defense` with root's coordinated target directory.

Outstanding qualification: native facing/settled firing and launches, terrain/obstruction behavior, actual movement spacing, protected-target health, casualties/resource losses, maximum pursuit distance, command churn, off-mode manifest/hash parity after integration, bounded comparison with ACH-1038 real radar, and standalone replay. The initial report records implementation, not completion of the task's replay/native qualification acceptance criteria.


Review correction: support rear alignment now clips its waypoint before both arrival testing and emission. Candidate selection reserves both final stations and actual emitted rear waypoints; tight-leash candidates are rejected when either would violate this module's spacing. The regression uses an 80-unit leash, requires at least three support movements, checks every pair of actual emitted waypoints, and teleports units to issued endpoints to verify clipped alignment can progress. These are module outputs: downstream coordinated positioning still has a larger 96-unit spacing rule and can adjust destinations. Native issued endpoint/arrival parity remains a qualification check. The 256-unit cap avoids the known downstream leash truncation of patrol waypoints.


Root verification follow-up: root's first integrated Cargo run passed 12 of 13 active-defense tests; the new tight-leash fixture failed because it changed the mission region without changing the required matching StayWithin constraint. The adapter correctly rejected that invalid order and preserved collocated original commands. The fixture now updates the constraint and explicitly validates the order/snapshot before exercising spacing. The spacing assertion is unchanged. Agent performed scoped formatting only; root owns the rerun result.


Second root verification follow-up: spacing passed with the repaired fixture, but rear-to-final station identity failed. The reported prior station (740.47107,853.44446) is 80.0000238 units from the asset: the generated nominal-radius-80 point was rejected by an exact `distance <= leash` retention check. Once rear reservations cleared, a new earlier station candidate became feasible, causing churn. Retention now uses the existing Region::contains 0.01 geometry tolerance. The regression still requires the exact original final station after reachable clipped-rear arrival; its assertion was not weakened. Scoped rustfmt passed; root owns the next Cargo result.

## Frozen native comparison reviewed offline

Root supplied frozen ACH `bcbf7d876c15574f` results under `runs/ach-1042/matrix/results.json`. This owner performed no new native or Cargo calls and made no product edits during diagnosis. [Small analysis receipt](../../runs/ach-1039/qualification-analysis.json) retains extracted compact outcomes and actor-replay measurements.

| Defend case | Off own/enemy losses | Patrol own/enemy losses | Off / Patrol asset health | Off / Patrol engine actions |
| --- | --- | --- | --- | --- |
| Original, no base radar, seed313 | 0 / 1 | 2 / 3 | 100% / 76.99% | 155 / 384 |
| Base radar, seed313 | 0 / 2 | 0 / 3 | 100% / 100% | 372 / 237 |
| Base radar, seed317 | 0 / 2 | 0 / 3 | 100% / 100% | 372 / 223 |

All six complete Defend at tick1800, with zero rejected commands. The original case is a protection/resource regression despite passing the mission. These small consumed comparisons do not qualify promotion. Keep Off as default and leave Patrol unpromoted.

The original enabled run is compact evidence only, so it cannot identify lost units, victim attribution, contact history, or exact engagement sequence. Source inspection establishes a specific sensing/posture vulnerability: with no current contacts and no parent sectors, support/cover face the +X fallback; source loss retains the last legal axis indefinitely. The initial scout is east of the asset while the raid starts west (spawn/referee facts used only for diagnosis). The historical ACH-1037 off capture legally sees only the eastern scout at ticks42-72, with no other current contacts. Sampling avenues every150 ticks can miss that short window entirely. Thus the available evidence supports a no-information/last-axis hazard and changed encounter timing, but does not prove that the enabled regression specifically latched the scout or identify its damage chain. Active patrol changes sensing and opponent encounters, so the historical off contact sequence cannot be substituted for the unrecorded enabled sequence.

The radar seed313 full capture supplies stronger bounded behavior evidence. Nearest legal contact changes east to west at tick68; requested support/cover stations change west by tick150. Armart first launches at318 and records10 launches; armrock records4 and armwar2. All defenders and the factory finish at full health. The Pawn and Flash visit all four asset-relative quadrants after tick300 and remain within249.88/255.31 units respectively, but launch zero shots while travelling2623/2749.7 units. This proves bounded moving coverage and native artillery launches; it does not establish that patrol motion itself improved reconnaissance or protection over the already-present radar.

Requested stations are not achieved stations: the artillery's requested final station from about tick300 is around(2280,657), while its actual body settles near(2337,858) and launches there. Downstream spacing/travel handling continues to change issued waypoints. The replay therefore does not demonstrate guaranteed movement-based gun facing or arrival at the declared support station. Launch counters establish launches, not victim identity.

A next bounded design candidate is an explicit no-information coverage posture or parent-supplied sectors, plus expiry/reversion of obsolete axes and coordination with actual issued station waypoints. It must be isolated from radar changes and evaluated against the original regression; no such product change was made under the frozen comparison.
