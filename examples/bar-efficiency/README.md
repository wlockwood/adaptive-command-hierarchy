# Train for earlier successful completion

These recipes opt into `success_time_v1`. The original `legacy` reward remains the default. Neither recipe changes production weights automatically.

Run from the repository root after the [native build setup](../../README.md). The model files below are included in the checkout.

Start with the turn-aware **Assigned** experiment. Its initializer (selection iteration520, `models/platoon/turn-aware-headroom-candidate-2026-10-21.json`) passed ten ordinary development and positive training cases; it remains unpromoted and lost four units on one moderate raid. This run tests whether learning can improve timing while retaining mission success and casualties.

```powershell
cargo build --release -p ach-train
python tools/prepare-motion-experiment.py --mode turn-aware --travel-formation assigned --base-config examples/bar-efficiency/ppo-success-time-turn-aware.json --initial-policy models/platoon/turn-aware-headroom-candidate-2026-10-21.json --out runs/my-efficiency-inputs
Copy-Item .\target\release\ach-train.exe .\runs\my-efficiency-inputs\ach-train.exe
Get-FileHash .\runs\my-efficiency-inputs\ach-train.exe -Algorithm SHA256 | Out-File .\runs\my-efficiency-inputs\executable-hash.txt
.\runs\my-efficiency-inputs\ach-train.exe --gradient-config runs/my-efficiency-inputs/ppo.json --out runs/my-efficiency-training --iterations 8192
```

For this first launch, `runs/my-efficiency-inputs` and `runs/my-efficiency-training` must not exist; the commands create them. The preparer copies policy, maps, catalogs and scenarios into a portable input bundle with SHA-256 receipts. It does not build or start training. Pass `--initial-policy` explicitly: the preparer otherwise uses its own older default, irrespective of the base recipe's `initial_policy`.

A model is the learned platoon plan selector; movement and firing still use the configured executor. Keep the same executor when comparing or resuming. The commands copy the executable into the input bundle and record its hash, so later local builds cannot silently replace it. Keep that directory and the source revision/snapshot identified by its receipt. Resume the same run with its saved executable and existing training output:

```powershell
.\runs\my-efficiency-inputs\ach-train.exe --gradient-resume runs/my-efficiency-training --iterations 1024
```

Run the resume command after the active process finishes. Changing the reward profile or inputs requires a fresh campaign.

## What the reward prefers

- Successful Raid/Withdraw missions earn a small bonus for the learner side's first objective-success tick, independently of when the opponent finishes. The actor and referee must agree; Raid scenarios use legal witnessed destruction.
- The maximum bonus is `3/N`, where `N` is the initial combat roster, at least one. A casualty costs `12/N`, larger than the whole time bonus plus the maximum action penalty difference. Reinforcements cannot refill lost casualty credit; excess losses still cost points.
- Hold, Defend and Delay receive no early bonus: their requested duration remains part of the objective.
- The new profile also changes survivor credit, the Withdraw retention gate and the action penalty. Compare behavior and retained goals, rather than numerical scores across profiles. Legacy configurations/checkpoints retain their old scoring and serialization.

`training/training.jsonl` records reward components, first-success timing, sampled mission outcomes and optimizer diagnostics. `best-policy.json` is selected on development score; inspect it in ordinary replays before recommending it. Development success alone missed a favorable-training failure in the geometric6479 candidate. See [results and limitations](../../design-docs/ACH-Efficiency-Results.md).

## Formation experiments

The preparer supports an independent `--travel-formation` override:

| Option | Learner-side effect |
| --- | --- |
| omitted | Preserve each source scenario's setting. |
| `assigned` | Remove the key, restoring the existing executor default. |
| `line` | Explicitly enable the experimental advance line. |

Only `bots[side]` changes; opposition and objectives remain unchanged. The override is independent of `--mode`. Historical execution with Line or nondefault motion is rejected before output creation. The receipt records the override and each scenario's resulting formation; all output hashes and relative resources survive relocation. [Focused tests](../../tools/test_prepare_motion_experiment.py).

Line preserves natural lateral order before combat while respecting Pincer/Regroup parent jobs. It remains default-off: the corrected turn-aware pilot lost one of six raids and doubled casualties. `ppo-success-time.json` plus geometric6479 is retained as a matched experimental initializer, not the recommended starting recipe. Both Assigned and Line versions of that candidate fail favorable Raid seeds7/19.

`geometric6479` means selection iteration6479, stored in `models/platoon/geometric-headroom-candidate-2026-10-21.json`. Its Assigned/Line variants use the same weights and different executor flags.

The matched512 reward comparison selected unchanged initial weights in both arms. During its extension, the new profile selected iteration2217: ten of ten ordinary goals versus eight of ten for its initializer under that exact older Line controller. Reusing those weights under current Assigned instead increases time and casualties; they are not promoted. The exact frozen Legacy/new-profile arms continue to8192. The separate turn-aware Assigned run above uses the corrected source and a different initializer; it is not a matched arm of that comparison. [Campaign analysis](../../agent-board/ACH-858-matched-reward-results.md).

## Raid plan-set ablation

The preparer also accepts `--raid-plan-mask all|no_screen`. Omitted preserves each scenario; `all` removes the key; `no_screen` sets only the learner. The option affects free learned-policy Raid choices without a protected asset. Fixed policies ignore it; lifecycle and forced plan dwell still apply. The changed option has a distinct configuration fingerprint and manifest disclosure.

