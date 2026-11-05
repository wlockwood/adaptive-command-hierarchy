# ACH-1212 Prepare the reserve-delivery runtime transaction

Status: DONE / ROOT ACCEPTED NOVEMBER 3. Historical limits and results remain below.

Deliver a source-backed design and reviewable PATCH FILE, not applied Rust. Root owns the shared source/Cargo/native window. Work against immutable `runs/ach-1208/frozen-source-v4/ach/` source bytes; record base hashes. Put code/test changes in `agent-board/ACH-1212-runtime.patch` and rationale in `ACH-1212-report.md`. No Cargo, worktree mutation, native/preview/World, optimizer, activation, old artifact changes or budget use.

Read parent [ACH-1103](../ACH-1103-operations-pilot-followup.md), [reserve contract](../../design-docs/ACH-Reserve-Delivery-Contract.md), pure D1-D3 helpers and [handoff](../../runs/ach-1208/operations-handoff.md). Current pure source passes but `reserve_by_delivery_v1` is not live. Original132-call table is unregistered; old pilot budget is exhausted.

Implement the smallest complete D4 transaction in the patch: current coherent demand/J/P/H facts; joint staged roster/assignment/ledger admission with all IDs/revisions validated before mutation; pre-generation tactical/scout gating for pending delivery/reset units; actual epoch-bound command/reset/stop/cleanup acknowledgments; coherent compact lifecycle reporting. Reuse actual existing types/methods, not conceptual APIs. No repeated single-unit mutation plus poison flag described as atomic. Preserve failed/quarantined episodes, once-only phase keys and original mission truth. Unknown geometry/unsupported height guard cannot become authority.

Keep new mode default-off and refuse it unless all required runtime components exist. Include meaningful tests in the patch for stale delta/epoch, partial batch failure, duplicate demand/ACK, reset failure, no double participation, canceled/expired mission, full-cohort conservation and default legacy parity. Root will review/apply/compile separately; unexecuted tests must be labeled unexecuted. If a real prerequisite is absent, deliver the exact smallest missing primitive and explicit remaining integration rather than fabricating a complete path. Do not touch current factory-ingress code.

## Claim (2026-11-02)

NEW files only: agent-board/ACH-1212-runtime.patch (unified diff against runs/ach-1208/frozen-source-v4/ach, base hashes in the report) and agent-board/ACH-1212-report.md. No Cargo/preview/native/World/optimizer. Verification limited to git apply --check and, where the touched crate has no unavailable dependencies, plain rustc in the session scratchpad (not Cargo); anything not compiled will be labelled unexecuted. Index untouched; no factory-ingress edits; no duplication of the ACH-1213 rescue ledger.


## Root acceptance November3

[Individual current-source acceptance](../../runs/ach-board-20261103/integration-acceptance.md). Own delivery accepted with exact limits; unfinished parent/native/tactical gates stay open. No policy promotion or old allowance reuse.
