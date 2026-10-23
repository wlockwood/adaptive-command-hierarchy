# Bounded native training

The campaign tools freeze a trainer, model and inputs, run finite chunks, and stop when the generation, time, disk or progress limit is reached. They resume the same optimizer and preserve the child's actual exit code.

The retained 64-input research initializer passes all 40 historical goal/casualty checks and 12 of 28 new cases, versus 10 for the old initializer. Its paired fixed-center seed reaches 10; the improvement covers two combat seeds in one geometry. Sixteen new cases remain unresolved. The completed 32-generation comparison binding all 68 cases retained competence but added no further mission successes. A day-long extension of that recipe is not recommended. See [current readiness](../agent-board/ACH-1019-extended-training-readiness.md).

## Run a bounded competence experiment

From this repository in PowerShell, choose unused output names:

```powershell
$repoPath = (Get-Location).Path
New-Item -ItemType Directory -Force runs | Out-Null
cargo build --release -p ach-train --locked
python tools/prepare-safe-campaign.py --trainer "$repoPath/target/release/ach-train.exe" --initial-policy "$repoPath/models/platoon/competence-bootstrap-v2-2026-10-23.json" --out runs/extended-inputs --hours 1 --max-generations 64 --patience-generations 32 --allow-infeasible-reference --all-retention --reference-guard
python tools/run-safe-campaign.py --plan "$repoPath/runs/extended-inputs/plan.json" --out runs/extended-campaign
```

The checked-in initializer already uses v2. Preparation copies the executable, model, 34 exposed scenarios and their unchanged map/catalog resources. It creates two optimizer seeds, each evaluating 68 scenario/seed cases per proposal: 28 new optimization cells plus all 40 consumed historical retention cells. Every historical family keeps its exact combat seeds. Train and development are both used by this search. The separate E3 evaluation scenarios are not copied or executed.

The initializer already fails some new cases. `--allow-infeasible-reference` explicitly permits competence training from that baseline. Until every current optimization case passes its goals, actor evidence, timing and casualty limits, the trainer writes `search-policy.json` and reports bootstrap state. It publishes `safe-policy.json` only after current-case feasibility. That artifact still needs the separate original guard qualification and final evaluation before promotion.

`--reference-guard` permits adoption only when every existing reference casualty cap and already-qualified reference case is retained. It uses the declared proposal factors 1, 0.1, 0.01 and 0.001 with named parameter scales and a reward tie-break for exactly equal infeasible keys. `--all-retention` includes the complete portable historical guard archive; omitting it reproduces the earlier 40-cell recipe with only 12 internal historical guards. Preparation uses at most 16 native workers in one active seed and population 16. Keep the separate `--target-sight` observer experiment off for this comparison.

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

A plateau stops a seed when its constraint key has not improved for the configured patience. Accepted equal-key reward gains remain visible but do not reset patience. Constraint progress is observed at completed chunk boundaries; the first completed chunk initializes it, and an older controller state receives one persisted patience window on migration. Wall time includes controller downtime; a running bounded chunk can finish after the deadline. Default disk reserve is 10 GiB. Completed campaigns stop polling. Generation completion and clean process exits do not establish stronger tactics.

Once a recipe demonstrates continued useful improvement and passes the readiness gates, prepare a new campaign with the qualified initializer, `--hours 24`, a suitable generation ceiling and a longer patience limit. Do not merely extend a failed frozen recipe or reuse an output name. Training stores compact metrics/checkpoints rather than a replay per episode; request ordinary full replays only for selected review cases.

For lower-level contracts and tests, see the [controller report](../agent-board/ACH-1025-report.md), [policy interface](../agent-board/ACH-1020-policy-interface-v2.md), [search](../agent-board/ACH-1021-feasible-search.md), and the [gradient reference](GRADIENT-TRAINING.md).
