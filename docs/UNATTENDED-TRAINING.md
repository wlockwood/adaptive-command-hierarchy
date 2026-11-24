# Unattended platoon training

Use `tools/resilient_training.py` for new overnight or three-day fixed PPO runs.
It preserves committed actor, critic, optimizer and random state across trainer
failures, restarts a stuck scheduler, and moves exhausted lanes to prepared
independent reserves. A Windows reboot or termination of the outer guardian
requires operator intervention. Training remains research; final results never
automatically promote a model.

## Prepared machine profile

The November 12 profiles freeze their launcher, input files, trainer and source
evidence together. They use the matching completed 128/32-case calibration.
Run these commands from the source checkout,
`D:\code\BAR\adaptive-command-hierarchy`. They create fresh seeds, output
directories and deadlines at launch:

```powershell
python -B tools/resilient_training.py launch --profile E:/ach/profiles/resilient-training-ready-20261112-v5/profile.json --hours 10 --check-only
python -B tools/resilient_training.py launch --profile E:/ach/profiles/resilient-training-ready-20261112-v5/profile.json --hours 10
```

For three days, use the package with a larger declared work supply:

```powershell
python -B tools/resilient_training.py launch --profile E:/ach/profiles/resilient-training-72h-ready-20261112-v1/profile.json --hours 72 --check-only
python -B tools/resilient_training.py launch --profile E:/ach/profiles/resilient-training-72h-ready-20261112-v1/profile.json --hours 72
```

`--check-only` is read-only. The launch command
remains attached; `latest-launch.json` beside the profile names the actual new
campaign. A profile lock prevents overlapping launches from this profile.
The overnight profile uses 1,550 updates per lane and a 5.5 GiB output cap.
The three-day profile allows 10,000 updates per lane and 40 GiB of output,
giving more work supply if healthy updates become faster than calibration.
Both retain the 10 GiB free-disk floor. These are ceilings within the requested
time window. The launcher checks free space on
the E: output volume immediately before preparing and running.

New campaigns write to `E:\ach\runs`. Profiles use `E:\ach\profiles`; models,
datasets, history and caches have separate directories under `E:\ach`.
The source checkout remains on D:. Its old data paths are compatibility links.
Historical bundles retain their original bytes and path pins. Use the new E:
profile for fresh training: moving a bundle does not make its old canonical
path fingerprints valid for exact continuation.

The checks performed during implementation did not start a long campaign.

The normal arrangement is two active lanes with four reserves, 32 total worker
threads, one-update chunks, two consecutive recovery attempts without a new
commit, sixteen recovery attempts per lane overall, and eight scheduler
recoveries. Each reserve starts from the declared initial actor with its own
seed, cases and optimizer; it is a separate study. Failed work remains charged.

## Prepare and launch

Preparation copies a frozen trainer, its build receipt and source pins, all
Python dependencies, and independent train/development/final panels. It
creates a new directory and an explicit finite contract. `prepare` and `check`
launch no trainer. Never edit a prepared manifest, script, model or deadline.
Prepare a new package for different settings.

Use a matching measured calibration (below), then prepare a new output:

```powershell
$stamp = (Get-Date).ToUniversalTime().ToString('yyyyMMddHHmmss')
$run = "E:/ach/runs/resilient-overnight-$stamp"
python -B tools/resilient_training.py prepare `
  --out $run --hours 10 --final-minutes 60 `
  --trainer <frozen-build>/bin/ach-train.exe `
  --catalog <catalog.json> --pools <faction-pools.json> --actor <initial-actor.json> `
  --seed $stamp --workers 32 --slots 2 --reserves 4 --iterations 1550 `
  --output-gib 5.5 --calibration <calibration.json>
python -B tools/resilient_training.py check --root $run
```

For the prepared three-day recipe, use `--hours 72`, `--iterations 10000` and
`--output-gib 40`. The duration includes the final-evaluation
reserve. Check the printed deadlines and limits before launch. If the measured
final reserve needs more than an hour, increase `--final-minutes` in a new
preparation. The 5.5 GiB output cap is an example: storage sizing must pass for
the chosen calibration, update target and lane count.

Start with the exact contract digest printed by preparation:

```powershell
$digest = (Get-FileHash "$run/contract.json" -Algorithm SHA256).Hash.ToLowerInvariant()
python -B tools/resilient_training.py run --root $run --contract-sha256 $digest
```

The command stays attached until its owned work finishes. For a hidden
background launch, preserve the working directory and redirect both logs:

```powershell
$repo = (Get-Location).Path
$absoluteRun = (Resolve-Path $run).Path
$python = (Get-Command python).Source
$arguments = '-B "' + $repo + '/tools/resilient_training.py" run --root "' + $absoluteRun + '" --contract-sha256 ' + $digest
Start-Process -FilePath $python -ArgumentList $arguments -WorkingDirectory $repo `
  -WindowStyle Hidden -RedirectStandardOutput "$absoluteRun/launch.stdout.log" `
  -RedirectStandardError "$absoluteRun/launch.stderr.log"
```

Launching is an explicit step. A successful preparation does not start a run.
The scoped idle-sleep request keeps the system active while the guardian owns
work; it does not change the persistent power plan or keep the display awake.
Explicit system sleep still spends the absolute run window, while awake-time
stall ages exclude suspension.

## Calibrate a matching recipe

Calibration must match trainer SHA256, panel counts and workers **per lane**.
Measure it under representative load. Preparation assumes work can become
twice as fast after other workloads stop, and uses conservative timing/storage
margins. This is a capacity estimate, not proof of a completed three-day soak.

```powershell
$cal = "E:/ach/runs/resilient-calibration-$stamp"
python -B tools/resilient_training.py prepare `
  --out $cal --calibration-run --slots 1 --reserves 0 --workers 16 `
  --iterations 3 --recoveries 2 --train-cases 128 --development-cases 32 `
  --final-cases 8 --hours 1.5 --final-minutes 10 `
  --trainer <frozen-build>/bin/ach-train.exe `
  --catalog <catalog.json> --pools <faction-pools.json> --actor <initial-actor.json> `
  --seed $stamp
