# ACH-1221 Prepare typed rescue parent input and receipts

Status: DONE / ROOT ACCEPTED. Reviewed November3,2026.

Root source/build receipt: [ACH-1217](../../runs/ach-1217/build-receipt.json), SHA256 bc6d72fb63ec7c67e4a33ece2d5ed3850d886c9fa350fb0db376116f61f17e03.

Implement the next P2 slice of actual rescue runtime intake as a reviewable patch. Reuse the hardened rescue_ledger and checked receipt APIs, not the original Claude1213 stub assumptions. Parent responses need captured current full-cohort per-unit tokens, u64 roster identity, exact mission/parent, bounded evidence/expiry/review, explicit unknown-risk consent, original objective accounting and separately justified metal/energy constraints. Consume/deduplicate real parent input on Operations cadence; emit submitted/consumed/accepted/refused/committed/reset-ready/executed IDs truthfully. No DecisionEvent alone certifies application.

Base ../runs/ach-1217/frozen-source/ach. First implement supported Continue/parent-authorized same-cohort revision with real mission receipt/reset correlation; unsupported Release must refuse before mutation until a prepared atomic child/roster/lease transaction exists. Never remove units from the original Reach goal or infer abandonment from immobility. Keep mode default off. Add adversarial fresh/stale/wrong cohort/token/ticket/time, repeated feedback, absent parent, finite fallback and preserved original-goal tests. Report P3 child release as absent unless actually implemented and checked; do not claim P2 alone is operational rescue.

Shared rules: patch-only against the immutable ACH-1217 frozen source, never edit live Rust or frozen files. Root owns Cargo, native execution, index integration and activation. No World, preview, optimizer, training, old-budget reuse or source authority inferred from a passing stub. Provide exact base hashes, patch, adversarial tests, concise report and implementation limits. Read agent-board/AGENTS.md and the parent task first. The new root diagnostic window is separately bounded and grants you no native calls.

## Claim (2026-11-02)

NEW files only: agent-board/ACH-1221-rescue-parent.patch (unified diff against runs/ach-1217/frozen-source/ach, base hashes in the report) and agent-board/ACH-1221-report.md. No Cargo/preview/native/World/optimizer; checked by git apply --check and a plain-rustc build of the patched ach-core. Shared index row moved READY to IN PROGRESS only.


## November 3 independent execution review

Root is integrating the shared runtime/mod hooks; reviewer extracted the new parent module/tests and corrected four source issues: late complete ACKs executed after deadline; intake retained unbounded payloads; Raid/nonarrival orders could be revised; duplicate identity used only a64-bit Debug hash. Added tactics_gated(unit) for Applying/Barrier/quarantine, stronger default-off byte comparison and a live-bot pending/rejected-reset gating regression for root RED/GREEN. Fresh real-crate plain-rustc parent30 and ledger27 tests pass; final live-bot gate/Cargo result is root-owned and pending at this update. No price bypass: real default resource exposure still refuses. Assessment builder, cleanup and release remain absent.

[Per-ticket acceptance, implemented corrections and verification](../../runs/ach-board-20261103/rescue-review.md). Source acceptance is not native or tactical qualification.


## November 3 final independent source acceptance

Disposition: ACCEPTED for the bounded P2 delivery after independent corrections and root-authorized live P1/P2 integration. Actual-source plain-rustc checks pass421 tests, including33 parent,12 bot,13 evidence and15 withdrawal. Full legal content/current-prefix observation now replaces the roles/escalations fingerprint; exact source prices bind intake; real accepted OrderAck advances only its prepared revision; accepted evidence survives execution until review; cache clears on failed steps. Applying/Barrier/quarantine gates are enforced. Legacy unbound posting/reduced ACK refuses.

Default off; the bot refuses claimed executor flags and real priced offers remain UnsupportedConstraint. Release/child creation/atomic mission-roster application, native qualification and tactical benefit remain absent. Full-snapshot currency is deliberately conservative with no liveness claim. Root owns final Cargo/index/archive; none was changed by this reviewer. [Acceptance limits and exact live-source receipt](../../runs/ach-board-20261103/rescue-freshness/live-integration/README.md).


## Root acceptance

Root accepted the bounded P1/P2 runtime delivery with fresh complete captured evidence, current exact cohort/tokens/source prices, correlated mission/native cancel acknowledgments and pre-generation quarantine. Current Cargo core checks pass (375 tests across6 relevant targets), in addition to421 independent actual-source rustc checks. Host budget capability remains refused: real priced cohorts cannot bypass UnsupportedConstraint, and Release remains absent. No operational rescue or tactical benefit is claimed. Parent1044/1048 remain open. Full limits and evidence: runs/ach-board-20261103/rescue-freshness/live-integration/README.md.
