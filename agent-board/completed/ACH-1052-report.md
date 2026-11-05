# ACH-1052 report: extractor-outpost construction gap report and curriculum specification

Author: Claude, 2026-10-25. Specification and tooling only. New files: `tools/prepare-outpost-curriculum.py`, `tools/test_prepare_outpost_curriculum.py`, `examples/bar-outpost-curriculum/{manifest.json,README.md}`. No Cargo build of the ach workspace, no native call, no edit of any existing fixture, result, model or shared source; sibling MiniBAR was read only for this task. Nothing here is natively runnable and nothing was trained. Labels: **verified** (source read this session, not executed), **missing** (confirmed absent), **proposal**.

This report builds on, and agrees with, [ACH-1087](ACH-1087-outpost-readiness.md), which another agent wrote from the same sources while this task was open. I re-read the cited code instead of trusting the summary; where I add or sharpen something it is marked **new**.

## 1. Answer in brief

- **ACH cannot build anything today.** Its command translation issues only Move, Attack, Cancel, SetFireTarget and factory-queue operations (`crates/ach-minibar/src/commands.rs`). The native engine can build; the bridge, the job identity, the evidence feed and the accounting do not exist. A learned "outpost brain" that could only pick a string would be fake; this work therefore stops at a contract, a minimal slice and a frozen curriculum.
- **The existing outpost fixtures are not construction.** `examples/bar-terrain-battles/*/mex-outpost-defend-*` pre-spawn extractors and defenses. They stay labeled Defend diagnostics and are pinned in the manifest as such.
- **The native construction lifecycle has five sharp edges a policy would hit** (section 3), two of them new relative to ACH-1087: execution-time Build failures are swallowed, and a late placement rejection leaves the constructor stuck forever with an event every tick.
- **A 12-pair, 54-episode capability smoke is specified** with a matched no-build control for every case, plus six training families with predeclared seed ranges and whole held-out layout families. It is explicitly not generated and not runnable.

## 2. Verified native mechanics

All from local source, not executed. File pointers are in the manifest (`mechanics.verified`).

| Id | Fact | New |
| --- | --- | --- |
| strategy.build_validation | A Build is rejected at the strategy boundary unless the builder is owned and capable, position and definition are valid, the builder's menu contains the definition, and a static placement check passes against the world's current occupancy. The check uses no builder range. | |
| strategy.rejection_leak | That static check runs on authoritative occupancy, so a rejection can reveal a hidden enemy structure. The actor-facing contract must redact or avoid it. | |
| world.issue_build | `issue_build` creates a project and a travelling builder task without validating placement. The project has no nanoframe until the builder arrives. | |
| world.late_placement | Placement is validated again when the builder is within `build_distance` plus a footprint reach. A rejection emits `PlacementRejected`, leaves the builder in `WaitingForSite`, and is retried on every world step with no terminal state or timeout. | **new** |
| world.execution_swallows | The action executor calls `issue_build` and discards its result (`let _ =`), so errors after a passing validation are silent. | **new** |
| construction.rate | Progress per second is `build_power / build_time` times the resource allocation fraction. One `armck` (build speed 80) builds an `armmex` (build time 1,800) in a nominal minimum of 22.5 s (675 ticks), drawing at most 2.22 metal/s and 22.2 energy/s at an unconstrained rate. | |
| cancel.project | `cancel_project` charges the spent value to `sunk_cost`, removes the nanoframe and its occupancy, drops builder tasks and counts `projects_cancelled`. No refund. | |
| cancel.gap | `Cancel::Orders` removes the builder's task without cancelling its project; `Cancel::Project` addresses a project through the nanoframe entity, so a project that has not been placed (no entity) cannot be cancelled through the strategy interface. | |
| destroy.frame | Destroying a nanoframe charges its spent value to `sunk_cost` and counts `projects_destroyed`; unfinished frames earn no wreck value. Destroying a builder removes only its task; a partly built frame can remain. | |
| placement.snap | Even footprints snap to multiples of 16, odd to 16k+8; the `armmex` footprint is 4x4. | |
| placement.metal | A site yielding under 0.001 is rejected; the FIRST authored node within `extract_range` of the snapped site is reserved, and a node already reserved by another occupant is rejected. | |
| income.formula | Income is `extracts_metal x metal_yield_at(site, extract_range)` per active, enabled, powered extractor; `metal_yield_at` is the MAXIMUM of the raw field and the best eligible node, never a sum; separate extractors sum. | |
| energy.income | Energy income adds `energy_make` plus any negative `energy_upkeep`. The `armck` makes 7 energy/s and the `armmex` carries a 3 energy/s upkeep. | |
| ach.commands | No Build, Assist, Repair or Reclaim path from ACH to the engine. | |

