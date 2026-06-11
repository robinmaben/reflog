use crate::config::{self, Config};
use crate::db::{query_to_json, AppDb};
use crate::models::StatsResponse;
use rusqlite::params;
use std::{
    collections::VecDeque,
    fs::File,
    io::{BufRead, BufReader},
};

const DEMO_USER_ID: &str = "demo-user-001";

fn get_user_id(demo: bool) -> Result<String, String> {
    if demo {
        return Ok(DEMO_USER_ID.to_string());
    }
    let cfg_path = config::config_path();
    let cfg = Config::load(&cfg_path)?;
    Ok(cfg.user.id)
}

#[allow(dead_code)]
fn get_conn(db: &AppDb, demo: bool) -> std::sync::MutexGuard<'_, rusqlite::Connection> {
    if demo {
        let guard = db.demo_conn.lock().unwrap();
        if guard.is_some() {
            drop(guard);
            // We need to return a connection - for demo we use the demo_conn
            // Since we can't return from Option<Connection>, use main conn as fallback
            // The proper approach: use demo db path directly
        }
    }
    db.conn.lock().unwrap()
}

/// Helper: open a connection to the appropriate DB (demo or main).
fn open_conn(demo: bool) -> Result<rusqlite::Connection, String> {
    let path = if demo {
        config::demo_db_path()
    } else {
        config::db_path()
    };
    rusqlite::Connection::open(&path).map_err(|e| format!("Failed to open DB: {e}"))
}

#[tauri::command]
pub fn get_stats(demo: Option<bool>) -> Result<StatsResponse, String> {
    let demo = demo.unwrap_or(false);
    let user_id = get_user_id(demo)?;
    let conn = open_conn(demo)?;

    let my_prs: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM pull_requests WHERE author_id = ?1 AND status = 'active'",
            params![user_id],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;

    let threads: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM pull_requests WHERE author_id = ?1 AND status = 'active' AND thread_count_active > 0",
            params![user_id],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;

    let review: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM pull_requests WHERE (author_id IS NULL OR author_id != ?1) AND status = 'active' AND (vote_status IS NULL OR vote_status = 0)",
            params![user_id],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;

    let fails: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM builds WHERE result = 'failed'",
            [],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;

    let merged: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM pull_requests WHERE author_id = ?1 AND status = 'completed'",
            params![user_id],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;

    let last_sync: Option<String> = conn
        .query_row("SELECT MAX(last_synced) FROM repos", [], |r| r.get(0))
        .map_err(|e| e.to_string())?;

    Ok(StatsResponse {
        my_prs,
        threads,
        review,
        fails,
        merged,
        last_sync,
        user_id,
    })
}

