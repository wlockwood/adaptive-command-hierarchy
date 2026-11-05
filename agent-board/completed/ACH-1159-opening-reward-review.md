# ACH-1159 Opening reward and evidence review

Status: DONE. Owner: Codex review helper. Parent: [ACH-1136](ACH-1136-contested-opening.md).

Read-only independent review of the actual opening temporal metrics, casualty/source-cost channels, builder utilization and [ACH-1154](ACH-1154-opening-evidence-adapter.md) proposed conversion. Produce agent-board/ACH-1159-report.md. Work independently while the adapter is implemented. Identify explicit units/normalizers, energy-to-metal exchange assumptions, double counting of destroyed unfinished frames, horizon censoring, idle versus productive builder time, and the distinction between high energy overflow and useful early power. Do not invent a fitted reward from the current two selection pairs. Propose a small prospective scalar contract with a published component vector and feasibility gates; clearly mark all coefficients as proposals. Check whether the actual result schema contains every required quantity, and give exact refusal behavior for missing values. Cover full/compact equivalence and sampled/Teacher distinction. Recommend meaningful tests for the adapter and communicate findings on its task page.

No native calls, source changes, campaign edits or model selection. Existing opening cases are selection/smoke evidence, not held-out data. Preserve frozen evidence. This review does not authorize a new training campaign.

## Delivered 2026-10-29

Read-only source review: [ACH-1159-report.md](ACH-1159-report.md). Actual temporal AUC and casualty/job/builder schemas inspected; native generated acquisitions include reclaim; unassigned time differs from travel/assigned stall; casualty source-cost lookup can silently emit 0/0, so verified catalog binding is required for known-cost claims. Report proposes explicit nonfitted scalar/component/feasibility contracts, nonoverlapping finished-unit casualty versus unfinished abandoned-spend accounting, model-checked sampled old log probabilities, full/compact semantic parity, and refusal cases/tests.

Root clarification incorporated: complete finite-horizon runs can naturally have factory WIP. Propose mandatory `HorizonWorkPolicy::{RequireTerminal,AllowRecordedWip}` with contract identity, exact run-horizon gate in both modes, and WIP separately reported without abandoned penalty or invented completion. Strict-only initial adapter must disclose inability to consume ordinary continuous production. H is terminal only for an expressly finite-window objective; a truncated longer objective needs continuation/bootstrap evidence.

No source edits, Cargo, native calls, campaign/model changes, commits or test execution. Exhausted 8/8 native and 3/3 capture limits unchanged. Review remains open for root integration; current two selection pairs do not establish improvement.