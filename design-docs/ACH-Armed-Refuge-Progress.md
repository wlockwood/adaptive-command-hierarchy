# ACH-1205: armed refuge selection and bounded progress recovery (design)

Written for: the root reviewer who will assign implementation and register any budget. Status: design only. No source, Cargo, World, native process, optimizer, frozen artifact or budget was touched, and no new fixture file was added: `tools/test_armed_support.py` already has 18 tests pinning the validator semantics this design depends on (radar marker, role label, unknown weapon facts, exact boundary, partial-disk union unknown, station certificates), and a second Python model of a Rust selector would only test itself. The executable checks are specified as Rust and pure tests for the implementer (section 8).

Read for this document: [ACH-1048-report.md](../agent-board/ACH-1048-report.md) sections 6 and 7, the ACH-1048 root review, `runs/ach-1195/review-operations-scale.md`, `tools/armed_support.py`, `crates/ach-core/src/observation.rs`, `brains/orderly_withdrawal.rs`, `brains/sync_approach.rs`, `build_priority.rs`, `combat_positioning.rs`, `terrain_navigation.rs` (escape ring), `brains/operations.rs`, and [ACH-Rescue-Runtime-Integration.md](ACH-Rescue-Runtime-Integration.md) (ACH-1204), whose revision and ack rules this design reuses.

## 1. What is already done, and what this contract is for

| Item | State | Consequence here |
|---|---|---|
| ACH-1081 static-body whole-segment geometry, ACH-1080 optional terrain navigator | delivered, default Off | Route legality is queried through the navigator; no new geometry. |
| ACH-1181 / ACH-1192 bounded escape ring | delivered for exactly two triggers: an unreleased inactive body, and a stationary Builder-role body within spacing + 48 | The recovery ladder reuses this mechanism and its two classes. It does **not** extend to active Combat peers. |
| Multi-platoon ownership (ACH-1097/1099) | delivered | A unit can be owned by another platoon or reserve. That is an ownership mechanism, not available relief. |
| ACH-1047 `armed_support.py` | delivered, offline | The only existing definition of "armed, with nominal ground coverage". |
| Autonomous refuge choice | **open** | Part A. |
| General per-unit stall detection and bounded recovery | **open** | Part B. |
| Original 1046 raw trajectories | absent | No claim in this document depends on them. The 663.8 / 730 / 882 / 2,718 figures stay report-derived history. |

Nothing below says that a refuge, a recovery move or a progress rule is operationally good. It specifies interfaces and falsifiable tests.

## 2. Facts the design must respect (read at the cited paths)

1. **Operations today uses an authored destination.** `OperationsController::order` writes `o.rally = c.rally` and, for Withdraw, a `Reach` region centered on `c.rally` (`brains/operations.rs`). Nothing chooses among friendlies.
2. **`UnitRole::Structure` does not mean armed.** The enum comment covers "a radar tower, or an armed static defense" (`observation.rs`). Role alone cannot certify support, which matches ACH-1047's rule.
3. **The Rust profile cannot certify eligibility by itself.** `UnitProfile` has `range`, `damage` and `combat.nominal_dps`, with "zero values mean unknown for legacy profiles". It has no per-weapon `paralyzer`, `interceptor`, `only_target_categories`, `manual_fire` or `stockpile` facts, which `armed_support.py::_weapon_fact` needs to reject EMP, interceptors, air-only mounts and readiness-gated weapons. A positive `nominal_dps` is therefore only **unknown eligibility** on the Rust side.
4. **Name collision to avoid.** `combat_positioning::terrain_refuges` means high-ground cover positions for movers, not friendly support. New types use the prefix `ArmedRefuge` and no existing name is reused.
5. **Progress watchdogs exist but are narrow.** (a) `orderly_withdrawal.rs`: protected unit only, `STALL_TICKS = 90`, `PROGRESS_DISTANCE = 12.0`, emits `WithdrawalEscalation::ProtectedStalled`, which authorizes nothing. (b) `sync_approach.rs`: cohort pacing, a unit whose ETA does not fall by 0.5 s over 6 s is excluded from pacing (`stalled` set); it takes no recovery action. (c) `build_priority.rs`: `NO_PROGRESS_TICKS = 90` for builder leases. (d) `combat_positioning::blocked_units` means "unplaced in the formation allocation", not stalled in motion. No generic `StalledUnit` exists.
6. **Active-peer spacing is intentional.** ACH-1181/1192 left dense active Combat peers under the original spacing protection; `spacing_wait` for them is correct behavior, not a defect.
7. **Rescue and refuge are different decisions.** ACH-1204's ledger decides whether named survivors are *released*. A refuge decision changes only *where the same mission goes*. They must not be fused into one step.