#[tauri::command]
pub fn get_timeline(
    repo: Option<String>,
    scope: Option<String>,
    demo: Option<bool>,
) -> Result<Vec<serde_json::Value>, String> {
    let demo = demo.unwrap_or(false);
    let scope = scope.unwrap_or_else(|| "mine".to_string());
    let user_id = get_user_id(demo)?;
    let conn = open_conn(demo)?;

    let mut events: Vec<serde_json::Value> = Vec::new();

    // PRs
    let mut sql = String::from(
        "SELECT p.*, r.name as repo_name FROM pull_requests p JOIN repos r ON r.id = p.repo_id",
    );
    let mut conditions = Vec::new();
    let mut param_values: Vec<String> = Vec::new();

    if scope == "mine" {
        conditions.push(format!("p.author_id = ?{}", param_values.len() + 1));
        param_values.push(user_id.clone());
    }
    if let Some(ref r) = repo {
        conditions.push(format!("r.name = ?{}", param_values.len() + 1));
        param_values.push(r.clone());
    }
    if !conditions.is_empty() {
        sql.push_str(" WHERE ");
        sql.push_str(&conditions.join(" AND "));
    }
    sql.push_str(" ORDER BY COALESCE(p.closed_date, p.created_date) DESC LIMIT 50");

    let params_refs: Vec<&dyn rusqlite::types::ToSql> =
        param_values.iter().map(|s| s as &dyn rusqlite::types::ToSql).collect();
    let rows = query_to_json(&conn, &sql, &params_refs)?;

    for r in &rows {
        let status = r["status"].as_str().unwrap_or("");
        let is_draft = r["is_draft"].as_i64().unwrap_or(0);
        let icon = if status == "completed" {
            "merged"
        } else if is_draft == 1 {
            "draft"
        } else {
            "open"
        };
        let ts = r["closed_date"]
            .as_str()
            .or_else(|| r["created_date"].as_str());

        events.push(serde_json::json!({
            "type": "pr",
            "icon": icon,
            "title": r["title"],
            "description": r["description"],
            "repo": r["repo_name"],
            "branch": r["source_branch"],
            "pr_id": r["pr_id"],
            "url": r["url"],
            "threads": r["thread_count_active"],
            "author": r["author"],
            "timestamp": ts,
        }));
    }

    // Builds (failed only)
    let mut build_sql = String::from(
        "SELECT b.*, r.name as repo_name FROM builds b JOIN repos r ON r.id = b.repo_id WHERE b.result = 'failed'",
    );
    let mut build_params: Vec<String> = Vec::new();
    if let Some(ref r) = repo {
        build_sql.push_str(&format!(" AND r.name = ?{}", build_params.len() + 1));
        build_params.push(r.clone());
    }
    build_sql.push_str(" ORDER BY b.start_time DESC LIMIT 20");

    let build_refs: Vec<&dyn rusqlite::types::ToSql> =
        build_params.iter().map(|s| s as &dyn rusqlite::types::ToSql).collect();
    let build_rows = query_to_json(&conn, &build_sql, &build_refs)?;

    for r in &build_rows {
        events.push(serde_json::json!({
            "type": "build",
            "icon": "failed",
            "title": format!("Build failed: {}", r["pipeline_name"].as_str().unwrap_or("")),
            "description": null,
            "repo": r["repo_name"],
            "branch": r["source_branch"],
            "pr_id": r["pr_id"],
            "url": r["url"],
            "threads": null,
            "timestamp": r["start_time"],
        }));
    }

    // Agent sessions
    let mut sess_sql = String::from(
        "SELECT a.*, r.name as repo_name FROM agent_sessions a LEFT JOIN repos r ON r.id = a.repo_id WHERE 1=1",
    );
    let mut sess_params: Vec<String> = Vec::new();
    if let Some(ref r) = repo {
        sess_sql.push_str(&format!(" AND r.name = ?{}", sess_params.len() + 1));
        sess_params.push(r.clone());
    }
    sess_sql.push_str(" ORDER BY a.last_modified DESC");

    let sess_refs: Vec<&dyn rusqlite::types::ToSql> =
        sess_params.iter().map(|s| s as &dyn rusqlite::types::ToSql).collect();
    let sess_rows = query_to_json(&conn, &sess_sql, &sess_refs)?;

    for r in &sess_rows {
        let agent = r["agent_type"].as_str().unwrap_or("unknown");
        let branch = r["branch"].as_str().unwrap_or("");
        let wt = r["worktree_name"].as_str().unwrap_or("unknown");
        let label = if !branch.is_empty() { branch } else { wt };
        let title = r["summary"]
            .as_str()
            .map(str::to_string)
            .unwrap_or_else(|| format!("{} session on {}", capitalize(agent), label));

        events.push(serde_json::json!({
            "type": "session",
            "icon": r["status"],
            "title": title,
            "description": r["summary"],
            "repo": r["repo_name"],
            "branch": r["branch"],
            "session_id": r["session_id"],
            "pr_id": null,
            "url": null,
            "threads": null,
            "timestamp": r["last_modified"].as_str().or_else(|| r["created_date"].as_str()),
        }));
    }

    // Sort by timestamp descending, filter nulls
    events.retain(|e| e["timestamp"].as_str().is_some());
    events.sort_by(|a, b| {
        let ta = a["timestamp"].as_str().unwrap_or("");
        let tb = b["timestamp"].as_str().unwrap_or("");
        tb.cmp(ta)
    });

    Ok(events)
}

fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        None => String::new(),
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
    }
}

