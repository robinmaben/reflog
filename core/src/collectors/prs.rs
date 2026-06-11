use chrono::Utc;
use rusqlite::{params, Connection};
use serde_json::Value;
use std::collections::HashSet;
use std::path::Path;

use crate::ado;
use crate::config::Config;

fn now_ts() -> String {
    Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string()
}

fn get_repo_id(conn: &Connection, name: &str) -> Option<i64> {
    conn.query_row("SELECT id FROM repos WHERE name = ?1", params![name], |r| {
        r.get(0)
    })
    .ok()
}

fn strip_ref_prefix(s: &str) -> String {
    s.strip_prefix("refs/heads/").unwrap_or(s).to_string()
}

fn get_my_vote(reviewers: &Value, user_id: &str) -> i64 {
    if let Some(arr) = reviewers.as_array() {
        for r in arr {
            if r["id"].as_str() == Some(user_id) {
                return r["vote"].as_i64().unwrap_or(0);
            }
        }
    }
    0
}

async fn fetch_thread_counts(config: &Config, token: &str, repo_guid: &str, pr_id: i64) -> (i64, i64) {
    let path = format!(
        "/_apis/git/repositories/{}/pullRequests/{}/threads?",
        repo_guid, pr_id
    );
    match ado::ado_get(config, token, &path).await {
        Ok(resp) => {
            let mut active = 0i64;
            let mut resolved = 0i64;
            if let Some(threads) = resp["value"].as_array() {
                for t in threads {
                    match t["status"].as_str() {
                        Some("active") => active += 1,
                        Some("closed") | Some("fixed") => resolved += 1,
                        _ => {}
                    }
                }
            }
            (active, resolved)
        }
        Err(_) => (0, 0),
    }
}

/// v2: Fetch thread content and store in pr_threads table
async fn store_thread_content(
    config: &Config,
    token: &str,
    db_path: &Path,
    repo_id: i64,
    repo_guid: &str,
    pr_id: i64,
) {
    let path = format!(
        "/_apis/git/repositories/{}/pullRequests/{}/threads?",
        repo_guid, pr_id
    );
    let resp = match ado::ado_get(config, token, &path).await {
        Ok(r) => r,
        Err(_) => return,
    };

    // Open a fresh connection (can't hold Connection across await)
    let conn = match Connection::open(db_path) {
        Ok(c) => c,
        Err(_) => return,
    };

    // Clear old threads for this PR
    let _ = conn.execute(
        "DELETE FROM pr_threads WHERE repo_id = ?1 AND pr_id = ?2",
        params![repo_id, pr_id],
    );

    if let Some(threads) = resp["value"].as_array() {
        for t in threads {
            let status = t["status"].as_str().unwrap_or("unknown");
            // Skip system threads (no comments) and unknown status
            if status == "unknown" {
                continue;
            }
            let thread_id = t["id"].as_i64().unwrap_or(0);
            if thread_id == 0 {
                continue;
            }

            // Get first comment content
            let (author, content, created, updated) =
                if let Some(comments) = t["comments"].as_array() {
                    if let Some(first) = comments.first() {
                        let a = first["author"]["displayName"]
                            .as_str()
                            .unwrap_or("")
                            .to_string();
                        let c = first["content"].as_str().unwrap_or("").to_string();
                        let c_trunc = if c.len() > 200 {
                            format!("{}...", &c[..200])
                        } else {
                            c
                        };
                        let cr = first["publishedDate"].as_str().unwrap_or("").to_string();
                        let up = first["lastUpdatedDate"].as_str().unwrap_or("").to_string();
                        (a, c_trunc, cr, up)
                    } else {
                        continue;
                    }
                } else {
                    continue;
                };

            let _ = conn.execute(
                "INSERT OR REPLACE INTO pr_threads (repo_id, pr_id, thread_id, status, author, content, created_date, updated_date) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![repo_id, pr_id, thread_id, status, author, content, created, updated],
            );
        }
    }
}

async fn fetch_prs(config: &Config, token: &str, repo_guid: &str, search_param: &str) -> Vec<Value> {
    let path = format!(
        "/_apis/git/repositories/{}/pullrequests?{}&",
        repo_guid, search_param
    );
    match ado::ado_get(config, token, &path).await {
        Ok(resp) => resp["value"].as_array().cloned().unwrap_or_default(),
        Err(e) => {
            eprintln!("PR fetch error: {e}");
            Vec::new()
        }
    }
}

fn upsert_pr(conn: &Connection, data: &PrRow) {
    let _ = conn.execute(
        "INSERT INTO pull_requests (repo_id, pr_id, title, author, author_id, status, is_draft, source_branch, target_branch, created_date, vote_status, thread_count_active, thread_count_resolved, closed_date, description, reviewers, last_pushed, url, updated_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19) ON CONFLICT(repo_id, pr_id) DO UPDATE SET title=excluded.title, status=excluded.status, is_draft=excluded.is_draft, vote_status=excluded.vote_status, thread_count_active=excluded.thread_count_active, thread_count_resolved=excluded.thread_count_resolved, closed_date=excluded.closed_date, description=excluded.description, reviewers=excluded.reviewers, last_pushed=excluded.last_pushed, updated_at=excluded.updated_at",
        params![
            data.repo_id, data.pr_id, data.title, data.author, data.author_id,
            data.status, data.is_draft, data.source_branch, data.target_branch,
            data.created_date, data.vote_status, data.active_threads, data.resolved_threads,
            data.closed_date, data.description, data.reviewers, data.last_pushed,
            data.url, data.now,
        ],
    );
}