`armmex.extract_range = 500` is a MiniBAR fallback (`scripts/prepare_from_replays.py`), not a source-declared BAR value; `armmex.lua` declares none. The manifest records that provenance.

## 3. What a policy would hit (sharp edges)

1. **Hidden-state leak in validation.** A rejection at issue time depends on authoritative occupancy. If it is surfaced verbatim to the actor, it discloses unseen enemy structures. Mitigation: the actor proposes from public geometry plus own and observed occupancy; native revalidates on dispatch; failure reasons reach the actor redacted.
2. **Late placement deadlock (new).** If a site becomes invalid between dispatch and arrival, the builder waits forever and the engine emits a rejection event on every world step. Nothing in ACH may rely on the engine to end this; the construction job needs its own deadline and an explicit cancel of the builder's orders.
3. **Silent execution failure (new).** A Build that passed validation but fails inside the executor produces no event. Treat an accepted action as unknown execution until a `ProjectOrdered` or `ProjectPlaced` event is observed.
4. **Unplaced projects cannot be cancelled** through the strategy interface (`cancel.gap`), and `Cancel::Orders` alone leaves the project. A pre-placement cancel must be specified as "stop the builder, observe no nanoframe, mark the job terminal, release only unspent authorization"; it must not claim a native project cancel happened.
5. **Builder loss is not cancellation.** A killed builder leaves any placed frame in the world with its spend already charged; the job must report an orphan frame and keep the charge.

## 4. Implementation contract (proposal)

Each row names the native fact, what ACH has today and what is required. ACH-1087 section "Proposed executable contract" gives the state machine; this table is the ownership and accounting view the task asked for.

| Concern | Native fact | ACH today | Required |
| --- | --- | --- | --- |
| Constructor owner | The builder is an ordinary owned unit with a menu | Per ACH-1047 and ACH-1087 (not re-read here), all own mobile Combat units join one platoon and a builder is classed before Combat or Structure, but nothing leases it | Explicit builder lease to a construction job; never a platoon member, never counted as armed support |
| Menu, prerequisites, placement | Menu check, static placement, snapping, node reservation | Profiles carry menu and cost; no build distance, extraction or footprint facts | Owned-only capability supplement; the actor proposes public candidates, native revalidates |
| Authorization, reservation, spending | Progress is scaled by the resource allocation fraction, so spending tracks progress | `BudgetLedger` serves factory jobs | A separate construction job using ledger operations; mark authorization apart from native stores; monotonic cumulative spend |
| Acknowledgment and progress | `ProjectOrdered`, `ProjectPlaced`, `PlacementRejected`, progress, `EntityActivated` | Production events only | Retain and correlate builder, accepted proposal, project, frame and completed entity across delayed polls |
| Safe cancellation, sunk cost | `cancel_project` charges sunk cost; unplaced projects unreachable | `CancelOrders` and `CancelProduction` only | `CancelProject` mapping plus the pre-placement rule in section 3.4; release only proven-unspent authorization |
| Attack interruption | Frames can be destroyed; builders can die | No construction-aware reporting | Distinct terminal reasons for lost builder, destroyed frame, placement rejection, deadline and withdrawal |
| Completed ownership | The activated entity is an ordinary structure | A frame cannot be a Defend target | Resolve the completed entity, confirm owner, definition, position and activation, then issue Defend naming exactly that entity |
| Blockers and escalation | None | `MissionReport.blocker` exists for missions | A construction blocker vocabulary reported to the parent; no silent retry after an unknown ack |

## 5. Minimal vertical slice and exact files (proposal)

Agrees with ACH-1087: one owned constructor, one extractor, one selected legal site, first real income, then hand that exact extractor to an armed Defend until a fixed horizon. Everything below is new work for root's reservation; I have changed none of it.

| Step | Files | Tests |
| --- | --- | --- |
| 1 Pure outcome evidence | new `crates/ach-core/src/outpost_outcome.rs`, `crates/ach-core/tests/outpost_outcome.rs` | reject mismatched builder, project and asset ids; non-monotone spend; income before completion; distinguish live-unpowered, builder loss and no-build baseline |
| 2 Pure job state machine | new `crates/ach-core/src/outpost_job.rs` and tests | table-driven: duplicate, reordered and lost ack; placed then completed; partial cancel; builder and frame death; terminal deadline; no second project after an unknown ack |
| 3 Commands | `crates/ach-core/src/contracts.rs`, `crates/ach-minibar/src/commands.rs` | Build and CancelProject emission; one correlated Build per job; unplaced-cancel rule |
| 4 Observation supplement | `crates/ach-core/src/observation.rs`, `crates/ach-minibar/src/observation.rs` | owned-only facts; no enemy build facts; schema version bump |
| 5 Evidence and runner | `crates/ach-minibar/src/{runner,lib}.rs` | project events retained across polls; per-extractor income; episode-end finalization; late-placement deadline |
| 6 Scenarios | a new `tools/prepare-outpost-scenarios.py` generating the 12 pairs from the manifest | the manifest's validator plus a native smoke in root's window |