#[tauri::command]
pub fn get_pull_requests(
    repo: Option<String>,
    status: Option<String>,
    demo: Option<bool>,
) -> Result<Vec<serde_json::Value>, String> {
    let demo = demo.unwrap_or(false);
    let conn = open_conn(demo)?;

    let mut sql = String::from(
        "SELECT p.*, r.name as repo_name, \
         (SELECT MAX(b.last_commit_date) FROM branches b WHERE b.repo_id = p.repo_id AND b.branch_name = p.source_branch) as last_pushed \
         FROM pull_requests p JOIN repos r ON r.id = p.repo_id WHERE 1=1",
    );
    let mut param_values: Vec<String> = Vec::new();
    if let Some(ref r) = repo {
        sql.push_str(&format!(" AND r.name = ?{}", param_values.len() + 1));
        param_values.push(r.clone());
    }
    if let Some(ref s) = status {
        sql.push_str(&format!(" AND p.status = ?{}", param_values.len() + 1));
        param_values.push(s.clone());
    }
    sql.push_str(" ORDER BY COALESCE(p.last_pushed, p.closed_date, p.created_date) DESC");

    let params_refs: Vec<&dyn rusqlite::types::ToSql> =
        param_values.iter().map(|s| s as &dyn rusqlite::types::ToSql).collect();
    query_to_json(&conn, &sql, &params_refs)
}

#[tauri::command]
pub fn get_branches(
    repo: Option<String>,
    demo: Option<bool>,
) -> Result<Vec<serde_json::Value>, String> {
    let demo = demo.unwrap_or(false);
    let conn = open_conn(demo)?;

    let mut sql = String::from(
        "SELECT b.*, r.name as repo_name FROM branches b JOIN repos r ON r.id = b.repo_id WHERE 1=1",
    );
    let mut param_values: Vec<String> = Vec::new();
    if let Some(ref r) = repo {
        sql.push_str(&format!(" AND r.name = ?{}", param_values.len() + 1));
        param_values.push(r.clone());
    }
    sql.push_str(" ORDER BY b.last_commit_date DESC");

    let params_refs: Vec<&dyn rusqlite::types::ToSql> =
        param_values.iter().map(|s| s as &dyn rusqlite::types::ToSql).collect();
    query_to_json(&conn, &sql, &params_refs)
}

#[tauri::command]
pub fn get_builds(
    repo: Option<String>,
    demo: Option<bool>,
) -> Result<Vec<serde_json::Value>, String> {
    let demo = demo.unwrap_or(false);
    let conn = open_conn(demo)?;

    let mut sql = String::from(
        "SELECT b.*, r.name as repo_name FROM builds b JOIN repos r ON r.id = b.repo_id WHERE 1=1",
    );
    let mut param_values: Vec<String> = Vec::new();
    if let Some(ref r) = repo {
        sql.push_str(&format!(" AND r.name = ?{}", param_values.len() + 1));
        param_values.push(r.clone());
    }
    sql.push_str(" ORDER BY b.start_time DESC");

    let params_refs: Vec<&dyn rusqlite::types::ToSql> =
        param_values.iter().map(|s| s as &dyn rusqlite::types::ToSql).collect();
    query_to_json(&conn, &sql, &params_refs)
}

#[tauri::command]
pub fn get_sessions(
    repo: Option<String>,
    demo: Option<bool>,
) -> Result<Vec<serde_json::Value>, String> {
    let demo = demo.unwrap_or(false);
    let conn = open_conn(demo)?;

    let mut sql = String::from(
        "SELECT a.*, r.name as repo_name FROM agent_sessions a LEFT JOIN repos r ON r.id = a.repo_id WHERE 1=1",
    );
    let mut param_values: Vec<String> = Vec::new();
    if let Some(ref r) = repo {
        sql.push_str(&format!(" AND r.name = ?{}", param_values.len() + 1));
        param_values.push(r.clone());
    }
    sql.push_str(" ORDER BY a.last_modified DESC");

    let params_refs: Vec<&dyn rusqlite::types::ToSql> =
        param_values.iter().map(|s| s as &dyn rusqlite::types::ToSql).collect();
    query_to_json(&conn, &sql, &params_refs)
}