$calDigest = (Get-FileHash "$cal/contract.json" -Algorithm SHA256).Hash.ToLowerInvariant()
python -B tools/resilient_training.py run --root $cal --contract-sha256 $calDigest
python -B tools/verify_resilient_training.py measure --campaign $cal --out "$cal/calibration.json"
```

The bounded calibration exemption permits one lane, at most three updates,
eight final cases, two hours and 16,384 charged episodes. The separate
`--verification` exemption is smaller: at most thirty minutes, eight updates,
sixteen train cases, eight development/final cases and four lanes. These
exemptions do not authorize a long unmeasured run.

If a check refuses readiness, correct the new profile. Too little planned work
needs more update capacity/reserves. Projected storage must fit the output cap
and free disk must cover remaining cap plus the 10 GiB floor. Measured startup,
chunks, progress gaps and final jobs must fit their watchdog allowances. A
changed trainer or worker allocation needs matching calibration. Do not hide
an unexplained stall by raising its timer.

## Progress and outcomes

`status.json` reports phase, real active workers, committed updates/episodes,
recovery counts, remaining reserves, last error, next action and deadlines.
Status refreshes every ten awake seconds; durable health reviews occur every
thirty awake minutes and after detected suspension. `guardian-state.json`
records scheduler recovery and cleanup. `journal.jsonl` is the checksummed,
fsynced accounting authority; `attempts/*` retains each command and receipt.

The guardian renews a scheduler lease only after a completed scheduling turn.
A live reporting thread cannot conceal a stuck scheduler. Before any replacement,
its Windows Job Object must report that the old owned process tree is empty.
Unknown cleanup produces a terminal ownership error and prevents replacement.

Each lane retains checkpoints, the initial-state proof, learning history,
actor archives and `final/summary.json`. A failed continuation with a validated
committed actor still gets paired held-out evaluation. Valid completed pairs
are adopted after a controller crash; retries repeat only the identical failed
job. Unfavorable valid scores are never retried or used to pick a reserve.

Exit code 0 means all activated lanes reached their normal declared stops and
complete paired final evaluation. Code 2 means failed/degraded/incomplete work
or a resource/deadline stop; useful checkpoints and final results can still
exist. An outer process's clean exit alone is not evidence of learning benefit.
Read the terminal status and per-lane comparisons.

The guardian is itself the outer recovery boundary. If it is killed, crashes,
or the machine restarts, it does not automatically relaunch. A prior unclean
guardian receipt refuses a manual duplicate launch until ownership is inspected.
Never delete its ledger/lock/status to pretend an attempted package is new.

## Pause, resume and stop

A package prepared after ACH-1277 has an explicit operator control. It exists
only in packages whose frozen scripts include `resilient_training_pause.py`; an
older package has no `pause-state.json`, and the commands refuse it rather than
guess. Use the frozen entry point of the package you mean to control:

```powershell
python -B <campaign>/frozen/scripts/resilient_training.py pause-status --root <campaign>
python -B <campaign>/frozen/scripts/resilient_training.py pause  --root <campaign>
python -B <campaign>/frozen/scripts/resilient_training.py resume --root <campaign>
python -B <campaign>/frozen/scripts/resilient_training.py stop   --root <campaign>
```

The commands write one request file naming the live scheduler session and wait
for its acknowledgement; they never open, signal or enumerate a process.
`pause` suspends every native attempt (training and final) that the scheduler
itself started, including its whole Job Object tree, and blocks every new launch
while queued work, retries and reserves wait. The scheduler loop, heartbeat,
journal and guardian keep running, so a paused campaign shows
`control_state: paused` on a live heartbeat and in `status.json`, whereas a hung
scheduler still lets its loop lease lapse and is recovered by the guardian.

Pause time is removed from each attempt's awake allowance and no-progress age,
by shifting the timers forward. Stall age accumulated before the pause is
preserved, never reset. Nothing else changes: the absolute training and final
cutoffs keep running in wall-clock time, a spent attempt/episode charge is not
refunded, and a pause never extends a deadline. If the cutoff arrives while
paused, the suspended trees are terminated.

`resume` names the `pause_id` it read and resumes only the handles held for that
pause. If the guardian replaces a scheduler while paused, the replacement boots
paused from `pause-ledger.jsonl` (its old attempts were terminated with the old
tree and are recovered as interrupted), launches nothing, and needs a fresh
`resume` against its new session and `pause_id`. `stop` is terminal: it works
while paused, terminates the owned trees directly (never resuming them first)
and blocks the campaign with `operator_stop`. A request for another session, an
expired or replayed request, or a resume naming another `pause_id` is rejected
and recorded in `pause-ledger.jsonl`. Pause is not a retrofit: do not send it
to a campaign that was launched without it.

## Verification

`tools/verify_resilient_training.py build --out <new-directory>` freezes source
and compiles a matching trainer offline. `native-study` takes that trainer,
catalog, pools and actor and creates three fresh finite campaigns: uninterrupted
control, scheduler-hang/trainer-crash recovery, and repeated-failure reserve
activation. Fault controls verify PID creation time and executable identity
before acting, and only target the new study's recorded children.

The retained November 12 native evidence is under
`runs/resilient-training-native-20261112-v4/verification.json`. It proves exact
recovered actor/critic/optimizer/RNG parity, subsequent committed work, reserve
activation and complete final pairs. It does not establish tactical improvement
or a physical three-day soak.
