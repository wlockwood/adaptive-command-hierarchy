# Continuous builder scheduling examples

These Armada openings opt into completion-driven builder scheduling with
`builder_scheduling.event_driven_refill: true`. They reconsider useful work after
job readiness or builder availability, retaining the existing resource, safety,
placement and ownership checks. Future builds remain in the host plan;
MiniBAR's construction interface replaces one task rather than queuing builds.

Build and inspect without simulation, from the repository root:

```powershell
cargo build -p ach-runner --release --bin ach-opening
target/release/ach-opening.exe --preview examples/bar-opening/continuous-builders/normal.json
```

Run one five-minute development episode with a fresh qualification allowance:

```powershell
$runDir = Join-Path 'runs' ('continuous-builders-' + (Get-Date -Format 'yyyyMMdd-HHmmss'))
New-Item -ItemType Directory -Path $runDir -ErrorAction Stop | Out-Null
$qualification = Join-Path $runDir 'qualification.json'
$body = @{ schema_version=1; max_calls=1; max_captures=1; expectations=@(
    'One 9000-tick development opening; no training or automatic promotion.'
) } | ConvertTo-Json -Depth 4
[IO.File]::WriteAllText([IO.Path]::GetFullPath($qualification), $body, [Text.UTF8Encoding]::new($false))
& target/release/ach-opening.exe --scenario examples/bar-opening/continuous-builders/normal.json --out (Join-Path $runDir 'result') --qualification $qualification
```

Open `result/replay.html` in the new run directory. To inspect the other case,
use `resource-stress.json` and a new run directory/allowance. Existing periodic
controls are in `../strategic-supply-v1/`; a controlled comparison must use the
same compiled executable for both modes.

The final two engineering captures complete the strategic bootstrap and have
no fully built product still unreleased at tick 9000. Some release waits remain;
this does not establish universal factory throughput. The stressed numerical
repair produces more active combat resource value and less metal income than
its preceding version. Raid objectives still fail. The strategic parent is
scripted, and this scheduling mode remains opt-in.

[Implementation, comparisons and limitations](../../../design-docs/ACH-Builder-Continuity-2026-11-03.md)
