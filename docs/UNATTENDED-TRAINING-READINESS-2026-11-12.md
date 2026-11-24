# Unattended training readiness, November 12

Process recovery is implemented, reviewed and fault-tested. The overnight
profile is `E:/ach/profiles/resilient-training-ready-20261112-v5/profile.json`.
The larger three-day profile is
`E:/ach/profiles/resilient-training-72h-ready-20261112-v1/profile.json`.
Read-only checks and preparation proofs pass. No long campaign was started.

See [operator commands](UNATTENDED-TRAINING.md#prepared-machine-profile).

Both profiles were freshly prepared for E: from the same verified trainer,
calibration and inputs, with current self-contained launcher helpers. Each
writes to `E:\ach\runs`. Historical v4 packages remain unchanged;
their old path identities are not reused after relocation.

## Prepared bounds

| Setting | Value |
| --- | --- |
| Active lanes / reserves | 2 / 4 |
| Total workers / workers per lane | 32 / 16 |
| Train / development / held-out cases per lane | 128 / 32 / 32 |
| Native chunk size | 1 update |
| Consecutive recovery allowance / total per lane | 2 / 16 |
| Scheduler recovery allowance | 8 |
| Final retry allowance | 1 per identical failed job |
| Final reserve | 1 hour within the requested duration |
| Minimum free-disk floor | 10 GiB |

| Profile | Updates per lane | Output cap | Attempts | Episodes |
| --- | ---: | ---: | ---: | ---: |
| Overnight v5 | 1,550 | 5.5 GiB | 10,164 | 1,533,504 |
| Three-day v1 | 10,000 | 40 GiB | 60,864 | 9,645,504 |

The three-day package uses the E: headroom to reduce the risk of exhausting
declared work if training speeds up. It retains the same timing, ownership,
checkpoint, recovery and final-evaluation controls.

Each native attempt is precharged, including interrupted/repeated work. The
limits above are ceilings, not executed work. Reserves are independent studies;
they do not reset or pretend to continue the failed lane's optimizer.

The launcher freezes new inputs, seeds, directories and offset-bearing absolute
cutoffs on each explicit launch. It verifies measured capacity and input hashes
again before native work. Each profile carries its own trainer, catalog, pools,
actor, calibration, Python helpers and 704 frozen build-source files.

## Verification evidence

- 32 resilient Python tests pass, covering charge replay, torn-ledger refusal,
  ownership/locking, deadlines, missing telemetry, phase-counter reset,
  scheduler interruption, repeated hangs, reserve activation, preserved final
  results, calibration mismatch and a simulated 72-hour cutoff.
- Existing fixed-controller/runtime suites pass: 14 and 13 tests.
- Three native publication tests pass, including an actual Windows reader lock.
- Twelve frozen-trainer gradient integration tests pass, including deterministic
  optimizer/RNG continuation and unchanged learning with diagnostic output toggled.
- `runs/resilient-training-native-20261112-v4/verification.json` records actual
  Windows scheduler suspension, guardian tree cleanup/restart, killed native
  trainers and useful reserve training. Recovered actor, critic, both Adam
  states and RNG exactly equal the uninterrupted control. Paired final
  evaluation completed for the studies, including the retired primary.
- `runs/resilient-training-cli-20261112-v1/verification.json` records a complete
  native campaign through the canonical CLI's owned frozen handoff.
- `runs/resilient-training-calibration-20261112-v1/calibration.json` records
  three committed updates and complete final pairs on the intended 128/32-case,
  16-worker recipe. Capacity uses a two-times-faster work-supply assumption,
  timing margins, output growth and the declared final retry allowance.
- A six-lane preparation from the self-contained frozen launcher passed all
  checks without starting a trainer. Original pre-move v4 ten-hour/72-hour reports
  remain at `runs/resilient-profile-{10,72}h-readiness-20261112.json`; those are
  historical evidence rather than launch approval for relocated v4 packages.
- Storage integration adds 22 migration tests, six read-ahead tests, ten path tests and four Git
  asset tests. The relocated archives verify all 733 members. All 78 pressure
  tests and 51 guard-boundary tests pass through the data compatibility paths.
- `E:/ach/runs/resilient-training-storage-prepare-20261112-v1` records a fresh
  six-lane preparation and successful 72-hour contract check using the v5 frozen
  launcher. No trainer was started for that preparation. The trainer's `--help`
  command also exits successfully from E: without running episodes.
- Post-cutover v5 reports are
  `E:/ach/profiles/resilient-training-ready-20261112-v5/preflight-10h.json` and
  `preflight-72h.json`. `storage-verification.json` beside them records both
  checks, the preparation proof and the supported launcher's refusal of the
  relocated v4 profile's stale identity.
- The three-day profile also has `preflight-72h.json` and
  `preparation-proof.json` beside its `profile.json`. The latter records a
  successful six-lane 10,000-update/40-GiB preparation at
  `E:/ach/runs/resilient-training-72h-storage-prepare-20261112-v1`, without
  starting training.

Fresh review findings were fixed with regressions. The final review confirmed
actual trainer/worker/panel calibration matching, copied source paths and
readiness checks. Unrelated checkout edits were preserved.

## Limits and retained negatives

A physical three-day soak has not run. These results prove recovery mechanics,
not tactical improvement or production promotion. Reboot/power-loss recovery
and automatic relaunch of the outer guardian are outside the approved scope.
Unrecoverable storage, ambiguous accounting or unknown ownership stops work
explicitly and preserves the evidence.

Free disk changed substantially during implementation. The launcher rechecks
space immediately before launch and retains the 10 GiB floor. Compiler caches
created by this task were removed after checking their Cargo locks; published
binaries, frozen sources, histories and receipts remain. The removal receipt
is `runs/resilient-training-cache-cleanup-20261112.json`.

Early failed preparation/build packages remain intact. They exposed missing
embedded viewer files in the first build snapshot, a newly introduced shared
Python dependency, insufficient reservation headroom and concurrent source
changes. The repairs use complete dependency freezing and a pinned bootstrap;
no failed native allowance was refunded or reused. One early temporary test-log
deletion encountered WinError 32; subsequent focused runs and real process-tree
controls passed. Production keeps these log files.
