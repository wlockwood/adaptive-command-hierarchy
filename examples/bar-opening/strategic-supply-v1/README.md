# Strategic opening with capability-based production

These five-minute Armada development examples enable the scripted strategic
parent and capability-based ground production. They use the same physical
inputs as the reviewed normal/stressed opening comparisons. Selective
commitment is disabled. The strategic parent is scripted, not a trained model.

Build and inspect the prepared jobs without simulation:

    cargo build -p ach-runner --release --bin ach-opening
    target/release/ach-opening.exe --preview examples/bar-opening/strategic-supply-v1/resource-stress.json

Run a finite two-case comparison from the repository root in PowerShell:

    $reviewDir = Join-Path 'runs' ('strategic-supply-' + (Get-Date -Format 'yyyyMMdd-HHmmss'))
    New-Item -ItemType Directory -Path $reviewDir -ErrorAction Stop | Out-Null
    $qualification = Join-Path $reviewDir 'qualification.json'
    $qualificationBody = @{ schema_version=1; max_calls=2; max_captures=2; expectations=@(
        'Two development openings, 9000 ticks each, no training or automatic promotion.'
    ) } | ConvertTo-Json -Depth 4
    [IO.File]::WriteAllText([IO.Path]::GetFullPath($qualification), $qualificationBody, [Text.UTF8Encoding]::new($false))
    & target/release/ach-opening.exe --scenario examples/bar-opening/strategic-supply-v1/normal.json --out (Join-Path $reviewDir 'normal') --qualification $qualification
    & target/release/ach-opening.exe --scenario examples/bar-opening/strategic-supply-v1/resource-stress.json --out (Join-Path $reviewDir 'stress') --qualification $qualification

Open each result directory's replay.html. Captures retain every command and
ownership transition; ordinary physical frames are sampled to reduce size.
Use a fresh run directory for another comparison.

Production, native factory release, ownership reset and ready platoon strength
are separate stages. Known static target identity can support a production
request after LOS is lost; it does not grant current firing permission or prove
the target still exists. In the reviewed stressed case, raid and defense units
move concurrently, but additional raid expenditure also leads to additional
losses. These demonstrations make that behavior inspectable; they do not
promise a win or establish tactical superiority.
