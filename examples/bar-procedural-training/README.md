# Fresh encounter training

The [October 25 overnight review](../../design-docs/ACH-Overnight-Review-2026-10-25.md) includes the selected checkpoint, matched results, replays and a prepared 32-worker continuation command. Use that command for the currently prepared campaign; the examples below explain the general workflow.

From this repository in PowerShell, start a new campaign with an explicit local cutoff:

```powershell
python -B tools/run-procedural-training.py --out runs/my-training --stop-at "2026-10-25T07:00:00-07:00"
```

Use an unused output name and a future timestamp. This command stays in the foreground; leave its terminal open. The controller owns hidden trainer processes; a foreground controller still needs its terminal left open.

Prerequisites for this checkout are the qualified catalog at `runs/ach-1059/export-qualified/catalog.json`, the bootstrap policy in `models/platoon/`, and the current release trainer. To rebuild the trainer using the existing cache:

```powershell
cargo build --release -p ach-train --locked --offline --target-dir runs/ach-809/target
```

For a fresh checkout, first follow [MiniBAR setup](../../README.md) and [source-backed catalog export](../bar-procedural-battles/README.md). Supply exported paths using `--catalog` and `--pools` if they differ from the local defaults. Omit `--offline` when dependencies must be downloaded.

The controller freezes the executable, scripts (including the slope helper and pinned movement profiles), catalog, pools, initial policy, settings and absolute cutoff. It samples 24 new encounters per batch: separate train/development scenarios, mixed Armada/Cortex/Legion ground units, varied squad sizes and force sizes from one through 256 per side. Most encounters target resource parity; some deliberately vary strength or numerical advantage. Configure another bounded size range with `--sampling-config FILE`; the first implementation supports up to 512 per side. These are optimization scenarios, not independent assessment.

On a machine with more CPU capacity, increase both workers and the number of queued encounters. For example, this prepares or starts a separate 24-worker learner with 128 cases per batch (96 train, 32 development):

```powershell
python -B tools/run-procedural-training.py --out runs/my-parallel-training --stop-at "2026-10-25T07:00:00-07:00" --workers 24 --sampling-config examples/bar-procedural-training/parallel-128.json
```

Choose a future cutoff. The default is at most eight workers; the controller currently accepts up to 32. Native matches are independent worker jobs, but each match runs sequentially. Every evaluation/rollout phase waits for its slowest match, so utilization can drop sharply at a phase's end even with a larger queue. Increasing worker count alone cannot accelerate the last match. Larger batches also change the amount of experience used per update, so compare retained checkpoints on the same review cases. Multiple concurrent campaigns are independent learners with separate optimizers; their weights are not merged. Count workers across campaigns and retain disk headroom. Existing frozen campaigns keep their original worker count and settings.

For a **new campaign**, two optional performance controls queue estimated longer matches first and combine independent initial work. This recipe only prepares the campaign, using a cutoff two hours from now; choose an unused output directory:

```powershell
$cutoff = (Get-Date).AddHours(2).ToString("o")
python -B tools/run-procedural-training.py --out runs/my-performance-training --stop-at $cutoff --prepare-only --episode-schedule longest_estimated_work_first_v1 --initial-phase-fusion dev_train_first_rollout_v1
```

Start that prepared campaign before its cutoff with:

```powershell
python -B tools/run-procedural-training.py --resume runs/my-performance-training
```

`--resume` starts a prepared campaign as well as continuing an interrupted one. Use the same directory and leave the controller terminal open. Omit `--prepare-only` in the original command if you want preparation and launch together.

Preparation checks trainer capability support before creating the output, then freezes the controls in the campaign plan. Defaults remain input order and separate phases. Resume cannot toggle either control. Fusion puts initial development evaluation, initial training evaluation and the first sampled rollout in one worker queue, retaining the original result order. Post-update development evaluation still waits for the optimizer update.

Add `--diagnostics` when creating a new campaign to record sampled action counts, entropy, critic error, approximate PPO KL and clipping in each batch's `learning-000/training.jsonl`. Diagnostics inspect existing rollouts and updates; they do not add training episodes. The default remains disabled. The setting is frozen and cannot be enabled by passing it to `--resume` on an existing campaign.

The controller enables optional native activity telemetry (`ACH_TRAIN_ACTIVITY_FILE`). While jobs run, its one-second heartbeat refreshes elapsed time, `active_workers`, active-job `duration_seconds` and `single_job_tail_seconds`. Completed episode and tick counts advance only when real work finishes. For the first fused update, step elapsed time excludes the earlier rollout collection; throughput explicitly excludes those precollected episodes and ticks, and ETA is unavailable until a full rollout iteration is measured (or zero when finished).

