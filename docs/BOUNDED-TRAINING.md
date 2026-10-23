# Bounded native training

The campaign tools freeze a trainer, model and inputs, run finite chunks, and stop when the generation, time, disk or progress limit is reached. They resume the same optimizer and preserve the child's actual exit code.

The new 64-input platoon policy and search are still being qualified. The best current bootstrap completes 22 of 28 fresh cases, but fails six goals and several casualty limits. A day-long extension of the completed recipe is not recommended. See [current readiness](../agent-board/ACH-1019-extended-training-readiness.md) for the active experiment and retained failures.

## Run a bounded competence experiment

From this repository in PowerShell, choose unused output names:

```powershell
$repoPath = (Get-Location).Path
New-Item -ItemType Directory -Force runs | Out-Null
cargo build --release -p ach-train --locked
.\target\release\ach-train.exe --upgrade-platoon-policy models/platoon/diverse-review-2026-10-22.json --out runs/extended-initial-v2.json
python tools/prepare-safe-campaign.py --trainer "$repoPath/target/release/ach-train.exe" --initial-policy "$repoPath/runs/extended-initial-v2.json" --out runs/extended-inputs --hours 1 --max-generations 64 --patience-generations 16 --allow-infeasible-reference
python tools/run-safe-campaign.py --plan "$repoPath/runs/extended-inputs/plan.json" --out runs/extended-campaign
```

Migration appends zero weights for the new observations and preserves the old model's decisions. Preparation copies the executable, model, 20 exposed scenarios and their unchanged map/catalog resources. It creates two optimizer seeds, each evaluating 40 scenario/seed cases per proposal. The original six guard families keep their exact historical combat seeds; the new cases use their frozen seed pairs. Train and development are both used by this search. The separate E3 evaluation scenarios are not copied or executed.

The initializer already fails some new cases. `--allow-infeasible-reference` explicitly permits competence training from that baseline. Until every current optimization case passes its goals, actor evidence, timing and casualty limits, the trainer writes `search-policy.json` and reports bootstrap state. It publishes `safe-policy.json` only after current-case feasibility. That artifact still needs the separate original guard qualification and final evaluation before promotion.

Preparation defaults to at most 16 native workers in one active seed, population 16, broad named perturbation scales, and the measured raw-reward tie-break for exactly equal infeasible constraint keys. The experimental multiscale schedule did worse in the bounded comparison and is not selected by this recipe. `--target-sight` enables the separately tested observer experiment; leave it off when reproducing the ordinary executor. Its fresh failures remain under investigation.

## Monitor and resume

The campaign console and `runs/extended-campaign/status.json` report the active seed/chunk, generation, episode/tick counts, measured throughput, last accepted improvement and actual child exit. The checkpoint is the optimizer's saved state; a combat seed controls episode randomness, while an optimizer seed controls the search proposals.

Stop the controller with Ctrl+C. The currently owned hidden trainer may finish its finite chunk. Resume with:

```powershell
python tools/run-safe-campaign.py --resume "$repoPath/runs/extended-campaign"
```

Resume reconciles the owned final receipt before scheduling another chunk. It never launches a second copy of pending work or recreates the initial reference episodes. Changed executable/input bytes are refused. An unresolved receipt stays pending for inspection.

A read-only snapshot of an individual seed is also available:

```powershell
python tools/watch-safe-tempo.py runs/extended-campaign/runs/seed127
```

A plateau stops a seed once its accepted incumbent has not improved for the configured patience. Wall time includes controller downtime; a running bounded chunk can finish after the deadline. Default disk reserve is 10 GiB. Completed campaigns stop polling. Generation completion and clean process exits do not establish stronger tactics.

Once a recipe demonstrates continued useful improvement and passes the readiness gates, prepare a new campaign with the qualified initializer, `--hours 24`, a suitable generation ceiling and a longer patience limit. Do not merely extend a failed frozen recipe or reuse an output name. Training stores compact metrics/checkpoints rather than a replay per episode; request ordinary full replays only for selected review cases.

For lower-level contracts and tests, see the [controller report](../agent-board/ACH-1025-report.md), [policy interface](../agent-board/ACH-1020-policy-interface-v2.md), [search](../agent-board/ACH-1021-feasible-search.md), and the [gradient reference](GRADIENT-TRAINING.md).
