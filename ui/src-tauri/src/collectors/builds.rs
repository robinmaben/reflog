use chrono::Utc;
use regex::Regex;
use rusqlite::{params, Connection};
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

fn extract_pr_id(branch: &str) -> Option<i64> {
    let re = Regex::new(r"refs/pull/(\d+)/merge").ok()?;
    re.captures(branch)
        .and_then(|c| c.get(1))
        .and_then(|m| m.as_str().parse().ok())
}

pub async fn collect(config: &Config, db_path: &Path) -> Result<(), String> {
    let token = ado::get_ado_token()?;
    let conn =
        Connection::open(db_path).map_err(|e| format!("Build collector DB open error: {e}"))?;
    let now = now_ts();

    for (repo_name, repo_cfg) in &config.repos {
        let repo_id = match get_repo_id(&conn, repo_name) {
            Some(id) => id,
            None => continue,
        };

        for pipeline in &repo_cfg.pipelines {
            // Default-only: skip non-default pipelines
            if !pipeline.default {
                continue;
            }

            let def_id = pipeline.id;
            let path = format!(
                "/_apis/build/builds?definitions={}&$top=5&queryOrder=startTimeDescending&",
                def_id
            );

            let resp = match ado::ado_get(config, &token, &path).await {
                Ok(r) => r,
                Err(e) => {
                    eprintln!("Build fetch error for {}: {e}", pipeline.name);
                    continue;
                }
            };

            if let Some(builds) = resp["value"].as_array() {
                for build in builds {
                    let source_branch = build["sourceBranch"].as_str().unwrap_or("");
                    let clean_branch = source_branch
                        .strip_prefix("refs/heads/")
                        .unwrap_or(source_branch);
                    let pr_id = extract_pr_id(source_branch);
                    let requested_by = build["requestedFor"]["displayName"]
                        .as_str()
                        .or_else(|| build["requestedBy"]["displayName"].as_str());

                    let _ = conn.execute(
                        "INSERT INTO builds (repo_id, pr_id, pipeline_id, pipeline_name, build_number, status, result, source_branch, start_time, finish_time, requested_by, url, updated_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13) ON CONFLICT(repo_id, pipeline_id, build_number) DO UPDATE SET status=excluded.status, result=excluded.result, finish_time=excluded.finish_time, requested_by=excluded.requested_by, updated_at=excluded.updated_at",
                        params![
                            repo_id,
                            pr_id,
                            def_id,
                            pipeline.name,
                            build["buildNumber"].as_str().unwrap_or(""),
                            build["status"].as_str().unwrap_or(""),
                            build["result"].as_str(),
                            clean_branch,
                            build["startTime"].as_str(),
                            build["finishTime"].as_str(),
                            requested_by,
                            build["_links"]["web"]["href"].as_str(),
                            now,
                        ],
                    );
                }
            }
        }
    }

    Ok(())
}
