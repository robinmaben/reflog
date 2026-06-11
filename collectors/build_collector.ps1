<#
.SYNOPSIS
    Fetches recent Azure Pipelines builds for configured pipelines.
    Writes results to the builds table in control-center.db.
#>
param(
    [string]$ConfigPath = (Join-Path $PSScriptRoot '..\config.yaml'),
    [switch]$DefaultOnly  # Only fetch default (tracked) pipelines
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

# --- Upsert a build row ---
function Upsert-Build {
    param([hashtable]$B)
    $jsonData = @{
        repo_id = [int]$B.repoId
        pr_id = if ($B.prId) { [int]$B.prId } else { $null }
        pipeline_id = [int]$B.pipelineId
        pipeline_name = $B.pipelineName
        build_number = $B.buildNumber
        status = $B.status
        result = $B.result
        source_branch = $B.sourceBranch
        start_time = $B.startTime
        finish_time = $B.finishTime
        url = $B.url
        now = $now
    } | ConvertTo-Json -Compress
    $jsonData | & python -c @"
import sqlite3, json, sys
d = json.loads(sys.stdin.read())
conn = sqlite3.connect(r'$dbPath')
conn.execute('''INSERT INTO builds
    (repo_id, pr_id, pipeline_id, pipeline_name, build_number, status, result,
     source_branch, start_time, finish_time, url, updated_at)
    VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
    ON CONFLICT(repo_id, pipeline_id, build_number) DO UPDATE SET
        status=excluded.status, result=excluded.result,
        finish_time=excluded.finish_time, updated_at=excluded.updated_at''',
    (d['repo_id'], d['pr_id'], d['pipeline_id'], d['pipeline_name'], d['build_number'],
     d['status'], d['result'], d['source_branch'], d['start_time'], d['finish_time'],
     d['url'], d['now']))
conn.commit()
conn.close()
"@
}

# --- Extract PR ID from source branch (refs/pull/12345/merge) ---
function Get-PrIdFromBranch {
    param([string]$Branch)
    if ($Branch -match 'refs/pull/(\d+)/merge') {
        return [int]$Matches[1]
    }
    return $null
}

# --- Main ---
Write-Host "`n=== Build Collector ===" -ForegroundColor Green

foreach ($repoEntry in $config.repos.PSObject.Properties) {
    $repoName = $repoEntry.Name
    $repo = $repoEntry.Value
    $repoId = Get-RepoId -RepoName $repoName

    if (-not $repoId) { continue }

    Write-Host "`n[$repoName]" -ForegroundColor White

    foreach ($pipeline in $repo.pipelines) {
        # Skip non-default pipelines if -DefaultOnly
        if ($DefaultOnly -and -not $pipeline.default) { continue }

        $defId = $pipeline.id
        $url = "$baseUrl/_apis/build/builds?definitions=$defId&`$top=5&api-version=$apiVersion"

        try {
            $resp = Invoke-RestMethod -Headers $headers -Uri $url
        }
        catch {
            Write-Host "  FAIL $($pipeline.name): $($_.Exception.Message)" -ForegroundColor Red
            continue
        }

        Write-Host "  $($pipeline.name): $($resp.value.Count) builds" -ForegroundColor Cyan

        foreach ($build in $resp.value) {
            $sourceBranch = $build.sourceBranch -replace '^refs/heads/', ''
            $prId = Get-PrIdFromBranch -Branch $build.sourceBranch

            $buildData = @{
                repoId       = $repoId
                prId         = $prId
                pipelineId   = $defId
                pipelineName = $pipeline.name
                buildNumber  = $build.buildNumber
                status       = $build.status
                result       = $build.result
                sourceBranch = $sourceBranch
                startTime    = $build.startTime
                finishTime   = $build.finishTime
                url          = $build._links.web.href
            }
            Upsert-Build -B $buildData
        }
    }
}

Write-Host "`nBuild collection complete." -ForegroundColor Green
