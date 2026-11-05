param(
    [switch]$CheckOnly,
    [double]$Hours = 24,
    [string]$StopAt,
    [ValidateSet('hybrid', 'batch')][string]$Mode = 'hybrid',
    [string]$PreparedDirectory = (Join-Path (Split-Path $PSScriptRoot -Parent) 'runs/hybrid-ready-retention-v1'),
    [string]$SourceModel,
    [switch]$Baseline,
    [switch]$Pin
)
$ErrorActionPreference = 'Stop'
$boundFiles = Get-Content -LiteralPath (Join-Path $PreparedDirectory 'ready-sha256.json') -Raw | ConvertFrom-Json
foreach ($entry in $boundFiles.PSObject.Properties) {
    $actual = (Get-FileHash -LiteralPath (Join-Path $PreparedDirectory $entry.Name) -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($actual -ne $entry.Value) { throw "Prepared file changed: $($entry.Name)" }
}
$launchArguments = @('-B', (Join-Path $PSScriptRoot 'launch-hybrid-training.py'), '--prepared-dir', $PreparedDirectory, '--mode', $Mode)
if ($StopAt) { $launchArguments += @('--stop-at', $StopAt) }
else { $launchArguments += @('--hours', $Hours.ToString([Globalization.CultureInfo]::InvariantCulture)) }
if ($CheckOnly) { $launchArguments += '--check' }
if ($SourceModel) { $launchArguments += @('--source-model', $SourceModel) }
if ($Baseline) { $launchArguments += '--baseline' }
if ($Pin) { $launchArguments += '--pin' }
& python @launchArguments
exit $LASTEXITCODE
