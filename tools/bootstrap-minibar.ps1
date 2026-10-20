param([switch]$CloneIfMissing, [switch]$ApplyRoutingPatch)
$ErrorActionPreference = 'Stop'
$achRoot = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..'))
$minibarRoot = [IO.Path]::GetFullPath((Join-Path $achRoot '../minibar'))
$revision = '8994234ef8ec954c729a3d4fb72664337949964b'
$routingRevision = '3d758b07029cb54fdd01a886fe3588d22291ae8a'
$routingPatch = Join-Path $achRoot 'patches/minibar-route-start.patch'
$created = $false
if (-not (Get-Command git -ErrorAction SilentlyContinue)) { throw 'Git is required.' }
if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) { throw 'Rust/Cargo supporting edition 2024 is required.' }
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
if ($actual.Trim() -ne $revision -and $actual.Trim() -ne $routingRevision) { throw "MiniBAR is at $actual; expected $revision plus the ACH routing patch, or $routingRevision. Existing checkout was left untouched." }
& git -c "safe.directory=$minibarRoot" -C $minibarRoot apply --reverse --check $routingPatch 2>$null
if ($LASTEXITCODE -ne 0) {
    if (-not ($ApplyRoutingPatch -or $created)) { throw 'MiniBAR needs the tested ACH routing fixes. Review patches/minibar-route-start.patch, then rerun with -ApplyRoutingPatch. Existing checkout was left untouched.' }
    & git -c "safe.directory=$minibarRoot" -C $minibarRoot apply --check $routingPatch
    if ($LASTEXITCODE -ne 0) { throw 'Routing patch does not apply cleanly; no changes were reset.' }
    & git -c "safe.directory=$minibarRoot" -C $minibarRoot apply $routingPatch
    if ($LASTEXITCODE -ne 0) { throw 'Routing patch failed; inspect the checkout before continuing.' }
}
$dirty = & git -c "safe.directory=$minibarRoot" -C $minibarRoot status --porcelain --untracked-files=all
if ($LASTEXITCODE -ne 0) { throw 'Cannot inspect MiniBAR working tree.' }
if ($dirty) { Write-Warning 'MiniBAR has local changes; ACH manifests fingerprint relevant source contents. No changes were reset.' }
Write-Output "MiniBAR ready: $minibarRoot at $actual with the ACH routing fixes verified."
Write-Output 'Next: cargo test --workspace --locked; cargo run -p ach-runner -- --scenario examples/hold.json'