#[tauri::command]
pub fn get_session_transcript(
    session_id: String,
    limit: Option<usize>,
) -> Result<serde_json::Value, String> {
    if !session_id
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err("Invalid session id".to_string());
    }

    let path = dirs::home_dir()
        .ok_or_else(|| "Could not resolve home directory".to_string())?
        .join(".copilot")
        .join("session-state")
        .join(&session_id)
        .join("events.jsonl");
    if !path.exists() {
        return Err("Session transcript not found".to_string());
    }

    let message_limit = limit.unwrap_or(120).clamp(1, 400);
    let file = File::open(&path).map_err(|e| format!("Failed to open transcript: {e}"))?;
    let reader = BufReader::new(file);
    let mut messages: VecDeque<serde_json::Value> = VecDeque::with_capacity(message_limit);
    let mut message_count = 0usize;
    let mut skipped_lines = 0usize;

    for line in reader.lines() {
        let line = line.map_err(|e| format!("Failed to read transcript: {e}"))?;
        let event: serde_json::Value = match serde_json::from_str(&line) {
            Ok(event) => event,
            Err(_) => {
                skipped_lines += 1;
                continue;
            }
        };

        let role = match event["type"].as_str() {
            Some("user.message") => "user",
            Some("assistant.message") => "assistant",
            _ => continue,
        };
        let data = &event["data"];
        let content = data["content"]
            .as_str()
            .or_else(|| data["transformedContent"].as_str())
            .unwrap_or("")
            .trim();
        if content.is_empty() {
            continue;
        }

        message_count += 1;
        if messages.len() == message_limit {
            messages.pop_front();
        }
        messages.push_back(serde_json::json!({
            "role": role,
            "timestamp": event["timestamp"].as_str(),
            "content": content,
            "model": data["model"].as_str(),
        }));
    }

    let metadata = std::fs::metadata(&path).map_err(|e| format!("Failed to stat transcript: {e}"))?;
    let last_modified = metadata
        .modified()
        .ok()
        .map(|t| chrono::DateTime::<chrono::Utc>::from(t).to_rfc3339());

    Ok(serde_json::json!({
        "session_id": session_id,
        "source_path": path.display().to_string(),
        "last_modified": last_modified,
        "messages": messages.into_iter().collect::<Vec<_>>(),
        "message_count": message_count,
        "returned_count": message_count.min(message_limit),
        "truncated": message_count > message_limit,
        "skipped_lines": skipped_lines,
    }))
}

#[tauri::command]
pub fn get_repos(demo: Option<bool>) -> Result<Vec<serde_json::Value>, String> {
    let demo = demo.unwrap_or(false);
    let conn = open_conn(demo)?;
    query_to_json(&conn, "SELECT * FROM repos ORDER BY name", &[])
}

/// v2: Get commit history for a branch
#[tauri::command]
pub fn get_branch_commits(
    branch_id: i64,
    demo: Option<bool>,
) -> Result<Vec<serde_json::Value>, String> {
    let demo = demo.unwrap_or(false);
    let conn = open_conn(demo)?;
    query_to_json(
        &conn,
        "SELECT * FROM branch_commits WHERE branch_id = ?1 ORDER BY commit_date DESC",
        &[&branch_id as &dyn rusqlite::types::ToSql],
    )
}

/// v2: Get thread content for a PR
#[tauri::command]
pub fn get_pr_threads(
    repo_id: i64,
    pr_id: i64,
    demo: Option<bool>,
) -> Result<Vec<serde_json::Value>, String> {
    let demo = demo.unwrap_or(false);
    let conn = open_conn(demo)?;
    query_to_json(
        &conn,
        "SELECT * FROM pr_threads WHERE repo_id = ?1 AND pr_id = ?2 ORDER BY created_date DESC",
        &[
            &repo_id as &dyn rusqlite::types::ToSql,
            &pr_id as &dyn rusqlite::types::ToSql,
        ],
    )
}

/// v2: Get latest build for a specific branch
#[tauri::command]
pub fn get_build_for_branch(
    source_branch: String,
    demo: Option<bool>,
) -> Result<Option<serde_json::Value>, String> {
    let demo = demo.unwrap_or(false);
    let conn = open_conn(demo)?;
    let results = query_to_json(
        &conn,
        "SELECT b.*, r.name as repo_name FROM builds b JOIN repos r ON r.id = b.repo_id WHERE b.source_branch = ?1 ORDER BY b.start_time DESC LIMIT 1",
        &[&source_branch as &dyn rusqlite::types::ToSql],
    )?;
    Ok(results.into_iter().next())
}

