param([ValidateSet('Smoke')][string]$Profile = 'Smoke', [string]$OutputRoot)
$ErrorActionPreference = 'Stop'
$achRoot = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..'))
if (-not $OutputRoot) { $OutputRoot = Join-Path $achRoot ('runs/smoke-' + [DateTime]::UtcNow.ToString('yyyyMMdd-HHmmss')) }
$OutputRoot = [IO.Path]::GetFullPath($OutputRoot)
if (Test-Path -LiteralPath $OutputRoot) { throw "Output already exists: $OutputRoot" }
Push-Location $achRoot
try {
    & cargo build -p ach-runner --release --locked --offline
    if ($LASTEXITCODE -ne 0) { throw 'Release build failed.' }
    $binaryName = if ($IsWindows) { 'ach-runner.exe' } else { 'ach-runner' }
    $targetRoot = if ($env:CARGO_TARGET_DIR) { [IO.Path]::GetFullPath($env:CARGO_TARGET_DIR) } else { Join-Path $achRoot 'target' }
    $binary = Join-Path $targetRoot "release/$binaryName"
    $cases = @(Get-ChildItem -LiteralPath (Join-Path $achRoot 'examples') -Filter '*.json' | Sort-Object Name)
    $total = $cases.Count * 2
    $done = 0
    $receipts = @()
    foreach ($case in $cases) {
        foreach ($seed in @(7,19)) {
            $caseOut = Join-Path $OutputRoot ($case.BaseName + '-' + $seed)
            Write-Output "[$($done+1)/$total] $($case.BaseName), seed $seed"
            & $binary --scenario $case.FullName --seed $seed --out $caseOut
            if ($LASTEXITCODE -ne 0) { throw "Scenario failed: $($case.Name) seed $seed" }
            foreach ($name in @('manifest.json','summary.json','referee.json','decisions.jsonl','actions.jsonl','replay.json','replay.html')) {
                if (-not (Test-Path -LiteralPath (Join-Path $caseOut $name))) { throw "Missing $name in $caseOut" }
            }
            $summary = Get-Content -Raw -LiteralPath (Join-Path $caseOut 'summary.json') | ConvertFrom-Json
            $manifest = Get-Content -Raw -LiteralPath (Join-Path $caseOut 'manifest.json') | ConvertFrom-Json
            $replay = Get-Content -Raw -LiteralPath (Join-Path $caseOut 'replay.json') | ConvertFrom-Json
            if ($replay.schema_version -ne 1 -or $replay.verified_ticks -ne $summary.ticks -or $replay.frames[0].tick -ne 0 -or $replay.frames[-1].tick -ne $summary.ticks -or $replay.frames.Count -gt 2001) { throw "Invalid or incomplete inspector evidence in $caseOut" }
            if ($summary.schema_version -ne 1 -or $manifest.schema_version -ne 1) { throw 'Unsupported evidence schema.' }
            if ($summary.rejected -ne 0) { throw "Unexpected engine rejection in $caseOut" }
            if (($summary.tiers.PSObject.Properties | Measure-Object).Count -ne 6) { throw "Missing controller evidence in $caseOut" }
            if ($case.BaseName -eq 'withdraw' -and -not $summary.outcomes[0].success) { throw "Expected withdrawal mission success in $caseOut" }
            $holdControlPassed = $false
            if ($summary.outcomes[0].mission -eq 'hold') {
                $holdBot = $manifest.configuration.bots[0]
                $deadline = [int]$holdBot.deadline
                $center = $holdBot.region.center
                $radiusSquared = [double]$holdBot.region.radius * [double]$holdBot.region.radius
                if ($deadline -gt $replay.verified_ticks -or $replay.sample_stride -ne 1 -or $replay.frames.Count -le $deadline) {
                    throw "HOLD referee replay does not cover every tick through deadline $deadline in $caseOut"
                }
                $holdControlPassed = $true
                $holdControlFailure = $null
                for ($tick = 1; $tick -le $deadline; $tick++) {
                    $frame = $replay.frames[$tick]
                    if ($frame.tick -ne $tick) { throw "HOLD referee replay is missing tick $tick in $caseOut" }
                    $friendlyInside = $false
                    foreach ($unit in @($frame.referee.units | Where-Object { $_.active -and $_.role -eq 'combat' -and $_.side -lt 2 })) {
                        $dx = [double]$unit.position.x - [double]$center.x
                        $dz = [double]$unit.position.z - [double]$center.z
                        if (($dx * $dx + $dz * $dz) -le $radiusSquared) {
                            if ($unit.side -ne 0) {
                                $holdControlPassed = $false
                                if (-not $holdControlFailure) { $holdControlFailure = "enemy combat unit entered at tick $tick" }
                            } else { $friendlyInside = $true }
                        }
                    }
                    if (-not $friendlyInside) {
                        $holdControlPassed = $false
                        if (-not $holdControlFailure) { $holdControlFailure = "no active friendly combat unit inside at tick $tick" }
                    }
                }
                if ([bool]$summary.outcomes[0].success -ne $holdControlPassed) {
                    throw "HOLD outcome disagrees with continuous referee control ($holdControlPassed; $holdControlFailure) in $caseOut"
                }
            }
            if ($case.BaseName -eq 'reinforcement' -and -not $summary.outcomes[0].delivered_on_time) { throw "No acknowledged on-time reinforcement in $caseOut" }
            $attacker = @(0..1 | Where-Object { $manifest.configuration.bots[$_].mission -eq 'raid' } | Select-Object -First 1)
            if ($attacker.Count -eq 0) { throw "No attacking opponent in $caseOut" }
            $attackSide = $attacker[0]
            $objective = $manifest.configuration.bots[$attackSide].region.center
            $startingDistance = [double]::PositiveInfinity
            $closestDistance = [double]::PositiveInfinity
            $reachedRange = $false
            foreach ($frame in $replay.frames) {
                foreach ($unit in @($frame.referee.units | Where-Object { $_.side -eq $attackSide -and $_.range -gt 0 })) {
                    $distance = [Math]::Sqrt([Math]::Pow($unit.position.x - $objective.x, 2) + [Math]::Pow($unit.position.z - $objective.z, 2))
                    if ($frame.tick -eq 0) { $startingDistance = [Math]::Min($startingDistance, $distance) }
                    $closestDistance = [Math]::Min($closestDistance, $distance)
                    foreach ($opponent in @($frame.referee.units | Where-Object { $_.side -ne $attackSide })) {
                        $separation = [Math]::Sqrt([Math]::Pow($unit.position.x - $opponent.position.x, 2) + [Math]::Pow($unit.position.z - $opponent.position.z, 2))
                        if ($separation -le [Math]::Max($unit.range, $opponent.range) + 20) { $reachedRange = $true }
                    }
                }
            }
            $advance = $startingDistance - $closestDistance
            if ($advance -le 40 -or -not $reachedRange) { throw "Opponent did not advance into pressure in $caseOut" }
            if ($case.BaseName -in @('defend','reinforcement','developed-base')) {
                if ($manifest.configuration.mission_targets[0] -ne $manifest.configuration.mission_targets[1] -or $summary.outcomes[0].success -eq $summary.outcomes[1].success) { throw "Asset objectives are not complementary in $caseOut" }
            }
            $receipts += [pscustomobject]@{scenario=$case.BaseName;seed=$seed;ticks=$summary.ticks;actions=$summary.issued_actions;attacker_side=$attackSide;attacker_advance=$advance;opposing_weapon_range_reached=$reachedRange;requested_mission=$manifest.configuration.bots[0].mission;final_mission=$summary.outcomes[0].mission;hold_controlled_through_deadline=$holdControlPassed;outcomes=$summary.outcomes}
            $done++
        }
    }
    $receipt = [pscustomobject]@{schema_version=1;profile=$Profile;runs=$done;binary_sha256=(Get-FileHash -LiteralPath $binary -Algorithm SHA256).Hash;results=$receipts}
    $receipt | ConvertTo-Json -Depth 12 | Set-Content -LiteralPath (Join-Path $OutputRoot 'verification.json') -Encoding utf8
    Write-Output "Verified $done release scenarios. Receipt: $OutputRoot/verification.json"
} finally { Pop-Location }
