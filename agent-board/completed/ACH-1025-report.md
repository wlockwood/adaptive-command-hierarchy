# ACH-1025: bounded safe-training campaign supervisor

Implemented [`tools/run-safe-campaign.py`](../../tools/run-safe-campaign.py) and [fake-child tests](../../tools/test_run_safe_campaign.py). No native episode, Cargo command, real trainer launch, frozen-run modification, or policy promotion was performed.

## CLI and frozen plan

```powershell
python tools/run-safe-campaign.py --plan D:/absolute/campaign-plan.json --out D:/absolute/new-campaign
python tools/run-safe-campaign.py --resume D:/absolute/new-campaign
```

The first command requires a new output directory whose parent already exists. The second loads its frozen plan and state. Example plan, with illustrative paths:

```json
{
  "schema_version": 1,
  "trainer": "D:/absolute/ach-train.exe",
  "trainer_sha256": "<64-character SHA256 of that executable>",
  "configs": [
    {"id": "seed131", "config": "D:/absolute/seed131.json"},
    {"id": "seed137", "config": "D:/absolute/seed137.json"}
  ],
  "chunk_generations": 16,
  "max_generations": 256,
  "max_hours": 8,
  "patience_generations": 64,
  "minimum_free_bytes": 10737418240
}
```

Config files, scenario paths and initial policies must already be absolute. Nested scenario `map_path`/`catalog_path` resources follow the native contract: relative resources resolve against the scenario file's canonical parent, and absolute resources remain absolute. Their bytes and path resolutions are bound without rewriting any source JSON. Configs must share the same training inputs and controls, with only optimizer `seed` and config `generations` allowed to differ. The controller preserves their bytes, workers, seeds, reward definitions, casualty caps, and references. IDs allow letters, numbers, underscore and hyphen; traversal, Windows device names, duplicate IDs and duplicate config paths are refused.

The original plan, executable, configs, referenced scenarios/models/map/catalog files and owning supervisor script are SHA256-bound. Both resolved paths and source aliases are checked, so changing a symlink/junction target cannot silently change a later chunk. Every new chunk rechecks inputs. Output contains `plan.json`, `state.json`, atomically replaced `status.json`, append-only `events.jsonl`, trainer runs under `runs/ID`, and owned child receipts/logs under `jobs/ID/chunk-NNNNNN`.

## Scheduling and evidence

One seed trains at a time, in round-robin order. Its first chunk uses `--safe-tempo-config`; later chunks use `--safe-tempo-resume`. The last chunk is shortened to the per-seed generation ceiling. The controller never recreates an existing reference or adopts an existing unrecorded run.

Generation and work counts come from checkpoints, using `search_state` or legacy `es`; progress can supply startup display information. A zero safety key is reported as a feasible incumbent, while failed keys are explicitly bootstrap search state. Neither an artifact filename nor a clean exit qualifies a policy. Console updates approximately every 15 seconds include seed, generation, last accepted progress, episode/tick counts, observed throughput, chunk target, campaign limits and actual child exit. The loop stops printing when it returns.

Generation and patience limits apply per seed. Wall time includes controller downtime and applies to the campaign. Disk and wall limits prevent new launches; a child already running may finish its bounded chunk. Stale seeds stop receiving chunks; the campaign stops when no seed remains eligible. Patience uses accepted `search_progress_generation`/`safe_generation`, including strictly higher raw reward at an equal infeasible key for the declared dense bootstrap variant. Feasible equal-key or regressing-key changes do not reset patience.

[`supervise-training.py`](../../tools/supervise-training.py) creates hidden Windows children and records their owned `Popen.wait()` result. The campaign verifies the frozen job and prelaunch identity before accepting `final-process.json`. Actual nonzero child exits are recorded and returned unchanged, including on resume; supervision-only failures return 1. Failed chunks are not automatically retried. Observed partial checkpoint counts are retained when available.

An OS-held byte lock in `controller.lock` prevents simultaneous controllers for one root. It contains no PID or permission state; process exit releases the lock. Ctrl+C returns 130 and preserves pending work. Resume first reconciles the owned final receipt. A planned job whose exclusive job directory does not exist can still launch after fresh input/limit checks. An existing pending directory without a trustworthy final receipt remains unresolved: it is never relaunched, attached by PID, or reported complete. A failed supervisor launch in that interval can therefore require inspection of its existing receipts/logs.

## Validation and limits

`python -m unittest discover -s tools -p test_run_safe_campaign.py -v`: **12 tests passed**. They cover round-robin/exact-resume arguments and counts, generation/wall/disk/patience limits, dense equal-key progress, immutable inputs, accepted relative scenario resources and mutation detection, actual nonzero exits, interrupted-controller reconciliation, ambiguous pending ownership, pending command/path binding, unsafe IDs and incompatible/relative configs. The OS-lock test also starts an isolated fake Python process that acquires the lock and exits abruptly; a later resume acquires it successfully. No trainer executable is invoked by these tests.

The existing supervisor tests passed (4) and watcher tests passed (27). Real hidden trainer launch and a complete campaign remain unverified by this ticket. Throughput is episodes per observed child wall second, including launch/polling delay and interrupted-controller downtime; it is not isolated simulator throughput. Atomic replacement handles process interruption; sudden power-loss durability has not been qualified. Root owns the concrete campaign, runtime rebuild/qualification and integration.

Root integration verification: a real hidden-launch smoke completed two optimizer seeds in two one-generation chunks each, with population 2 and 40 cases. All four owned trainer exits were zero. Counts are exactly 400 episodes (80 initial reference episodes plus 320 proposals), so resume did not recreate references. The controller stopped at the generation ceiling with final status and no continuing polling. Resuming the completed controller returned zero without another launch. Source-bound trainer was frozen ACH 5b5ea36931555e3c / MiniBAR c66ab00f98ca2d39. This validates scheduling and actual trainer integration, not policy competence. Evidence: runs/ach-1019/controller-smoke and controller-smoke.log.
