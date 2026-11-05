# ACH-1227 Feasible capability supply alternatives

Status: DONE / ROOT ACCEPTED. Reviewed November 3, 2026.

The new scripted Strategy now enforces real admission caps and consumes Operations shortfalls, but its Quartermaster continuation remains a fixed recipe. Read [native analysis](../../runs/ach-1226/demo-analysis-final-v1.md), [architecture review](../../design-docs/ACH-Upper-Layers-Architecture-Review.md), and both original V2 documents. In the frozen stress cases the next120M Rocket is blocked with113.25M remaining military allowance, despite151M uncommitted lifetime authority. A54M Pawn may fit, but the recipe/dependency chain cannot offer it. All Raid contexts stay empty while defensive units remain leased.

Prepare a bounded design and PATCH ONLY against immutable runs/ach-1226/frozen-source/ach (receipt1f3825cfa0ca9e6ccd8c833abe63b0edcc3579fb5384410354bb9f737b1ff5f3). No liveRust, Cargo, World, preview, native call, optimizer or campaign mutation. Root owns review/integration/registration. No new budget or retune of recorded cases.

Implement the smallest deterministic, actor-legal capability-demand/offer prototype: Operations expresses mission-key-bound unmet value and required role/stat constraints; Quartermaster enumerates feasible products/compositions from actual owned producer menus, prerequisites, source prices/build work, category/lifetime authority and streamed demand. Return alternatives, explicit unknown/unavailable and a defer outcome. Do not silently substitute a Pawn for a request that needs artillery or anti-air. No hardcoded universal unit recipe or DPS-only valuation; public capability/health/range/mobility facts must remain distinct from realized usefulness.

Forecast factory completion separately from release, assembly, current readiness and actual delivery. Missing route/application evidence stays unknown; do not fabricate delivery ETA or count queued products as reinforcement. Stable request/revision/job identities, shared ledger conservation, cancellation/expiry, nonrenewing priority and exactly-once release must match existing authority. No second economy scheduler may control the same factory.

Deliver explicit API/file claims first, then source-only prototype/pure tests prepared for root registration. Cover indivisible fits, insufficient metal versus energy, wrong role, unavailable menu/prerequisite, producer busy/lost, multiple competing requests, stale authority, canceled offers and no positive delivery claim. Existing frozen cases are development evidence, not a sealed training set. Do not activate a new policy or promote anything. Keep scope small enough for an independent source review.


## Codex source claim, November 3, 2026

Root delegated the bounded pure prototype after checking this ticket was unclaimed. Own NEW staged `runs/ach-board-20261103/staged-capability/capability_supply.rs` and `capability_supply_tests.rs`, `ACH-1227-report.md`, `ACH-1227-capability-supply.patch` and [design](../../runs/ach-board-20261103/capability-supply-design.md). No live Rust during root source freeze; root registers/integrates. API: typed mission/request/revision/authority-bound demand, readonly legal producer/menu/prerequisite/capability/funding views, bounded deterministic alternatives and joint shadow recommendation, current-input selection revalidation. Existing host retains every job, scheduler, reservation, spend and cancellation/release action. No Cargo/World/native/training.


## Codex delivery, November 3, 2026

Source prototype and [report](ACH-1227-report.md) / [patch](ACH-1227-capability-supply.patch) delivered for root review, staged outside live crates during root freeze. Pure advisor enumerates legal bounded combat-product alternatives, role/stat/effect-specific capability constraints, actual producer/menu/prerequisite facts and shared lifetime/category/stream checks; it returns defer/unknown and deterministic shadow recommendations. Read-only original-grant getter rejects missing/drifted authority. Existing host keeps all jobs, scheduling, actual reservations/spending/cancellation and release. No production policy activated; release/assembly/ready/delivery stay unknown. Seventeen pure tests pass against a copy of immutable1226 source plus the getter. Root owns module registration/current crate checks, integration and any new native budget.


## Root acceptance, November 3

Root accepted the bounded pure advisor after reading the implementation and tests, correcting zero mission/request identities, and running the actual current Cargo capability_supply target (18 tests PASS in frozen V2). Alternatives use actual menus, source prices/work, role and effect-specific range, prerequisites, shared authority and cash; joint recommendations share one shadow budget. It does not reserve, emit or certify delivery. The new host adapter and useful concurrency remain separately open under ACH-1226; this ticket's prototype scope is complete. No training policy promoted.
