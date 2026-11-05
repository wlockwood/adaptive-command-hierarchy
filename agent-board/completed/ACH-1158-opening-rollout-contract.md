# ACH-1158 Bounded opening rollout contract

Status: DONE. Owner: Claude / delegate. Parent: [ACH-1136](ACH-1136-contested-opening.md). Coordinate adapter types with [ACH-1154](ACH-1154-opening-evidence-adapter.md).

Delivery (2026-10-29, Codex helper): preparation implemented in
[opening_pilot_plan.py](../../tools/opening_pilot_plan.py) and
[test_opening_pilot_plan.py](../../tools/test_opening_pilot_plan.py). No simulator,
training, policy promotion, or existing-run mutation occurred. Root retains final
review/archive ownership.

The immutable prospective spec freezes source, catalog, model, layout, scoring,
reward and paired-reference-cache identities; learning/selection/held-out whole-layout
ids; independent action-sampling versus paired simulator RNG semantics; global calls,
learning episodes, captures, parallelism, absolute wall deadline, per-call timeout,
managed bytes and free-space floor. `write_plan(spec, fresh_directory)` creates
`pilot-plan.json` and a durable `calls.jsonl` start record, refusing existing output
directories. `PilotLedger(plan_path, exact_spec)` resumes the original deadline and
budgets. `reserve_learning` does not spend a native call; `reserve_call` spends one
permanent global call and must return successfully before an external launch.
`finish_call` records success, failure or timeout without refunding calls/captures.
`lock_held_out(frozen_selection_identity)` irreversibly stops search before held-out
evaluation, including held-out reference calls.

Each learning episode permits one learning-call attempt. Interrupted, failed and
timed-out attempts permanently consume that episode's attempt; a retry needs a new
episode reservation and spends both budgets. The frozen model identity describes
the initial actor/update contract. A future external driver must also register
each call's actual actor checkpoint/model fingerprint and update index, bound to
the invocation id, before launch. This planner does not supply trained-actor
provenance or update a model.

Every ledger append is flushed/fsynced under a Windows/POSIX OS file lock. A hash
chain detects altered or interrupted records. Process interruption leaves reserved
calls active; resume requires explicit terminal accounting before replacement.
Torn/missing ledgers fail closed, never truncate or recreate budgets. The external
launcher must verify frozen artifact bytes, whole-layout/family membership against
the real generated layout manifest, and enforce each returned deadline and
`max_output_bytes`; this helper cannot stop an external process or prevent its
output. Actual overruns remain recordable; aggregate budget exhaustion blocks further reservations. The launcher must enforce each call's individual byte limit. No native
qualification or learned-policy result is claimed.

Verification: `python -m unittest discover -s tools -p test_opening_pilot_plan.py`
passed 13 tests after observed missing-module and episode-reuse regression failures.
The reuse regression covers interrupted, failed and timed-out attempts. Tests cover global
cap exhaustion including failed/time-out calls, independent episode budgets, exact
continuation after an interrupted reservation, duplicate ids, changed contracts,
held-out lock, resource caps, competing writers, durable pre-launch records,
post-deadline/overrun accounting and corrupt/missing ledger refusal.
`git diff --check -- tools/opening_pilot_plan.py tools/test_opening_pilot_plan.py agent-board/index.md`
passed. Tests use fresh temporary directories only; no native calls or Cargo checks.

Implement a pure prospective opening pilot planner and append-only call-accounting helper in NEW tools/opening_pilot_plan.py and NEW tests. No native execution in this task. Target real rollout integration after the adapter; do not create a second optimizer or alter shared trainer math. Inputs must explicitly freeze source/catalog/model/layout/scoring/reward contracts, paired-reference cache identity, learning/selection/held-out splits, max calls/captures/parallelism/wall time/bytes/free-space floor. Count reference, failed, timeout, learning and evaluation calls against one global cap. A reserved learning episode is distinct from an external native-call reservation. Crash/resume must not silently reset either budget; refuse changed contracts and duplicate invocation ids. Declare how sampled action RNG differs from simulator seed. Outputs are fresh immutable plans plus append-before-launch reservations; no arbitrary deletion. Tests must exercise cap exhaustion, interrupted reservation, exact continuation, changed inputs and held-out lock.

Current qualification runs/ach-1136 is exhausted at8/8 calls and3/3 captures. Do not run the simulator or reuse that budget. Do not touch the live hybrid campaign or its frozen files. Root owns Cargo-j2 in runs/ach-809/target; pure Python tests are independent. Post the proposed API early. Deliver source, focused tests and concise report; label this preparation rather than a trained opening policy.

Actual upstream integration example: runs/ach-1136/scripted-sweep-spec.json and scripted-sweep-proposal/sweep-plan.json consume the real generated opening-layouts manifest. Nine scripted arms,44 anticipated calls including8held-out,48call ceiling,4parallel,900secondtimeout,512MiBcap. Root verified regeneration with no outcomes/native calls. This is an unapproved, unexecuted proposal and its layouts are not natively qualified. Use the example to align contracts, not to authorize execution or copy a PPO reward.
