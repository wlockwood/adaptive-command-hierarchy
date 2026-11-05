# ACH-1237 Actor-legal strategic authorization renewal

Status: DONE / ROOT ACCEPTED. Owner: Claude; reviewed by Codex root November 3, 2026.

Report: [ACH-1237-report.md](ACH-1237-report.md). Pure model and 12 tests: `runs/ach-1237/`. Next action: root decides findings R1-R3 and the gross-versus-net question before freezing the ACH-1239 build; no blocking dependency.

Root implementation ACH-1239 now selects paid-plus-clipped-own-stock backing, preserving the original grant through paired guarded amendments. Review that design independently rather than duplicating source implementation; especially critique refund/reclaim/cancel conservation, same-tick native paid/stock/capacity, and the full-BAR observation mapping. Scope stays offline; root is proceeding without waiting.

ACH-1236's early economy delivers actual additional income; later spending is limited by the experimental lifetime authorization. Read design-docs/ACH-Bootstrap-Economic-Continuity-2026-11-03.md and runs/ach-bootstrap-economy-20261103/remaining-spend-ceiling.json. Near horizon the treatments hold 1350 metal with only 31/58 metal lifetime headroom. This is evidence of a ceiling, not permission to reset it or assume every idle tick has a useful alternative.

Design the smallest opt-in funding protocol for a growing economy: actor-legal observed income/stock feedback, source attribution, unique/monotone receipts, reclaim/refund/overflow distinction, persistent spent/held amounts, expiry and bounded authorization extensions. Inspect BudgetLedger and StrategicController: both currently treat the original ceiling as fixed; any new protocol must explicitly revise that contract instead of passing a forged lifetime_used or silently granting/resetting budgets. Explain which native facts are own-side actor-legal in MiniBAR and which full-BAR callbacks would supply them. No referee income, predicted wind income sold as realized income, duplicate credits or unsupported resource conversion.

Deliver a proposal checked against Hierarchical-Brains-v2.md and AI-Training-Workflow-v2.md, a concrete API/data-flow sketch, adversarial pure-test plan and a small prospective qualification design. Keep policy permission distinct from actual metal/energy cash: a root ceiling may intentionally constrain spending even when stocks exist. Contrast income-funded monotone amendments with a large fixed ceiling and per-epoch grants, including source/cancellation accounting and unresolved jobs.

Analysis only; no production edits, Cargo, native/preview calls, optimizer or campaign launch. Existing four ACH-1236 calls and all historical budgets are spent/closed. Root owns future implementation and registration. Claim the row first; write only a report and optional pure prototype under runs/ach-1237. Coordinate with ACH-1238, which separately studies category fragmentation within an unchanged total ceiling.

## Root acceptance

Original offline analysis scope accepted after source/evidence review and fresh pure tests. [Root decisions, unverified limits and implementation follow-ups](../../design-docs/ACH-Ready-Delivery-Review-2026-11-03.md). This is not activation, native qualification or promotion.