A small comparison executed 120 episodes across three arms: baseline wall time was 5.42 seconds versus 2.82 seconds with both controls, with exact final actor, critic, optimizer and random state equality. This single-update sample used small exposed cases; it does not establish a general speedup. See the [comparison plan and limitations](../../runs/ach-1080/performance-plan/README.md).

The existing PPO trainer selects four platoon plans. New v3 inputs distinguish large forces and resource value; `resource_value_v1` rewards verified mission completion and retained resource value. Successful time efficiency is bounded below the cost of one cheapest initial casualty. The valuation convention is `metal + energy / 60`, with separate metal/energy accounting retained. This does not yet train squad geometry, construction or terrain-specific actions, and does not credit sensor utility separately.

Each new batch carries the learner's raw actor, critic, Adam optimizer states and random state forward. Batch-best selection resets because different encounters have incomparable scores. No production policy is promoted automatically. Compact checkpoints and reports are retained; full replays are generated separately for selected cases. The controller stops for the deadline, child errors, less than 10 GiB free space, or 12 GiB of campaign artifacts.

Inspect progress:

```powershell
Get-Content runs/my-training/status.json
```

`completed_updates`, `committed_episodes` and `committed_native_ticks` come from committed checkpoints. `phase_activity` reports completed native episodes in the current evaluation or rollout phase. The state ledger records every completed batch and actual child exit; each batch contains the sampled scenario manifest and optimizer checkpoint. `latest-learner-policy.json` is the raw learning policy; `latest-batch-best-policy.json` is only the latest batch's best candidate.

After Ctrl+C or an interrupted controller, resume the same frozen campaign:

```powershell
python -B tools/run-procedural-training.py --resume runs/my-training
```

Resume keeps the original deadline and rejects duplicate ownership or changed frozen inputs. It resumes the last committed learning state; an uncommitted episode can be repeated. A recorded genuine trainer error stops for inspection rather than being retried silently. To train beyond the cutoff, create a new campaign explicitly. Its default initializer is the bootstrap policy. To retain the previous actor's learned weights, add `--initial-policy runs/OLD-CAMPAIGN/latest-learner-policy.json` to the new-campaign command. This starts a fresh critic, optimizer and random state; cross-campaign transfer of their full state is not exposed by this controller. Within one campaign, all of that state continues across batches.

For custom sampling, copy [parallel-128.json](parallel-128.json), change `cases`, `min_units` and `max_units`, then pass its path with `--sampling-config`. The file is a settings object, not a list of scenarios; omitted fields use generator defaults. Keep resource-parity and deliberate-disadvantage settings unless you intend to change the experiment. Add `"differential_terrain": true` only for the separate experimental positioning path described below.

The October24 review found the original encounters were unintentionally capped at1,000 energy. Generator version `ach-procedural-ground-v2-funded` introduced explicit storage and a conservative finite full-horizon weapon-energy bank for the qualified pool, symmetrically for both sides. This isolates combat and does not model economic income. Old frozen campaigns keep their historical budgets. After this runtime change, start a new campaign with fresh optimizer state; do not resume an old native checkpoint across source identities. [Review and replays](../../design-docs/ACH-Overnight-Review-Results.md); the [next campaign recipe](next-campaign-review.json) is prepared with launch disabled.

New generator version `ach-procedural-ground-v3-slope` also fixes movement masks: local height gradients and pinned movement-class limits determine traversability. High flat interiors remain passable; steep surrounding edges can prevent access. Tanks tolerate less slope than ordinary bots; all-terrain classes can cross steeper edges. Unit-level `max_slope` is not used as a class limit. Frozen campaigns and old replays retain their original maps. See [slope correction and replays](../../design-docs/ACH-Slope-Masking-Results.md).

For a separate experimental terrain-positioning run, set `"differential_terrain": true` in a new sampling configuration. Ridge/choke encounters include elevated shelves and side 0 enables `terrain_positioning: tactical_high_ground`. This deterministic preference values accessible hills for all ground combat units, weights cannons and high-trajectory artillery more strongly, and uses disclosed enemy movement and route evidence for an access bonus. It does not add terrain inputs to the learned platoon model. The normal overnight configuration leaves this experiment off; class-specific slope masks still apply to every newly generated map.

General height positioning remains experimental: an artillery survival regression and the [native elevation-range correction](../../agent-board/completed/ACH-1073-elevation-range-mechanics.md) must be resolved before terrain training. Binary slope masks approximate authored geometry; continuous slope speed penalties, exact Recoil terrain sampling and water rules are separate work. [Current positioning results](../../design-docs/ACH-General-High-Ground-Results.md).
