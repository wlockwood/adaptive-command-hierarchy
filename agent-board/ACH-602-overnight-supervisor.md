# ACH-602 Overnight Training Supervisor

`tools/run-overnight-training.ps1` runs a frozen `ach-train.exe` against every `campaign*.json` directly under a frozen curriculum directory. It creates one independent output directory per config, runs each for an initial 64 generations, then resumes them in round-robin chunks until the explicit deadline.

The supervisor rewrites each run's `workers` setting in an output-side config copy and resolves its scenario paths to the frozen curriculum. It does not alter the campaign sources or trainer executable. A resume uses the run's checkpoint, so the trainer's build identity and scenario-input checks remain active.

Example from PowerShell:

```powershell
pwsh -NoProfile -File .\tools\run-overnight-training.ps1 `
  -Trainer 'D:\frozen build\ach-train.exe' `
  -CampaignRoot 'D:\frozen curriculum' `
  -OutputRoot 'D:\training runs\overnight-2026-10-20' `
  -StopAt '2026-10-20T07:00:00-07:00' `
  -Workers 8
```

`OutputRoot` must not already exist. The script writes atomic `status.json`, append-only `events.jsonl`, output-side config copies, and unique stdout/stderr logs under that directory. Status reports aggregate completed generations, episodes and native ticks, the best development score, and the most recently written valid checkpoint. The checkpoint is the authority for completed work: if the deadline interrupts a generation, the status records the last completed checkpoint and does not count the interrupted generation.

To start it hidden and keep the process handle in the launching PowerShell session:

```powershell
$supervisor = Start-Process pwsh -WindowStyle Hidden -PassThru -ArgumentList @(
  '-NoProfile', '-File', (Resolve-Path '.\tools\run-overnight-training.ps1').Path,
  '-Trainer', 'D:\frozen build\ach-train.exe',
  '-CampaignRoot', 'D:\frozen curriculum',
  '-OutputRoot', 'D:\training runs\overnight-2026-10-20',
  '-StopAt', '2026-10-20T07:00:00-07:00',
  '-Workers', '8'
)
```

The trainer CLI accepts no worker override, so `-Workers` is applied to copied configs before each run starts. The supervisor stops only the trainer process it launched when the deadline arrives. A nonzero trainer exit marks the run failed, records both log paths, and stops the supervisor without retrying.
