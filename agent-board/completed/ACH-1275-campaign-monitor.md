# ACH-1275: Explain live campaign progress without changing it

## Root acceptance, November 13

Accepted after 27 source tests and a read-only observation of the completed
overnight campaign. Terminal state, zero workers and the instruction to review
final evidence match the verified authority. No campaign bytes changed.
See [overnight review](../../docs/OVERNIGHT-TRAINING-2026-11-13.md).
No remaining review or integration is required for this standalone monitor.
Future pause-field compatibility remains part of ACH-1277.

## Original delivery and handoff

Status: DONE / ROOT REVIEWED. Owner: Claude board_1275. Priority: P1.

Claim (new files only): `tools/watch_resilient_training.py`, `tools/test_watch_resilient_training.py`, `agent-board/ACH-1275-report.md`.

Next action: inspect the resilient status, heartbeat and journal schemas; build
a read-only terminal monitor with JSON output and portable synthetic tests.

Blocking dependency: none. Follow the [wave boundaries](../ready-work-2026-11-12.md).

The old repeated “no change” message did not distinguish completed work from a
stalled controller. Report campaign/lane state, committed updates and episodes,
charged allowance, active versus reserved workers, last real progress, recovery,
next action, absolute cutoffs and final-pair completeness. Missing/stale data is
unknown; do not infer CPU utilization from worker occupancy or timestamps.

Read [scheduler](../../tools/resilient_training_scheduler.py),
[guardian](../../tools/resilient_training_guardian.py), and
[operator documentation](../../docs/UNATTENDED-TRAINING.md). Own new
`tools/watch_resilient_training.py` and its test. Do not edit scheduler/control
code. Include a single-snapshot mode, bounded polling, meaningful change output,
and an optional quiet interval. Never launch, kill, repair or compact anything.

Acceptance: fixtures cover active, explicitly paused when represented, stale,
recovering, failed, terminal and incomplete-final states; counters remain
distinct; observing a directory leaves all source bytes unchanged. Output names
an actionable next check rather than claiming training is healthy from a fresh
heartbeat alone. Deliver usage and sample fixture output.

## Delivery (Nov 13)

Delivered `tools/watch_resilient_training.py`, `tools/test_watch_resilient_training.py` and
[report](ACH-1275-report.md) (usage, schema notes, sample output). Coordinator reran
`python -B -m unittest test_watch_resilient_training` from `tools/`: 27 tests OK.
New files only; scheduler/control code untouched. Synthetic fixtures only; no real
run directory was read. Source test, not training health.

Unverified: pause field names (`paused: true` / `control_state: "paused"`) are
assumed until ACH-1277 defines them; trainer `activity.json` field names come from
scheduler reads, not a full Rust writer audit; freshness uses wall-clock `utc`.

**Next action:** Root review and acceptance; reconcile pause field names when ACH-1277 lands.
**Blocking dependency:** Root review.
