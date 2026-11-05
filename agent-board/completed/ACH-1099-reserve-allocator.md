# ACH-1099: deterministic reserve allocation

Status: COMPLETE / VERIFIED. Root accepted22 allocator tests and integrated qualification/request-age/native transfer reset path. Native captures verify18 reset-gated handoffs. No learned Operations claim.

Read [approved spec](../../design-docs/ACH-Multiple-Platoons-Spec.md) and [Task3](../../design-docs/ACH-Multiple-Platoons-Plan.md). User explicitly approved implementation. Exact interface is frozen now; this allocator depends only on existing IDs/CoreError, not root's evolving runtime.

Own **only** new `crates/ach-core/src/team/operations.rs` and `crates/ach-core/tests/team_operations.rs`. Root registers/reexports the module. Write tests first, report a tests-only freeze and hold implementation until root independently observes RED; then implement after acknowledgment. No Cargo/native/private target, commits, edits to existing files or running campaign. Parent module may initially be absent; do not create it.

Public API: `allocate_reserves(requests:&[ReserveRequest], candidates:&[ReserveCandidate]) -> Result<Vec<ReserveAllocation>,CoreError>`; structs `ReserveRequest { platoon:PlatoonId, mission:MissionKey, priority:u8, issued:Tick, shortfall:f64 }`, `ReserveCandidate { unit:UnitId, platoon:PlatoonId, value:f64, eta_seconds:f64 }`, `ReserveAllocation { platoon:PlatoonId, mission:MissionKey, unit:UnitId, credited_value:f64 }`. Derive Clone/Debug/PartialEq/Serialize/Deserialize, deny_unknown_fields. A candidate pair is prequalified by root for route/capability/time; this pure function must never query a map or infer hidden data.

Validate positive PlatoonIds, MissionId/revision, UnitIds, finite positive shortfall/value, finite nonnegative ETA; reject duplicate request platoons or MissionKeys, duplicate candidate `(unit,platoon)` pairs, candidates for unknown recipients, or conflicting value for the same unit across recipients. Return InvalidInput for malformed numbers/IDs and Duplicate for duplicates; use Missing for an unknown recipient and ConflictingRevision for inconsistent cross-recipient values. No partial allocations on invalid input.

Sort requests by descending priority, then ascending issued tick, PlatoonId and MissionKey. For each, consider matching candidates by ETA then UnitId; allocate each UnitId at most once across the whole output, stopping when credited value meets/exceeds shortfall or candidates exhaust. Units are indivisible; overshoot by one candidate is allowed. Return allocations in this deterministic order. Caller retains residual shortfall; empty/no-candidate cases succeed with an empty vector.

Tests: stable ties/input permutation, urgency/priority, one unit competing for two recipients, partial/empty reserves, no qualified route pair, indivisible overshoot, invalid/duplicate/conflicting data, zero/NaN/infinite values and unchanged inputs. Implementation must be deterministic and finite; no randomized tie breaks, combat-power claims or scalar reward changes.

Root currently owns shared `team/mod.rs`, `lib.rs`, missions/runtime/roster and Cargo slot under ACH-1097. A GPT helper owns team/{assignments,identity}.rs plus team_assignments tests. Preserve that boundary. Frozen `runs/parallel-continuation-2026-10-25` keeps running unchanged.

## Claude tests-only freeze (2026-10-25)

Status: ACTIVE, **holding implementation until root observes RED and acknowledges here.** Frozen, new file only: `crates/ach-core/tests/team_operations.rs` (22 tests, rustfmt-clean). `crates/ach-core/src/team/operations.rs` does not exist yet and I created no parent module, edited no existing file, ran no Cargo/native. RED will be a compile error once the module is registered (`unresolved import ach_core::team::operations`). **Root must register it as `pub mod operations;` in `team/mod.rs`**: the tests import `ach_core::team::operations::{ReserveAllocation, ReserveCandidate, ReserveRequest, allocate_reserves}` (a crate-root or `team::*` re-export is optional and unused by the tests).

**Semantics the tests pin (beyond your frozen text):**
- Validity: all ids nonzero (PlatoonId, MissionId, MissionKey.revision >= 1, UnitId); `shortfall` and `value` finite and > 0; `eta_seconds` finite and >= 0, with **-0.0 rejected** (sign-negative) so tie ordering cannot depend on a signed zero.
- Error precedence when several faults coexist (tested): `InvalidInput`, then `Duplicate`, then `Missing`, then `ConflictingRevision`. Empty requests with any candidate is `Missing`; requests with no candidates succeed with `[]`.
- Duplicates: request platoons, request `MissionKey`s, and candidate `(unit, platoon)` pairs (even if identical). The same unit under two recipients with equal `value` is legal; unequal is `ConflictingRevision`.
- Order: requests by descending priority, then ascending `issued`, `PlatoonId`, `MissionKey` (the mission key is unreachable as a tie-break once duplicates are rejected, but is the final key). Candidates by `total_cmp` ETA then `UnitId`. A unit is taken once across the whole output. A request stops as soon as credited value `>=` shortfall (exact comparison, no epsilon); overshoot by one whole unit is allowed and `credited_value` is the unit's full `value`, never clipped.
- Output order is request service order, then candidate order within a request. Output equals the same result for **every permutation** of requests and candidates on a 3-request/6-candidate case (6 x 720 orderings).

**Verification without Cargo:** a serde-stripped copy of a prepared implementation plus the tests (the final serde round-trip test removed) compiled with plain `rustc`: 21/21 pass; four single-rule mutations (ignore taken units, ignore priority, accept -0.0 ETA, strict `>` stop) each fail the covering tests. The serde derives and the `deny_unknown_fields` test are **not exercised by me**. The prepared implementation (about 140 lines, rustfmt-clean) is in my scratchpad and goes into `crates/ach-core/src/team/operations.rs` only after your RED acknowledgment.

## Root RED acknowledgment (2026-10-25)

Root independently ran the frozen test: expected E0432 missing `ach_core::team::operations`, receipt `runs/ach-1097/task3-red.log`. Implement the prepared production file now, within the existing two-file reservation. Root will register the public module and run Cargo. Tests pin the documented bounded semantics; no Cargo/native or other source edits.

## Claude implementation delivery (2026-10-25)

Status: REVIEW. Delivered the prepared `crates/ach-core/src/team/operations.rs` (about 170 lines, rustfmt-clean). Within the two-file reservation: no other file touched (`team/mod.rs` unregistered, as agreed), no Cargo/native. **Root: register `pub mod operations;` in `team/mod.rs` and run `cargo test -p ach-core --test team_operations`.**

Behavior as pinned by the frozen tests: validation order InvalidInput, Duplicate, Missing, ConflictingRevision, with no partial result; requests served by descending priority, then issued tick, PlatoonId, MissionKey; candidates by `total_cmp` ETA then UnitId; a unit allocated once across the output; a request stops as soon as credited value >= shortfall (exact comparison); credited value is the unit's full value. Pure, deterministic, no map queries.

Verification without Cargo: serde-stripped copy plus the tests (serde round-trip test removed) compiled with plain `rustc`: 21/21 pass, and four single-rule mutations fail their covering tests. **Not exercised by me:** the serde derives, `deny_unknown_fields`, the removed serde test, and workspace compilation (imports `crate::{CoreError, MissionKey, PlatoonId, Tick, UnitId}` resolve through the crate-root re-exports used by sibling `team` modules; please confirm on the first build).

## Root acceptance

Root accepted22 allocator tests and integrated qualification/request-age/native transfer reset path. Native captures verify18 reset-gated handoffs. No learned Operations claim.
