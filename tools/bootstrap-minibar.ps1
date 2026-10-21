param(
    [switch]$CloneIfMissing,
    [switch]$ApplyRoutingPatch,
    [switch]$ApplySplashPatch,
    [switch]$ApplyEvidencePatch,
    [switch]$ApplyVelocityPatch,
    [switch]$ApplyArrivalPatch,
    [switch]$ApplyTurretPatch,
    [switch]$ApplyTelemetryPatch,
    [switch]$ApplyFireTargetPatch
)
$ErrorActionPreference = 'Stop'
$achRoot = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..'))
$minibarRoot = [IO.Path]::GetFullPath((Join-Path $achRoot '../minibar'))
$revision = '8994234ef8ec954c729a3d4fb72664337949964b'
$routingRevision = '3d758b07029cb54fdd01a886fe3588d22291ae8a'
$splashRevision = '12c6356013df8399c8c18c62e982b2d2e6486f43'
$routingPatch = Join-Path $achRoot 'patches/minibar-route-start.patch'
$splashPatch = Join-Path $achRoot 'patches/minibar-splash-surface.patch'
$evidencePatch = Join-Path $achRoot 'patches/minibar-witnessed-destruction.patch'
$velocityPatch = Join-Path $achRoot 'patches/minibar-blocked-velocity.patch'
$arrivalPatch = Join-Path $achRoot 'patches/minibar-ground-arrival.patch'
$turretPatch = Join-Path $achRoot 'patches/minibar-turret-state.patch'
$telemetryPatch = Join-Path $achRoot 'patches/minibar-shot-telemetry.patch'
$fireTargetPatch = Join-Path $achRoot 'patches/minibar-fire-target.patch'
$created = $false
if (-not (Get-Command git -ErrorAction SilentlyContinue)) { throw 'Git is required.' }
if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) { throw 'Rust/Cargo supporting edition 2024 is required.' }
foreach ($patchPath in @($routingPatch, $splashPatch, $evidencePatch, $velocityPatch, $arrivalPatch, $turretPatch, $telemetryPatch, $fireTargetPatch)) {
    if (-not (Test-Path -LiteralPath $patchPath -PathType Leaf)) { throw "Required MiniBAR patch is missing: $patchPath" }
}
if (-not (Test-Path -LiteralPath $minibarRoot)) {
    if (-not $CloneIfMissing) { throw "MiniBAR is missing at $minibarRoot. Run this script with -CloneIfMissing to create the pinned sibling checkout." }
    & git clone --no-checkout 'https://github.com/wlockwood/minibar.git' $minibarRoot
    if ($LASTEXITCODE -ne 0) { throw 'MiniBAR clone failed. Existing paths were not reset.' }
    & git -c "safe.directory=$minibarRoot" -C $minibarRoot checkout --detach $revision
    if ($LASTEXITCODE -ne 0) { throw 'Pinned MiniBAR revision is unavailable in the new clone.' }
    $created = $true
}
if (-not (Test-Path -LiteralPath (Join-Path $minibarRoot 'Cargo.toml'))) { throw "MiniBAR path is not a Cargo project: $minibarRoot" }
$actual = & git -c "safe.directory=$minibarRoot" -C $minibarRoot rev-parse HEAD
if ($LASTEXITCODE -ne 0) { throw 'Cannot inspect MiniBAR revision.' }
if ($actual.Trim() -notin @($revision, $routingRevision, $splashRevision)) { throw "MiniBAR is at $actual; expected a qualified revision ($revision, $routingRevision or $splashRevision). Existing checkout was left untouched." }
# Later patches intentionally refine earlier patch hunks. Test and peel the
# layers in a temporary copy, then reconstruct all eight before touching the sibling.
$layers = @(
    [pscustomobject]@{ Name = 'routing'; Path = $routingPatch; Flag = 'ApplyRoutingPatch'; Allow = $ApplyRoutingPatch; Applied = $false },
    [pscustomobject]@{ Name = 'splash'; Path = $splashPatch; Flag = 'ApplySplashPatch'; Allow = $ApplySplashPatch; Applied = $false },
    [pscustomobject]@{ Name = 'witnessed-destruction'; Path = $evidencePatch; Flag = 'ApplyEvidencePatch'; Allow = $ApplyEvidencePatch; Applied = $false },
    [pscustomobject]@{ Name = 'blocked-target velocity'; Path = $velocityPatch; Flag = 'ApplyVelocityPatch'; Allow = $ApplyVelocityPatch; Applied = $false },
    [pscustomobject]@{ Name = 'ground arrival'; Path = $arrivalPatch; Flag = 'ApplyArrivalPatch'; Allow = $ApplyArrivalPatch; Applied = $false },
    [pscustomobject]@{ Name = 'turret state'; Path = $turretPatch; Flag = 'ApplyTurretPatch'; Allow = $ApplyTurretPatch; Applied = $false },
    [pscustomobject]@{ Name = 'shot telemetry'; Path = $telemetryPatch; Flag = 'ApplyTelemetryPatch'; Allow = $ApplyTelemetryPatch; Applied = $false },
    [pscustomobject]@{ Name = 'nonpursuing fire target'; Path = $fireTargetPatch; Flag = 'ApplyFireTargetPatch'; Allow = $ApplyFireTargetPatch; Applied = $false }
)
$relativePaths = @($layers | ForEach-Object {
    foreach ($line in Get-Content -LiteralPath $_.Path) {
        if ($line -match '^\+\+\+ b/(.+)$') { $Matches[1] }
    }
} | Sort-Object -Unique)
$probeRoot = Join-Path ([IO.Path]::GetTempPath()) ('ach-minibar-bootstrap-' + [Guid]::NewGuid().ToString('N'))
$probeRoot = [IO.Path]::GetFullPath($probeRoot)
New-Item -ItemType Directory -Path $probeRoot | Out-Null
try {
    foreach ($relativePath in $relativePaths) {
        $sourcePath = Join-Path $minibarRoot $relativePath
        $probePath = [IO.Path]::GetFullPath((Join-Path $probeRoot $relativePath))
        if (-not $probePath.StartsWith($probeRoot + [IO.Path]::DirectorySeparatorChar, [StringComparison]::OrdinalIgnoreCase)) {
            throw "Patch path escapes the qualification copy: $relativePath"
        }
        if (Test-Path -LiteralPath $sourcePath -PathType Leaf) {
            New-Item -ItemType Directory -Force -Path (Split-Path -Parent $probePath) | Out-Null
            Copy-Item -LiteralPath $sourcePath -Destination $probePath
        }
    }
    for ($index = $layers.Count - 1; $index -ge 0; $index--) {
        $layer = $layers[$index]
        & git -C $probeRoot apply --reverse --check $layer.Path 2>$null
        $layer.Applied = ($LASTEXITCODE -eq 0)
        if ($layer.Applied) {
            & git -C $probeRoot apply --reverse $layer.Path
            if ($LASTEXITCODE -ne 0) { throw "Cannot inspect the $($layer.Name) patch; sibling checkout was left untouched." }
        }
    }
    # Once recognized layers are removed, affected files must match the pinned
    # source. Preserve unrelated dirty files, but do not qualify unknown edits
    # in a file that these patches change. Normalize checkout CRLF only.
    & git -c "safe.directory=$minibarRoot" -C $minibarRoot cat-file -e "$revision^{commit}" 2>$null
    if ($LASTEXITCODE -ne 0) { throw 'Pinned MiniBAR source is unavailable for preflight; sibling checkout was left untouched.' }
    $normalizedPath = Join-Path $probeRoot '.ach-normalized-source'
    foreach ($relativePath in $relativePaths) {
        $object = "${revision}:$relativePath"
        $probePath = Join-Path $probeRoot $relativePath
        & git -c "safe.directory=$minibarRoot" -C $minibarRoot cat-file -e $object 2>$null
        $existsInBase = ($LASTEXITCODE -eq 0)
        if ($existsInBase) {
            if (-not (Test-Path -LiteralPath $probePath -PathType Leaf)) {
                throw "Pinned source file is missing: $relativePath. Sibling checkout was left untouched."
            }
            $baseHash = & git -c "safe.directory=$minibarRoot" -C $minibarRoot rev-parse $object
            if ($LASTEXITCODE -ne 0) { throw "Cannot inspect pinned source: $relativePath" }
            $normalized = [IO.File]::ReadAllText($probePath).Replace("`r`n", "`n")
            [IO.File]::WriteAllText($normalizedPath, $normalized, [Text.UTF8Encoding]::new($false))
            $probeHash = & git -C $probeRoot hash-object $normalizedPath
            if ($LASTEXITCODE -ne 0 -or $probeHash.Trim() -ne $baseHash.Trim()) {
                throw "Unknown source changes in $relativePath; sibling checkout was left untouched."
            }
        } elseif (Test-Path -LiteralPath $probePath) {
            throw "Unknown source file at $relativePath; sibling checkout was left untouched."
        }
    }
    foreach ($layer in $layers) {
        & git -C $probeRoot apply --check $layer.Path
        if ($LASTEXITCODE -ne 0) { throw "The $($layer.Name) patch does not compose cleanly; sibling checkout was left untouched." }
        & git -C $probeRoot apply $layer.Path
        if ($LASTEXITCODE -ne 0) { throw "Cannot qualify the $($layer.Name) patch; sibling checkout was left untouched." }
    }
    foreach ($layer in $layers) {
        if (-not $layer.Applied -and -not ($layer.Allow -or $created)) {
            $patchName = Split-Path -Leaf $layer.Path
            throw "MiniBAR needs the tested ACH $($layer.Name) fix. Review patches/$patchName, then rerun with -$($layer.Flag). Existing checkout was left untouched."
        }
    }
    foreach ($layer in $layers) {
        if (-not $layer.Applied) {
            & git -c "safe.directory=$minibarRoot" -C $minibarRoot apply $layer.Path
            if ($LASTEXITCODE -ne 0) { throw "The $($layer.Name) patch failed; inspect the checkout before continuing." }
        }
    }
    foreach ($relativePath in $relativePaths) {
        $expectedHash = (Get-FileHash -Algorithm SHA256 -LiteralPath (Join-Path $probeRoot $relativePath)).Hash
        $actualHash = (Get-FileHash -Algorithm SHA256 -LiteralPath (Join-Path $minibarRoot $relativePath)).Hash
        if ($actualHash -ne $expectedHash) { throw "Qualified patch contents differ at $relativePath; inspect the checkout." }
    }
} finally {
    $tempRoot = [IO.Path]::GetFullPath([IO.Path]::GetTempPath()).TrimEnd([IO.Path]::DirectorySeparatorChar)
    if ($probeRoot.StartsWith($tempRoot + [IO.Path]::DirectorySeparatorChar, [StringComparison]::OrdinalIgnoreCase) -and
        (Split-Path -Leaf $probeRoot).StartsWith('ach-minibar-bootstrap-')) {
        Remove-Item -LiteralPath $probeRoot -Recurse -Force
    }
}
$dirty = & git -c "safe.directory=$minibarRoot" -C $minibarRoot status --porcelain --untracked-files=all
if ($LASTEXITCODE -ne 0) { throw 'Cannot inspect MiniBAR working tree.' }
if ($dirty) { Write-Warning 'MiniBAR has local changes; ACH manifests fingerprint relevant source contents. No changes were reset.' }
Write-Output "MiniBAR ready: $minibarRoot at $actual with ACH routing, splash, witnessed-destruction, blocked-target velocity, ground arrival, turret state, shot telemetry and nonpursuing fire-target patches verified."
Write-Output 'Next: cargo test --workspace --locked; cargo run -p ach-runner -- --scenario examples/hold.json'
