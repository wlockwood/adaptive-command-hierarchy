# Economic work while the initial army is being built

These five-minute Armada examples enable `macro_strategy_per_side[0].bootstrap_economy:true` with completion-driven builder refill. Once all prepared buildings are completed, activated and alive, the commander can start feasible economic construction while the factory finishes its mandatory units. The strategic parent protects those units' remaining lifetime authorization; metal and energy still stream through the existing cash-flow and temporary-priority rules. New military production and Operations strategic priorities retain the full-bootstrap gate.

The option is off by default. In the exposed qualification, the first normal commander expansion produces income 48.8 seconds earlier and total metal generation increases. Some initial army releases are later, and the contexts have different later objectives, so this is an economic/execution result rather than a universal combat improvement. The fixed lifetime authorization still limits later spending; this does not implement an unbounded economy or enable longer training automatically.

Build and inspect the prepared program without simulation:

```powershell
cargo build -p ach-runner --release --bin ach-opening
target/release/ach-opening.exe --preview examples/bar-opening/bootstrap-economy-v1/normal.json
```

Run a new single development episode:

```powershell
$runDir = Join-Path 'runs' ('bootstrap-economy-' + (Get-Date -Format 'yyyyMMdd-HHmmss'))
New-Item -ItemType Directory -Path $runDir -ErrorAction Stop | Out-Null
$qualification = Join-Path $runDir 'qualification.json'
$body = @{ schema_version=1; max_calls=1; max_captures=1; expectations=@(
    'One 9000-tick exposed development opening; no optimizer or promotion.'
) } | ConvertTo-Json -Depth 4
[IO.File]::WriteAllText([IO.Path]::GetFullPath($qualification), $body, [Text.UTF8Encoding]::new($false))
& target/release/ach-opening.exe --scenario examples/bar-opening/bootstrap-economy-v1/normal.json --out (Join-Path $runDir 'result') --qualification $qualification
```

Open `result/replay.html`. Use `resource-stress.json` with a fresh directory and allowance for the other case. These commands collect a replay and construction evidence; they do not train. Completion-driven learned clocks remain unsupported. The original default-off controls are in `../continuous-builders/`; a controlled comparison uses the same executable for both arms.

[Design](../../../design-docs/ACH-Bootstrap-Economic-Continuity.md), [qualified results and replays](../../../design-docs/ACH-Bootstrap-Economic-Continuity-2026-11-03.md).