This is a diagnostic option, **not a recommended default**. It stops the measured Screen/Pincer cycle and wins the two favorable raids, but loses a previously won development raid and increases casualties. [Native comparison](../../agent-board/ACH-865-native-results.md). Keep it out of a production configuration. A changed action set or reward profile requires a new training bundle.

## Review a faster candidate

The earlier formation232 checkpoint, reused with the current nominal Assigned executor, wins all ten development/positive training cases. It finishes9.6% faster overall than C1 with9 versus10 losses; moderate seed7 adds one casualty, so it remains unpromoted. This checkpoint predates the new time reward. Continuous playback also finds closer transient passes (about27 versus78 units in one matched raid), so faster completion does not establish better formation safety.

```powershell
cargo run --release -p ach-runner -- --scenario examples/bar-formation-combat/training/raid-open-road-favorable-two-defenders.json --seed 7 --platoon-model models/platoon/formation-headroom-candidate-2026-10-21.json --out runs/my-formation-review
```

Open `runs/my-formation-review/replay.html`. In this matched case it completes in997ticks versus the prior candidate's1351, with the same one casualty. [Full case comparison](../../agent-board/ACH-872-production-contrast.md). The existing production default is unchanged.

## Compact native evaluation

Use `--evidence metrics` when you need outcomes and first-success times without a replay:

```powershell
cargo run --release -p ach-runner -- --scenario examples/bar-formation-combat/training/raid-open-road-favorable-two-defenders.json --seed 7 --platoon-model models/platoon/formation-headroom-candidate-2026-10-21.json --evidence metrics --out runs/my-formation-metrics
```

The new directory contains `metrics.json`: retained outcomes, per-side first-success ticks, final native state hash, resolved configuration, model/input fingerprints and build identity. It executes the same per-tick native physics as a full run. It reduces evidence generation and disk use; it is not the deferred approximate hyper-training path. Omit the option for an ordinary replay. Existing outputs are never overwritten.

## Positive Raid warm-up and advantage experiment

`ppo-success-time-positive.json` samples only the two existing favorable/moderate Raids, from formation232, while keeping the original three development scenarios. It is a bounded learning experiment. The completed matched512 Legacy/new-profile comparison did **not** produce a safer, faster policy; neither selected model passed ordinary qualification. Original hard Raid failures remain report-only controls. [Results](../../agent-board/ACH-890-report.md).

The explicit experiment is `ppo-reference-positive.json`: entropy zero and `actor_advantage_baseline: initial_reference`. The paired control removes that key (default GAE) and also sets entropy zero. Reference mode uses a frozen initial greedy score for each training scenario/seed when assigning actor advantages; the critic still trains on its normal targets. This tests a different baseline, not a proven learning fix. The implemented matched512 pilot is complete: neither arm produced a faster safe candidate under [ordinary qualification](../../agent-board/ACH-902-report.md). A fresh matched8192 duration trial is preparing; its results cannot be assumed from development scores. Never resume an older GAE campaign with changed options.

Reference mode requires PPO, an explicit initial model, `gamma: 1` and `gae_lambda: 1`. It adds one counted greedy reference episode per training scenario/seed at startup, stores the scores and their input/model identity, and reuses them on resume. `gae` is the unchanged default. With zero entropy, an all-zero actor gradient leaves actor optimizer state untouched; critic training continues. Clipping and batch standardization still limit the interpretation of this experiment. No safer or faster learned result has been qualified.

## Spaced combat review

The v3 traffic repair with formation232 is a review candidate: ten ordinary goals, eight versus production C1's ten losses, and9.05% fewer total episode ticks. The two traced favorable crossing pairs remain97–99 units apart. One favorable case is24ticks slower; earlier no-focus spacing remains open. This result combines existing learned weights with a repaired executor, not a newly learned time-reward gain. [Native comparison](../../agent-board/ACH-905-report.md).

Prepare an explicit learner-only configuration and play it:

```powershell
python tools/prepare-motion-experiment.py --mode nominal --surround-transit separated --base-config examples/bar-efficiency/ppo-reference-positive.json --initial-policy models/platoon/formation-headroom-candidate-2026-10-21.json --out runs/my-spaced-inputs
cargo run --release -p ach-runner -- --scenario runs/my-spaced-inputs/train/00-raid-open-road-favorable-two-defenders.json --seed 7 --platoon-model runs/my-spaced-inputs/initial-policy.json --out runs/my-spaced-replay
```

Open `runs/my-spaced-replay/replay.html`. The repair uses current own movement and the actual decision interval to yield before braking becomes unsafe. A held unit can keep firing while teammates pass. Extended avoidance waypoints must progress toward the assigned station. Default Off behavior is preserved.

## Preserve intermediate actors during training

Set `"actor_archive_interval": 32` in a fresh gradient configuration to save the initial model, every32updates and the final update under `actor-archive/`. Each model has metadata binding its iteration, SHA-256, inputs and build. These are raw policies requiring ordinary qualification; `best-policy.json` remains the independent development selection.

The trainer writes these files directly. No external snapshot monitor is required. Resume verifies existing files and can repair the latest partial pair from checkpoint state; corrupt or missing earlier archives are reported. Zero or omitted disables archiving and preserves existing learning and artifacts. Use the frozen executable belonging to the run when resuming. [Implementation and checks](../../agent-board/ACH-908-report.md).