## 3. Part A: armed refuge selection (typed assessment, parent-applied)

### 3.1 Candidate eligibility ladder (pure, actor-legal)
A candidate is an own unit (`Structure` or `Combat`) that is alive and active, on the mission's side, and **not** in the withdrawing roster (a unit cannot support itself; same rule as the validator). Eligibility is a three-valued status with reasons, reusing `armed_support.py` semantics exactly:
- **Eligible**: at least one weapon that is direct-HP, non-paralyzer, non-interceptor, positive damage/range/reload/burst/projectiles, not manual/stockpile, not air/sub-only. Ranges are the weapon ranges.
- **Rejected** (never a refuge): explicitly unarmed, zero damage, paralyzer or interceptor only, air/sub-only, not friendly, inactive or dead, withdrawing unit, duplicate identity.
- **Unknown**: any missing or invalid fact; never treated as zero and never as armed.

**Fact source (decision D2).** Because of fact 3, the runtime must not re-derive eligibility from `nominal_dps`. Recommended: an offline, hash-pinned **`ArmedDefinitionTable`** (definition -> `Eligible{ranges} | Rejected{reason} | Unknown{reason}`) produced by the existing Python logic over the pinned catalog and loaded as typed config; the Rust assessor only looks definitions up. Alternative (larger, adapter-visible): add the per-weapon booleans to the profile payload. Until one exists, every candidate is `Unknown` and the assessor reports `no_useful_support: FactsMissing`; it never guesses.

