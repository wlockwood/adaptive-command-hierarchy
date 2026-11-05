# ACH-1213 Prepare a bounded rescue-decision ledger

Status: DONE / ROOT ACCEPTED NOVEMBER 3. Historical limits and results remain below.

Deliver a design plus reviewable PATCH FILE against immutable `runs/ach-1208/frozen-source-v4/ach/`. Do not apply source, run Cargo/preview/native/World/optimizer, expand config defaults or consume an old budget. Write `agent-board/ACH-1213-rescue.patch` and `ACH-1213-report.md`, with exact base hashes and unexecuted test status.

Read [ACH-1044](ACH-1044-rescue-policy.md), [corrected integration design](../../design-docs/ACH-Rescue-Runtime-Integration.md), existing schema1 `team/rescue.rs`, new pure `rescue_authority.rs`, and the source-backed [review](../../runs/ach-1195/review-rescue-integration.md). Current runtime intake, child creation and release transaction remain absent. Do not silently call schema1 a v2 implementation.

Prepare P1 only: typed bounded ledger/decision protocol with u64 roster identity, per-unit captured token/epoch/recipient, fresh evidence and mission expiry; phase-specific exactly-once authorization/effect receipts; failure tombstones and genuinely new offers; finite pending/review/accepted/effect bounds; current evidence even while accepted; full-cohort resource accounting. Unsupported metal or energy constraints fail explicitly. Original roster obligation/history and released-child outcome stay distinct; reduced-roster arrival cannot manufacture original success.

No runtime wiring or named-child transfer is supplied by this patch. Define its actual prepared-transaction interface without duplicating ACH-1212 reserve ownership code or claiming opening-only APIs create arbitrary children. Test patch should cover redelivery, stale authority, rejection/expiry, repeated effect, changed owner, unsupported budgets, bounded memory, partial cohort and unchanged original outcome. If authority APIs disagree, report the exact mismatch rather than inventing alias fields. Parent/task-board changes are root-owned; update only this page and report.

## Claim (2026-11-02)

NEW files only: agent-board/ACH-1213-rescue.patch (a unified diff against runs/ach-1208/frozen-source-v5/ach, with base hashes), agent-board/ACH-1213-report.md. No Cargo/preview/native/World; the patch is checked only by patch --dry-run against the frozen bytes and a syntax-only parse; its tests are UNEXECUTED until root applies and compiles. Shared index untouched.


## November 3 independent execution review

Reviewed the actual hardened live ledger rather than relying on the original stub patch. Fresh plain-rustc real-crate library tests pass27 ledger cases, including complete ticket matching, checked currency, immutable original scope and128-member bounds. No further ledger edit was needed. This accepts the bounded pure P1 deliverable; parent1044 child/runtime/physical qualification gates remain open. Root owns final integrated Cargo disposition.

[Per-ticket acceptance, implemented corrections and verification](../../runs/ach-board-20261103/rescue-review.md). Source acceptance is not native or tactical qualification.


## Root acceptance November3

[Individual current-source acceptance](../../runs/ach-board-20261103/integration-acceptance.md). Own delivery accepted with exact limits; unfinished parent/native/tactical gates stay open. No policy promotion or old allowance reuse.
