# ACH-1227 capability supply prototype

Status: SOURCE PROTOTYPE DELIVERED FOR ROOT REVIEW. [Patch](ACH-1227-capability-supply.patch), SHA256 `cb1c95e94bdf1ef890be36fcb73745b22ec0ca4d8d0b29f2c8f428c48ae2dacf`, against immutable `runs/ach-1226/frozen-source/ach`; receipt SHA256 `1f3825cfa0ca9e6ccd8c833abe63b0edcc3579fb5384410354bb9f737b1ff5f3` verified. No live Rust or frozen bytes were edited. All source/build scratch stayed in `runs/ach-board-20261103/staged-capability/` during root freeze. No Cargo, World, preview, native call, optimizer, campaign mutation or budget use.

## Delivered source

| Path in patch | Change |
| --- | --- |
| `crates/ach-core/src/capability_supply.rs` | NEW ~631 formatted lines: bounded pure typed capability-demand/offer advisor, deterministic joint shadow recommendations, current-input revalidation. |
| `crates/ach-core/tests/capability_supply.rs` | NEW 17 pure behavior tests, including actual shared ledger seam. |
| `crates/ach-core/src/budget.rs` | Six-line read-only original authorization lookup; base SHA256 `4a8c9df77e5cac494c0c960ac2b13b5fbd9931cef1dd50d0543e991d2c0d2411`. No accounting mutation or scheduling change. |

Root registers exactly `pub mod capability_supply;` in `crates/ach-core/src/lib.rs` after applying. Registration is deliberately outside the patch's shared ownership claim. Root can copy the staged module and use `capability_supply_integration_tests.rs` as the permanent integration test; the original `capability_supply_tests.rs` is only the standalone harness variant.

## API and behavior

`enumerate_supply(&SupplyContext, &[SupplyDemand]) -> SupplyReport` reads only legal `ActorSnapshot`, real `Roster` producer tokens, current Operations bindings, explicit host producer idle/busy/unknown facts, source-backed product prerequisite/capability/range metadata, the SAME shared `BudgetLedger`, original `Authorization`, current military-category remainder and existing `opening_policy::CashFlow`. `BudgetLedger::authorization` lets it reject missing/forged same-ID limit/expiry views rather than trusting a caller-supplied budget. No grants, reservations, production orders, job IDs or spend are emitted.

`SupplyDemand` retains request ID/revision, exact MissionKey, requester/epoch, original issued/expiry and authorization. It asks for unmet source value plus per-unit role, design health, firing range, mobility and explicit capability tags. Product prices/build work come directly from the legal snapshot profile and the product must appear in the actual owned active factory's build menu. Busy or unavailable host state, missing prerequisites and producer loss remain explicit. Missing prerequisite/capability metadata is Unknown; long range alone never becomes artillery or AA. Effect-specific range must be supplied for an effect-specific positive range requirement; a long ground gun cannot certify AA range.

The prototype offers homogeneous compositions of one through four Combat products, including partial source-value shortfall, capped at 256 quotes per request. It uses the current allocator's nominal `metal + energy/60` convention to describe demand fit, keeping health/range/mobility/capability separate. This is neither DPS valuation nor realized military usefulness. Cheaper alternatives are generated from source menus rather than a universal Pawn recipe. In the pure source example, 120M Rocket fails the 113.25M category remainder while 108M for two 54M Pawns fits; an artillery request still cannot receive those Pawns.

Requests rank by priority then stable ID. Alternatives are individually admissible; only a separate joint recommendation pass shares a shadow lifetime/category/stream pool and uses each factory at most once. Shadow accounting reserves/spends nothing and cannot grant delivery. Defer remains explicit even when alternatives exist. Bounded-input overflow fails closed; quote overflow discards the entire affected list rather than ranking a truncated menu.

