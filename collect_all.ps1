<#
.SYNOPSIS
    Orchestrator that runs all collectors in sequence.
    Usage: .\collect_all.ps1 [-Loop] [-IntervalSeconds 300] [-DefaultOnly]
#>
param(
    [switch]$Loop,
    [int]$IntervalSeconds = 300,
    [switch]$DefaultOnly
)

$ErrorActionPreference = 'Stop'
$ScriptRoot = $PSScriptRoot
$collectorsDir = Join-Path $ScriptRoot 'collectors'

function Run-Collection {
    $startTime = Get-Date

    Write-Host "`n========================================" -ForegroundColor Magenta
    Write-Host "  Control Center Collection Run" -ForegroundColor Magenta
    Write-Host "  $(Get-Date -Format 'yyyy-MM-dd HH:mm:ss')" -ForegroundColor Magenta
    Write-Host "========================================" -ForegroundColor Magenta

    # 1. Git branches
    try {
        & (Join-Path $collectorsDir 'git_collector.ps1')
    }
    catch {
        Write-Host "git_collector failed: $($_.Exception.Message)" -ForegroundColor Red
    }

    # 2. Pull requests (requires ADO token)
    try {
        & (Join-Path $collectorsDir 'pr_collector.ps1')
    }
    catch {
        Write-Host "pr_collector failed: $($_.Exception.Message)" -ForegroundColor Red
    }

    # 3. Builds
    try {
        $buildArgs = @{}
        if ($DefaultOnly) { $buildArgs['DefaultOnly'] = $true }
        & (Join-Path $collectorsDir 'build_collector.ps1') @buildArgs
    }
    catch {
        Write-Host "build_collector failed: $($_.Exception.Message)" -ForegroundColor Red
    }

    # 4. Agent sessions (Python)
    try {
        & python (Join-Path $collectorsDir 'agent_collector.py')
    }
    catch {
        Write-Host "agent_collector failed: $($_.Exception.Message)" -ForegroundColor Red
    }

    # 5. Board (Python)
    try {
        & python (Join-Path $collectorsDir 'board_collector.py')
    }
    catch {
        Write-Host "todo_collector failed: $($_.Exception.Message)" -ForegroundColor Red
    }

    $elapsed = (Get-Date) - $startTime
    Write-Host "`n========================================" -ForegroundColor Magenta
    Write-Host "  Collection complete in $([math]::Round($elapsed.TotalSeconds, 1))s" -ForegroundColor Magenta
    Write-Host "========================================`n" -ForegroundColor Magenta
}

# --- Main ---
if ($Loop) {
    Write-Host "Starting collection loop (interval: ${IntervalSeconds}s, Ctrl+C to stop)" -ForegroundColor Yellow
    while ($true) {
        Run-Collection
        Write-Host "Next run in ${IntervalSeconds}s..." -ForegroundColor DarkGray
        Start-Sleep -Seconds $IntervalSeconds
    }
}
else {
    Run-Collection
}
