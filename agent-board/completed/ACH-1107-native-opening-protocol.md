# ACH-1107: native construction protocol patch

Status: DONE. Reviewed by Codex on October 30, 2026.

Review disposition: Native protocol patch delivery is complete and current sibling source contains executor-correlated receipts, unplaced project cancellation, per-entity generation and canonical snapped building routing. Retained qualification documents account for original failures and later fixes.

Evidence and validation scope: [October 30 review](../../design-docs/ACH-Task-Board-Review-2026-10-30.md). Delivery closure does not enable an experimental default or establish promotion. Earlier status, owner and source-window notes below are historical.

---

Status: REVIEW / patch delivered. Owner GPT helper, coordinated by root under approved ACH-1104 design/plan. See [patch receipt and validation limits](ACH-1107-report.md).

Own only new `patches/minibar-opening-protocol.patch`, this task/report, and temporary copies under `runs/ach-1104/native-patch/`. Sibling MiniBAR is read-only for this helper. No Cargo or native episodes. Root applies and qualifies the patch with required filesystem permissions.

Deliver correlated BuildExecuted receipts, owned unplaced project-ID cancellation with final sunk spend receipt, opt-in per-entity actual generation evidence, and safe unreachable builder routing. Preserve source baseline hashes, existing serialization and numeric rejection codes. Keep generation telemetry off by default. Do not alter the running campaign or existing frozen fixtures.

Root owns `ach-minibar/tests/opening_native.rs` and the single build window. Coordinate interfaces in messages; exact API contract is in the implementation plan. Review current native source and existing consumers before introducing enum variants. See [plan](../../design-docs/ACH-Five-Minute-Opening-Plan.md).
