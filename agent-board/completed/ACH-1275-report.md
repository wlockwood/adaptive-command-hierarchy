# ACH-1275 report: read-only resilient campaign monitor

Root accepted November 13 after 27 tests and a read-only real terminal
campaign observation. See [overnight review](../../docs/OVERNIGHT-TRAINING-2026-11-13.md).
The original pre-acceptance delivery record follows.

Status: delivered for review (source and synthetic tests only). Author: Claude board_1275.
Task page: [ACH-1275](ACH-1275-campaign-monitor.md). Wave rules: [ready-work-2026-11-12](../ready-work-2026-11-12.md).

This is not a training result, a health qualification, or permission to start training.
No real campaign, run directory, PID, Cargo, native or optimizer process was touched.

## Files written (new only)

- `tools/watch_resilient_training.py` - the monitor (Python 3 stdlib, no writes, no locks, no process probing).
- `tools/test_watch_resilient_training.py` - 27 tests, temp directories and synthetic fixtures only.
- `agent-board/ACH-1275-report.md` - this report.

Nothing else was edited (scheduler/guardian/state/process code, task page and index untouched).

## Usage

```powershell
# one snapshot, human text
python -B tools/watch_resilient_training.py --campaign E:/ach/runs/resilient-<stamp>
# one snapshot, JSON
python -B tools/watch_resilient_training.py --campaign <dir> --json
# newest campaign under the configured runs root (tools/ach_data_paths.py: ACH_DATA_ROOT /
# .ach-storage.json); never a hardcoded drive. --runs-root overrides the root.
python -B tools/watch_resilient_training.py --latest --json
# bounded polling: 20 polls, 60 s apart; print only meaningful changes, plus a one-line
# "unchanged" notice at most every 600 s. JSON mode emits one compact object per line.
python -B tools/watch_resilient_training.py --latest --polls 20 --interval 60 --quiet-interval 600
# optional wall bound on a long poll
python -B tools/watch_resilient_training.py --campaign <dir> --polls 1000 --interval 30 --max-seconds 3600
```

Limits: `--polls` 1..100000, `--interval` 1..86400 s (when polling), `--max-seconds` and
`--quiet-interval` up to 7 days. Exit code 0 means a snapshot was produced (it is NOT a health
verdict); 2 means the directory or runs root could not be found; argparse errors exit 2.

## What it reports

`campaign.state` is one of `active`, `paused`, `stale`, `recovering`, `failed`,
`terminal_complete`, `terminal_incomplete_final`, `terminal_unverified`, `unknown`, with reason
codes. It also reports: freshness (heartbeat/status age against the manifest lease); committed
updates and episodes; charged allowance (attempts, episodes, training attempts, training episodes,
limits, remaining, pending reserved episodes); active versus reserved workers; per-lane stage,
commits, failures, recoveries and final-pair completeness; pending attempts with trainer activity;
last durable commit; guardian and lane recovery; absolute cutoffs (UTC, seconds remaining);
warnings; and `next_check` (an actionable code and text). The JSON schema id is
`ach-resilient-campaign-monitor-v1`.

Rules that matter:

- The journal (checksum chain re-verified read-only, incrementally between polls) is the authority.
  `status.json` is a lagging copy. A status newer than the journal whose charged counters differ
  produces `status_journal_mismatch`.
- Counters are never merged: committed updates/episodes (lane checkpoints), charged
  attempts/episodes (reserved allowance, failed work included), training-only charges, and
  pending reserved episodes are separate fields.
- Missing, unreadable, unparsable or stale data is the string `Unknown`. When liveness is stale,
  `workers.active` is `Unknown` and the old figure appears only as `last_reported_active`.
  A broken journal chain makes the state `unknown` and the file is left untouched.
- `workers.active` is what the trainer reported; `reserved` is allocation. Nothing derives CPU
  utilization from workers or timestamps, and no field name contains cpu/util (tested).
- A fresh heartbeat yields `active` only as "controller reports running". Its `next_check` says
  a fresh heartbeat is not evidence of progress and names the counters to re-check and the
  attempt activity file to open. Other states name process checks, evidence to preserve, or the
  missing final keys. Terminal "complete" means normal stops and a complete journaled pair set
  (mirrors `completion_code`); the text says it is not evidence of learning benefit. Scores and
  comparison values are deliberately never printed.
