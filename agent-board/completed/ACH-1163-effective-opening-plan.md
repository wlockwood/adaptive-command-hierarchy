# ACH-1163 Expose and validate the effective opening plan

Status: DONE. Owner: Codex. Reviewed and delivered October 30, 2026.

Delivery: Shared pure preparation, runtime binding and preview are reviewed and verified; physical pilot qualification remains a separate task.

This is the current review disposition. Earlier status, owner and source-window notes below are historical; preserve frozen evidence and obtain a new bounded contract before additional native work.

---

Status: READY. Owner: Codex. Parent: [ACH-1150](ACH-1150-pressure-diagnosis.md).

The frozen pressure fixture's declared plan differed materially from execution: energy adaptation changed generators and siting, rolling_bootstrap removed later planned extractors and aliased dependencies (advancing the planned LLT), and builder_work appended combat production. The original not_created outcome is valid. Add a pure shared preparation/preview boundary so experiments can freeze the effective plan before any episode, rather than infer it from input JSON.

Inspect the actual preparation path before choosing the smallest API. Factor/reuse existing transformations; do not duplicate them in Python. Preview should expose per-side effective jobs and dependencies, energy/wind choices, optional production augmentation and a versioned transform receipt bound to original config/catalog/public map. Provide a read-only command/preflight path without World construction, simulation ticks or engine mutation. The execution path must consume the same prepared result, with tests proving equivalence rather than a second approximate implementation.

Tests: constant high wind/no wind, later extractor removal and exact dependency alias, discretionary production on/off, unique planned LLT identity and dependencies, source input drift, no missing producer/cycle and unchanged ordinary default behavior. A fixture can then preregister uniqueness/order/count invariants and refuse before launch when transforms violate them. Do not retune or relabel the original frozen case, inflate units, add hidden sensors or claim the future fixture creates actual pressure without separate qualification. One coordinated Cargo owner, existing ach-809 target -j2; no native budget on this task, no live campaign/frozen source edits. Shared runner edits must be narrowly claimed before starting.

Root source window October 30: owns new opening/preparation.rs, opening/mod.rs, preparation binding in opening/runner.rs and ach-runner/src/bin/ach-opening.rs. Shared Cargo target ach-809 -j2, no cold build, no commits/resets. Claude owns1164guard,1023safe-campaign,1093profiling and1104newhidden-worldtests; source changes must stay scoped. Existing campaigns are stopped; all frozen inputs/results remain immutable.

Claude partial work: no source or board-row change made; read-only analysis only. Stood down on root's reservation. Notes for the implementer: [ACH-1163-claude-notes.md](ACH-1163-claude-notes.md).

## Delivered October 30

The shared pure preparation/preview implementation and all required static regressions pass; independent review fixes were re-reviewed with no remaining preparation finding. See [delivery report](ACH-1163-report.md) and [results](../../design-docs/ACH-Opening-Preparation-Results.md). Production consumes the same immutable object. Native qualification remains separate on1162; binding is assigned1167. No native calls, training, promotion or commit. This task is complete and ready for the completed folder.
