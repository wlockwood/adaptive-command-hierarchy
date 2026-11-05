# ACH-1234 Bootstrap builder continuity and useful lookahead

Status: DONE / ROOT ACCEPTED. Owner: Claude; reviewed by Codex root November 3, 2026.

Report: [ACH-1234-report.md](ACH-1234-report.md). Helpers and 10 pure tests: `runs/ach-1234/`. Next action: root decides whether to take the P0 telemetry fields; the assist-versus-far-build gate (P1) stays specified and unactivated. No blocking dependency.

## Scope update after ACH-1236 delivery

Root has implemented and independently qualified the opt-in early economic gate; do not reimplement it or repeat its four spent calls. Start with design-docs/ACH-Bootstrap-Economic-Continuity-2026-11-03.md and the V2 raw audit. Review remaining useful-work policy: normal Warrior is 7.6 seconds later, stressed constructor 12.47 seconds later, despite earlier income and a faster stressed full roster. Analyze Build versus Assist/Repair/Reclaim and temporary priority stop conditions, source-price/time value and safe alternatives. New authorization ceiling/fragmentation work belongs to ACH-1237/1238. Deliver independent tradeoff findings/counterexamples and narrow follow-up proposal, offline only. The original gap analysis below is historical context.

The user notes that commander openings must keep useful queued work ready to avoid thinking gaps. The host already stores future build DAG steps; MiniBAR Build replaces a singleton task. Do not submit speculative native build FIFOs.

Frozen normal V3 source evidence: `runs/ach-refill-20261103/comparison-v3/normal-event/result/result.json`. The compact audited chronology is `runs/ach-side-learning-20261103/commander-handoff-audit.json`. Early mex/solar/wind/factory successor dispatch occurs on the predecessor's activation tick, so it is not a periodic-wake problem. After the last authored commander wind activates at 1776, the next economic build dispatches at 3240 (1464 ticks / 48.8 seconds). The parent records bootstrap_incomplete while utility records no_candidate or assist over_budget. Do not assume all of that gap is avoidable or all construction affordable.

Analyze how to keep a small, feasible reserve of useful commander jobs while factory/bootstrap production is unfinished. Distinguish economic building, assist, repair, reclaim, travel, resources, ownership, safety and mandatory prefix dependencies. Propose a narrow gate that preserves prepared mandatory jobs, streaming demand/priority, factory corridors and the parent's real authority. Consider an explicit per-builder prefix-ready boundary rather than waiting for every factory product; revalidate queued work immediately before dispatch. Define completion-to-next-useful-task delay independently of game/host wall time and count idle only when an actor-legal useful alternative exists.

Deliver a report with exact frozen witnesses, source paths, failure modes and minimal test/qualification plan. Analysis only; no Cargo, no native calls, no production edits and no reopening old budgets. ACH-1233 and ACH-1236 shared source claims are released; consult the parallel integration handoff for later owners. No optimizer or event-driven learning change. Claim on the board before work. Root will implement/review under a separate source window.

## Root acceptance

Original offline analysis scope accepted after source/evidence review and fresh pure tests. [Root decisions, unverified limits and implementation follow-ups](../../design-docs/ACH-Ready-Delivery-Review-2026-11-03.md). This is not activation, native qualification or promotion.