`refresh_selection(context, current_request, original_request, key)` rechecks CURRENT ownership, menu, prerequisites, request/mission/revision, cancellation, expiry, category/ledger charge and streamed demand. Request content changes cannot silently reuse an offer. Original expiry is not renewed by polling. The typed `OfferKey` is an advisory identity, never a manufactured production JobId or ReservationId.

Nominal completion is continuous-power work completion at 30 ticks/second, separate from physical factory release, assembly, readiness and actual delivery (all explicitly None). Eight-second bounded streaming feasibility uses the EXISTING CashFlow and bounded_demand services, including already committed demand. A quote is not a calibrated prediction of sustained resource availability or arrival; completion at/after expiry is refused. No queued or completed product is credited as reinforcement.

## Verification

- `git apply --check --directory=runs/ach-board-20261103/staged-capability/patch-check agent-board/ACH-1227-capability-supply.patch` passes against untouched copies of the immutable base budget bytes; new file paths are absent before application.
- Built immutable ACH-1226 `ach-core` using plain rustc and read-only existing serde/serde_json rlibs, writing only staged outputs. Built a separate scratch copy with only the read-only getter and staged advisor plus scratch module registration. The real crate compiled. Two pre-existing warnings: unused `TerrainState::prefer`, unread `rescue_ledger::State::Retired` payload.
- Seventeen source-only tests pass against the frozen-base copy plus getter; final actual registered-module integration result is appended below. Original indivisible-fit regression first failed on the empty advisor. Additional completion-expiry and canceled-offer regressions failed before corrections; quote-bound regression failed before bounding. No source correctness claim comes from a World episode.
- Tests cover the indivisible budget example, exact artillery/role/design-health/range/speed refusal, AA-specific range uncertainty, separate metal/energy lifetime/category/stream shortage, income-versus-stock and committed demand, missing menu/prerequisites, unknown facts, busy/lost producers, stale mission/token/authority, competing requests and two factories sharing one allowance, original nonrenewing offer expiry/cancellation/revision, unknown/forged grants, stale quotes after a real competing ledger reservation, actual ledger unspent release exactly once, invalid inputs and bounded quote overflow.

## Integration limits and next source seam

This is an advisory military factory-product prototype, with no runtime activation. It does not construct economic buildings, make mixed-unit compositions, plan prerequisite technology chains, allocate constructors/build power, reorder or cancel real queued jobs, or replace the existing Quartermaster. The actual host remains the sole factory scheduler and retains final category admission, ordinary shared-ledger reservation/commit, stable job IDs and real spend/cancel/release reconciliation. No existing factory may receive a second scheduler.

Root's later adapter must build these demands from current Operations shortfalls and authoritative mission/request bindings; supply catalog capability/effect-range/prerequisite facts only when proven; read real existing job/queue busy state; and route the chosen quote through the existing host final gate. Missing source metadata must stay Unknown. No such live adapter was activated here, and the new API must not be called an executed replacement for the frozen fixed recipe. Preserve the frozen failed concurrency demonstration and all original cases. A separate future source/qualification contract is needed before any native comparison or delivery claim.


Final scratch registration check: the actual new module was registered in a COPY of immutable1226 ach-core, compiled with plain rustc, and the permanent integration-test form linked against that real patched crate passed all17 tests. Rustfmt checks on staged source/tests and scoped whitespace checks pass. Final patch SHA256: `cb1c95e94bdf1ef890be36fcb73745b22ec0ca4d8d0b29f2c8f428c48ae2dacf`. Root working crates remain unchanged by this worker.


Root review correction: matched zero MissionId, mission revision0 or requester0 bindings could previously offer supply. New adversarial test was RED; explicit identity checks and ActorSnapshot.validate now reject these and malformed source profiles before any offer. All18 standalone pure tests pass against the frozen1226+getter library. Updated patch SHA256 `fd10ad65e06e04710c8c2fba7123a21d6d42c8552b8a4567cdeb65eb6a6dc596`; this supersedes the earlier17-test patch hash. No live Rust changed.
