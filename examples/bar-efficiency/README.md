# Train for earlier successful completion

Current learning status: the separate constrained ES pilot found a learned policy passing every original ten-case casualty/goal gate, with six-Raid completion7077→6819 (-3.65%) and losses8→6. [Results](../../agent-board/completed/ACH-993-safe-tempo-pilot.md). Earlier sparse-PPO/local probes found no faster-safe policy. [Matched replay review](../../agent-board/completed/ACH-997-replay-review.md) confirms the outcome gain but exposes an allocator blind spot that leaves one short-range unit out of range. The attempted fix passed source tests but failed native casualty gates in [ACH-1000](../../agent-board/completed/ACH-1000-annulus-native-matrix.md); both source files were restored to995. Replay diagnosis and a useful bounded longer-training plan are in progress. These are familiar optimization/regression cases, not held-out transfer. The starting controller below remains the reference.

The subsequent supported-recovery variant retains every original casualty/goal budget and improves this actor to6777 Raid ticks. [Matched replay](../../agent-board/completed/ACH-1010-supported-participation-replay.md) confirms19shots from the previously idle Pawn and a42-tick Moderate7 gain. It slows the older initializer, so it failed the default gate; an explicit default-off option is source-tested/reviewed as an archived patch, awaiting native qualification before a larger campaign. The user requested wrap; larger training has not started. Do not apply these measurements to a different executor or use the rejected broad recovery.

Start with **nominal prediction, Assigned formation, All Raid plans, separated surround transit, and formation232**. This qualified v3 review configuration wins all ten ordinary cases with eight versus production C1's ten losses and9.05% fewer total episode ticks. Its two diagnosed favorable crossings clear97–99 units. One favorable case is24ticks slower; earlier no-focus spacing remains open. This reference combines existing weights with a repaired executor; the constrained-search candidate above remains experimental with explicit participation/spacing limits. It does not change production defaults. [Native reference evidence](../../agent-board/completed/ACH-905-report.md).

Run from the repository root after the [native build setup](../../README.md). The following commands freeze a fresh reference-baseline experiment from the included model. The recipe uses entropy zero, `success_time_v1` and512 updates; it is an experiment, not a proven learning fix.

## Prepare and review the current starting configuration

```powershell
cargo build --release -p ach-train -p ach-runner
if ($LASTEXITCODE -ne 0) { throw 'Build failed; stop before preparing a run.' }
python tools/prepare-motion-experiment.py --mode nominal --travel-formation assigned --raid-plan-mask all --surround-transit separated --base-config examples/bar-efficiency/ppo-reference-positive.json --initial-policy models/platoon/formation-headroom-candidate-2026-10-21.json --out runs/my-spaced-inputs
if ($LASTEXITCODE -ne 0) { throw 'Preparation failed; stop before copying executables.' }
Copy-Item .\target\release\ach-train.exe .\runs\my-spaced-inputs\ach-train.exe
Copy-Item .\target\release\ach-runner.exe .\runs\my-spaced-inputs\ach-runner.exe
(Get-FileHash .\runs\my-spaced-inputs\ach-train.exe -Algorithm SHA256).Hash.ToLowerInvariant() | Set-Content .\runs\my-spaced-inputs\trainer-sha256.txt
(Get-FileHash .\runs\my-spaced-inputs\ach-runner.exe -Algorithm SHA256).Hash.ToLowerInvariant() | Set-Content .\runs\my-spaced-inputs\runner-sha256.txt
git rev-parse HEAD | Set-Content .\runs\my-spaced-inputs\source-revision.txt
.\runs\my-spaced-inputs\ach-runner.exe --scenario runs/my-spaced-inputs/train/00-raid-open-road-favorable-two-defenders.json --seed 7 --platoon-model runs/my-spaced-inputs/initial-policy.json --out runs/my-spaced-replay
```

`runs/my-spaced-inputs` and `runs/my-spaced-replay` must be new directories. Open `runs/my-spaced-replay/replay.html`. The preparer copies policy, maps, catalogs and scenarios into a portable bundle with SHA-256 receipts; it does not build or start training. Pass `--initial-policy` explicitly, since the preparer's older default is independent of the recipe's initial-policy field.

