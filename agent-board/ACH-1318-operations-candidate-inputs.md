# ACH-1318 Actor-legal Operations candidate inputs

Status: IN PROGRESS. Owner: Claude pool-candidates. Priority: P1.

Claim (2026-11-20, user-directed, run alongside ACH-1317 on disjoint files): creating only `crates/ach-minibar/src/opening/operations_candidates.rs` (new, not mounted), `agent-board/ACH-1318-report.md`, `agent-board/ACH-1318-mount.patch` (narrow mount patch for root), and helpers under `runs/ach-1318/`. No edits to `mod.rs`, `operations.rs`, the ranker or any existing file. No Cargo, native, training, commit or push; verify with plain `rustc` and named test filters, root runs the Cargo filters.

Next action: build the read-only input projection for the existing [ranker](completed/ACH-1290-operations-objective-ranking.md). Read the [milestone](../docs/superpowers/plans/2026-11-20-operations-capability-delivery.md) and active candidate generation in [OpeningOperations](../crates/ach-minibar/src/opening/operations.rs).

Blocking dependency: none.

Own a new `crates/ach-minibar/src/opening/operations_candidates.rs` and its focused tests. Supply root a narrow mount/integration patch. The helper receives caller-owned observed assets/contacts, active operation bindings, public travel information, current Strategy intent, and known ready force or uncertainty. Hydrate the existing `RankingInput` and return the ranked candidates with stable, typed source bindings. Strategy priorities affect ranking through the current intent, and the ranker remains advisory to the owning Operations caller.

- Demonstrate Defend, Raid and defer/recon alternatives. An unidentified or merely remembered enemy can produce uncertainty or a scouting lead. A target-specific Raid requires current legally identified evidence accepted by the existing host.
- Keep candidate identity stable across enumeration order, repeated polls and fresh observations of the same entity. Preserve entity generation and objective kind. Report bounded omissions and uncertain required inputs explicitly.
- An actionable capability shortfall retains its exact objective/deadline context even when insufficient force makes immediate execution infeasible. Explicitly distinguish a producible missing capability from an illegal target or impossible deadline. This projection grants no spending, mission or transfer authority.

Acceptance uses checked-in cases for competing opportunities, missing force, unknown route/delivery facts, stale/anonymous contacts, changed Strategy priority, and permutation and hidden-world equivalence. Keep new mounts and shared Operations changes in ACH-1322.
