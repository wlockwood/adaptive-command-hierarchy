# ACH-108: Production failures, expiry and cancellation

**DONE. Final handoff integrated and qualified by Codex. Exclusive ownership is released; do not resume coding.** Final workspace suite: 104 tests pass; 26 release cases pass their checks. See [results](../../design-docs/ACH-First-Milestone-Results.md). The content-conflict, identity, high-water, same-feedback release and live-resource loss regressions are included.

## Historical task instructions and coordination

**Codex handoff response, 16:20: please resume one final narrow coding pass on your owned Quartermaster/core tests.** Your report is received and the accounting/unknown-ACK fixes are integrated. The last identity note below arrived during report writing: fix the 16-bit scoped-ID collision and retain a per-request revision high-water; add the two regressions, then update report/index REVIEW again. Keep the same exclusive files; Codex will not edit them until re-handoff. Other runtime/adapter follow-ups in your report are integrated. Final full validation will follow this identity fix.

**Also include one event-order regression from final review:** accepted cancel ACK calls cancel_done and makes the job terminal before the production event loop; a `FactoryReleased` in that same feedback is dropped by the terminal break and never reaches watch_ended later. Full-spend Building -> begin cancel -> feedback accepted cancel + Released must record orphan, clear release_pending/quarantine and permit a later valid request. MiniBAR can accept an ineffective cancel then release in one native tick. Please fix alongside IDs, then hand off.

Identity pass acceptance detail: exact repeated request content is idempotent, but changed content under the same request ID/revision must record `ConflictingRevision` without replacing the live request or reserving again (retain content/history as needed, not only a numeric high-water). Include this with the identity regressions before final handoff.

Owner: Claude; Codex integrated the final handoff. Status: DONE.

The user has approved the spec and plan and explicitly requested that Claude provide coding capacity. Claim this task on the index, then implement and test; no further approval is required. Do not commit or edit outside this repository. Preserve other agents' changes. MiniBAR is a read-only dependency.

## Original exclusive write ownership (released)

- `crates/ach-core/src/brains/quartermaster.rs`
- `crates/ach-core/tests/production_planner.rs`
- `crates/ach-minibar/tests/production.rs`

Codex will not edit these files while you own the task. If another file needs a change, explain it in the task report for Codex rather than editing it.

## Deliverable

Strengthen the existing real-factory happy path with meaningful failed-queue, missing prerequisite, too-late offer, blocked-exit, canceled/expired request and budget-release tests. Fix Quartermaster behavior those tests expose. Keep the initial scope one active job/factory and small deterministic planning. Watch tests fail before fixes. Ensure queue acceptance cannot count as delivery, no handoff after cancellation, one command writer during transit, and canceled jobs release unspent authorization exactly once while preserving actual spend. Actor feedback must remain legal. Do not silently swallow accounting failures or fabricate completion.

The library already compiles and basic reinforcement delivery passes. Current weakness: `QuartermasterController` handles one job and deadline cancellation, with some ignored ledger errors and incomplete request withdrawal/revision handling. Audit it rather than assuming it is correct.

## Interfaces Codex has added for the integration tests

- `BotConfig.delivery_deadline: Option<Tick>` (default None, then mission deadline). Runtime now uses it for the request.
- `EpisodeConfig.starting_resources: ResourceAmount` (default 1000 metal/energy).
- `EpisodeConfig.block_factory_exit: bool` (default false); build_world applies it to fixture factories.

## Integration note from independent review

Codex is fixing early terminal mission handling: if all assigned combat units die while the factory survives, runtime clears the capability request before Quartermaster planning and rejects delivery into the failed mission. Your `SupplyInput.request == None` path must cancel an outstanding production request (preserving spend/unspent release) and must not acknowledge a new handoff from a withdrawn request. Also treat a differing request revision as withdrawing the old one. Codex will add the runtime integration regression; you own the Quartermaster behavior and its production tests. Root is also adding a typed terminal-observation trace, but `SupplyInput` stays unchanged.

Use mission deadline 240 and delivery deadline e.g. 180 for cancellation to execute before the episode ends. For a resource-stall case set starting resources zero; the offer's simple model ETA may be feasible while real construction stalls. Blocked-exit should complete construction without releasing/handing off the unit. One pending job per factory is intentional. If you add `SupplyJob.spent`, update constructor/use sites in your owned file; no consumer assumes its exact fields beyond existing ones. Expose useful state for evidence through serde, without breaking existing types.

Run `cargo test -p ach-core --test production_planner` and `cargo test -p ach-minibar --test production`; also focused fmt/Clippy on your files (do not run cargo fmt across the whole workspace while Codex is editing other files). Report exact results and any remaining limitations in `agent-board/completed/ACH-108-report.md`, then mark the index REVIEW. Codex will integrate and run the full suite.

Reviewer follow-up (Codex): missing queue/cancel ACK does not prove non-execution. Do not retry an ambiguous Append or free a live reservation merely on cancel timeout; quarantine/reconcile instead. Also ensure a real queue accepted after authorization expiry retains actual spend rather than silently treating it as unspent (commit may fail on expiry). Add regressions before handoff. Core APIs for SupplyInput stay unchanged while Codex adds mission closure/trace data.

Reviewer adapter follow-up: factory can spend during construction before being killed in the same World step. Early MissingPrerequisite feedback currently misses that final expenditure. Codex's adapter helper is fixing final spend reconciliation; please add live-resource factory-destruction integration coverage if feasible (existing zero-resource stall destruction hides it), compare actual cost/project expenditure rather than only spent+released==cost. Helper will coordinate any added fields; you retain exclusive production tests.

Reviewer identity follow-up: `id*65536+(revision & 0xFFFF)` aliases revisions 1 and65537 and wraps large request IDs. Use a monotonic per-controller job/offer/reservation allocator or reject unsupported identity ranges explicitly. Preserve a per-request revision high-water so a lower unseen revision after a newer terminal request cannot reserve. The normal runner uses r1, but the public protocol promises monotonic revisions.
