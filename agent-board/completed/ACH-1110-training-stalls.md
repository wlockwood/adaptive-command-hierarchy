# ACH-1110: bounded training progress

Status: COMPLETE / VERIFIED. Owner: Codex. User asks to review and repair low CPU utilization in `runs/long-run-ready-2026-10-25/Start-Training.ps1`.

Scope/reservation: Python controller, its tests, and the prepared launcher only. No Rust/Cargo changes, production promotion, or extended training. Preserve all existing frozen campaigns. Bounded native reproduction uses the old frozen trainer and separate `runs/training-utilization-review-2026-10-26` outputs.

Evidence: the launched `long-training-20261026T060310763131Z` committed 14 updates by 00:30 Pacific October 26. Batch 14 completed 223/224 initial episodes; development case 0019 alone remained active for 24,589 seconds, with a 24,279-second single-worker tail. Controller interruption at 07:20 preserved the prior checkpoints. The isolated case still had no completed episode at a 55-second probe cutoff. This establishes unbounded waiting at a batch barrier, not the internal native cause.

Implementation plan (writing-plans and tests-first debugging):

- [x] Add failing tests for progress versus heartbeat, optional read failures, owned-child termination, deadline precedence, audited fresh-batch continuation and repeat-stall stopping.
- [x] Add opt-in frozen stall/batch limits (300/1800 seconds in this launcher), preserve watchdog receipts and abandoned batches, carry committed checkpoints forward and stop after three consecutive stalled batches. Other native/input failures remain failures.
- [x] Show real active workers and no-progress age; clear cached telemetry across batches.
- [x] Test launcher selecting the latest committed compatible actor from its stopped launches, and refresh prepared hash bindings without modifying any old frozen run.
- [x] Run focused and existing Python suites, a bounded real trainer watchdog probe, and the exact launcher readiness check. Record limits and results.

Decisions: retain one optimizer chain and existing 32-worker native dispatcher. Independent learners would change training semantics and do not solve the slow match itself. Constant 100% CPU cannot be guaranteed at synchronization boundaries. Resource limits explicitly abandon incomplete batches; they never manufacture scores or promote incomplete checkpoints. Preserve the original absolute deadline on every recovery.

Delivered: source-controlled `tools/launch-long-training.py`, a thin prepared wrapper, 14 progress tests and 4 launcher tests. Existing frozen resume semantics stay intact. New plans opt into resource limits; existing controllers receive no changes. The launcher now selects the latest completed actor across its own previous stopped launches, and accepts positive finite hour budgets beyond the previous 168-hour ceiling. Existing disk/artifact limits still apply. Batches abandoned on timing limits bias retained data toward faster cases; no model-quality or unchanged-sampling claim is made. For multi-iteration batches, only a fully completed target batch joins the controller chain; partial native checkpoints are preserved in the abandoned folder.

Verification:

- `python -B -m unittest discover -s tools -p 'test_*.py'`: **391 passed**, including 29 existing procedural and 19 telemetry tests; 35.8 seconds.
- `runs/training-utilization-review-2026-10-26/native-verification-final.json`: bounded 55-second native campaign using the frozen v7 trainer, with deliberately short 5/40-second test limits and 128 cases of 2–16 units/side. Injected the exact pathological development case into batch 0. Watchdog abandoned batch 0, then **three fresh real batches committed** and the controller stopped on its original deadline. Peak sampled active workers **32**, peak measured process CPU **29.086 logical CPUs / 32** (kernel+user time / monotonic wall time). This is a peak on the bounded verification workload, not a sustained-utilization guarantee for the production size mix.
- Full-state transfer checked via actual `--gradient-fork` commands; actor and critic Adam steps **1964 → 3936 → 5828**. Verification learners are isolated and never selected by the production launcher.
- Exact user command with `-CheckOnly`: ready, unblocked, zero active trainers, 32 workers, 300/1800-second limits, source `long-training-20261026T060310763131Z/batches/batch-000013/learning-000/checkpoint.json` (14 committed updates), actor hash `b4befa761ccc3c02072681f7fdc7dea5aae0d973b66ab9b2468f3db861e5cad8`.
- Original long-training and parallel-continuation plans match their state bindings; all 11 and 10 frozen file hashes respectively verify. Focused `git diff --check` passes.
- Independent code review found a stale-view issue at batch changes; fixed before final verification with per-attempt `job-NNN/activity.json` and view resets. No remaining critical/important findings. Review's optimizer-continuation verification gap was covered by the final native probe.

Internal native cause of the pathological case remains undiagnosed. The delivered fix bounds its impact rather than altering native mechanics. No Rust/Cargo edits, long training, model promotion or commits in this task.