struct PrRow {
    repo_id: i64,
    pr_id: i64,
    title: String,
    author: String,
    author_id: String,
    status: String,
    is_draft: i64,
    source_branch: String,
    target_branch: String,
    created_date: String,
    vote_status: i64,
    active_threads: i64,
    resolved_threads: i64,
    closed_date: Option<String>,
    description: Option<String>,
    reviewers: Option<String>,
    last_pushed: Option<String>,
    url: String,
    now: String,
}

pub async fn collect(config: &Config, db_path: &Path) -> Result<(), String> {
    let token = ado::get_ado_token()?;
    let conn =
        Connection::open(db_path).map_err(|e| format!("PR collector DB open error: {e}"))?;
    let now = now_ts();

    // Clear old PRs
    conn.execute("DELETE FROM pull_requests", [])
        .map_err(|e| format!("clear PRs: {e}"))?;

    let user_id = &config.user.id;
    let mut seen: HashSet<String> = HashSet::new();

    for (repo_name, repo_cfg) in &config.repos {
        let repo_id = match get_repo_id(&conn, repo_name) {
            Some(id) => id,
            None => continue,
        };
        let repo_guid = &repo_cfg.guid;
        if repo_guid.is_empty() {
            continue;
        }

        // My active PRs
        let my_prs = fetch_prs(
            config,
            &token,
            repo_guid,
            &format!("searchCriteria.creatorId={user_id}&searchCriteria.status=active"),
        )
        .await;

        // PRs I'm reviewing
        let review_prs = fetch_prs(
            config,
            &token,
            repo_guid,
            &format!("searchCriteria.reviewerId={user_id}&searchCriteria.status=active"),
        )
        .await;

        // My completed PRs (top 10)
        let completed_prs = fetch_prs(
            config,
            &token,
            repo_guid,
            &format!("searchCriteria.creatorId={user_id}&searchCriteria.status=completed&$top=10"),
        )
        .await;

        let mut combined = Vec::new();
        combined.extend(my_prs);
        combined.extend(completed_prs);
        for pr in review_prs {
            let key = format!("{}-{}", repo_guid, pr["pullRequestId"].as_i64().unwrap_or(0));
            if !seen.contains(&key) {
                combined.push(pr);
            }
        }

        for pr in &combined {
            let pr_id = pr["pullRequestId"].as_i64().unwrap_or(0);
            let key = format!("{}-{}", repo_guid, pr_id);
            if seen.contains(&key) {
                continue;
            }
            seen.insert(key);

            let (active_threads, resolved_threads) =
                fetch_thread_counts(config, &token, repo_guid, pr_id).await;
            let vote = get_my_vote(&pr["reviewers"], user_id);

            let source_branch = strip_ref_prefix(pr["sourceRefName"].as_str().unwrap_or(""));
            let target_branch = strip_ref_prefix(pr["targetRefName"].as_str().unwrap_or(""));

            let desc = pr["description"].as_str().map(|d| {
                d.chars().take(300).collect::<String>()
            });

            let reviewers_json = pr["reviewers"].as_array().map(|arr| {
                let mapped: Vec<Value> = arr
                    .iter()
                    .map(|r| {
                        serde_json::json!({
                            "name": r["displayName"].as_str().unwrap_or(""),
                            "vote": r["vote"].as_i64().unwrap_or(0),
                        })
                    })
                    .collect();
                serde_json::to_string(&mapped).unwrap_or_else(|_| "[]".to_string())
            });

            upsert_pr(
                &conn,
                &PrRow {
                    repo_id,
                    pr_id,
                    title: pr["title"].as_str().unwrap_or("").to_string(),
                    author: pr["createdBy"]["displayName"]
                        .as_str()
                        .unwrap_or("")
                        .to_string(),
                    author_id: pr["createdBy"]["id"].as_str().unwrap_or("").to_string(),
                    status: pr["status"].as_str().unwrap_or("active").to_string(),
                    is_draft: if pr["isDraft"].as_bool().unwrap_or(false) {
                        1
                    } else {
                        0
                    },
                    source_branch: source_branch.clone(),
                    target_branch,
                    created_date: pr["creationDate"].as_str().unwrap_or("").to_string(),
                    vote_status: vote,
                    active_threads,
                    resolved_threads,
                    closed_date: pr["closedDate"].as_str().map(|s| s.to_string()),
                    description: desc,
                    reviewers: reviewers_json,
                    last_pushed: None,
                    url: format!(
                        "{}/_git/{}/pullrequest/{}",
                        config.ado.base_url, repo_name, pr_id
                    ),
                    now: now.clone(),
                },
            );

            // v2: Store thread content for active PRs
            if pr["status"].as_str() == Some("active") {
                store_thread_content(config, &token, db_path, repo_id, repo_guid, pr_id).await;
            }
        }
    }

    Ok(())
}