### 3.2 Static defense versus mobile relief
- **Static defense** (`Structure`, never given movement orders per the role comment): a fixed disk. Fully assessable now.
- **Mobile relief** (`Combat` outside the withdrawing roster): a *moving* disk with an owner and an ETA, available only through an explicit Operations transfer (the allocator in `team/operations.rs`, which ACH-1195's O1/O2 jobs are still scoping). Phase 1 lists such units as `NotAvailable{owner}` and **never counts their coverage**. A relief unit becomes a candidate only after the ownership/delivery contract exists, then with `eta` and `owner` fields and coverage evaluated at its arrival position, not its current one. This keeps the document honest about ACH-1048's gap: independent mobile relief ownership is not implemented, so no result may describe a fixture structure as mobile relief.

### 3.3 Coverage, route, capacity, exposure
For each Eligible candidate and each target disk (the arrival disk, the entry point on the approach side, and any declared assembly stations):
- **Coverage**: `Covered` only when one eligible weapon disk analytically contains the whole disk (`distance + radius <= reach`). `Uncovered` when a witness point is outside every disk **and** no unknown candidate exists. Otherwise `Unknown`. A union of partial disks never certifies coverage (same conservative rule as `_coverage`). Record the margin `reach - distance - radius`.
- **Route**: `KnownClear | Blocked | Unknown`, from the public map plus own occupancy through the existing navigator (ACH-1081 static bodies, own bodies as reservations). No new router and no GridRouter change. If terrain is not enabled the answer is `Unknown`.
- **Capacity**: stations that fit inside the covered region at the configured spacing versus `needed = roster size`; derived from the configured spacing and body radii, not from the 1/6/12/18/25 table in the 1048 report (that table is arithmetic for spacing 96, kept only as a cross-check).
- **Exposure**: always `Unknown` today (no calibrated model exists). It is attached to every candidate and every recommendation verbatim.

### 3.4 Output and decision boundary
```text
ArmedRefugeAssessment {          // schema 1, pure data
  mission: MissionKey, roster_revision: u64,      // u64: never narrowed (see ACH-1204 finding 1)
  observed_at, evidence_expires: Tick,
  candidates: [ { id, kind: Static | Mobile{owner, eta}, status, reasons,
                  coverage_arrival, coverage_entry, stations: [..],
                  route, capacity: {fits, needed}, exposure: Unknown, margin } ],
  recommended: Option<candidate id>,
  no_useful_support: Option<NoArmedFriendly | ArmedButUncovered | CapacityInsufficient
                           | RouteBlocked | FactsMissing>,
}
```
`recommended` requires `Covered` arrival and entry, `KnownClear` route, sufficient capacity. `exposure: Unknown` does **not** block a recommendation (otherwise it would always block, since no model exists) but is reported with it and the parent decides (decision D1). If nothing qualifies, `no_useful_support` carries the first failing reason in the fixed order above, and the **authored rally stays in force**: Operations emits the reason explicitly rather than silently continuing, and a Withdraw with no useful support is a decision for the parent (continue, change doctrine, or request relief), never a quiet execution failure. Nominal range certifies geometry only; the output states "no fire, survival or arrival is implied".

### 3.5 Applying a choice: a destination revision, nothing more
Operations turns a recommendation into a new revision of the **same mission** (rally and `Reach` region moved), through the normal acknowledged path, `MissionBook::apply`, with `revision.checked_add(1)` (never the unchecked `+= 1` at `brains/operations.rs:56`), and only after a fresh assessment in the same step. It does not move units directly, does not create a child mission, and is never combined with an ACH-1204 release in one step (a release changes the roster; a refuge change must see the post-release roster, so it is re-assessed afterward).

### 3.6 Reassessment and hysteresis (no flip-flop)
Reassess on cadence and immediately when a candidate is destroyed or disabled. Switch only when the current choice is invalid (dead, inactive, now `Uncovered`/`Blocked`) **or** a challenger's margin exceeds the current margin by `switch_margin` and at least `min_dwell_ticks` have passed since the last switch; at most `max_switches` per mission (then the last valid choice stays). All three are validated config constants declared before any run; proposed starting values (margin 48 world units, dwell 180 ticks, 3 switches) are not measured.

## 4. Part B: minimal progress evidence and finite recovery

### 4.1 Evidence (legal data only, no behavior change)
New pure `ProgressWatch` fed once per decision tick from the actor snapshot and the controller's own issued commands. Per own mobile Combat unit with an active move command it keeps `(anchor position, anchor tick, goal, last distance-to-goal)` and emits `StallEvidence { unit, since, goal, displacement, goal_distance_reduction, touching: [TouchingBody{id, role, active, class}], intentional_hold: Option<HoldReason> }`.
- **Stalled** when, with no intentional hold, the unit is outside the arrival tolerance and over at least `W` ticks both its net displacement is below `D` **and** its remaining distance to the goal fell by less than `D`. To stay consistent with the existing watchdog the proposed constants are `W = 90` ticks and `D = 12.0` (the `orderly_withdrawal` values). They are declared now and are not tuned on any single case (the 1048 instruction).
- **Intentional holds are not stalls**: formation/sync hold, `spacing_wait` against an active peer, pending native reset, transfer in progress, arrived, mission terminal. The clock restarts when the hold ends (as `sync_approach` restarts).
- **Touching class** (bodies within contact distance plus margin): `OwnStructure` (armed or not), `OwnInactiveBody` (the ACH-1181 class), `OwnStationaryBuilder` (the ACH-1192 class), `OwnActiveCombatPeer`, `StaticTerrainOrUnknown`. The class decides what is allowed (4.2).
- Output goes to a new additive report field and the platoon status (`blocker: stalled_unit`), absent when the feature is off. It is evidence and an escalation request, **never** release authority (ACH-1044/1204: a stall alone grants nothing).

### 4.2 Finite ladder (per unit, per goal)
1. **Observe** (stage 0): the detector above; nothing is commanded.
2. **Re-issue once** (stage 1): re-send the original destination so the router replans from the current pose. One attempt.
3. **Bounded clearing move** (stage 2), allowed only for the classes `OwnStructure`, `OwnInactiveBody`, `OwnStationaryBuilder`: reuse the existing escape-ring generator (16 directions x 16/32/48) to pick one short move with the **full physical contact distance** to the blocker and a legal segment (ACH-1081). At most **2** clearing moves per unit per goal, cooldown `W` between attempts.
4. **Alternate station** (stage 3): if the unit's assigned station is itself blocked, request one alternative legal station in the mission's allowed region from the platoon (a request, not a teleport). One attempt.
5. **Abandon the attempt** (stage 4): after the caps, or `3 W` (270 ticks) since the first detection, whichever first, the unit holds position, the evidence is escalated to Operations as `StalledUnit{unit, since, touching, attempts}`, and recovery for that goal is closed. The unit is neither sacrificed nor silently dropped; whether to release it belongs to the ACH-1204 path.
6. **Closing conditions at any stage**: arrival, goal change, mission revision, token/epoch change (reassigned), unit dead.

**Invariant (required test): `OwnActiveCombatPeer` and `StaticTerrainOrUnknown` blockers never produce a clearing move.** Active-peer spacing protection is not disabled, relaxed or bypassed by this contract; such a stall is reported and bounded by stage 4 only.

### 4.3 What this does not claim
It does not repair the sibling MiniBAR GridRouter's 16-unit-cell clearance arithmetic (explicitly out of scope: no sibling edit), does not provide a World-layer order timeout (that is engine-side and needs a separate decision), and does not show that the original ACH-1046 stall class is fixed; with the raw captures gone, the stall must be **re-created prospectively** (section 7).

## 5. Source ownership and file claims (exact, proposed)

ACH-1202 owns `terrain_navigation.rs`, "runtime config only", the generic runner compact transport and its own tests. ACH-1204's plan (see its design) owns `team/rescue*.rs`, the ledger, and its wiring in `team/runtime.rs` and `brains/operations.rs`. This plan is disjoint from all of that for P0-P2, with one sequenced dependency noted.

| Phase | File | Change |
|---|---|---|
| P0 | NEW `tools/export_armed_definition_table.py` + NEW `tools/test_export_armed_definition_table.py` | Offline exporter reusing `armed_support._weapon_fact`; `armed_support.py` itself is **not** edited. Deterministic, hash-pinned output. |
| P1 | NEW `crates/ach-core/src/armed_refuge.rs`, NEW `crates/ach-core/tests/armed_refuge.rs` | Pure types and `assess(...)`; hysteresis state as a small pure struct. |
| P1 | NEW `crates/ach-core/src/progress_watch.rs`, NEW `crates/ach-core/tests/progress_watch.rs` | Pure detector and evidence types. |
| P1 | `crates/ach-core/src/lib.rs` | Two `mod` lines (shared one-line edit; check no concurrent claim). |
| P2 | `crates/ach-core/src/brains/operations.rs` | Destination revision from a recommendation, with `checked_add`. **Sequence after ACH-1204 P2**, which also edits this file. |
| P2 | `crates/ach-core/src/team/runtime.rs` | Feed `ProgressWatch`, carry the assessment input. **Sequence after ACH-1204 P2.** |
| P3 | `crates/ach-core/src/terrain_navigation.rs` | Expose the existing escape-ring generator to the ladder. **Only after ACH-1202 is delivered**; until then stage 2 is not implementable and the ladder ships through stage 1 and stage 4 (evidence and escalation only). |

Not touched: `crates/ach-minibar/**`, opening guard logic, `protected_sites.rs`, `contracts.rs`, `missions.rs`, `team/rescue*.rs`, the sibling MiniBAR router, any frozen input. Cargo for any phase uses the shared lock, `--release`, `-j2`, and named `--test` filters only.

## 6. Reuse and interaction with other contracts
- Roster revisions are `u64` in every new type (ACH-1204 finding 1); no `as u32`.
- A stalled unit is released only through ACH-1204's ledger with a parent directive; this contract supplies `StalledUnit` as an escalation input and nothing more.
- Mobile relief (3.2) waits for the delivery/ownership contract (ACH-1195 O2) and the allocator input (O1). It is deliberately not designed here.

## 7. Prospective qualification cells (proposals; root registers any budget; none authorized)
All cells require their pure prerequisites to pass first and must declare pass/fail thresholds in a hashed spec **before** any call. No native run is authorized by this document.

- **Pure first (no native)**: exporter output for covered / partial-coverage / unarmed-structure / radar-only / paralyzer-only / air-only / manual-fire definitions; assessor reason order; hysteresis with a scripted destroy-and-recover sequence; detector on scripted position traces (stall, intentional hold, oscillation, arrival, reassignment); ladder caps and the active-peer no-clearing-move invariant; feature-off byte identity.
- **Cell C1, own-structure stall reconstruction** (replaces the absent 1046 raw evidence): one Combat unit, one own structure whose footprint blocks the straight route to the rally, fixed seed, arms feature-off and feature-on. Declared in advance: the off arm must itself show the stall (otherwise the cell is `uninterpretable`, never retried); the on arm must arrive, or hold at stage 4 with the `StalledUnit` record, within `3 W` plus travel time. Proposal: 2 arms x 2 seeds = 4 calls, 0 captures, 1 optional capture of one pair.
- **Cell C2, active-peer control**: a dense active Combat cluster; the feature-on arm must show **no** clearing move and `spacing_wait` unchanged. 2 calls.
- **Cell C3, refuge choice**: two armed structures (one covering the arrival disk, one not) must select the covering one; a map with only an unarmed building and a radar must return `no_useful_support` and keep the authored rally. 3 calls (one per layout).
Total proposal: at most 9 calls, 1 capture, one child process, no retries, free-space floor and wall cap declared by root. Nothing here is a measured expectation.

## 8. Test plan the implementer must satisfy (pure)
Exporter: each Rejected/Unknown reason maps to the same status as `armed_support.py` on the same definition (cross-check against that module's own output, not a copy of its rules). Assessor: radar-only and factory-only rejected; unknown eligibility never recommended; partial and union coverage `Unknown`; boundary exact; withdrawing unit excluded; mobile relief `NotAvailable` and uncounted; each `no_useful_support` reason in order; capacity from spacing; destroyed candidate reassessed the same cadence; no switch inside `min_dwell_ticks`, none beyond `max_switches`; off mode byte-identical. Detector/ladder: stall only with no hold; oscillation counted as no progress only if both displacement and goal-distance tests fail; each touching class mapped; at most 2 clearing moves; `3 W` bound closes recovery; closing conditions; active-peer and unknown blockers never move; `StalledUnit` carries attempts; no release authority emitted.

## 9. Decisions for root and what I did not establish
**D1** may unknown exposure accompany a recommendation (recommended) or block it. **D2** offline `ArmedDefinitionTable` config (recommended) versus extending the profile payload. **D3** accept the proposed `W`, `D`, `switch_margin`, `min_dwell_ticks`, `max_switches` as declared constants, or specify others now; none was measured. **D4** whether a World-layer order timeout is wanted at all (needs sibling-engine ownership; not assumed here).

Not established: whether the adapter discloses enough static-body and own-occupancy facts for `route` to be `KnownClear` outside the terrain navigator; whether the snapshot's `OwnUnit.range` is the maximum weapon range or the first (it is not per-weapon either way); how a stage-3 alternate-station request enters the platoon API (I did not read `HierarchyBot`); and the real frequency of the stall class on the current default configuration, which only a prospective cell can measure. No claim here is a safety, competence or learning result.

## Codex takeover correction and implemented pure slice, November 2, 2026

Revision-2 armed-refuge selection remains a proposal pending the source-backed weapon-fact/export path, actual current health/readiness, route guard/body checks and bounded application adapter. `UnitRole::Structure`, nominal DPS alone and an arbitrary unarmed building are never sufficient eligibility. No table/exporter/armed-refuge selector or mission destination change was implemented by this takeover. Unknown route authority cannot be repaired by a default guard; full current terrain/body/constraint checks and source-backed weapon range remain required before recommending a destination.

NEW `crates/ach-core/src/progress_watch.rs` implements the smallest independent P1 evidence slice, with four focused tests in `tests/progress_watch.rs`. `ProgressWatch::observe(ProgressSample)` consumes legal observed position, exact mission/unit/token, goal, arrival tolerance and current movement/hold facts. It uses W90 and D12; real displacement or goal reduction starts a fresh observation window. Formation, active-peer spacing, reset, transfer, arrived and terminal holds clear the active clock. Same/nonmonotone ticks, invalid positions/tolerance and tick-overflow refuse before state mutation. A stalled window emits evidence once until actual progress, scope change or hold; command/ACK cadence cannot reset it.

The watch emits **no recovery commands**, classifies no touching body, and authorizes no release. The finite recovery ladder remains future work. Its abandoned-at-3W branch must eventually use an acknowledged native stop/clear barrier, not merely omit a future command: native Move persists. Active-peer spacing remains fully protected. No existing ACH-1081/1181/1192 geometry, builder escape or ACH-1202 navigator source was edited. Runtime feeding, reports, full recovery, armed support choice and prospectively recreated native cells are unimplemented. No qualification budget is opened.
