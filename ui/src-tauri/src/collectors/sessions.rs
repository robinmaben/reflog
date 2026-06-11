use chrono::{Duration, Utc};
use rusqlite::{params, Connection};
use std::path::{Path, PathBuf};
use std::process::Command;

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

fn classify_session(last_modified: Option<&str>) -> &'static str {
    let Some(lm) = last_modified else {
        return "completed";
    };
    let parsed = if lm.ends_with('Z') {
        chrono::DateTime::parse_from_rfc3339(&lm.replace('Z', "+00:00")).ok()
    } else {
        chrono::DateTime::parse_from_rfc3339(lm).ok()
    };
    match parsed {
        Some(dt) => {
            let age = Utc::now().signed_duration_since(dt.with_timezone(&Utc));
            if age < Duration::hours(1) {
                "active"
            } else if age < Duration::hours(24) {
                "stale"
            } else {
                "completed"
            }
        }
        None => "completed",
    }
}

fn upsert_session(conn: &Connection, data: &SessionData) {
    let metadata_json = data
        .metadata
        .as_ref()
        .map(|m| serde_json::to_string(m).unwrap_or_else(|_| "{}".to_string()));

    let _ = conn.execute(
        "INSERT INTO agent_sessions (repo_id, path, agent_type, session_id, worktree_name, branch, summary, created_date, last_modified, status, metadata, updated_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12) ON CONFLICT(agent_type, session_id) DO UPDATE SET last_modified=excluded.last_modified, status=excluded.status, summary=excluded.summary, metadata=excluded.metadata, updated_at=excluded.updated_at",
        params![
            data.repo_id,
            data.path,
            data.agent_type,
            data.session_id,
            data.worktree_name,
            data.branch,
            data.summary,
            data.created_date,
            data.last_modified,
            data.status,
            metadata_json,
            now_ts(),
        ],
    );
}

struct SessionData {
    repo_id: Option<i64>,
    path: String,
    agent_type: String,
    session_id: String,
    worktree_name: Option<String>,
    branch: Option<String>,
    summary: Option<String>,
    created_date: Option<String>,
    last_modified: Option<String>,
    status: String,
    metadata: Option<serde_json::Value>,
}

fn get_dir_mtime(dir: &Path) -> Option<String> {
    let mut max_mtime: Option<std::time::SystemTime> = None;
    if let Ok(entries) = walkdir(dir) {
        for mtime in entries {
            match max_mtime {
                None => max_mtime = Some(mtime),
                Some(current) if mtime > current => max_mtime = Some(mtime),
                _ => {}
            }
        }
    }
    max_mtime.map(|mt| {
        let dt: chrono::DateTime<Utc> = mt.into();
        dt.to_rfc3339()
    })
}

fn walkdir(dir: &Path) -> Result<Vec<std::time::SystemTime>, std::io::Error> {
    let mut mtimes = Vec::new();
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        // Skip .git directories
        if path
            .components()
            .any(|c| c.as_os_str() == ".git")
        {
            continue;
        }
        if path.is_file() {
            if let Ok(meta) = path.metadata() {
                if let Ok(mt) = meta.modified() {
                    mtimes.push(mt);
                }
            }
        } else if path.is_dir() {
            if let Ok(sub) = walkdir(&path) {
                mtimes.extend(sub);
            }
        }
    }
    Ok(mtimes)
}

fn git_branch(dir: &Path) -> Option<String> {
    let output = Command::new("git")
        .args(["-C", &dir.to_string_lossy(), "branch", "--show-current"])
        .output()
        .ok()?;
    if output.status.success() {
        let branch = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if branch.is_empty() {
            None
        } else {
            Some(branch)
        }
    } else {
        None
    }
}

pub fn collect(config: &Config, db_path: &Path) -> Result<(), String> {
    let conn =
        Connection::open(db_path).map_err(|e| format!("Session collector DB open error: {e}"))?;
    let projects_root = PathBuf::from(&config.projects_root);

    // Clear old sessions
    conn.execute("DELETE FROM agent_sessions", [])
        .map_err(|e| format!("clear sessions: {e}"))?;

    // Scan copilot worktrees
    for (repo_name, repo_cfg) in &config.repos {
        let repo_id = get_repo_id(&conn, repo_name);

        if let Some(ref wt_root_rel) = repo_cfg.worktree_root {
            let wt_root = projects_root.join(wt_root_rel);
            if wt_root.exists() {
                if let Ok(entries) = std::fs::read_dir(&wt_root) {
                    for entry in entries.flatten() {
                        if !entry.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                            continue;
                        }
                        let name = entry.file_name().to_string_lossy().to_string();
                        if !name.starts_with("copilot-worktree") {
                            continue;
                        }

                        let branch = git_branch(&entry.path());
                        let last_mod = get_dir_mtime(&entry.path());
                        let status = classify_session(last_mod.as_deref());

                        upsert_session(
                            &conn,
                            &SessionData {
                                repo_id,
                                path: entry.path().to_string_lossy().to_string(),
                                agent_type: "copilot".to_string(),
                                session_id: format!("wt-{name}"),
                                worktree_name: Some(name),
                                branch,
                                summary: None,
                                created_date: None,
                                last_modified: last_mod,
                                status: status.to_string(),
                                metadata: Some(serde_json::json!({"source": "filesystem", "type": "worktree"})),
                            },
                        );
                    }
                }
            }
        }

        // Scan Claude sessions
        for rel_path in &repo_cfg.paths {
            let repo_path = projects_root.join(rel_path);
            let claude_wt_dir = repo_path.join(".claude").join("worktrees");
            if !claude_wt_dir.exists() {
                continue;
            }
            if let Ok(entries) = std::fs::read_dir(&claude_wt_dir) {
                for entry in entries.flatten() {
                    if !entry.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                        continue;
                    }
                    let session_name = entry.file_name().to_string_lossy().to_string();
                    let last_mod = get_dir_mtime(&entry.path());
                    let status = classify_session(last_mod.as_deref());

                    upsert_session(
                        &conn,
                        &SessionData {
                            repo_id,
                            path: entry.path().to_string_lossy().to_string(),
                            agent_type: "claude".to_string(),
                            session_id: format!("claude-{repo_name}-{session_name}"),
                            worktree_name: Some(session_name),
                            branch: None,
                            summary: None,
                            created_date: None,
                            last_modified: last_mod,
                            status: status.to_string(),
                            metadata: Some(serde_json::json!({"source": "filesystem", "repo": repo_name})),
                        },
                    );
                }
            }
        }
    }

    Ok(())
}
