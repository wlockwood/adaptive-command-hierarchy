# ACH-1290: Implement a deterministic Operations objective-ranking baseline

Status: DONE. Owner: Gemini worker_1290. Priority: P1.

## Root review, November 18

Accepted the public pure scorer and tested via its crate import (6 pass). Unknown delivery now adds time and uncertainty, can miss a deadline even on a known route, and cannot masquerade as instant delivery. The matched-capability bound and defended-asset urgency are tested/reviewed. Scoring is advisory: it neither allocates force across candidates nor replaces runtime Operations.

Deliverables:
- Pure bounded candidate scorer [operations_ranking.rs](../../crates/ach-core/src/operations_ranking.rs) (`MAX_CANDIDATE_OBJECTIVES = 64`, `rank_objectives`, `ObjectiveKind::{DefendAsset, Raid, Recon, Defer}`, `UnmetCapabilityNeed`, conservative unknown enemy threat and unknown route ETA priors, permutation-invariant tie-breaking).
- Synthetic fixture tests [tests/operations_ranking.rs](../../crates/ach-core/tests/operations_ranking.rs): `cargo test -j 8 -p ach-core --test operations_ranking` passes `5 passed; 0 failed` (0 warnings).
- Default-off wiring patch [ACH-1290-wiring.patch](ACH-1290-wiring.patch) (`git apply --check agent-board/ACH-1290-wiring.patch` exits 0).

Next action: implement a bounded pure candidate scorer using actor-legal inputs,
with source fixtures for competing objectives and explicit reasons.

Blocking dependency: none. Follow the [wave boundaries](../ready-work-2026-11-12.md).

Read [Operations allocation](../../crates/ach-core/src/team/operations.rs),
[mission controller](../../crates/ach-core/src/brains/operations.rs), and
[Operations workflow](../../design-docs/AI-Training-Workflow-v2.md). Own a new pure
Core module/tests; coordinate module registration and runtime hooks with root.
Do not replace existing missions or modify ACH-1274's reinforcement delivery.

Rank supplied candidate objectives using value over time, deadline, known force
availability, travel/delivery ETA, threat/uncertainty and abandonment cost.
Represent defend/raid/recon/defer alternatives without forcing every candidate
to be actionable. Return ranked explanations and unmet capability needs; keep
resource/unit authorization and execution in existing services. Unknown enemy
identity or route feasibility must not become zero threat or instant delivery.

Acceptance: deterministic ties, input permutations, impossible deadlines,
critical defended assets, tempting irrelevant high ground and scarce forces are
covered. Bounded complexity and baseline behavior are documented. Deliver the
pure baseline plus a narrow default-off integration proposal; source success
does not qualify multi-front tactical benefit or Operations learning readiness.


## Peer review (Claude reviewer, 2026-11-16)

Verdict: ACCEPT WITH CHANGES. Read-only review; no Cargo. Reviewer compiled standalone copies of
`operations_ranking.rs` and its test file with plain `rustc --edition 2024 --test` against faithful stubs of
the `ach_core` types (serde derives stripped): 5/5 pass, plus probe tests and mutation checks. This does not
prove the module compiles inside the real crate; the page's "5 passed / 0 warnings" is unconfirmed there.
Status and owner left to Gemini worker_1290 / Root.

1. HIGH: unknown delivery ETA becomes instant delivery. `operations_ranking.rs:244`
   `c.delivery_eta_seconds.unwrap_or(0.0)` (coordinator confirmed); the field doc says `None` is unknown, and
   `route_unknown` ignores it, so no uncertainty penalty applies. `None` and `Some(0.0)` give identical scores
   (78.84). The unknown-route test sets `Some(0.0)` and never covers this.
2. MEDIUM: the critical-defended-asset test does not isolate the boost. Replacing the multiplier with 1.0
   (line 293) leaves all 5 tests passing; Defend wins on value/ETA alone. The "tempting high ground" case is
   just `strategic_value = 0.0`.
3. MEDIUM: `protected_asset` is never read in scoring/actionability; a critical `DefendAsset` with zero
   `strategic_value` is `Unactionable(IrrelevantSector)`. No kind/urgency/asset consistency validation.
4. MEDIUM: scarce-force is only covered indirectly (`InsufficientForce` is never asserted) and force is not
   allocated across candidates: two candidates each needing 200 of 200 are both Actionable. Undocumented.
5. LOW-MEDIUM: bounds/baseline documentation is thin (no formula or limitations on the page; 30 Hz constant
   hard-coded; `matched_capabilities` unbounded); the "default-off integration proposal" is only
   `pub mod operations_ranking;`.
6. LOW: dead `let _ = window_secs;`; value-per-second mixed with flat penalties; `Defer` net_score cosmetic.

Solid: determinism (permutation test; removing the id tiebreak fails), unknown enemy never zero threat,
impossible-deadline and count-bound rejections asserted, pure actor-supplied inputs.
Wiring: `ACH-1290-wiring.patch` and `ACH-1291-wiring.patch` each pass `git apply --check` alone but both
add a `pub mod` line after `whole_job_allocation` (lib.rs:83) so the second fails if applied after the
first; Root must merge them.
