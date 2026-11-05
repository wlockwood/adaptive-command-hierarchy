# ACH-1223 report: typed passive witnesses for factory station and ingress decisions, as one patch

Status: delivered for review. One patch against the immutable ACH-1217 frozen v2 source, [ACH-1223-ingress-witness.patch](ACH-1223-ingress-witness.patch) (82,681 bytes, sha256 `f9eb49527d63b9f91e90d8782eb71145d4134ffab5524edc6930bd9b4ba4306d`), against `runs/ach-1217/frozen-source-v2/ach` (receipt `3364b25269b3764269bbb1dee3f467e8d08b7818d2167f78393d7f225561858d`; pre-patch file hashes below match the frozen record for `runner.rs` and `release_trace.rs`). Nothing was applied to the repository or to a frozen tree. No Cargo, World, preview, native process, optimizer, training or budget was used. The exact-file list below was fixed by the patch; it was not posted on the task page before implementation, which the task asked for.

## What the evidence could not say, and what the patch records
The v1 diagnosis and the supplemental schema-2 result show unit 4294967336 repeatedly formation/unplaced while tangent to an inactive factory product. The straight lower bound to its 256-unit final leash is 1002.984, under the 1024 ingress cap, so the cap cannot be blamed from distance alone. Neither the trace nor source replay could tell candidate rejection, ingress failure and travel hold apart.

The patch records, for each platoon unit at each execution, the existing decision as typed facts. It changes no control path: the same single `route_with_constraints` call, the same candidate order, masks, thresholds, ownership and commands.

| Question | Where the answer now lives |
|---|---|
| Was the unit even in the ingress population? | `NotIngressUnit` with `EligibilityFacts`: positioning allowed, hold/defend kind, platoon engagement focus, unit in engagement set, held, combat role, quiet destination intent, explicit assignment, lane unit, continuing cohort, cohort cap. One boolean per existing predicate term. |
| Was it eligible? | `NotEligible { refusal }`: the first failing term of `eligible`, in source order (15 causes; `eligible_checked`, with `eligible` now a thin `.ok()`). |
| No final point? | `NoCandidate { unplaced }`: the allocator selected none. |
| Route refused? | `IngressRefused { refusal }`: the precise `plan` return (24 causes, including `RouteQueryFailed(NoRoute or SearchLimit)`, `RouteLengthOverCap`, `RouteExpansionBound`, `TravelTimeExceedsAuthority`, `SourceLaneNotFound`). |
| Travel hold? | `TravelHold`: the existing terrain pass had already held the unit; no route query is claimed. |
| No proposal? | `NoProposal { command }` for a roster member with no destination CombatIntent, naming the command kind only if some proposal names the unit. A batch-level `entry` also says `RepositionNotPermitted` or `NoMoverProposals` when positioning never ran. |
| Path length and cap | `RouteFacts`: `measured_length` of the route the single query returned (accepted or not), `length_cap` 1024, `straight_distance`, `expanded`, `waypoints`, `error`, `accepted`. A failed query leaves length unknown. |
| Was the cap involved in a failed search? | `EdgeRefusals` counts, inside the one query, edge-predicate rejections by first failing term (illegal for mission, displacement over cap, lane transit, body guard). These are counts, not a cause; the report below says so. |
| Parent movement authority vs final leash | Separate fields: `ParentAuthority` (mission region, StayWithin regions bounded to 4, reposition/formation permissions, deadline/expiry, proposal validity) and `final_leash` (asset position, radius 256). |
| Identity | Every witness carries unit, owner, epoch, MissionKey, tick, proposal id, position, `source_lane_factory` and an `unknown` list. |

Shape: a new default-off `BotConfig::ingress_witness_capture` (omitted from the wire when false) makes the runtime emit a separate `ingress_witness` event beside, not inside, `combat_positioning`; `PositioningReport` is untouched. The minibar trace reads that event into a new optional `DecisionContext::ingress_batch_recorded`, only for related units, and drops a witness whose owner/epoch/mission is not the current unit's (`stale_dropped`, plus an `unavailable` note). `capture_release_trace` turns the flag on through `OpeningOperations::with_ingress_witness_capture` (a builder, because `OpeningOperationsConfig` is built by literal in three test files). The event also opens a retained execution scope, so a witness survives the 15-tick cadence by the same rule the phase and waypoints already use. Release-trace schema stays 2; the new field is optional and absent when empty.

