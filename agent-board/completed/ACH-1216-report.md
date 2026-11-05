# ACH-1216 report: bounded fresh-lineage comparison supervisor

Written for: root, who reviews and would authorize any real execution. Status: delivered for review. Files (all NEW): `tools/fresh_comparison_supervisor.py`, `tools/test_fresh_comparison_supervisor.py`, this report. **Nothing was launched**: no trainer, evaluator, preview, native process, World, optimizer or Cargo; no prepared input, existing tool or the shared index was edited; no budget is registered. Default use of the CLI launches nothing, and root's current allowance is exhausted, so this is code for later review.

## Source-backed commands and the ordering problem
Read in `crates/ach-train/src` (frozen sources, read-only):
- `--gradient-config CFG --out NEW [--iterations N]` overrides `config.iterations` for a new run; `--iterations 0` is refused by `validate_shape`. So the **ordinary CLI cannot pause before its first update phase**. The immutable `initial-state.json` is written during the counted startup, before that update, but the process does not wait for anyone to compare it.
- `--gradient-resume RUN_DIR --iterations ADDITIONAL` continues the same run directory.
- `--pipeline-job ABS_JOB.json --out NEW_DIR` with `operation: evaluate` is the supported frozen-policy evaluator (one scenario and seed per call, `resource_value_v1`, `result.json` committed last by rename). It needs no wrapper and nothing was invented.
- `ACH_TRAIN_ACTIVITY_FILE` makes the trainer atomically write a heartbeat with phase, finished episodes and native ticks. The trainer saves `best-policy.json` (the development-selected winner) and `checkpoint.json`.

**Staged plan, unchanged 336 total** (144 per arm + 48 final):

| Stage | Command shape | Episodes charged |
|---|---|---|
| S1, each arm in turn | `--gradient-config configs/<arm>.json --out OUT/runs/<arm> --iterations 1` | 80 (startup 48 + first update phase 32) |
| gate | compare both `initial-state.json` with `prepare_credit_ablation.verify_initial` (the ACH-1207 wrapper verifier) | 0 |
| S2, each arm in turn | `--gradient-resume OUT/runs/<arm> --iterations 2` | 64 |
| gate | freeze each arm's `best-policy.json` (copy + hash, development-selected) | 0 |
| S3, 48 jobs | `--pipeline-job` evaluate: shared initial actor once and each frozen winner once on each of the 16 final cases | 1 each |

**What this does not guarantee, stated plainly:** the first update phase of each arm (32 episodes, 64 across both arms) runs **before** the two snapshots can be compared, because the ordinary CLI cannot stop earlier. The gate guarantees only that no *later* update phase and no final evaluation starts after a mismatch; the spent work stays charged. I did not try to interrupt the process after the snapshot appears: a kill at a chosen instant is a race against the checkpoint writes, not a supported barrier.

## What the supervisor enforces
- `check` and `plan` are read-only. `plan` prints the exact prospective registration (all 52 attempts with argv and environment) and a `plan_sha256`. `run` validates everything and, **without `--execute`, prints what it would do and launches nothing**. With `--execute` it needs a root-written contract whose own sha256 is typed on the command line and which binds the plan hash, bundle manifest hash and trainer hash, an unexpired `not_after_unix_seconds`, `max_episodes_total`, `max_attempts` and five caps (total wall, per-attempt wall, output bytes, free-space floor, seconds without progress).
- Before **any** Popen of an attempt: contract expiry, remaining wall, episode and attempt caps, free space, new-output rules, and (for final jobs) the policy bytes against the frozen hash. The prepared bundle is re-hashed (trainer, initial policy, both configs, all 151 inventory files, budget arithmetic, final-panel isolation from both configs) before the run starts.
- Durable accounting: an append-only, hash-chained, fsynced `ledger.jsonl`. The charge is written **before** the launch intent, the intent before Popen, the pid at launch, the result after. No retry, no refund, no duplicate attempt. A launch intent without a result (a crash) blocks everything as unreconciled. A failed attempt halts the run. A failed initial-state comparison halts the run. A second supervisor on the same output is refused by an exclusive lock. Rerunning resumes from the ledger and never resets state or relaunches finished attempts.
- Owned children and cleanup reuse `opening_pilot_executor.run_owned` (process-tree kill on timeout, output overrun or low free space). A progress watch reads the trainer's own activity file and kills the tree when finished episodes and native ticks do not advance for the contracted time; the attempt is then recorded `stalled` and stays charged.
- Post-run checks come from the trainer's own artifacts: checkpoint iteration and episode counts equal the plan; evaluation results must be valid, for the requested seed, scenario and frozen policy hash. Final results are stored and **not interpreted**: there is no ranking, no winner declaration and no promotion.