Keep the frozen executables and their hashes with the input bundle. Record the clean source revision used to build them; if source files were edited, preserve that exact source snapshot too. A HEAD string or preparer input receipt alone does not identify a dirty build's complete source. Later local builds must not replace the run's saved executables. A learned model selects platoon plans; the executor still controls movement and firing, so keep that executor when comparing or resuming.

## Start a bounded training experiment

Choose exactly one: the foreground launch or the optional hidden launch below. Both use the same frozen executable and configuration, and require a fresh `runs/my-spaced-training` output directory.

```powershell
.\runs\my-spaced-inputs\ach-train.exe --gradient-config runs/my-spaced-inputs/ppo.json --out runs/my-spaced-training
```

Before preparing an archived experiment, create a fresh recipe beside the supplied recipe, set its desired `iterations` and `actor_archive_interval: 32`, and pass that file to `--base-config`. Keeping it in the same recipe directory preserves its relative scenario paths. Change the source recipe before freezing so the receipt matches the configuration; do not edit a launched run's frozen inputs. The examples above use the supplied512-update recipe with archiving disabled by default.

### Optional hidden Windows launch with an actual exit receipt

This supervises a new child process; it does not attach to a running trainer. The trainer output and supervisor output are separate fresh directories. From the repository root:

```powershell
$root = (Get-Location).Path
$trainer = (Resolve-Path .\runs\my-spaced-inputs\ach-train.exe).Path
$config = (Resolve-Path .\runs\my-spaced-inputs\ppo.json).Path
$trainingOut = Join-Path $root 'runs\my-spaced-training'
$jobPath = Join-Path $root 'runs\my-spaced-inputs\supervisor-job.json'
$job = @{
    command = @($trainer, '--gradient-config', $config, '--out', $trainingOut)
    cwd = $root
    expected_image = $trainer
    expected_image_sha256 = (Get-FileHash -LiteralPath $trainer -Algorithm SHA256).Hash.ToLowerInvariant()
}
[System.IO.File]::WriteAllText($jobPath, ($job | ConvertTo-Json -Depth 5), [System.Text.UTF8Encoding]::new($false))
python tools/supervise-training.py launch --job $jobPath --out runs/my-spaced-supervisor
```

The job contains the full argv with an absolute executable/config/output and explicit working directory. `WriteAllText` writes the JSON as UTF-8 without a BOM. The helper verifies the executable hash and image while alive, owns its child handle, and records the observed return code before optional post-exit diagnostics.

Read `runs/my-spaced-supervisor/final-process.json` for `actual_exit_code`; check `start-process.json` for identity. Trainer console logs are `child.stdout.log`/`child.stderr.log` in that supervisor directory; helper errors are `supervisor.stderr.log`. The trainer's checkpoint, report and history are under `runs/my-spaced-training`. A launch PID or missing process is not exit0, and an exit0 still needs coherent final artifacts and ordinary safety qualification. [Supervisor contract and tests](../../agent-board/completed/ACH-937-supervisor-and-926-audit.md).

After the active process finishes, resume only with the same frozen executable and unchanged inputs/options:

```powershell
.\runs\my-spaced-inputs\ach-train.exe --gradient-resume runs/my-spaced-training --iterations 1024
```

Resume reads its configuration and optimizer state from `checkpoint.json` and verifies unchanged inputs/build; do not also pass `--gradient-config`. The example adds1024 updates to the completed count (512 becomes1536). Changing reward, actor baseline or executor inputs requires a fresh campaign. More updates do not make a failed candidate qualified.

## What the reward prefers

- Successful Raid/Withdraw missions earn a small bonus for the learner side's first objective-success tick, independently of when the opponent finishes. The actor and referee must agree; Raid scenarios use legal witnessed destruction.
- The maximum bonus is `3/N`, where `N` is the initial combat roster, at least one. A casualty costs `12/N`, larger than the whole time bonus plus the maximum action penalty difference. Reinforcements cannot refill lost casualty credit; excess losses still cost points.
- Hold, Defend and Delay receive no early bonus: their requested duration remains part of the objective.
- The new profile also changes survivor credit, the Withdraw retention gate and the action penalty. Compare behavior and retained goals, rather than numerical scores across profiles. Legacy configurations/checkpoints retain their old scoring and serialization.

`training/training.jsonl` records reward components, first-success timing, sampled mission outcomes and optimizer diagnostics. `best-policy.json` is selected on development score; inspect it in ordinary replays before recommending it. Development success alone missed a favorable-training failure in the geometric6479 candidate. See [results and limitations](../../design-docs/ACH-Efficiency-Results.md).

