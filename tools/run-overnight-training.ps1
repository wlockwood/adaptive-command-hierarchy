param(
    [Parameter(Mandatory = $true)]
    [string]$Trainer,

    [Parameter(Mandatory = $true)]
    [string]$CampaignRoot,

    [Parameter(Mandatory = $true)]
    [string]$OutputRoot,

    [Parameter(Mandatory = $true)]
    [string]$StopAt,

    [ValidateRange(1, 4096)]
    [int]$ChunkGenerations = 32,

    [ValidateRange(1, 256)]
    [int]$Workers = 8
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$isoOffsetPattern = '^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(?:\.\d+)?(?:Z|[+-]\d{2}:\d{2})$'
if ($StopAt -notmatch $isoOffsetPattern) {
    throw '-StopAt must be an ISO 8601 timestamp with an explicit UTC offset, for example 2026-10-20T07:00:00-07:00.'
}
$deadline = [DateTimeOffset]::Parse($StopAt, [Globalization.CultureInfo]::InvariantCulture)
if ($deadline -le [DateTimeOffset]::Now) {
    throw '-StopAt must be in the future.'
}

foreach ($entry in @(@{ Name = 'Trainer'; Value = $Trainer }, @{ Name = 'CampaignRoot'; Value = $CampaignRoot }, @{ Name = 'OutputRoot'; Value = $OutputRoot })) {
    if (-not [IO.Path]::IsPathRooted($entry.Value)) {
        throw "-$($entry.Name) must be an absolute path."
    }
}
$trainerPath = [IO.Path]::GetFullPath($Trainer)
$campaignPath = [IO.Path]::GetFullPath($CampaignRoot)
$outputPath = [IO.Path]::GetFullPath($OutputRoot)
if (-not (Test-Path -LiteralPath $trainerPath -PathType Leaf)) { throw "Trainer executable not found: $trainerPath" }
if ([IO.Path]::GetExtension($trainerPath) -ne '.exe') { throw '-Trainer must name the frozen ach-train.exe executable.' }
if (-not (Test-Path -LiteralPath $campaignPath -PathType Container)) { throw "Campaign root not found: $campaignPath" }
if (Test-Path -LiteralPath $outputPath) { throw "OutputRoot must be new and must not already exist: $outputPath" }

$campaignFiles = @(Get-ChildItem -LiteralPath $campaignPath -File -Filter 'campaign*.json' | Sort-Object Name)
if ($campaignFiles.Count -eq 0) { throw "No campaign*.json files found in $campaignPath" }
if ($campaignFiles.Count -lt 2) { throw 'At least two campaign configs are required for round-robin training.' }

$utf8NoBom = [Text.UTF8Encoding]::new($false)
$null = New-Item -ItemType Directory -Path $outputPath
$configPath = Join-Path $outputPath 'configs'
$runRoot = Join-Path $outputPath 'runs'
$logRoot = Join-Path $outputPath 'logs'
$null = New-Item -ItemType Directory -Path $configPath
$null = New-Item -ItemType Directory -Path $runRoot
$null = New-Item -ItemType Directory -Path $logRoot
$statusPath = Join-Path $outputPath 'status.json'
$eventsPath = Join-Path $outputPath 'events.jsonl'

$jobs = @()
foreach ($file in $campaignFiles) {
    $config = Get-Content -LiteralPath $file.FullName -Raw | ConvertFrom-Json -AsHashtable
    if (-not $config.ContainsKey('workers')) { throw "Config has no workers setting: $($file.FullName)" }
    $config.workers = $Workers
    foreach ($field in @('train', 'development')) {
        if (-not $config.ContainsKey($field) -or $config[$field].Count -eq 0) { throw "Config has no $field scenarios: $($file.FullName)" }
        $config[$field] = @($config[$field] | ForEach-Object {
            if ([IO.Path]::IsPathRooted([string]$_)) { [IO.Path]::GetFullPath([string]$_) }
            else { [IO.Path]::GetFullPath((Join-Path $campaignPath ([string]$_))) }
        })
    }
    $name = [IO.Path]::GetFileNameWithoutExtension($file.Name)
    $configOut = Join-Path $configPath "$name-workers$Workers.json"
    [IO.File]::WriteAllText($configOut, ($config | ConvertTo-Json -Depth 100) + "`n", $utf8NoBom)
    $jobs += [pscustomobject]@{
        Name = $name
        SourceConfig = $file.FullName
        Config = $configOut
        Run = Join-Path $runRoot $name
        InitialComplete = $false
    }
}

function Write-Event([string]$Kind, [hashtable]$Data = @{}) {
    $record = @{ timestampUtc = [DateTimeOffset]::UtcNow.ToString('o'); event = $Kind }
    foreach ($key in $Data.Keys) { $record[$key] = $Data[$key] }
    [IO.File]::AppendAllText($eventsPath, (($record | ConvertTo-Json -Depth 20 -Compress) + "`n"), $utf8NoBom)
}

function Get-CheckpointSnapshot($Job) {
    $path = Join-Path $Job.Run 'checkpoint.json'
    if (-not (Test-Path -LiteralPath $path -PathType Leaf)) { return $null }
    try {
        $checkpoint = Get-Content -LiteralPath $path -Raw | ConvertFrom-Json
        if ($null -eq $checkpoint.es -or $null -eq $checkpoint.best_model -or $null -eq $checkpoint.best_development_score) { return $null }
        $generation = [long]$checkpoint.es.generation
        if ($generation -lt 0) { return $null }
        $info = Get-Item -LiteralPath $path
        return [pscustomobject]@{
            run = $Job.Name
            path = $path
            generation = $generation
            bestDevelopmentScore = [double]$checkpoint.best_development_score
            completedEpisodes = [long]$checkpoint.completed_episodes
            nativeTicks = [long]$checkpoint.native_ticks
            checkpointTimeUtc = $info.LastWriteTimeUtc.ToString('o')
            writeTicks = $info.LastWriteTimeUtc.Ticks
        }
    } catch {
        return $null
    }
}

function Get-Progress {
    $snapshots = @($jobs | ForEach-Object { Get-CheckpointSnapshot $_ } | Where-Object { $null -ne $_ })
    $latest = $snapshots | Sort-Object writeTicks -Descending | Select-Object -First 1
    $best = $snapshots | Sort-Object bestDevelopmentScore -Descending | Select-Object -First 1
    $rows = @($snapshots | ForEach-Object {
        @{ run = $_.run; completedGenerations = $_.generation; completedEpisodes = $_.completedEpisodes; nativeTicks = $_.nativeTicks; bestDevelopmentScore = $_.bestDevelopmentScore }
    })
    $totalGenerations = 0L
    $totalEpisodes = 0L
    $totalTicks = 0L
    if ($snapshots.Count -gt 0) {
        $totalGenerations = [long](($snapshots | Measure-Object -Property generation -Sum).Sum)
        $totalEpisodes = [long](($snapshots | Measure-Object -Property completedEpisodes -Sum).Sum)
        $totalTicks = [long](($snapshots | Measure-Object -Property nativeTicks -Sum).Sum)
    }
    $counts = @{
        completedGenerationsTotal = $totalGenerations
        completedEpisodesTotal = $totalEpisodes
        nativeTicksTotal = $totalTicks
        runs = $rows
    }
    $lastCheckpoint = $null
    if ($null -ne $latest) {
        $lastCheckpoint = @{ run = $latest.run; path = $latest.path; completedGeneration = $latest.generation; checkpointTimeUtc = $latest.checkpointTimeUtc }
    }
    return @{ workCounts = $counts; lastValidCheckpoint = $lastCheckpoint; bestDevelopmentScore = if ($null -ne $best) { $best.bestDevelopmentScore } else { $null }; bestRun = if ($null -ne $best) { $best.run } else { $null } }
}

function Write-Status {
    $progress = Get-Progress
    $status = @{
        schemaVersion = 1
        supervisorPid = $PID
        childPid = if ($null -ne $script:child) { $script:child.Id } else { $null }
        state = $script:state
        startedAtUtc = $script:startedAtUtc
        updatedAtUtc = [DateTimeOffset]::UtcNow.ToString('o')
        deadline = $deadline.ToString('o')
        currentRun = $script:currentRun
        currentOperation = $script:currentOperation
        currentChunkGenerations = $script:currentChunk
        workCounts = $progress.workCounts
        lastValidCheckpoint = $progress.lastValidCheckpoint
        bestDevelopmentScore = $progress.bestDevelopmentScore
        bestRun = $progress.bestRun
        lastExitCode = $script:lastExitCode
        lastStdoutLog = $script:lastStdoutLog
        lastStderrLog = $script:lastStderrLog
    }
    $temporaryPath = "$statusPath.$PID.tmp"
    [IO.File]::WriteAllText($temporaryPath, ($status | ConvertTo-Json -Depth 30) + "`n", $utf8NoBom)
    Move-Item -LiteralPath $temporaryPath -Destination $statusPath -Force
}

function Quote-Argument([string]$Value) {
    if ($Value -notmatch '[\s"]') { return $Value }
    return '"' + $Value.Replace('"', '\"') + '"'
}

$script:child = $null
$script:state = 'starting'
$script:startedAtUtc = [DateTimeOffset]::UtcNow.ToString('o')
$script:currentRun = $null
$script:currentOperation = $null
$script:currentChunk = $null
$script:lastExitCode = $null
$script:lastStdoutLog = $null
$script:lastStderrLog = $null
$script:invocation = 0
$script:lastCheckpointKeys = @{}
Write-Event 'supervisor_started' @{ supervisorPid = $PID; trainer = $trainerPath; campaignRoot = $campaignPath; outputRoot = $outputPath; deadline = $deadline.ToString('o'); workers = $Workers; chunkGenerations = $ChunkGenerations; configs = @($jobs | ForEach-Object { $_.Name }) }
Write-Status

try {
    # Finish the initial 64-generation run for every config before round-robin resumes.
    $queue = @($jobs | ForEach-Object { @{ Job = $_; Operation = 'initial'; Generations = 64 } })
    $roundRobin = 0
    while ([DateTimeOffset]::UtcNow -lt $deadline) {
        if ($queue.Count -gt 0) {
            $next = $queue[0]
            if ($queue.Count -gt 1) { $queue = @($queue | Select-Object -Skip 1) } else { $queue = @() }
        } else {
            $job = $jobs[$roundRobin % $jobs.Count]
            $roundRobin++
            $next = @{ Job = $job; Operation = 'resume'; Generations = $ChunkGenerations }
        }

        $job = $next.Job
        if ($next.Operation -eq 'resume' -and -not (Test-Path -LiteralPath (Join-Path $job.Run 'checkpoint.json'))) {
            throw "Cannot resume $($job.Name): its checkpoint is missing."
        }
        $script:currentRun = $job.Name
        $script:currentOperation = $next.Operation
        $script:currentChunk = $next.Generations
        $script:state = if ($next.Operation -eq 'initial') { 'running_initial' } else { 'running_resume' }
        $script:invocation++
        $stamp = [DateTimeOffset]::UtcNow.ToString('yyyyMMddTHHmmssfffZ')
        $logStem = '{0}_{1:D4}_{2}' -f $job.Name, $script:invocation, $stamp
        $script:lastStdoutLog = Join-Path $logRoot "$logStem.stdout.log"
        $script:lastStderrLog = Join-Path $logRoot "$logStem.stderr.log"
        if ($next.Operation -eq 'initial') {
            $arguments = @('--config', (Quote-Argument $job.Config), '--out', (Quote-Argument $job.Run), '--generations', '64')
        } else {
            $arguments = @('--resume', (Quote-Argument $job.Run), '--generations', [string]$next.Generations)
        }
        Write-Event 'trainer_started' @{ run = $job.Name; operation = $next.Operation; generations = $next.Generations; stdout = $script:lastStdoutLog; stderr = $script:lastStderrLog }
        Write-Status
        $script:child = Start-Process -FilePath $trainerPath -ArgumentList $arguments -PassThru -WindowStyle Hidden -RedirectStandardOutput $script:lastStdoutLog -RedirectStandardError $script:lastStderrLog
        $script:state = if ($next.Operation -eq 'initial') { 'running_initial' } else { 'running_resume' }
        Write-Status
        $lastHeartbeat = [DateTimeOffset]::UtcNow
        $lastSeenGeneration = -1L
        while ($true) {
            $script:child.Refresh()
            if ($script:child.HasExited) { break }
            if ([DateTimeOffset]::UtcNow -ge $deadline) {
                $script:state = 'stopping_at_deadline'
                $lastSnapshot = Get-CheckpointSnapshot $job
                $lastCompletedGeneration = if ($null -ne $lastSnapshot) { $lastSnapshot.generation } else { $null }
                Write-Event 'deadline_child_stop' @{ run = $job.Name; childPid = $script:child.Id; lastCompletedGeneration = $lastCompletedGeneration }
                Write-Status
                Stop-Process -Id $script:child.Id -Force -ErrorAction SilentlyContinue
                $script:child.WaitForExit()
                $script:child.Refresh()
                $script:lastExitCode = $script:child.ExitCode
                $script:child = $null
                $script:state = 'deadline_reached'
                Write-Event 'deadline_reached' @{ run = $job.Name; exitCode = $script:lastExitCode }
                Write-Status
                return
            }
            $snapshot = Get-CheckpointSnapshot $job
            if ($null -ne $snapshot -and $snapshot.generation -ne $lastSeenGeneration) {
                $lastSeenGeneration = $snapshot.generation
                $key = "$($job.Name):$($snapshot.generation)"
                if (-not $script:lastCheckpointKeys.ContainsKey($key)) {
                    $script:lastCheckpointKeys[$key] = $true
                    Write-Event 'checkpoint_completed' @{ run = $job.Name; generation = $snapshot.generation; bestDevelopmentScore = $snapshot.bestDevelopmentScore; completedEpisodes = $snapshot.completedEpisodes; checkpoint = $snapshot.path }
                }
            }
            if (([DateTimeOffset]::UtcNow - $lastHeartbeat).TotalSeconds -ge 15) {
                Write-Status
                $lastHeartbeat = [DateTimeOffset]::UtcNow
            }
            Start-Sleep -Milliseconds 500
        }
        $script:child.WaitForExit()
        $script:lastExitCode = $script:child.ExitCode
        $script:child = $null
        if ($script:lastExitCode -ne 0) {
            $script:state = 'failed'
            Write-Event 'trainer_failed' @{ run = $job.Name; exitCode = $script:lastExitCode; stdout = $script:lastStdoutLog; stderr = $script:lastStderrLog }
            Write-Status
            throw "Trainer exited with code $script:lastExitCode for $($job.Name). Logs: $script:lastStdoutLog ; $script:lastStderrLog"
        }
        if ($null -eq (Get-CheckpointSnapshot $job)) {
            $script:state = 'failed'
            Write-Event 'trainer_failed' @{ run = $job.Name; reason = 'successful exit without a valid checkpoint'; stdout = $script:lastStdoutLog; stderr = $script:lastStderrLog }
            Write-Status
            throw "Trainer exited successfully without a valid checkpoint for $($job.Name). Logs: $script:lastStdoutLog ; $script:lastStderrLog"
        }
        if ($next.Operation -eq 'initial') { $job.InitialComplete = $true }
        Write-Event 'trainer_chunk_completed' @{ run = $job.Name; operation = $next.Operation; generations = $next.Generations; checkpoint = (Get-CheckpointSnapshot $job).path }
        Write-Status
    }
    $script:state = 'deadline_reached'
    Write-Event 'deadline_reached' @{ reason = 'deadline arrived between chunks' }
    Write-Status
} catch {
    if ($null -ne $script:child) {
        $script:child.Refresh()
        if (-not $script:child.HasExited) { Stop-Process -Id $script:child.Id -Force -ErrorAction SilentlyContinue; $script:child.WaitForExit() }
        $script:lastExitCode = $script:child.ExitCode
        $script:child = $null
    }
    if ($script:state -ne 'failed') { $script:state = 'failed' }
    Write-Event 'supervisor_failed' @{ error = $_.Exception.Message; run = $script:currentRun; stdout = $script:lastStdoutLog; stderr = $script:lastStderrLog }
    Write-Status
    throw
} finally {
    if ($null -ne $script:child) {
        $script:child.Refresh()
        if (-not $script:child.HasExited) { Stop-Process -Id $script:child.Id -Force -ErrorAction SilentlyContinue; $script:child.WaitForExit() }
        $script:child = $null
        Write-Event 'child_cleanup' @{ state = $script:state }
        Write-Status
    }
}
