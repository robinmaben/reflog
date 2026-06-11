use chrono::Utc;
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

fn git_output(repo_path: &Path, args: &[&str]) -> Option<String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(repo_path)
        .args(args)
        .output()
        .ok()?;
    if output.status.success() {
        Some(String::from_utf8_lossy(&output.stdout).trim().to_string())
    } else {
        None
    }
}

fn scan_git_dir(
    conn: &Connection,
    repo_id: i64,
    repo_path: &Path,
    is_worktree: bool,
    worktree_name: &str,
) {
    if !repo_path.join(".git").exists() && !repo_path.join(".git").is_file() {
        // .git can be a file in worktrees
        return;
    }

    let branch = match git_output(repo_path, &["branch", "--show-current"]) {
        Some(b) if !b.is_empty() => b,
        _ => return,
    };

    let commit_hash = git_output(repo_path, &["log", "-1", "--format=%h"]).unwrap_or_default();
    let commit_msg = git_output(repo_path, &["log", "-1", "--format=%s"]).unwrap_or_default();
    let commit_date = git_output(repo_path, &["log", "-1", "--format=%aI"]).unwrap_or_default();

    let wt_name: Option<&str> = if is_worktree && !worktree_name.is_empty() {
        Some(worktree_name)
    } else {
        None
    };

    let _ = conn.execute(
        "INSERT OR REPLACE INTO branches (repo_id, path, branch_name, is_worktree, worktree_name, last_commit_hash, last_commit_msg, last_commit_date, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![
            repo_id,
            repo_path.to_string_lossy().to_string(),
            branch,
            is_worktree as i64,
            wt_name,
            commit_hash,
            commit_msg,
            commit_date,
            now_ts(),
        ],
    );

    // v2: Collect last 10 commits for this branch
    let branch_id: Option<i64> = conn
        .query_row(
            "SELECT id FROM branches WHERE repo_id = ?1 AND path = ?2 AND branch_name = ?3",
            params![repo_id, repo_path.to_string_lossy().to_string(), branch],
            |r| r.get(0),
        )
        .ok();

    if let Some(bid) = branch_id {
        // Clear old commits
        let _ = conn.execute("DELETE FROM branch_commits WHERE branch_id = ?1", params![bid]);

        // git log -10 with format: hash|short_hash|message|author|date
        if let Some(log_output) = git_output(
            repo_path,
            &["log", "-10", "--format=%H|%h|%s|%an|%aI"],
        ) {
            for line in log_output.lines() {
                let parts: Vec<&str> = line.splitn(5, '|').collect();
                if parts.len() == 5 {
                    let _ = conn.execute(
                        "INSERT OR IGNORE INTO branch_commits (branch_id, hash, short_hash, message, author, commit_date) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                        params![bid, parts[0], parts[1], parts[2], parts[3], parts[4]],
                    );
                }
            }
        }
    }
}

pub fn collect(config: &Config, db_path: &Path) -> Result<(), String> {
    let conn =
        Connection::open(db_path).map_err(|e| format!("Git collector DB open error: {e}"))?;
    let projects_root = PathBuf::from(&config.projects_root);
    let now = now_ts();

    for (repo_name, repo_cfg) in &config.repos {
        let repo_id = match get_repo_id(&conn, repo_name) {
            Some(id) => id,
            None => continue,
        };

        // Clear old branches for this repo
        let _ = conn.execute("DELETE FROM branches WHERE repo_id = ?1", params![repo_id]);

        // Scan main repo paths
        for rel_path in &repo_cfg.paths {
            let full_path = projects_root.join(rel_path);
            if full_path.exists() {
                scan_git_dir(&conn, repo_id, &full_path, false, "");
            }
        }

        // Scan worktrees
        if let Some(ref wt_root_rel) = repo_cfg.worktree_root {
            let wt_root = projects_root.join(wt_root_rel);
            if wt_root.exists() {
                if let Ok(entries) = std::fs::read_dir(&wt_root) {
                    for entry in entries.flatten() {
                        if entry.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                            scan_git_dir(
                                &conn,
                                repo_id,
                                &entry.path(),
                                true,
                                &entry.file_name().to_string_lossy(),
                            );
                        }
                    }
                }
            }
        }

        // Update last_synced
        let _ = conn.execute(
            "UPDATE repos SET last_synced = ?1 WHERE id = ?2",
            params![now, repo_id],
        );
    }

    Ok(())
}
