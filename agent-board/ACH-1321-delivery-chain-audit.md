# ACH-1321 Audit the Operations delivery and response chain

Status: REVIEW. Owner: Codex audit_1321. Priority: P1.

Claimed 2026-11-20. Source scope: tools/audit_operations_delivery.py, its focused tests, and portable fixtures.

Next action: review the offline verifier and wire the host evidence producer in ACH-1322. Eight focused Python tests and the portable CLI fixture pass. [Handoff](ACH-1321-report.md).

Blocking dependency: none for the verifier and fixtures. Coordinate the exact producer schema with ACH-1319/1320 before shared integration. Freeze that schema before the native comparison.

Own a new `tools/audit_operations_delivery.py`, its focused test module and small portable fixtures. The verifier consumes a registered case, source-bound trace and result receipts. Provide one compact report per case and matched deltas for objective outcomes, first useful effect time, losses, spend and mission churn. Record missing evidence as unknown or incomplete.

- Verify the causal order and exact identities from observed candidate through current objective and mission revision, request, admission, actual payment/production, full-generation product, release/handoff, arrival, native action or effect, mission report, and ensuing parent decision. Join on identities and lifecycle timestamps. A coincident tick alone cannot establish causation.
- Verify both objectives have live, authorized, capable participation in the same registered pressure window. Use engine-observed physical facts for evaluation. Do not introduce evaluator facts into the actor contract.
- Preserve failed, blocked and unlaunched cases with distinct dispositions. Adversarial fixtures reject mismatched source/manifest identities, omitted/truncated records, pre-Join fire, stale mission revisions, duplicate charge, late arrival represented as on time and a missing report-to-decision link.

Acceptance requires reproducible read-only results with checked-in fixtures, a bounded capture proposal for the exact required fields, and a reviewable integration handoff. No native launch belongs to this task.

Independent review 2026-11-21 (Codex review_1321): changes requested for report freshness and authoritative Join ownership evidence; see [review and reproductions](ACH-1321-independent-review-20261121.md). Retain REVIEW until resolved.