## Experimental exploration temperature

PPO recipes may set `"sampling_temperature": 0.25` before inputs are frozen. Omitted or explicit `1.0` preserves normal sampling. Lower values concentrate sampled choices around the actor's preferred plans; rollout probabilities, PPO updates and diagnostics use the same temperature. Greedy evaluation and exported models retain the base weights. This option is experimental, requires PPO, and does not establish safer or stronger learning.

Use `"diagnostics": true` for the bounded comparison. Non-default temperature adds a `sampling_temperature` history summary with chosen-action switches, deviations from the traced greedy choice, and zero/nonzero reference-advantage counts. These describe exploration; greedy goal, casualty and timing checks remain separate. Changing temperature requires a fresh campaign, and the new source build cannot resume an older frozen binary's checkpoint. [Implementation and limits](../../agent-board/completed/ACH-976-report.md), [bounded real-scenario probe](../../agent-board/completed/ACH-978-temperature-probe-preparation.md).

## Older formation experiments

The preparer supports an independent `--travel-formation` override:

| Option | Learner-side effect |
| --- | --- |
| omitted | Preserve each source scenario's setting. |
| `assigned` | Remove the key, restoring the existing executor default. |
| `line` | Explicitly enable the experimental advance line. |

Only `bots[side]` changes; opposition and objectives remain unchanged. The override is independent of `--mode`. Historical execution with Line or nondefault motion is rejected before output creation. The receipt records the override and each scenario's resulting formation; all output hashes and relative resources survive relocation. [Focused tests](../../tools/test_prepare_motion_experiment.py).

Line preserves natural lateral order before combat while respecting Pincer/Regroup parent jobs. It remains default-off: the corrected turn-aware pilot lost one of six raids and doubled casualties. `ppo-success-time.json` plus geometric6479 is retained as a matched experimental initializer, not the recommended starting recipe. Both Assigned and Line versions of that candidate fail favorable Raid seeds7/19.

`geometric6479` means selection iteration6479, stored in `models/platoon/geometric-headroom-candidate-2026-10-21.json`. Its Assigned/Line variants use the same weights and different executor flags.

The matched512 reward comparison selected unchanged initial weights in both arms. During its extension, the new profile selected iteration2217: ten of ten ordinary goals versus eight of ten for its initializer under that exact older Line controller. Reusing those weights under current Assigned instead increases time and casualties; they are not promoted. Those older frozen8192 campaigns are completed; this paragraph records their earlier selection/portability findings, not active jobs. The separate historical turn-aware Assigned run used a different initializer; it is not a matched arm of that comparison. [Campaign analysis](../../agent-board/completed/ACH-858-matched-reward-results.md).

## Raid plan-set ablation

The preparer also accepts `--raid-plan-mask all|no_screen`. Omitted preserves each scenario; `all` removes the key; `no_screen` sets only the learner. The option affects free learned-policy Raid choices without a protected asset. Fixed policies ignore it; lifecycle and forced plan dwell still apply. The changed option has a distinct configuration fingerprint and manifest disclosure.

This is a diagnostic option, **not a recommended default**. It stops the measured Screen/Pincer cycle and wins the two favorable raids, but loses a previously won development raid and increases casualties. [Native comparison](../../agent-board/completed/ACH-865-native-results.md). Keep it out of a production configuration. A changed action set or reward profile requires a new training bundle.

## Historical nominal-Off formation232 review

Before the separated-transit repair, formation232 reused with the nominal Assigned Off executor won all ten development/positive training cases. It finished9.6% faster overall than C1 with9 versus10 losses; moderate seed7 added one casualty, so it remains unpromoted. This checkpoint predates the new time reward. Continuous playback also found closer transient passes (about27 versus78 units in one matched raid), so faster completion does not establish better formation safety.

```powershell
cargo run --release -p ach-runner -- --scenario examples/bar-formation-combat/training/raid-open-road-favorable-two-defenders.json --seed 7 --platoon-model models/platoon/formation-headroom-candidate-2026-10-21.json --out runs/my-formation-review
```

Open `runs/my-formation-review/replay.html`. In this matched case it completes in997ticks versus the prior candidate's1351, with the same one casualty. [Full case comparison](../../agent-board/completed/ACH-872-production-contrast.md). These older Off results do not describe the separated configuration above; production defaults remain unchanged.

