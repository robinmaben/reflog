use chrono::Utc;
use regex::Regex;
use rusqlite::params;
use std::path::PathBuf;
use std::process::Command;

use crate::config::{self, Config};
use crate::models::OkResponse;

#[tauri::command]
pub fn create_worktree(
    repo_name: String,
    branch_name: String,
    item_id: Option<i64>,
    demo: Option<bool>,
) -> Result<OkResponse, String> {
    let demo = demo.unwrap_or(false);
    if demo {
        return Ok(OkResponse::err("Worktree creation disabled in demo mode"));
    }

    let cfg_path = config::config_path();
    let cfg = Config::load(&cfg_path)?;

    let repo_cfg = cfg
        .repos
        .get(&repo_name)
        .ok_or_else(|| format!("Unknown repo: {repo_name}"))?;

    let projects_root = PathBuf::from(&cfg.projects_root);

    // Find primary repo path
    let repo_path = repo_cfg
        .paths
        .iter()
        .map(|p| projects_root.join(p))
        .find(|p| p.join(".git").exists())
        .ok_or_else(|| format!("No local checkout found for {repo_name}"))?;

    // Determine worktree root
    let wt_root_rel = repo_cfg
        .worktree_root
        .as_ref()
        .ok_or_else(|| format!("No worktree_root configured for {repo_name}"))?;
    let wt_root = projects_root.join(wt_root_rel);

    // Sanitize branch name
    let re = Regex::new(r"[^a-zA-Z0-9/_.\-]").unwrap();
    let safe_branch = re.replace_all(&branch_name, "-").to_string();
    let wt_dir_name = safe_branch.replace('/', "-");
    let wt_path = wt_root.join(&wt_dir_name);

    if wt_path.exists() {
        return Ok(OkResponse::err(format!(
            "Worktree already exists: {}",
            wt_path.display()
        )));
    }

    // Fetch latest
    let _ = Command::new("git")
        .args(["-C", &repo_path.to_string_lossy(), "fetch", "origin"])
        .output();

    // Create worktree
    let default_branch = &repo_cfg.default_branch;
    let result = Command::new("git")
        .args([
            "-C",
            &repo_path.to_string_lossy(),
            "worktree",
            "add",
            "-b",
            &safe_branch,
            &wt_path.to_string_lossy(),
            &format!("origin/{default_branch}"),
        ])
        .output()
        .map_err(|e| format!("git worktree failed: {e}"))?;

    if !result.status.success() {
        let stderr = String::from_utf8_lossy(&result.stderr);
        let tail: String = stderr.chars().rev().take(300).collect::<String>().chars().rev().collect();
        return Ok(OkResponse::err(tail));
    }

    // Update board item if linked
    if let Some(id) = item_id {
        let conn = rusqlite::Connection::open(config::db_path())
            .map_err(|e| format!("DB error: {e}"))?;
        let now = Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string();
        let _ = conn.execute(
            "UPDATE board_items SET branch = ?1, board_column = 'in_progress', updated_at = ?2 WHERE id = ?3",
            params![safe_branch, now, id],
        );
    }

    // Open in VS Code
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        let _ = Command::new("code-insiders")
            .arg(&wt_path)
            .creation_flags(CREATE_NO_WINDOW)
            .spawn();
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = Command::new("code-insiders").arg(&wt_path).spawn();
    }

    Ok(OkResponse {
        ok: true,
        error: None,
        path: Some(wt_path.to_string_lossy().to_string()),
        branch: Some(safe_branch),
        stderr: None,
    })
}