Steps 1 and 2 can be written and tested without registering anything in `lib.rs` if the test file includes the module source with `#[path]`; they would then depend only on the standard library and `serde`, and could be reviewed before root's window. I have not started them.

## 6. The curriculum specification

`examples/bar-outpost-curriculum/manifest.json` (generated and checked by the tool; 27 tests pass offline).

**Capability smoke** (development split only, seeds 882001 to 882012, no retries, no learning, 54 episodes: 12 pairs x 2 mirrors, three pairs carry a third scripted arm). Each case has a matched no-build control and starts with zero base income.

| Pair | Case | What it separates |
| --- | --- | --- |
| 1 | isolated legal node | complete, first income, constructor survives; no-build earns zero |
| 2 | near low yield versus far rich | travel, completion and income over one identical horizon |
| 3 | path blocked for the constructor | gap of 24 is narrower than the 27-unit body; explicit blocker, no invented waypoint |
| 4 | site occupied by own structure | clean rejection at issue time; no double reservation |
| 5 | overlapping nodes | first-authored node is reserved, the richer one earns the income; neighbours do not stack |
| 6 | snapping changes legality | marker 498 from the node, snapped point 502 away: insufficient metal |
| 7 | metal below cost | no Build, no reservation leak |
| 8 | energy-starved | energy, not metal, makes completion impossible before the 1,800-tick horizon (lower bound 2,433 ticks) |
| 9 | lost acknowledgment | protocol qualification with fault injection; no duplicate project |
| 10 | cancel at half progress | spend stays charged; only unspent authorization released |
| 11 | builder killed mid-build | orphan frame and spend visible; no income credit |
| 12 | completed then raided | the exact extractor is the protected asset; a surviving radar never substitutes |

**Six training families** (site and approach; establish income; build order; defend and reinforce; adapt or abandon; transfer) with parameter ranges, failure gates and predeclared seeds: learning 884101 to 884664 (64 per family), development 885101 to 885616 (16), held-out 886101 to 886616 (16). Layout families `open-flat` and `ridge-shelf` train and develop; `choke-approach` and `cliff-ring` are held out whole; held-out attack onset (2,400 to 3,600 ticks) is disjoint from the learning window (600 to 1,800). Seeds are disjoint across splits and absent from every JSON under `examples/`.

**Controls, caps, acceptance:** matched no-build control per case; the existing prebuilt Defend fixtures kept as labeled diagnostics; at most 9,000 ticks and 2,000 metal and 20,000 energy per episode; training native calls: 0. Metal, energy and every loss component stay separate; no scalar reward is declared; `forbidden` lists bank-balance-as-income, an invented metal-to-energy rate, build and cancel loops, overdefending, hidden attacker state and the constructor counted as armed support.

## 7. Things the tooling found

- **Snapping is not mirror-symmetric on ties.** A knife-edge case authored at exactly 500 units behaved differently on the mirrored side; the generator's validator rejected it. Pair 6 is now authored with residues chosen so both mirrors snap away from the node. Any scenario generator for the real episodes must validate the mirrored geometry, not mirror blindly.
- The seed range 880000 to 889999 is free: only 41 distinct seeds exist under `examples/` and none lies in it.
- The 54-episode count differs from ACH-1087's suggested 48 because pairs 2, 5 and 6 add scripted arms (two build-site options; a second extractor expected to be rejected; a marker case and its legal twin).

## 8. Unknowns and limits

- Nothing here was executed. Whether the engine accepts each authored site as written, and how long a native call takes, are unknown.
- The forward-looking costs (build seconds, draw rates) are nominal minimums from the catalog and the progress formula; travel, stalls and placement add to them.
- Attacker timings in pairs 11 and 12 are declared as intent ("about 300 ticks after placement"), not as scheduled orders; they need a scenario generator and a native check.
- Per-extractor income attribution, preview disclosure and the late-placement timeout are open design decisions for root, listed under `mechanics.missing`.
