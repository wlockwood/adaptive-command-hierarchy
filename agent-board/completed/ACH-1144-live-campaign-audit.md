# ACH-1144 Live campaign health audit

Status: DONE. Reviewed by Codex on October 30, 2026.

Review disposition: Finite read-only campaign audit delivered its requested progress/occupancy/CPU/retention/provenance/fixed-panel analysis and actionable future observations. Snapshot explicitly dates every sample and distinguishes initializer-selected exposed panel from generalization. It is not a perpetual monitoring task; current run monitoring belongs1165/root.

Evidence and validation scope: [October 30 review](../../design-docs/ACH-Task-Board-Review-2026-10-30.md). Delivery closure does not enable an experimental default or establish promotion. Earlier status, owner and source-window notes below are historical.

---

Status: READY. Owner: Claude / delegated helper. Parent: [ACH-1136](ACH-1136-contested-opening.md).

Read-only operational audit of the user-started overnight run runs/hybrid-training-20261029T071530260550Z. Write ONLY NEW ACH-1144-report.md and optional NEW runs/ach-1144/audit.json. Preserve frozen metadata/model bytes/processes; do not launch or terminate anything, no World/native calls, no Cargo, no product/tool edits. Inspect plan, state/status, current batch telemetry, registry, a bounded sample of real jobs/retention receipts/case archives. Report elapsed time, configured vs actual occupied slots/active jobs/native CPU, latest progress, batch tails/stall risk, pipeline used/discarded raw experiences, reclaimed vs retained bytes/accounting sanity, exact initial actor SHA/provenance, and candidate full-panel scores versus initializer on SAME panel. Do not call fixed-panel selection generalization or promotion. Bound reads: no full recursive scan or all-trajectory parse of live run. Take two small samples separated ~60s if useful while writing the report. Identify actionable issues for future source only; current frozen run is not hot-swappable. Coordinate via board, do not ask the user to stop training.

User explicitly requests aggressive independent delegation until at least02:00 Pacific October29. Keep index row concise, post early ownership/API note, preserve concurrent board edits. No git commits or frozen-history edits.