- Polling reports "meaningful change" only: state, reasons, counters, lane stage/commits/
  recoveries/final status, pending attempt ids and phase/finished episodes, guardian action,
  warnings, next-check code and freshness verdict. Ages, loop sequence and timestamps are ignored.
  In a polling session it also records the last time committed counters or an attempt activity
  counter rose (`observed_in_session`) and warns `no_observed_advance` when nothing rose for the
  manifest stall allowance while the heartbeat stayed fresh.

## Schemas the monitor consumes (read from code, not from runs)

- `journal.jsonl` rows: `sequence, previous, event, utc, fields, state, sha256`;
  `sha256` = SHA-256 of the compact sorted-key JSON of the row without it
  (`resilient_training_state.Journal`). State keys used: `attempts, episodes, training_attempts,
  training_episodes, pending, started_wall, terminal, blocked, last_error, lanes[]` with lane keys
  `stage, last_commit, snapshot.completed_episodes, failures, recoveries, gate, training_reason,
  final_results, final_failed` (`Scheduler.__init__`).
- `status.json` (`Scheduler.summary`): `utc, terminal, blocked, completed_updates,
  committed_episodes, charged_attempts, charged_episodes, active_workers, reserved_workers,
  remaining_reserves, recoveries, last_error, next_action, running[], train_deadline,
  final_deadline, lanes[], promotion`; guardian additions `ownership, guardian_recoveries,
  reconstructed_from` (`resilient_training_guardian`).