/// v2: Approve a PR (vote = 10) via ADO REST API
#[tauri::command]
pub async fn approve_pr(
    repo_name: String,
    pr_id: i64,
) -> Result<serde_json::Value, String> {
    let cfg_path = config::config_path();
    let cfg = Config::load(&cfg_path)?;
    let token = crate::ado::get_ado_token()?;

    let repo_guid = cfg.repos.get(&repo_name)
        .map(|r| r.guid.clone())
        .ok_or_else(|| format!("Repo {} not found in config", repo_name))?;

    let url = format!(
        "{}/_apis/git/repositories/{}/pullRequests/{}/reviewers/{}?api-version={}",
        cfg.ado.base_url, repo_guid, pr_id, cfg.user.id, cfg.ado.api_version
    );

    let client = reqwest::Client::new();
    let headers = crate::ado::ado_headers(&token)?;

    let resp = client
        .put(&url)
        .headers(headers)
        .json(&serde_json::json!({"vote": 10}))
        .send()
        .await
        .map_err(|e| format!("Approve request failed: {e}"))?;

    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(format!("Approve failed {status}: {body}"));
    }

    Ok(serde_json::json!({"ok": true}))
}

/// v2: Resolve a PR thread via ADO REST API
#[tauri::command]
pub async fn resolve_thread(
    repo_name: String,
    pr_id: i64,
    thread_id: i64,
) -> Result<serde_json::Value, String> {
    let cfg_path = config::config_path();
    let cfg = Config::load(&cfg_path)?;
    let token = crate::ado::get_ado_token()?;

    let repo_guid = cfg.repos.get(&repo_name)
        .map(|r| r.guid.clone())
        .ok_or_else(|| format!("Repo {} not found in config", repo_name))?;

    let url = format!(
        "{}/_apis/git/repositories/{}/pullRequests/{}/threads/{}?api-version={}",
        cfg.ado.base_url, repo_guid, pr_id, thread_id, cfg.ado.api_version
    );

    let client = reqwest::Client::new();
    let headers = crate::ado::ado_headers(&token)?;

    let resp = client
        .patch(&url)
        .headers(headers)
        .json(&serde_json::json!({"status": "fixed"}))
        .send()
        .await
        .map_err(|e| format!("Resolve thread failed: {e}"))?;

    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(format!("Resolve failed {status}: {body}"));
    }

    Ok(serde_json::json!({"ok": true}))
}

/// v2: Fetch build timeline (failed steps) on demand
#[tauri::command]
pub async fn get_build_timeline(
    build_id: i64,
    _repo_name: String,
) -> Result<Vec<serde_json::Value>, String> {
    let cfg_path = config::config_path();
    let cfg = Config::load(&cfg_path)?;
    let token = crate::ado::get_ado_token()?;

    let path = format!("/_apis/build/builds/{}/timeline?", build_id);
    let resp = crate::ado::ado_get(&cfg, &token, &path).await?;

    let mut steps = Vec::new();
    if let Some(records) = resp["records"].as_array() {
        for r in records {
            let record_type = r["type"].as_str().unwrap_or("");
            if record_type != "Task" {
                continue;
            }
            let result = r["result"].as_str().unwrap_or("");
            let name = r["name"].as_str().unwrap_or("").to_string();
            let state = r["state"].as_str().unwrap_or("").to_string();
            let start = r["startTime"].as_str().unwrap_or("").to_string();
            let finish = r["finishTime"].as_str().unwrap_or("").to_string();

            // Get error message from issues
            let error_msg = r["issues"].as_array().and_then(|issues| {
                issues.iter().find_map(|issue| {
                    if issue["type"].as_str() == Some("error") {
                        issue["message"].as_str().map(|s| s.to_string())
                    } else {
                        None
                    }
                })
            });

            steps.push(serde_json::json!({
                "name": name,
                "state": state,
                "result": result,
                "startTime": start,
                "finishTime": finish,
                "errorMessage": error_msg,
            }));
        }
    }

    Ok(steps)
}
