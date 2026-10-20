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
            foreach ($name in @('manifest.json','summary.json','referee.json','decisions.jsonl','actions.jsonl')) {
                if (-not (Test-Path -LiteralPath (Join-Path $caseOut $name))) { throw "Missing $name in $caseOut" }
            }
            $summary = Get-Content -Raw -LiteralPath (Join-Path $caseOut 'summary.json') | ConvertFrom-Json
            $manifest = Get-Content -Raw -LiteralPath (Join-Path $caseOut 'manifest.json') | ConvertFrom-Json
            if ($summary.schema_version -ne 1 -or $manifest.schema_version -ne 1) { throw 'Unsupported evidence schema.' }
            if ($summary.rejected -ne 0) { throw "Unexpected engine rejection in $caseOut" }
            if (($summary.tiers.PSObject.Properties | Measure-Object).Count -ne 6) { throw "Missing controller evidence in $caseOut" }
            if ($case.BaseName -in @('hold','withdraw') -and -not $summary.outcomes[0].success) { throw "Expected mission success in $caseOut" }
            if ($case.BaseName -eq 'reinforcement' -and -not $summary.outcomes[0].delivered_on_time) { throw "No acknowledged on-time reinforcement in $caseOut" }
            $receipts += [pscustomobject]@{scenario=$case.BaseName;seed=$seed;ticks=$summary.ticks;actions=$summary.issued_actions;outcomes=$summary.outcomes}
            $done++
        }
    }
    $receipt = [pscustomobject]@{schema_version=1;profile=$Profile;runs=$done;binary_sha256=(Get-FileHash -LiteralPath $binary -Algorithm SHA256).Hash;results=$receipts}
    $receipt | ConvertTo-Json -Depth 12 | Set-Content -LiteralPath (Join-Path $OutputRoot 'verification.json') -Encoding utf8
    Write-Output "Verified $done release scenarios. Receipt: $OutputRoot/verification.json"
} finally { Pop-Location }