- `scheduler-heartbeat.json`: `pid, loop_sequence, loop_awake, utc, terminal`.
  `loop_awake` is deliberately not used (it is on the scheduler's awake clock); age comes from `utc`.
- `guardian-state.json` / `guardian-events.jsonl`: `utc, recoveries, running, next_action, reason,
  terminal, blocked, ownership`; events `utc, reason, recoveries, cleanup`.
- `resilient-manifest.json`: `controls` (lease/stall seconds, workers, final_cases, recovery
  limits, `train_deadline`/`final_deadline` epoch seconds), `limits`, `created_utc`.
- `attempts/<id>/activity.json`: `phase, finished_episodes, total_episodes, native_ticks,
  active_workers` (field names taken from what `WorkWatch` and `summary` read).

## Validation (exact commands and results)

```
cd D:\code\BAR\adaptive-command-hierarchy\tools
python -B -m unittest test_watch_resilient_training
-> Ran 27 tests in ~3-12 s ... OK
```

Last run: 27 tests OK. The fixtures are produced by the real `Scheduler`, `Journal` and
`terminal_recovery_status` code with the checked-in `FakeOwned` boundary, so the journal chain,
status and heartbeat bytes come from the actual writers. Coverage: active, explicit pause (only
from a fresh record; never inferred), stale (heartbeat-only and status-only), recovering (lane
retry and guardian between attempts), failed (blocked), terminal complete, terminal with
incomplete final pairs, Unknown (empty, missing directory, missing heartbeat, corrupted journal,
torn tail), distinct counters, polling (silence on heartbeat churn, change emission, quiet notice,
count and max-seconds bounds, no-advance warning), CLI/storage routing via `ACH_DATA_ROOT`,
and read-only behavior: whole-tree before/after digests (names, sizes, mtimes, SHA-256 of bytes)
are identical after text, JSON and polling observation of active, recovering, terminal and empty
directories, the monitor works while the scheduler lock is held, and a source check forbids
write/lock/process APIs.

Mutation checks (temporary, reverted, file diffed back identical): disabling the heartbeat-lease
test initially survived because the status-age test also caught it, so a heartbeat-only/status-only
stale test was added and then failed under the mutation; a write-during-observe mutation failed 3
tests; merging charged episodes into committed episodes failed 2 tests.

## Not run

Cargo, native trainers or World runs, any optimizer or training, `tools/resilient_training.py`
commands, any real or historical run directory (including under `runs/` and the configured data
root; `--latest` was only exercised against a temp root), the whole-package/repo test discovery,
git staging/commit/push, and any pause/stop/PID action. The existing scheduler, guardian and state
test modules were not run (nothing in them was edited).

## Limits and unverifiable assumptions

- Explicit pause is not represented by current writers (ACH-1277 is unimplemented). The monitor
  accepts `paused: true` or `control_state: "paused"` in status, heartbeat or guardian-state only
  when that record is fresh. Those field names are an assumption and must be reconciled with
  ACH-1277 once it lands.
- `activity.json` is written by the Rust trainer (`ACH_TRAIN_ACTIVITY_FILE`). Field names come from
  the scheduler's reads and one Rust test, not from a full audit of the writer.
- Heartbeat/status freshness is wall-clock (`utc`), so system sleep makes a healthy-but-asleep
  campaign look stale; this is stated in the output. The lease is the manifest value (fallback 60 s,
  marked `assumed_default`). The scheduler's awake-clock ages are shown only "as of status time".
- The monitor does not check that a PID is alive or what process owns it; it tells the operator to
  do that by hand. Stale or fresh files cannot distinguish a hung scheduler from one that is idle
  waiting between attempts; that is why `active` always carries a counters-must-advance next check.
- The full journal is re-verified on the first snapshot and incrementally afterwards. A very large
  journal makes the first snapshot slow; a rewrite of an already-read prefix that keeps the size
  not smaller would not be re-hashed during a polling session.
- Final-pair completeness needs `final_cases` from the manifest and `final_results` from the
  journal; otherwise it is `Unknown`. Lane roots are taken as `<campaign>/lanes/lane-NN`.
- `--latest` selects by manifest `created_utc` and includes calibration/verification campaigns.

## Integration

No wiring is needed. It is standalone and may be run beside a live campaign. Cite the file when
updating `docs/UNATTENDED-TRAINING.md` (root-owned) if an operator mention is wanted.

## Sample output (synthetic fixtures from the test module)

Active (text, trimmed):

```
STATE: active (controller_reports_running)
  - fresh heartbeat/status and a non-terminal journal; progress is not verified by this
Liveness: heartbeat fresh (age 1.0 s, lease 60 s), status age 1.0 s; pid 49800 loop 3
Committed: 0 updates, 0 episodes (source journal)
Charged allowance: attempts 1, episodes 8, training attempts 1, training episodes 8; pending attempts 1 (8 reserved episodes)
Workers: active 2 (last reported 2) of 2 reserved; trainer-reported, not CPU use
  attempt a000000001 lane 0 train activity rollouts 4/10 episodes, 50 ticks, 2 workers, file age 1.0 s
NEXT CHECK [confirm_counters_advance]: A fresh heartbeat is not evidence of progress. Re-run in about one
minute and confirm committed updates or an attempt finished_episodes count rose; if neither moves for 300 s,
check the attempt activity file and the scheduler/guardian processes. Start with
attempts/a000000001/activity.json (lane 0, phase rollouts).
```

Same campaign 600 s later:

```
STATE: stale (heartbeat_older_than_lease)
Workers: active Unknown (last reported 2) of 2 reserved; trainer-reported, not CPU use
WARNING long_silence: The last heartbeat is more than ten leases old; ...
NEXT CHECK [verify_processes]: Check by hand (OS process list) whether scheduler pid 49800 and the guardian
are alive with the recorded creation time, then re-run this monitor. The guardian does not relaunch itself
after a crash or reboot; wall-clock ages also grow during system sleep. This monitor takes no action.
```

Terminal with the fake pipeline, then with one winner final key removed via the real `Journal.commit`:

```
STATE: terminal_complete (completion_rule)
Committed: 6 updates, 28 episodes (source journal)
Charged allowance: attempts 10, episodes 32, training attempts 6, training episodes 28; pending attempts 0
  lane 0 completed  updates 3 episodes 14 ... final complete 1/1
Final pairs: complete (2 lanes complete, 0 incomplete; 1 per lane)
NEXT CHECK [review_terminal_evidence]: Read each lane final/summary.json and the journal. A terminal exit is
not evidence of learning benefit, and nothing is promoted.

STATE: terminal_incomplete_final (final_pairs_incomplete)
  lane 0 failed     updates 3 episodes 14 ... final incomplete 0/1
Final pairs: incomplete (1 lanes complete, 1 incomplete; 1 per lane)
NEXT CHECK [inspect_incomplete_finals]: Inspect missing/failed final keys for lane(s) [0] in journal.jsonl
and attempts/*/receipt.json. Do not relaunch or repair this directory; prepare a NEW package ...
```

JSON (abridged): `campaign.state`, `freshness.verdict`, `counters.{committed_updates,committed_episodes,
charged,limits,remaining_allowance,pending_attempts,pending_reserved_episodes}`, `workers.{active,
last_reported_active,reserved}`, `lanes[]`, `attempts[]`, `progress`, `recovery`, `cutoffs.{train,final}`,
`final_pairs`, `next_check.{code,text}`, `warnings[]`.
