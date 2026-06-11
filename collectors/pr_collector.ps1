<#
.SYNOPSIS
    Fetches active, completed, and abandoned PRs from Azure DevOps for all configured repos.
    Writes results to the pull_requests table in control-center.db.
#>
param(
    [string]$ConfigPath = (Join-Path $PSScriptRoot '..\config.yaml')
)

$ErrorActionPreference = 'Stop'
$ScriptRoot = Split-Path -Parent $PSScriptRoot

# --- Load config ---
$configJson = & python -c @"
import yaml, json
with open(r'$ConfigPath', encoding='utf-8') as f:
    print(json.dumps(yaml.safe_load(f)))
"@
$config = $configJson | ConvertFrom-Json

$baseUrl = $config.ado.base_url
$apiVersion = $config.ado.api_version
$userId = $config.user.id
$dbPath = Join-Path $ScriptRoot $config.db.path
$now = (Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ssZ')

# --- Auth ---
$TOKEN = (az account get-access-token --resource 499b84ac-1321-427f-aa17-267ca6975798 --query accessToken -o tsv)
$headers = @{ Authorization = "Bearer $TOKEN" }

# --- Get repo ID from DB ---
function Get-RepoId {
    param([string]$RepoName)
    $result = & python -c @"
import sqlite3
conn = sqlite3.connect(r'$dbPath')
row = conn.execute('SELECT id FROM repos WHERE name = ?', ('$RepoName',)).fetchone()
conn.close()
print(row[0] if row else '')
"@
    return $result.Trim()
}

# --- Upsert a PR row ---
function Upsert-PR {
    param([hashtable]$PR)
    $jsonData = @{
        repo_id = [int]$PR.repoId
        pr_id = [int]$PR.prId
        title = $PR.title
        author = $PR.author
        author_id = $PR.authorId
        status = $PR.status
        is_draft = [int]$PR.isDraft
        source_branch = $PR.sourceBranch
        target_branch = $PR.targetBranch
        created_date = $PR.createdDate
        vote_status = [int]$PR.voteStatus
        active_threads = [int]$PR.activeThreads
        resolved_threads = [int]$PR.resolvedThreads
        closed_date = $PR.closedDate
        description = $PR.description
        reviewers = $PR.reviewers
        last_pushed = $PR.lastPushed
        url = $PR.url
        now = $now
    } | ConvertTo-Json -Compress
    $jsonData | & python -c @"
import sqlite3, json, sys
d = json.loads(sys.stdin.read())
conn = sqlite3.connect(r'$dbPath')
conn.execute('''INSERT INTO pull_requests
    (repo_id, pr_id, title, author, author_id, status, is_draft, source_branch, target_branch,
     created_date, vote_status, thread_count_active, thread_count_resolved, closed_date, description, reviewers, last_pushed, url, updated_at)
    VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
    ON CONFLICT(repo_id, pr_id) DO UPDATE SET
        title=excluded.title, status=excluded.status, is_draft=excluded.is_draft,
        vote_status=excluded.vote_status, thread_count_active=excluded.thread_count_active,
        thread_count_resolved=excluded.thread_count_resolved, closed_date=excluded.closed_date,
        description=excluded.description, reviewers=excluded.reviewers, last_pushed=excluded.last_pushed,
        updated_at=excluded.updated_at''',
    (d['repo_id'], d['pr_id'], d['title'], d['author'], d['author_id'],
     d['status'], d['is_draft'], d['source_branch'], d['target_branch'],
     d['created_date'], d['vote_status'], d['active_threads'], d['resolved_threads'],
     d['closed_date'], d['description'], d.get('reviewers'), d.get('last_pushed'), d['url'], d['now']))
conn.commit()
conn.close()
"@
}

# --- Fetch thread counts for a PR ---
function Get-ThreadCounts {
    param([string]$RepoGuid, [int]$PrId)
    $url = "$baseUrl/_apis/git/repositories/$RepoGuid/pullRequests/$PrId/threads?api-version=$apiVersion"
    try {
        $resp = Invoke-RestMethod -Headers $headers -Uri $url
        $active = 0
        $resolved = 0
        foreach ($t in $resp.value) {
            if ($t.status -eq 'active') { $active++ }
            elseif ($t.status -eq 'closed' -or $t.status -eq 'fixed') { $resolved++ }
        }
        return @{ active = $active; resolved = $resolved }
    }
    catch {
        return @{ active = 0; resolved = 0 }
    }
}

# --- Get my vote on a PR ---
function Get-MyVote {
    param($Reviewers)
    foreach ($r in $Reviewers) {
        if ($r.id -eq $userId) {
            return $r.vote
        }
    }
    return 0
}

# --- Fetch PRs for a repo with a given search criteria ---
function Fetch-PRs {
    param(
        [string]$RepoGuid,
        [string]$SearchParam  # e.g. "searchCriteria.creatorId=xxx" or "searchCriteria.reviewerId=xxx"
    )
    $url = "$baseUrl/_apis/git/repositories/$RepoGuid/pullrequests?$SearchParam&api-version=$apiVersion"
    try {
        $resp = Invoke-RestMethod -Headers $headers -Uri $url
        return @($resp.value)
    }
    catch {
        Write-Host "    API error: $($_.Exception.Message)" -ForegroundColor Red
        return $null
    }
}

function Clear-RepoPrSnapshot {
    param([int]$RepoId)
    & python -c @"
import sqlite3
conn = sqlite3.connect(r'$dbPath')
conn.execute('DELETE FROM pull_requests WHERE repo_id = ?', ($RepoId,))
conn.commit()
conn.close()
"@
}

function Mark-RepoSynced {
    param([int]$RepoId)
    & python -c @"
import sqlite3
conn = sqlite3.connect(r'$dbPath')
conn.execute('''UPDATE repos SET last_synced = ? WHERE id = ?''', ('$now', $RepoId))
conn.commit()
conn.close()
"@
}

# --- Main ---
Write-Host "`n=== PR Collector ===" -ForegroundColor Green

$allPrIds = @{}  # track to avoid duplicates across active/completed/abandoned queries

foreach ($repoEntry in $config.repos.PSObject.Properties) {
    $repoName = $repoEntry.Name
    $repo = $repoEntry.Value
    $repoId = Get-RepoId -RepoName $repoName
    $repoGuid = $repo.guid

    if (-not $repoId) { continue }

    Write-Host "`n[$repoName]" -ForegroundColor White

    # Fetch ALL currently active PRs (all authors)
    $activePRs = Fetch-PRs -RepoGuid $repoGuid -SearchParam "searchCriteria.status=active&`$top=500"
    if ($null -eq $activePRs) {
        Write-Host "  Skipping $repoName because active PR fetch failed" -ForegroundColor Yellow
        continue
    }
    Write-Host "  Active PRs: $($activePRs.Count)" -ForegroundColor Cyan

    # Fetch completed and abandoned PRs from the last 90 days so stale statuses are refreshed.
    $minTime = [uri]::EscapeDataString((Get-Date).ToUniversalTime().AddDays(-90).ToString('yyyy-MM-ddTHH:mm:ssZ'))
    $completedPRs = Fetch-PRs -RepoGuid $repoGuid -SearchParam "searchCriteria.status=completed&searchCriteria.minTime=$minTime&`$top=500"
    if ($null -eq $completedPRs) {
        Write-Host "  Skipping $repoName because completed PR fetch failed" -ForegroundColor Yellow
        continue
    }
    Write-Host "  Completed (90d): $($completedPRs.Count)" -ForegroundColor Cyan

    $abandonedPRs = Fetch-PRs -RepoGuid $repoGuid -SearchParam "searchCriteria.status=abandoned&searchCriteria.minTime=$minTime&`$top=500"
    if ($null -eq $abandonedPRs) {
        Write-Host "  Skipping $repoName because abandoned PR fetch failed" -ForegroundColor Yellow
        continue
    }
    Write-Host "  Abandoned (90d): $($abandonedPRs.Count)" -ForegroundColor Cyan

    # Current PRs are a point-in-time snapshot. Clear previous rows only after
    # all status fetches succeed so stale statuses do not survive the refresh.
    Clear-RepoPrSnapshot -RepoId ([int]$repoId)

    $combined = @()
    $combined += $activePRs
    $combined += $completedPRs
    $combined += $abandonedPRs

    foreach ($pr in $combined) {
        $key = "$repoGuid-$($pr.pullRequestId)"
        if ($allPrIds.ContainsKey($key)) { continue }
        $allPrIds[$key] = $true

        # Only fetch live thread counts for active PRs (completed threads don't change)
        $threads = if ($pr.status -eq 'active') {
            Get-ThreadCounts -RepoGuid $repoGuid -PrId $pr.pullRequestId
        } else {
            @{ active = 0; resolved = 0 }
        }
        $vote = Get-MyVote -Reviewers $pr.reviewers

        $sourceBranch = $pr.sourceRefName -replace '^refs/heads/', ''
        $targetBranch = $pr.targetRefName -replace '^refs/heads/', ''

        $prData = @{
            repoId         = $repoId
            prId           = $pr.pullRequestId
            title          = $pr.title
            author         = $pr.createdBy.displayName
            authorId       = $pr.createdBy.id
            status         = $pr.status
            isDraft        = if ($pr.isDraft) { 1 } else { 0 }
            sourceBranch   = $sourceBranch
            targetBranch   = $targetBranch
            createdDate    = $pr.creationDate
            voteStatus     = $vote
            activeThreads  = $threads.active
            resolvedThreads = $threads.resolved
            closedDate     = $pr.closedDate
            description    = if ($pr.description) { $pr.description.Substring(0, [Math]::Min(300, $pr.description.Length)) } else { $null }
            reviewers      = if ($pr.reviewers) { ($pr.reviewers | ForEach-Object { @{ name = $_.displayName; vote = $_.vote } } | ConvertTo-Json -Compress) } else { $null }
            lastPushed     = $null
            url            = "$baseUrl/_git/$repoName/pullrequest/$($pr.pullRequestId)"
        }
        Upsert-PR -PR $prData

        $draftTag = if ($pr.isDraft) { " [DRAFT]" } else { "" }
        Write-Host "    PR #$($pr.pullRequestId): $($pr.title)$draftTag (threads: $($threads.active) active)" -ForegroundColor Gray
    }

    Mark-RepoSynced -RepoId ([int]$repoId)
}

Write-Host "`nPR collection complete." -ForegroundColor Green
