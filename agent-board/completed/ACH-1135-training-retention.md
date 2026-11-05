# ACH-1135 Long-run training and bounded history

Status: DONE. Owner: Codex root with focused helpers. User selected automatic
compaction with full-run pins; implementation and review are complete. No
extended training or existing-run cleanup was launched.

Delivered live consumed/stale experience retention, lossless retired-case
archives, completed managed history compaction, pin/unpin, exact old-run
preview/apply, validated learned-source selection, and a new bound prepared
profile. New sessions carry actor weights with fresh critic/Adam; exact frozen
session resume retains optimizer state and the original deadline.

- [User workflow](../../docs/TRAINING-STORAGE.md)
- [Accepted specification](../../design-docs/ACH-Training-Retention-Spec.md)
- [Implementation plan](../../design-docs/ACH-Training-Retention-Plan.md)
- [Results and limits](../../design-docs/ACH-Training-Retention-Results.md)
- [Execution ledger](ACH-1135-progress.md)
- [Independent source review](ACH-1135-code-review.md)
- [Native and preservation audit](../../runs/ach-1135/verification.json)
- [Old-run cleanup preview summary](../../runs/ach-1135/cleanup-summary.json)

Verification: 168 focused tests; two finite four-slot native smoke sessions,
including interruption and frozen exact resume; 128 old metadata/frozen-input
hash checks; new 24-hour readiness passes with October 28 pipeline 45. No failed
native jobs or disabled branches in the smoke sessions. The source review has no
remaining material finding. Old-run previews identify 18.537 GiB reclaimable but
remain unapplied. No native simulator/model arithmetic or shared Cargo-cache
changes, no production promotion, no commits. Root/helper source/native
reservations are released.

This qualifies the workflow, not day-scale strength or unconditional disk bounds.
Actual free-space and configured hard/history limits can still stop training.
