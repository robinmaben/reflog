<#
.SYNOPSIS
    Scans configured repos for active branches and worktree branches.
    Writes results to the branches table in control-center.db.
#>
param(
    [string]$ConfigPath = (Join-Path $PSScriptRoot '..\config.yaml')
)

$ErrorActionPreference = 'Stop'
$ScriptRoot = Split-Path -Parent $PSScriptRoot  # control-center root

# --- Load config via Python (YAML) ---
$configJson = & python -c @"
import yaml, json, sys
with open(r'$ConfigPath', encoding='utf-8') as f:
    print(json.dumps(yaml.safe_load(f)))
"@
$config = $configJson | ConvertFrom-Json

$projectsRoot = $config.projects_root
$dbPath = Join-Path $ScriptRoot $config.db.path
$now = (Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ssZ')

# --- SQLite helper: run a query via Python ---
function Invoke-Sql {
    param([string]$Query, [string[]]$Params = @())
    $paramsJson = ($Params | ConvertTo-Json -Compress)
    if (-not $paramsJson) { $paramsJson = '[]' }
    & python -c @"
import sqlite3, json, sys
conn = sqlite3.connect(r'$dbPath')
cur = conn.cursor()
params = json.loads(r'''$paramsJson''')
cur.execute(r'''$Query''', params)
conn.commit()
conn.close()
"@
}

# --- Get repo ID from DB ---
function Get-RepoId {
    param([string]$RepoName)
    $result = & python -c @"
import sqlite3
conn = sqlite3.connect(r'$dbPath')
cur = conn.cursor()
cur.execute('SELECT id FROM repos WHERE name = ?', ('$RepoName',))
row = cur.fetchone()
conn.close()
print(row[0] if row else '')
"@
    return $result.Trim()
}

# --- Clear stale branch entries for a repo ---
function Clear-Branches {
    param([string]$RepoId)
    & python -c @"
import sqlite3
conn = sqlite3.connect(r'$dbPath')
conn.execute('DELETE FROM branches WHERE repo_id = ?', ($RepoId,))
conn.commit()
conn.close()
"@
}

# --- Insert a branch row ---
function Insert-Branch {
    param(
        [string]$RepoId,
        [string]$Path,
        [string]$BranchName,
        [bool]$IsWorktree,
        [string]$WorktreeName,
        [string]$CommitHash,
        [string]$CommitMsg,
        [string]$CommitDate
    )
    $isWt = if ($IsWorktree) { 1 } else { 0 }
    $jsonData = @{
        repo_id = [int]$RepoId
        path = $Path
        branch_name = $BranchName
        is_worktree = $isWt
        worktree_name = $WorktreeName
        commit_hash = $CommitHash
        commit_msg = $CommitMsg
        commit_date = $CommitDate
        now = $now
    } | ConvertTo-Json -Compress
    $jsonData | & python -c @"
import sqlite3, json, sys
d = json.loads(sys.stdin.read())
conn = sqlite3.connect(r'$dbPath')
conn.execute('''INSERT OR REPLACE INTO branches
    (repo_id, path, branch_name, is_worktree, worktree_name, last_commit_hash, last_commit_msg, last_commit_date, updated_at)
    VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)''',
    (d['repo_id'], d['path'], d['branch_name'], d['is_worktree'], d['worktree_name'],
     d['commit_hash'], d['commit_msg'], d['commit_date'], d['now']))
conn.commit()
conn.close()
"@
}

# --- Scan a single git directory ---
function Scan-GitDir {
    param(
        [string]$RepoId,
        [string]$RepoPath,
        [bool]$IsWorktree = $false,
        [string]$WorktreeName = ''
    )

    if (-not (Test-Path (Join-Path $RepoPath '.git'))) { return }

    $branch = git -C $RepoPath branch --show-current 2>$null
    if ($LASTEXITCODE -ne 0 -or -not $branch) { return }

    $commitHash = git -C $RepoPath log -1 --format='%h' 2>$null
    $commitMsg = git -C $RepoPath log -1 --format='%s' 2>$null
    $commitDate = git -C $RepoPath log -1 --format='%aI' 2>$null

    Insert-Branch -RepoId $RepoId -Path $RepoPath -BranchName $branch `
        -IsWorktree $IsWorktree -WorktreeName $WorktreeName `
        -CommitHash $commitHash -CommitMsg $commitMsg -CommitDate $commitDate

    Write-Host "  $branch $(if($IsWorktree){"[worktree: $WorktreeName]"})" -ForegroundColor Cyan
}

# --- Main ---
Write-Host "`n=== Git Branch Collector ===" -ForegroundColor Green

foreach ($repoEntry in $config.repos.PSObject.Properties) {
    $repoName = $repoEntry.Name
    $repo = $repoEntry.Value
    $repoId = Get-RepoId -RepoName $repoName

    if (-not $repoId) {
        Write-Host "SKIP $repoName (not in DB)" -ForegroundColor Yellow
        continue
    }

    Write-Host "`n[$repoName]" -ForegroundColor White
    Clear-Branches -RepoId $repoId

    # Scan main repo paths
    foreach ($relPath in $repo.paths) {
        $fullPath = Join-Path $projectsRoot $relPath
        if (Test-Path $fullPath) {
            Scan-GitDir -RepoId $repoId -RepoPath $fullPath
        }
    }

    # Scan worktrees
    if ($repo.worktree_root) {
        $wtRoot = Join-Path $projectsRoot $repo.worktree_root
        if (Test-Path $wtRoot) {
            Get-ChildItem -Path $wtRoot -Directory -ErrorAction SilentlyContinue | ForEach-Object {
                Scan-GitDir -RepoId $repoId -RepoPath $_.FullName `
                    -IsWorktree $true -WorktreeName $_.Name
            }
        }
    }

    # Update repo last_synced
    & python -c @"
import sqlite3
conn = sqlite3.connect(r'$dbPath')
conn.execute('UPDATE repos SET last_synced = ? WHERE id = ?', ('$now', $repoId))
conn.commit()
conn.close()
"@
}

Write-Host "`nGit collection complete." -ForegroundColor Green
