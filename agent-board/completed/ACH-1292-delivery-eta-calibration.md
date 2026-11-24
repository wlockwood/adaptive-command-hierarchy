# ACH-1292: Measure capability-delivery forecasts against realized events

Status: DONE / ROOT REVIEWED. Owner: Claude board_1292. Priority: P2.

## Root closure, November 13

Accepted after independent identity/censoring review and three red-to-green repairs. All 66 portable tests pass. This is an offline synthetic-schema diagnostic; no Native trace exporter or real-log forecast accuracy is claimed.

Root review-wave verification: **284 Python tests and 15 pure Rust source tests
pass**. The Rust tests construct no World. This closes a source/tool delivery,
not Native qualification, useful learning, promotion or a new simulation allowance.

Next action: none for this accepted delivery. Future integration or experiments
remain outside its reviewed source scope. Blocking dependency: none.

## Earlier delivery and review history

Delivered (new files only): `tools/analyze_delivery_forecasts.py` (schema `ach-delivery-forecast-events-v1`),
`tools/test_analyze_delivery_forecasts.py`, `agent-board/ACH-1292-report.md`. Coordinator reran
`python -B -m unittest test_analyze_delivery_forecasts` from `tools/`: 63 tests OK. Agent-reported (not rerun):
14 throwaway mutations all caught. Credit requires a joined `combat_ready_ack`/`delivery_ack`; nanoframe
completion, factory exit, allocation intent and bare `job_end: delivered` are uncredited; unknown stages are
censored, never zero. Outputs go through `tools/report_output.py` (ACH-1305), whose publish step needs Windows
handles (one test skipped elsewhere).

Limits: NO real logs were read, and none can be yet - the native team trace carries no offered ETAs or
composition, so an exporter from native traces / `CapabilitySupplyReport` to the fixture schema is a separate
follow-up. Batch stages use the latest unit's time; same-tick ties earn no credit; cancel without a stated
reason before deadline is "unknown".

Next action: root review; decide whether to open an exporter/trace-extension ticket. Blocking dependency: root review.

Claim (new files only): `tools/analyze_delivery_forecasts.py`, `tools/test_analyze_delivery_forecasts.py`,
`agent-board/ACH-1292-report.md`.

Next action: implement an offline forecast/event joiner with synthetic
request/revision/build/release/join timelines and censored examples.

Blocking dependency: none. Follow the [wave boundaries](../ready-work-2026-11-12.md).

Own new `tools/analyze_delivery_forecasts.py` and tests. Read
[capability offers](../../crates/ach-core/src/capability_supply.rs),
[Quartermaster jobs](../../crates/ach-core/src/brains/quartermaster.rs), and
[team input traces](../../crates/ach-minibar/src/team_input_trace.rs).

Keep offered composition/cost/build ETA/release ETA/combat-ready ETA distinct.
Join using stable request/revision/job/unit identities, never spatial proximity
or a definition string alone. Report forecast error, deadline success, refusal,
cancellation, casualties, delivery gaps and missing observations. Do not count
a completed nanoframe, factory exit or allocation intent as an acknowledged
combat-ready reinforcement.

Acceptance: late release, reused unit IDs/generations, superseded requests,
interrupted captures, impossible commitments and no-realized-outcome cases are
tested. Produce per-stage errors and censored counts instead of scoring unknown
as zero. No calibration model, threshold tuning, recapture or native run is
needed; actual current logs may be analyzed read-only after fixture validation.


## Independent acceptance (Codex review_queue_20261113, November 13)

Accepted for archival at offline synthetic-schema tool scope. Independently inspected stable identity
joins, generation/collision handling, acknowledgment-only credit, per-stage errors, censoring, cost
separation and protected report output. Baseline 63 tests passed; three new regressions reproduced
oversized-line input-cap bypass, unreported composition multiplicity excess and malformed-record
false deadline misses. Narrow Python repairs pass all 66 tests. No real logs, Native episodes,
calibration or training occurred. The native trace/CapabilitySupplyReport exporter is still absent;
this completed diagnostic does not claim real-data adapter compatibility or measured forecast accuracy.
