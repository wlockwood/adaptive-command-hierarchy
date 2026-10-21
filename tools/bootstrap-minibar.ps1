param([switch]$CloneIfMissing, [switch]$ApplyRoutingPatch, [switch]$ApplySplashPatch, [switch]$ApplyEvidencePatch, [switch]$ApplyVelocityPatch)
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
$created = $false
if (-not (Get-Command git -ErrorAction SilentlyContinue)) { throw 'Git is required.' }
if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) { throw 'Rust/Cargo supporting edition 2024 is required.' }
foreach ($patchPath in @($routingPatch, $splashPatch, $evidencePatch, $velocityPatch)) {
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
$routingApplied = $false
& git -c "safe.directory=$minibarRoot" -C $minibarRoot apply --reverse --check $routingPatch 2>$null
$routingApplied = ($LASTEXITCODE -eq 0)
$splashApplied = $false
& git -c "safe.directory=$minibarRoot" -C $minibarRoot apply --reverse --check $splashPatch 2>$null
$splashApplied = ($LASTEXITCODE -eq 0)
& git -c "safe.directory=$minibarRoot" -C $minibarRoot apply --reverse --check $evidencePatch 2>$null
$evidenceApplied = ($LASTEXITCODE -eq 0)
& git -c "safe.directory=$minibarRoot" -C $minibarRoot apply --reverse --check $velocityPatch 2>$null
$velocityApplied = ($LASTEXITCODE -eq 0)
if (-not $routingApplied -and -not ($ApplyRoutingPatch -or $created)) { throw 'MiniBAR needs the tested ACH routing fixes. Review patches/minibar-route-start.patch, then rerun with -ApplyRoutingPatch. Existing checkout was left untouched.' }
if (-not $splashApplied -and -not ($ApplySplashPatch -or $created)) { throw 'MiniBAR needs the tested ACH splash surface fix. Review patches/minibar-splash-surface.patch, then rerun with -ApplySplashPatch. Existing checkout was left untouched.' }
if (-not $evidenceApplied -and -not ($ApplyEvidencePatch -or $created)) { throw 'MiniBAR needs the tested ACH witnessed-destruction channel. Review patches/minibar-witnessed-destruction.patch, then rerun with -ApplyEvidencePatch. Existing checkout was left untouched.' }
if (-not $velocityApplied -and -not ($ApplyVelocityPatch -or $created)) { throw 'MiniBAR needs the tested ACH blocked-target velocity fix. Review patches/minibar-blocked-velocity.patch, then rerun with -ApplyVelocityPatch. Existing checkout was left untouched.' }
if (-not $velocityApplied) {
    & git -c "safe.directory=$minibarRoot" -C $minibarRoot apply --check $velocityPatch
    if ($LASTEXITCODE -ne 0) { throw 'Blocked-target velocity patch does not apply cleanly; no changes were reset.' }
}
if (-not $evidenceApplied) {
    & git -c "safe.directory=$minibarRoot" -C $minibarRoot apply --check $evidencePatch
    if ($LASTEXITCODE -ne 0) { throw 'Witnessed-destruction patch does not apply cleanly; no changes were reset.' }
}
if (-not $routingApplied) {
    & git -c "safe.directory=$minibarRoot" -C $minibarRoot apply --check $routingPatch
    if ($LASTEXITCODE -ne 0) { throw 'Routing patch does not apply cleanly; no changes were reset.' }
}
if (-not $splashApplied) {
    & git -c "safe.directory=$minibarRoot" -C $minibarRoot apply --check $splashPatch
    if ($LASTEXITCODE -ne 0) { throw 'Splash patch does not apply cleanly; no changes were reset.' }
}
if (-not $routingApplied) {
    & git -c "safe.directory=$minibarRoot" -C $minibarRoot apply $routingPatch
    if ($LASTEXITCODE -ne 0) { throw 'Routing patch failed; inspect the checkout before continuing.' }
}
if (-not $splashApplied) {
    & git -c "safe.directory=$minibarRoot" -C $minibarRoot apply $splashPatch
    if ($LASTEXITCODE -ne 0) { throw 'Splash patch failed; inspect the checkout before continuing.' }
}
if (-not $evidenceApplied) {
    & git -c "safe.directory=$minibarRoot" -C $minibarRoot apply $evidencePatch
    if ($LASTEXITCODE -ne 0) { throw 'Witnessed-destruction patch failed; inspect the checkout before continuing.' }
}
if (-not $velocityApplied) {
    & git -c "safe.directory=$minibarRoot" -C $minibarRoot apply $velocityPatch
    if ($LASTEXITCODE -ne 0) { throw 'Blocked-target velocity patch failed; inspect the checkout before continuing.' }
}
& git -c "safe.directory=$minibarRoot" -C $minibarRoot apply --reverse --check $velocityPatch 2>$null
if ($LASTEXITCODE -ne 0) { throw 'Blocked-target velocity patch did not verify after application; inspect the checkout.' }
& git -c "safe.directory=$minibarRoot" -C $minibarRoot apply --reverse --check $evidencePatch 2>$null
if ($LASTEXITCODE -ne 0) { throw 'Witnessed-destruction patch did not verify after application; inspect the checkout.' }
& git -c "safe.directory=$minibarRoot" -C $minibarRoot apply --reverse --check $routingPatch 2>$null
if ($LASTEXITCODE -ne 0) { throw 'Routing patch did not verify after application; inspect the checkout.' }
& git -c "safe.directory=$minibarRoot" -C $minibarRoot apply --reverse --check $splashPatch 2>$null
if ($LASTEXITCODE -ne 0) { throw 'Splash patch did not verify after application; inspect the checkout.' }
$dirty = & git -c "safe.directory=$minibarRoot" -C $minibarRoot status --porcelain --untracked-files=all
if ($LASTEXITCODE -ne 0) { throw 'Cannot inspect MiniBAR working tree.' }
if ($dirty) { Write-Warning 'MiniBAR has local changes; ACH manifests fingerprint relevant source contents. No changes were reset.' }
Write-Output "MiniBAR ready: $minibarRoot at $actual with ACH routing, splash, witnessed-destruction and blocked-target velocity patches verified."
Write-Output 'Next: cargo test --workspace --locked; cargo run -p ach-runner -- --scenario examples/hold.json'