## Gates, completed versus genuinely pending
`check` on the real bundle reports: bundle integrity and pins, episode arithmetic and final isolation, and the origin and consumer build-receipt pins as **completed**; the manifest's four launch blockers (initial-state proof pending, a frozen trainer receipt with record_initial_state and matched counters, the trainer being only a hash, no registered budget) as **pending (not attestable here)**, quoted unchanged; the evaluator as **source-read only** (the pinned binary is not probed; `--training-capabilities` lists no `record_initial_state`, so that support is observable only when S1 writes the snapshot); the contract and the registered budget as **pending**.

## Real-bundle facts (read-only)
Plan for the prepared bundle with an example output `runs/ach-1216-run` (not created): trainer episodes 288, final 48, total 336, 52 attempts, matching the manifest budget; `plan_sha256` `e68a019eb26fe9eecbc974a235a408e48f92c170bdc4825227f1fb049191a3b4` (it depends on the output path); bundle manifest sha256 `d2643a3fc5b8d630e225c07cae4008024c248d3d23ea895044ff430bbd86134a`; trainer sha256 `2c3dfa9c744d5cee6dc45e67abaeaad8b2ed4652aef58145e45ef46da68f7191`; 151 pinned bundle files verified. Running `plan` on the real bundle found a real bug in my first version: a relative `--bundle` gave relative config paths in the argv while children run with `cwd=OUT`; the bundle path is now resolved and a test covers it.

| Artifact | SHA256 |
|---|---|
| `tools/fresh_comparison_supervisor.py` | `f7ef45f3b9cc7c54cc1e9cc7baba398959f8eb009d8215c90a7f3062491e8870` |
| `tools/test_fresh_comparison_supervisor.py` | `d4f1444832e74cee19b4ef7fee57679cee3e620a4078755daadea4adac96210c` |

## Verification
`cd tools && python -m unittest test_fresh_comparison_supervisor`: **31 tests OK** (about 17 s). A synthetic prepared bundle and a **fake trainer process** that obeys the real CLI shape run through the real owned-process runner, plus read-only tests on the real bundle. They cover accounting (36 + 6 = 42 for the synthetic 2/2/2 bundle and 336 for the real one), the exact stage plan, startup mismatch, partial failure, a wrong episode count, stale pins (trainer, config, panel case, initial policy, frozen winner), expired and malformed contracts, limits before Popen, owned cleanup of a stalled and a timed-out child (the child pid is confirmed gone), duplicate attempts, crash with an unreconciled intent, ledger tampering, concurrent supervisors, resume without resetting or rewriting the snapshot, final isolation, dry runs never listing a stage before its gate, no automatic launch, and no ranking or winner text.

A mutation check of 20 deliberate breakages is **20 of 20 killed**, after three initial survivors led to new tests (later stages listed before their gate, the budget arithmetic check). The breakages cover: S2 and final not gated, mismatch not halting, duplicates and failed attempts allowed, free-space and expiry limits ignored, no precharge, stale winner pin ignored, stall watch disabled, unreconciled intent ignored, contract plan hash unchecked, ledger chain unchecked, final isolation unchecked, a dry run that launches, skipped post-run verification, a launch_ready override accepted, lock ignored, and the timeout not capped.

## Limits and remaining gates
- The fake trainer proves the supervisor's control flow, not the real trainer's behavior: the real checkpoint episode counts (80 after S1, 144 after S2), the `best-policy.json` and `initial-state.json` file names, `--iterations` on resume, and the evaluator's result fields are taken from source reading and are **unexecuted** against the real binary. If any differs, the attempt fails verification and the run halts, spent work still charged.
- `verify_initial` is used as delivered (ACH-1207 wrapper, Codex-owned); this module does not re-derive it. Nothing here attests that the pinned frozen-v4 binary contains `record_initial_state` or the matched counters.
- A contract, a registered budget, root review and the actual run are all still required and none exists. Global historical seed novelty remains UNKNOWN.