## Compact native evaluation

Use `--evidence metrics` when you need outcomes and first-success times without a replay:

```powershell
cargo run --release -p ach-runner -- --scenario examples/bar-formation-combat/training/raid-open-road-favorable-two-defenders.json --seed 7 --platoon-model models/platoon/formation-headroom-candidate-2026-10-21.json --evidence metrics --out runs/my-formation-metrics
```

The new directory contains `metrics.json`: retained outcomes, per-side first-success ticks, final native state hash, resolved configuration, model/input fingerprints and build identity. It executes the same per-tick native physics as a full run. It reduces evidence generation and disk use; it is not the deferred approximate hyper-training path. Omit the option for an ordinary replay. Existing outputs are never overwritten.

## Positive Raid warm-up and advantage experiment

`ppo-success-time-positive.json` samples only the two existing favorable/moderate Raids, from formation232, while keeping the original three development scenarios. It is a bounded learning experiment. The completed matched512 Legacy/new-profile comparison did **not** produce a safer, faster policy; neither selected model passed ordinary qualification. Original hard Raid failures remain report-only controls. [Results](../../agent-board/completed/ACH-890-report.md).

The explicit experiment is `ppo-reference-positive.json`: entropy zero and `actor_advantage_baseline: initial_reference`. The paired control removes that key (default GAE) and also sets entropy zero. Reference mode uses a frozen initial greedy score for each training scenario/seed when assigning actor advantages; the critic still trains on its normal targets. This tests a different baseline, not a proven learning fix. The implemented matched512 pilot is complete: neither arm produced a faster safe candidate under [ordinary qualification](../../agent-board/completed/ACH-902-report.md). The matched8192 duration pair is completed, as are the v3 reference and matched GAE4096 endpoints: all four runs failed to produce a qualified faster-safe replacement. [Endpoint audit](../../agent-board/completed/ACH-923-training-endpoints.md), [matched GAE completion and exit caveat](../../agent-board/completed/ACH-926-matched-v3-gae.md). Never resume an older GAE campaign with changed options.

Reference mode requires PPO, an explicit initial model, `gamma: 1` and `gae_lambda: 1`. It adds one counted greedy reference episode per training scenario/seed at startup, stores the scores and their input/model identity, and reuses them on resume. `gae` is the unchanged default. With zero entropy, an all-zero actor gradient leaves actor optimizer state untouched; critic training continues. Clipping and batch standardization still limit the interpretation of this experiment. No faster learned result has passed every declared safety gate.

## Completed archive evidence and current limits

Both v3 4096-update arms have complete native archives of129 actors (0..4096 every32). Full ten-case screens evaluated1290 cells per arm. The reference arm has four safety-passing actors including the initializer, but each changed safe actor is slower; the matched GAE arm has only the initializer passing all safety gates. No faster-safe learned update qualifies. [Reference full screen](../../agent-board/completed/ACH-924-full-endpoint-screen.md), [matched GAE full screen](../../agent-board/completed/ACH-936-gae-full-archive.md).

These are repeatedly evaluated development/regression cases, not untouched transfer or a statistical claim from multiple training seeds. First-success speed counts only after retained goals, actor/referee completion and every cell's casualty budget pass. The new Screen pacing prototype remains unqualified; it is not selected by this guide's flags.

## Preserve intermediate actors during training

Set `"actor_archive_interval": 32` in a fresh gradient configuration to save the initial model, every32updates and the final update under `actor-archive/`. Each model has metadata binding its iteration, SHA-256, inputs and build. These are raw policies requiring ordinary qualification; `best-policy.json` remains the independent development selection.

The trainer writes these files directly. No external snapshot monitor is required. Resume verifies existing files and can repair the latest partial pair from checkpoint state; corrupt or missing earlier archives are reported. Zero or omitted disables archiving and preserves existing learning and artifacts. Use the frozen executable belonging to the run when resuming. [Implementation and checks](../../agent-board/completed/ACH-908-report.md).

## Warm-start native evolution

The ES trainer now accepts `initial_policy`, resolved relative to its configuration file. The model's ordered inputs/actions and hidden size must match the configuration. Its actual bytes are bound into the experiment; resume continues stored ES state and rejects changed model inputs. Omitting the field preserves the original default initialization. This capability does not establish a learned improvement.

