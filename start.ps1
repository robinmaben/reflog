<#
.SYNOPSIS
    One-command launcher: init DB if needed -> run collectors -> launch FastAPI + Vite dev server.
    Usage: .\start.ps1 [-SkipCollect] [-CollectOnly] [-ApiPort 8000] [-UiPort 5173]
#>
param(
    [switch]$SkipCollect,
    [switch]$CollectOnly,
    [int]$ApiPort = 8000,
    [int]$UiPort = 5173
)

$ErrorActionPreference = 'Stop'
$ScriptRoot = $PSScriptRoot
$dbPath = Join-Path $ScriptRoot 'control-center.db'

# --- Step 1: Init DB if it doesn't exist ---
if (-not (Test-Path $dbPath)) {
    Write-Host "Initializing database..." -ForegroundColor Yellow
    & python (Join-Path $ScriptRoot 'init_db.py')
}

# --- Step 2: Run collectors ---
if (-not $SkipCollect) {
    & (Join-Path $ScriptRoot 'collect_all.ps1') -DefaultOnly
}

if ($CollectOnly) {
    Write-Host "Collection done. Exiting (CollectOnly mode)." -ForegroundColor Green
    return
}

# --- Step 3: Launch FastAPI backend ---
Write-Host "`nStarting API server on port $ApiPort..." -ForegroundColor Green
$apiJob = Start-Job -ScriptBlock {
    param($root, $port)
    Set-Location $root
    & python -m uvicorn api.server:app --port $port --reload
} -ArgumentList $ScriptRoot, $ApiPort

# --- Step 4: Launch Vite dev server ---
Write-Host "Starting UI dev server on port $UiPort..." -ForegroundColor Green
Write-Host "Open http://localhost:$UiPort in your browser" -ForegroundColor Cyan
Write-Host "Press Ctrl+C to stop.`n" -ForegroundColor DarkGray

Set-Location (Join-Path $ScriptRoot 'ui')
try {
    & npx vite --port $UiPort
} finally {
    Stop-Job $apiJob -ErrorAction SilentlyContinue
    Remove-Job $apiJob -ErrorAction SilentlyContinue
}
