# Side-scoped opening investment control

These five-minute Armada examples run a candidate investment selector against a fixed economic opponent. Side 0 uses Teacher behavior: it follows the existing first legal investment offer while recording a reference trace. Side 1 uses the fixed identity model with Greedy behavior, seed 1233091 and its own 120-tick decision interval. The candidate interval is 90 ticks. The scripted strategic parent still controls budgets, posture and production.

The selectable investment classes are defer, metal extractor, power and light laser defense. Placement, resource admission, construction safety and movement remain deterministic. Both sides require actor-observed vacant expansion sites; public node positions alone do not establish vacancy. Each side has a constructor. Completion-driven learned decision clocks remain unsupported.

From the repository root, build and inspect the opening without simulating:

```powershell
cargo build -p ach-runner --release --bin ach-opening
target/release/ach-opening.exe --preview examples/bar-opening/side-scoped-learning-v1/normal.json
```

Run one development episode and produce a replay:

```powershell
$runDir = Join-Path 'runs' ('scoped-opening-' + (Get-Date -Format 'yyyyMMdd-HHmmss'))
New-Item -ItemType Directory -Path $runDir -ErrorAction Stop | Out-Null
$qualification = Join-Path $runDir 'qualification.json'
$body = @{ schema_version=1; max_calls=1; max_captures=1; expectations=@(
    'One 9000-tick exposed development episode; no optimizer update or promotion.'
) } | ConvertTo-Json -Depth 4
[IO.File]::WriteAllText([IO.Path]::GetFullPath($qualification), $body, [Text.UTF8Encoding]::new($false))
& target/release/ach-opening.exe --scenario examples/bar-opening/side-scoped-learning-v1/normal.json --out (Join-Path $runDir 'result') --qualification $qualification
```

Open `result/replay.html` in that new directory. Use `resource-stress.json` with a new directory and allowance for the other exposed context. These commands demonstrate the runtime and collect development data; they do not train a model. The opponent reacts to observations, so fixed policy does not mean fixed actions when the candidate changes.

For the bounded executor, the new scope is `candidate_side_fixed_opponent`. Its source template must leave the focal policy null so the driver can insert each registered candidate, while preserving the opponent. These examples instead set Teacher explicitly for direct playback. Existing campaign preparation still defaults to the legacy shared-policy scope; do not label it fixed-opponent training. Successful evidence plumbing alone does not establish learning headroom or day-scale readiness.

[Design and qualification history](../../../design-docs/ACH-Side-Scoped-Opening-Learning.md)

[Qualified development results and replays](../../../design-docs/ACH-Side-Scoped-Opening-Learning-2026-11-03.md)