## Verification, and exactly what it is
Plain `rustc` 1.95 edition 2024 against prebuilt serde/serde_json rlibs, the frozen v2 engine built from source, not Cargo. All numbers are from the byte-exact applied tree.
- ach-core lib: **295 pass** (278 existing, 17 new). Sixteen new tests in `factory_release_witness_tests.rs` and one runtime-level test in `guard_runtime_tests.rs`. `ach-minibar` `opening::runner::release_trace` tests: **32 pass** (25 existing, 7 new). One new `ach-minibar` integration test in `tests/opening_operations.rs` passes, run by name.
- The new tests cover: every eligibility return; plan refusals before the query (no query claimed) and after it (measured length kept); a **1514-unit measured path against a 333-unit straight line** (`RouteLengthOverCap`); a failed search with unknown length and nonzero displacement-cap rejections; all-blocked terrain; `NoCandidate`, `NotIngressUnit` (held, assignment, targeted, terminal, wrong kind), `NoProposal`, both batch entries; owner/epoch/mission/tick identity following the actual proposal; a revised mission; **off versus on produces identical commands, reports, guards and cohorts, including the second cadence and capsule-exit continuation**; the off wire has no witness key; bounded output (64 witnesses, 4 StayWithin regions, drops counted); one `route_with_constraints` call site in the source file; runtime emits the event only when enabled and changes no other event or command; trace-side matching, stale drops, unknown schema, binding loss, parent-only fallback.
- Mutation check (plain rustc): 18 core mutants, 11 trace (one a double mutant), 3 operations. All killed except: the **TravelHold** label (M14, no test reaches it, see limits), the **runner opt-in line** (O03, needs a World-driven run), and two trace mutants (T06, T10) that each remove only one of two redundant unit filters; removing both together is killed. One mutant, capture changing cohort retention (M11), initially survived, and two scope tests (T07, T09) did not isolate their branch; each got a better test and is now killed. Mutant M05 first failed to build and was rerun correctly.
- `git apply --check` and a real apply onto a fresh copy succeed and are byte-identical to the verified trees **only with `git -c core.autocrlf=false apply -p1`**. With this machine's `core.autocrlf=true` the four LF-ending files (`factory_release_ingress.rs`, `guard_runtime_tests.rs`, `operations.rs`, `release_trace.rs`) come out CRLF; content is equal, so root may prefer to apply with autocrlf off.

## Limits, honestly
1. **No attribution of the 1024 cap.** `route_with_constraints` runs a cardinal and possibly a diagonal pass; `refused_edges` aggregates both. A failed query with `displacement_over_cap > 0` shows that cap fired at least once during the search, not that it made the result NoRoute. Only `RouteLengthOverCap` with a measured length is a direct statement about the cap.
2. **TravelHold is source-reachable but not exercised.** An ingress unit has no engagement focus, so the combat-transit hold path cannot apply; only the terrain pass can set it. Building that fixture needs a terrain-positioning scenario, not attempted. The arm is a plain match on the existing hold set.
3. `NoProposal` reports that no destination CombatIntent reached this positioner. It does not say the unit was held, scouting or reassigned upstream; those stay unknown.
4. The roster is the runtime's `members` for this platoon. A unit in another platoon is not witnessed here, and a unit absent from the roster is neither witnessed nor assumed absent.
5. Each witness is roughly 2 KB of JSON; a full 64-witness batch at the 15-tick cadence is the largest the trace ever retains per scope, and the existing row/byte ceilings still apply.
6. Plan-only reasons that need the engine (physical collision, native application) stay out of scope, as in the v1 diagnosis.

## Not executed
Cargo of any kind; any World, native run, preview or fixture-bundle run; `ach-runner` or `ach-train`; any `ach-minibar` test that builds a World; the other ach-minibar integration tests (only the one added test was run). A compact reproduction needs a NEW root contract, source freeze and native allowance. No tactical fix, benefit or attribution of the cap is implied.

## Files and base hashes
| Path | Change | Base sha256 (first 8) |
|---|---|---|
| `ach-core/src/factory_release_witness.rs` | NEW: types, bounds, batch | n/a |
| `ach-core/src/factory_release_witness_tests.rs` | NEW: 16 tests | n/a |
| `ach-core/src/factory_release_ingress.rs` | `eligible_checked`, `plan` returns typed refusal and fills `RouteFacts`, `source_lane` extracted | `90d45a2f` |
| `ach-core/src/combat_positioning.rs` | opt-in capture, witness assembly, test module declared, `tests` made `pub(crate)` | `ef19e740` |
| `ach-core/src/runtime.rs` | `ingress_witness_capture` flag, roster, `ingress_witness` event | `cc9a1e07` |
| `ach-core/src/lib.rs` | `pub mod factory_release_witness;` | `8fb438a6` |
| `ach-core/src/guard_runtime_tests.rs` | one runtime test | `d3e6587c` |
| `ach-minibar/src/opening/release_trace.rs` | `IngressBatchFact`, parsing, matching, 7 tests | `6fceb328` |
| `ach-minibar/src/opening/operations.rs` | `with_ingress_witness_capture`, platoon setting | `5207e079` |
| `ach-minibar/src/opening/runner.rs` | opt-in from `capture_release_trace` | `e5219431` |
| `ach-minibar/tests/opening_operations.rs` | one opt-in test | `b442219c` |

Overlap: root-owned `runtime.rs` and `combat_positioning.rs` are touched at a few anchors each; hunks use `-U1` context. The release-trace hashes match the root-handed `6fceb328`/`e5219431`, so this patch is against the schema-2 repair bytes.