After building the release trainer as above, prepare a fresh small ES experiment with the same starting controller:

```powershell
python tools/prepare-motion-experiment.py --mode nominal --travel-formation assigned --raid-plan-mask all --surround-transit separated --base-config examples/bar-efficiency/es-warm-start.json --initial-policy models/platoon/formation-headroom-candidate-2026-10-21.json --out runs/my-es-inputs
if ($LASTEXITCODE -ne 0) { throw 'Preparation failed.' }
Copy-Item .\target\release\ach-train.exe .\runs\my-es-inputs\ach-train.exe
.\runs\my-es-inputs\ach-train.exe --config runs/my-es-inputs/ppo.json --out runs/my-es-training
```

The preparer names its configuration `ppo.json` for both algorithms; `--config` selects evolution, while `--gradient-config` selects gradient training. This example uses two positive Raid training families and the existing development cases,16 generations and16 candidates per generation. Its output still needs the original per-case qualification; scalar fitness can prefer casualty trades across cases. Preserve source/executable hashes as described above. [Implementation and verification](../../agent-board/completed/ACH-991-es-warm-start-integration.md).

## Experimental constrained tempo search

The measured experimental actor is archived as [safe-tempo-review](../../models/platoon/safe-tempo-review-2026-10-21.json), with [runtime, qualification and limitations](../../models/platoon/safe-tempo-review-2026-10-21.metadata.json). Its measured gains require the qualified995 executor; rejected1000 geometry is incompatible with that claim. Production defaults remain unchanged.

Use the same prepared ES inputs with the separate `--safe-tempo-config` mode to rank per-case goal and casualty violations before completion time:

```powershell
.\runs\my-es-inputs\ach-train.exe --safe-tempo-config runs/my-es-inputs/ppo.json --out runs/my-safe-tempo
```

The explicit initializer must pass every configured goal and actor-completion check before an output directory is created. Its actual losses become separate budgets for each case and seed. Raid/Withdraw first-success ticks count only after those constraints; duration missions still need their requested duration. Both `train` and `development` participate in optimization in this mode. They are regression data, not held-out validation.

`safe-policy.json` retains the fastest fully feasible policy seen, starting from the initializer. `raw-development-best-policy.json` is diagnostic and may violate the constraints. The immutable reference, safe-model evidence and exact optimizer state are bound into the checkpoint. Safe on these configured cases does not establish transfer robustness or full BAR compatibility. [Mode contract and review](../../agent-board/completed/ACH-992-constrained-tempo-es.md).

After the process actually exits, resume with the same frozen executable and unchanged inputs:

```powershell
.\runs\my-es-inputs\ach-train.exe --safe-tempo-resume runs/my-safe-tempo --generations 16
```

This adds16 generations without repeating the reference episodes. With `N` configured case/seed pairs and population `P`, counted episodes are `N * (1 + generations * (P + 1))`: one reference, every candidate, and one updated center. This differs from the legacy ES budget. A generation count or feasible saved artifact does not establish process exit0 or improvement over the initializer; inspect the supervisor exit receipt and compare the saved timing and per-case evidence.

## Historical turn-aware Assigned recipe

The older initializer at selection520 passed ten ordinary cases under its reviewed controller but lost four units on one moderate Raid. It remains unpromoted. The former starting commands are retained below for reference; a new build does not recreate their archived controller or results. Use the original frozen executable/source for historical reproduction. The nominal separated workflow above is the current starting point.

```powershell
cargo build --release -p ach-train
python tools/prepare-motion-experiment.py --mode turn-aware --travel-formation assigned --base-config examples/bar-efficiency/ppo-success-time-turn-aware.json --initial-policy models/platoon/turn-aware-headroom-candidate-2026-10-21.json --out runs/my-efficiency-inputs
Copy-Item .\target\release\ach-train.exe .\runs\my-efficiency-inputs\ach-train.exe
Get-FileHash .\runs\my-efficiency-inputs\ach-train.exe -Algorithm SHA256 | Out-File .\runs\my-efficiency-inputs\executable-hash.txt
.\runs\my-efficiency-inputs\ach-train.exe --gradient-config runs/my-efficiency-inputs/ppo.json --out runs/my-efficiency-training --iterations 8192
```
