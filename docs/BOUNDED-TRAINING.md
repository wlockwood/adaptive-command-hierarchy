# Bounded native training

This guide preserves historical fixed-curriculum experiments and their exact-resume workflow. The corrected general training direction is [procedural faction/value/size sampling](../examples/bar-procedural-battles/README.md). The fixed 20v20/10v40 examples and the 68/84-cell studies are regression/research artifacts, not training-design boundaries. ACH-1055 has stopped for patience; do not extend it as broad training. Scale/value inputs, resource-aware reward and fresh-batch orchestration remain next under ACH-1060–1062.

The campaign tools freeze a trainer, model and inputs, run finite chunks, and stop when the generation, time, disk or progress limit is reached. They resume the same optimizer and preserve the child's actual exit code.

The retained 64-input research initializer passes all 40 historical goal/casualty checks and 12 of 28 new cases, versus 10 for the old initializer. Its paired fixed-center seed reaches 10; the improvement covers two combat seeds in one geometry. Sixteen new cases remain unresolved. The completed 32-generation comparison binding all 68 cases retained competence but added no further mission successes. A day-long extension of that recipe is not recommended. See [current readiness](../agent-board/completed/ACH-1019-extended-training-readiness.md).

Recovery can leave gaps in the history log even when the optimizer checkpoint has advanced. History is an operational record, not checkpoint authority: a missing history row does not prove a missing update, and campaign decisions do not read that log. This is an accepted visibility limitation; use the owned completion receipt and checkpoint for progress.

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

The initializer already fails some new cases. `--allow-infeasible-reference` explicitly permits competence training from that baseline. Until every current optimization case passes its goals, actor evidence, timing and casualty limits, the trainer writes `search-policy.json` and reports bootstrap state. It publishes `safe-policy.json` only after current-case feasibility. That artifact still needs the separate original guard qualification and final evaluation before promotion. A settled run holds exactly one of the two names: publishing `safe-policy.json` removes `search-policy.json` in the same journaled commit (so recovery repeats the removal), and resume refuses a run in which both exist.

Interface caveats. The v2 policy schema is immutable: its aggregate enemy features (indices 15 and 16) cover only visible contacts with a public profile (and, for 16, a known health fraction), so radar-only blips read as no enemy force there. It marks target health and sight coverage as unknown honestly but not unidentified enemies; prefer v3, which adds identity/cost coverage and an unknown-potential-combatant count, for new training. The policy features see the full snapshot, including detached evasive scouts' sensors, while the action mask sees the scout-free platoon view. Toggling evasive scouting therefore changes a trained v2 or v3 model's inputs; do not enable both together in training without a pinned test of the intended behavior.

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

A plateau stops a seed when its constraint key has not improved for the configured patience. Accepted equal-key reward gains remain visible but do not reset patience. Constraint progress is observed at completed chunk boundaries; the first completed chunk initializes it, and an older controller state receives one persisted patience window on migration. Wall time includes controller downtime; a running bounded chunk can finish after the deadline. Default disk reserve is 10 GiB. Completed campaigns stop polling. If a launched chunk never produces its owned `final-process.json` (killed helper, reboot), the controller never relaunches or kills anything. It keeps waiting until the wall limit plus a one-hour grace has passed, then fails with `unreconciled_launch_past_deadline` and records the helper launch evidence under `unreconciled_launch` in `status.json`; resuming still reconciles a receipt that appears later. The same fail-closed stop applies sooner on a full disk: if a launched chunk has no receipt and free space is already below the reserve, the controller does not wait for the deadline; it fails at once with `unreconciled_launch_low_disk`, records `available_bytes` and `minimum_free_bytes` beside the helper launch evidence, keeps the pending reservation and folder, and kills and relaunches nothing. A valid owned receipt that is present is always reconciled first, and a receipt that appears later is still reconciled on resume. The progress and checkpoint authority remains the owned `final-process.json`; this stop does not re-derive it. Generation completion and clean process exits do not establish stronger tactics.

Once a recipe demonstrates continued useful improvement and passes the readiness gates, prepare a new campaign with the qualified initializer, `--hours 24`, a suitable generation ceiling and a longer patience limit. Do not merely extend a failed frozen recipe or reuse an output name. Training stores compact metrics/checkpoints rather than a replay per episode; request ordinary full replays only for selected review cases.

For lower-level contracts and tests, see the [controller report](../agent-board/completed/ACH-1025-report.md), [policy interface](../agent-board/completed/ACH-1020-policy-interface-v2.md), [search](../agent-board/completed/ACH-1021-feasible-search.md), and the [gradient reference](GRADIENT-TRAINING.md).
