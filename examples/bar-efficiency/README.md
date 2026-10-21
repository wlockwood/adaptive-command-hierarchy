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

The completed matched512 reward comparison selected unchanged initial weights in both arms: no learned speed improvement yet. Its exact frozen Legacy/new-profile arms now continue to8192, using older Line source. The separate turn-aware Assigned run above uses the corrected source and a different initializer; it is not a matched arm of that comparison. [Campaign analysis](../../agent-board/ACH-858-matched-reward-results.md).
