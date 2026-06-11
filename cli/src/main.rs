mod tui;

use clap::{Parser, Subcommand};
use reflog_core::config::{self, Config};
use reflog_core::db::query_to_json;
use rusqlite::Connection;
use tabled::{Table, Tabled};

#[derive(Parser)]
#[command(name = "reflog", about = "Local engineering dashboard", version)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Show active pull requests
    Prs {
        /// Filter by repo name
        #[arg(short, long)]
        repo: Option<String>,
        /// Show all (including completed)
        #[arg(long)]
        all: bool,
        /// Interactive mode — select a PR to view details
        #[arg(short, long)]
        interactive: bool,
        /// Output as JSON
        #[arg(long)]
        json: bool,
    },
    /// Show local branches
    Branches {
        /// Filter by repo name
        #[arg(short, long)]
        repo: Option<String>,
        /// Interactive mode
        #[arg(short, long)]
        interactive: bool,
        /// Output as JSON
        #[arg(long)]
        json: bool,
    },
    /// Show recent builds
    Builds {
        /// Show only failed builds
        #[arg(long)]
        failed: bool,
        /// Interactive mode
        #[arg(short, long)]
        interactive: bool,
        /// Filter by repo name
        #[arg(short, long)]
        repo: Option<String>,
        /// Output as JSON
        #[arg(long)]
        json: bool,
    },
    /// Show supervised process status
    Ps {
        /// Output as JSON
        #[arg(long)]
        json: bool,
    },
    /// Tail logs for a supervised process
    Logs {
        /// Process name
        name: String,
        /// Number of lines to show (default: 50)
        #[arg(long, default_value = "50")]
        tail: usize,
    },
    /// Diagnose common configuration problems
    Doctor,
    /// Show kanban board summary
    Board,
    /// Live dashboard — auto-refreshing table with keyboard controls
    Watch {
        /// Refresh interval in seconds (default: 300)
        #[arg(long, default_value = "300")]
        interval: u64,
    },
    /// Full TUI dashboard with split panes (ratatui)
    Tui,
    /// Refresh all data (run collectors)
    Refresh,
    /// Show dashboard status
    Status,
}

#[derive(Tabled)]
struct PrRow {
    #[tabled(rename = "Repo")]
    repo: String,
    #[tabled(rename = "PR")]
    pr: String,
    #[tabled(rename = "Threads")]
    threads: String,
    #[tabled(rename = "Reviewers")]
    reviewers: String,
    #[tabled(rename = "Status")]
    status: String,
}

#[derive(Tabled)]
struct BranchRow {
    #[tabled(rename = "Repo")]
    repo: String,
    #[tabled(rename = "Branch")]
    branch: String,
    #[tabled(rename = "Last Commit")]
    last_commit: String,
    #[tabled(rename = "Age")]
    age: String,
}

#[derive(Tabled)]
struct BuildRow {
    #[tabled(rename = "Repo")]
    repo: String,
    #[tabled(rename = "Pipeline")]
    pipeline: String,
    #[tabled(rename = "Build #")]
    build_number: String,
    #[tabled(rename = "Result")]
    result: String,
    #[tabled(rename = "Branch")]
    branch: String,
    #[tabled(rename = "Duration")]
    duration: String,
}

#[derive(Tabled)]
struct BoardRow {
    #[tabled(rename = "Column")]
    column: String,
    #[tabled(rename = "Count")]
    count: String,
    #[tabled(rename = "Items")]
    items: String,
}

fn open_db() -> Result<Connection, String> {
    let db_path = config::db_path();
    Connection::open(&db_path).map_err(|e| format!("Failed to open DB: {e}"))
}

fn time_ago(ts: &str) -> String {
    if ts.is_empty() {
        return String::new();
    }
    let now = chrono::Utc::now();
    let parsed = chrono::DateTime::parse_from_rfc3339(ts)
        .or_else(|_| chrono::DateTime::parse_from_str(ts, "%Y-%m-%dT%H:%M:%S%.fZ"))
        .or_else(|_| chrono::DateTime::parse_from_str(ts, "%Y-%m-%dT%H:%M:%SZ"));
    match parsed {
        Ok(dt) => {
            let diff = now.signed_duration_since(dt.with_timezone(&chrono::Utc));
            let mins = diff.num_minutes();
            if mins < 60 {
                format!("{}m", mins)
            } else if mins < 1440 {
                format!("{}h", mins / 60)
            } else {
                format!("{}d", mins / 1440)
            }
        }
        Err(_) => ts.to_string(),
    }
}

fn duration_str(start: &str, end: &str) -> String {
    if start.is_empty() || end.is_empty() {
        return String::new();
    }
    let s = chrono::DateTime::parse_from_rfc3339(start)
        .or_else(|_| chrono::DateTime::parse_from_str(start, "%Y-%m-%dT%H:%M:%S%.fZ"));
    let e = chrono::DateTime::parse_from_rfc3339(end)
        .or_else(|_| chrono::DateTime::parse_from_str(end, "%Y-%m-%dT%H:%M:%S%.fZ"));
    match (s, e) {
        (Ok(s), Ok(e)) => {
            let secs = (e - s).num_seconds();
            if secs < 60 {
                format!("{}s", secs)
            } else {
                format!("{}m {}s", secs / 60, secs % 60)
            }
        }
        _ => String::new(),
    }
}

fn parse_reviewers(json: &str) -> String {
    let parsed: Vec<serde_json::Value> = serde_json::from_str(json).unwrap_or_default();
    parsed
        .iter()
        .filter(|r| !r["name"].as_str().unwrap_or("").starts_with("[TEAM"))
        .map(|r| {
            let name = r["name"].as_str().unwrap_or("").split(' ').next().unwrap_or("");
            let vote = r["vote"].as_i64().unwrap_or(0);
            let icon = match vote {
                10 => "✓",
                5 => "~",
                -5 => "⏳",
                -10 => "✗",
                _ => "·",
            };
            format!("{}{}", name, icon)
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn cmd_prs(repo: Option<String>, all: bool, json: bool) -> Result<(), String> {
    let conn = open_db()?;
    let mut sql = String::from(
        "SELECT p.*, r.name as repo_name FROM pull_requests p JOIN repos r ON r.id = p.repo_id WHERE 1=1",
    );
    if !all {
        sql.push_str(" AND p.status = 'active'");
    }
    if let Some(ref r) = repo {
        sql.push_str(&format!(" AND r.name LIKE '%{}%'", r));
    }
    sql.push_str(" ORDER BY p.created_date DESC");

    let rows = query_to_json(&conn, &sql, &[])?;

    if rows.is_empty() {
        println!("No PRs found.");
        return Ok(());
    }

    let table_rows: Vec<PrRow> = rows
        .iter()
        .map(|r| {
            let threads_active = r["thread_count_active"].as_i64().unwrap_or(0);
            PrRow {
                repo: r["repo_name"].as_str().unwrap_or("").to_string(),
                pr: format!(
                    "#{}: {}",
                    r["pr_id"].as_i64().unwrap_or(0),
                    r["title"].as_str().unwrap_or("")
                ),
                threads: if threads_active > 0 {
                    format!("💬 {}", threads_active)
                } else {
                    String::new()
                },
                reviewers: r["reviewers"]
                    .as_str()
                    .map(|s| parse_reviewers(s))
                    .unwrap_or_default(),
                status: if r["is_draft"].as_i64() == Some(1) {
                    "draft".into()
                } else {
                    r["status"].as_str().unwrap_or("").to_string()
                },
            }
        })
        .collect();

    if json {
        println!("{}", serde_json::to_string_pretty(&rows).unwrap_or_default());
    } else {
        println!("{}", Table::new(table_rows));
    }
    Ok(())
}

fn cmd_branches(repo: Option<String>, json: bool) -> Result<(), String> {
    let conn = open_db()?;
    let mut sql = String::from(
        "SELECT b.*, r.name as repo_name FROM branches b JOIN repos r ON r.id = b.repo_id WHERE 1=1",
    );
    if let Some(ref r) = repo {
        sql.push_str(&format!(" AND r.name LIKE '%{}%'", r));
    }
    sql.push_str(" ORDER BY b.last_commit_date DESC");

    let rows = query_to_json(&conn, &sql, &[])?;
    if rows.is_empty() {
        println!("No branches found.");
        return Ok(());
    }

    let table_rows: Vec<BranchRow> = rows
        .iter()
        .map(|r| BranchRow {
            repo: r["repo_name"].as_str().unwrap_or("").to_string(),
            branch: r["branch_name"].as_str().unwrap_or("").to_string(),
            last_commit: r["last_commit_msg"]
                .as_str()
                .unwrap_or("")
                .chars()
                .take(50)
                .collect(),
            age: time_ago(r["last_commit_date"].as_str().unwrap_or("")),
        })
        .collect();

    if json {
        println!("{}", serde_json::to_string_pretty(&rows).unwrap_or_default());
    } else {
        println!("{}", Table::new(table_rows));
    }
    Ok(())
}

fn cmd_builds(repo: Option<String>, failed: bool, json: bool) -> Result<(), String> {
    let conn = open_db()?;
    let mut sql = String::from(
        "SELECT b.*, r.name as repo_name FROM builds b JOIN repos r ON r.id = b.repo_id WHERE 1=1",
    );
    if failed {
        sql.push_str(" AND b.result = 'failed'");
    }
    if let Some(ref r) = repo {
        sql.push_str(&format!(" AND r.name LIKE '%{}%'", r));
    }
    sql.push_str(" ORDER BY b.start_time DESC LIMIT 20");

    let rows = query_to_json(&conn, &sql, &[])?;
    if rows.is_empty() {
        println!("No builds found.");
        return Ok(());
    }

    let table_rows: Vec<BuildRow> = rows
        .iter()
        .map(|r| {
            let start = r["start_time"].as_str().unwrap_or("");
            let finish = r["finish_time"].as_str().unwrap_or("");
            BuildRow {
                repo: r["repo_name"].as_str().unwrap_or("").to_string(),
                pipeline: r["pipeline_name"].as_str().unwrap_or("").to_string(),
                build_number: r["build_number"].as_str().unwrap_or("").to_string(),
                result: r["result"]
                    .as_str()
                    .unwrap_or(r["status"].as_str().unwrap_or(""))
                    .to_string(),
                branch: r["source_branch"].as_str().unwrap_or("").to_string(),
                duration: duration_str(start, finish),
            }
        })
        .collect();

    if json {
        println!("{}", serde_json::to_string_pretty(&rows).unwrap_or_default());
    } else {
        println!("{}", Table::new(table_rows));
    }
    Ok(())
}

fn cmd_ps(json: bool) -> Result<(), String> {
    let path = config::app_root().join("supervisor-status.json");
    if !path.exists() {
        if json {
            println!("[]");
        } else {
            println!("No supervisor-status.json found.\nStart the reflog app and load a reflog.yaml to populate.");
        }
        return Ok(());
    }
    let content = std::fs::read_to_string(&path)
        .map_err(|e| format!("Failed to read supervisor-status.json: {e}"))?;
    if json {
        println!("{}", content);
        return Ok(());
    }
    let entries: Vec<serde_json::Value> = serde_json::from_str(&content).unwrap_or_default();
    if entries.is_empty() {
        println!("No processes defined.");
        return Ok(());
    }
    use tabled::{Table, Tabled};
    #[derive(Tabled)]
    struct PsRow {
        #[tabled(rename = "Name")]
        name: String,
        #[tabled(rename = "Command")]
        command: String,
        #[tabled(rename = "Status")]
        status: String,
        #[tabled(rename = "Restarts")]
        restarts: String,
    }
    let rows: Vec<PsRow> = entries.iter().map(|e| {
        let state = e["status"]["state"].as_str().unwrap_or("unknown");
        let status = match state {
            "running" => format!("running (pid {})", e["status"]["pid"].as_u64().unwrap_or(0)),
            "crashed" => format!("crashed ({})", e["status"]["exit_code"].as_i64().unwrap_or(-1)),
            _ => state.to_string(),
        };
        PsRow {
            name: e["name"].as_str().unwrap_or("").to_string(),
            command: e["command"].as_str().unwrap_or("").to_string(),
            status,
            restarts: e["restartCount"].as_u64().map(|n| n.to_string()).unwrap_or_else(|| "0".into()),
        }
    }).collect();
    println!("{}", Table::new(rows));
    Ok(())
}

fn cmd_logs(name: &str, tail: usize) -> Result<(), String> {
    let path = config::app_root().join(format!("supervisor-{}.log", name));
    if !path.exists() {
        println!("No log file found for process '{}'. Is it running?", name);
        return Ok(());
    }
    let content = std::fs::read_to_string(&path)
        .map_err(|e| format!("Failed to read log file: {e}"))?;
    let lines: Vec<&str> = content.lines().collect();
    let start = if lines.len() > tail { lines.len() - tail } else { 0 };
    for line in &lines[start..] {
        println!("{}", line);
    }
    Ok(())
}

fn cmd_doctor() -> Result<(), String> {
    use std::process::Command;
    let mut ok = true;

    // 1. config.yaml
    let cfg_path = config::config_path();
    if cfg_path.exists() {
        println!("[✓] config.yaml: {}", cfg_path.display());
    } else {
        println!("[✗] config.yaml not found at {}", cfg_path.display());
        ok = false;
    }

    // 2. reflog.yaml
    let ws_path = config::app_root().join("reflog.yaml");
    if ws_path.exists() {
        println!("[✓] reflog.yaml: {}", ws_path.display());
    } else {
        println!("[·] reflog.yaml not found (optional — needed for process supervisor)");
    }

    // 3. Database
    let db_path = config::db_path();
    if db_path.exists() {
        match Connection::open(&db_path) {
            Ok(conn) => {
                let count: i64 = conn.query_row("SELECT COUNT(*) FROM repos", [], |r| r.get(0)).unwrap_or(-1);
                println!("[✓] DB: {} repos", count);
            }
            Err(e) => {
                println!("[✗] DB: could not open — {}", e);
                ok = false;
            }
        }
    } else {
        println!("[✗] DB not found at {}", db_path.display());
        ok = false;
    }

    // 4. az CLI
    let az = Command::new("az")
        .args(["account", "show", "--query", "name", "-o", "tsv"])
        .output();
    match az {
        Ok(out) if out.status.success() => {
            let account = String::from_utf8_lossy(&out.stdout).trim().to_string();
            println!("[✓] az CLI: signed in as '{}'", account);
        }
        Ok(_) => {
            println!("[!] az CLI: not signed in (run `az login`)");
        }
        Err(_) => {
            println!("[·] az CLI: not installed or not in PATH");
        }
    }

    // 5. Supervisor status
    let sup_path = config::app_root().join("supervisor-status.json");
    if sup_path.exists() {
        println!("[✓] supervisor-status.json present (reflog app is/was running)");
    } else {
        println!("[·] supervisor-status.json not found (app not started yet)");
    }

    if ok {
        println!("\nAll checks passed.");
    } else {
        println!("\nSome checks failed — see above.");
    }
    Ok(())
}

fn cmd_board() -> Result<(), String> {
    let conn = open_db()?;
    let columns = ["inbox", "today", "in_progress", "to_be_released", "done"];
    let mut board_rows = Vec::new();

    for col in &columns {
        let sql = format!(
            "SELECT title FROM board_items WHERE board_column = '{}' ORDER BY position",
            col
        );
        let rows = query_to_json(&conn, &sql, &[])?;
        let titles: Vec<String> = rows
            .iter()
            .map(|r| r["title"].as_str().unwrap_or("").to_string())
            .collect();
        let display_col = col.replace('_', " ");
        board_rows.push(BoardRow {
            column: display_col,
            count: titles.len().to_string(),
            items: if titles.is_empty() {
                "—".into()
            } else {
                titles.join(", ")
            },
        });
    }

    println!("{}", Table::new(board_rows));
    Ok(())
}

fn cmd_status() -> Result<(), String> {
    let cfg_path = config::config_path();
    if !cfg_path.exists() {
        println!("Not configured. Run the Tauri app or create config.yaml.");
        return Ok(());
    }
    let cfg = Config::load(&cfg_path)?;
    let db_path = config::db_path();

    println!("reflog status");
    println!("─────────────");
    println!("Config:  {}", cfg_path.display());
    println!("DB:      {}", db_path.display());
    println!("DB size: {}", if db_path.exists() {
        let size = std::fs::metadata(&db_path).map(|m| m.len()).unwrap_or(0);
        format!("{:.1} MB", size as f64 / 1_048_576.0)
    } else {
        "not found".into()
    });
    println!("Org:     {}", cfg.ado.org);
    println!("Project: {}", cfg.ado.project);
    println!("Repos:   {}", cfg.repos.keys().cloned().collect::<Vec<_>>().join(", "));

    if db_path.exists() {
        let conn = open_db()?;
        let pr_count: i64 = conn.query_row("SELECT COUNT(*) FROM pull_requests WHERE status = 'active'", [], |r| r.get(0)).unwrap_or(0);
        let branch_count: i64 = conn.query_row("SELECT COUNT(*) FROM branches", [], |r| r.get(0)).unwrap_or(0);
        let build_count: i64 = conn.query_row("SELECT COUNT(*) FROM builds", [], |r| r.get(0)).unwrap_or(0);
        let board_count: i64 = conn.query_row("SELECT COUNT(*) FROM board_items", [], |r| r.get(0)).unwrap_or(0);
        println!("\nData:    {} active PRs, {} branches, {} builds, {} board items", pr_count, branch_count, build_count, board_count);

        let last_sync: String = conn.query_row("SELECT COALESCE(MAX(last_synced), 'never') FROM repos", [], |r| r.get(0)).unwrap_or("unknown".into());
        println!("Synced:  {}", time_ago(&last_sync));
    }

    Ok(())
}

// ─── Interactive Mode ───

fn interactive_prs(repo: Option<String>, all: bool) -> Result<(), String> {
    use colored::Colorize;
    use inquire::Select;

    let conn = open_db()?;
    let mut sql = String::from(
        "SELECT p.*, r.name as repo_name FROM pull_requests p JOIN repos r ON r.id = p.repo_id WHERE 1=1",
    );
    if !all { sql.push_str(" AND p.status = 'active'"); }
    if let Some(ref r) = repo {
        sql.push_str(&format!(" AND r.name LIKE '%{}%'", r));
    }
    sql.push_str(" ORDER BY p.created_date DESC");
    let rows = query_to_json(&conn, &sql, &[])?;
    if rows.is_empty() {
        println!("No PRs found.");
        return Ok(());
    }

    let options: Vec<String> = rows.iter().map(|r| {
        let icon = if r["is_draft"].as_i64() == Some(1) { "○" }
            else if r["status"].as_str() == Some("completed") { "●" }
            else { "●" };
        let threads = r["thread_count_active"].as_i64().unwrap_or(0);
        let thread_str = if threads > 0 { format!(" 💬{}", threads) } else { String::new() };
        format!("{} #{}: {}  [{}]{}",
            icon,
            r["pr_id"].as_i64().unwrap_or(0),
            r["title"].as_str().unwrap_or(""),
            r["repo_name"].as_str().unwrap_or(""),
            thread_str
        )
    }).collect();

    loop {
        let selection = Select::new("Select a PR (Esc to quit):", options.clone()).prompt();
        match selection {
            Ok(chosen) => {
                let idx = options.iter().position(|o| o == &chosen).unwrap_or(0);
                let pr = &rows[idx];
                println!();
                println!("  {} #{}: {}", "PR".bold(), pr["pr_id"].as_i64().unwrap_or(0), pr["title"].as_str().unwrap_or("").bold());
                println!("  {}", "─".repeat(60));
                if let Some(desc) = pr["description"].as_str() {
                    if !desc.is_empty() {
                        println!("  {} {}", "Why:".dimmed(), desc);
                    }
                }
                println!("  {} {}", "Branch:".dimmed(),
                    pr["source_branch"].as_str().unwrap_or("").cyan());
                println!("  {} {}", "Repo:".dimmed(), pr["repo_name"].as_str().unwrap_or(""));
                let active = pr["thread_count_active"].as_i64().unwrap_or(0);
                let resolved = pr["thread_count_resolved"].as_i64().unwrap_or(0);
                if active > 0 || resolved > 0 {
                    println!("  {} {} active, {} resolved", "Threads:".dimmed(), active, resolved);
                }
                if let Some(revs) = pr["reviewers"].as_str() {
                    let parsed: Vec<serde_json::Value> = serde_json::from_str(revs).unwrap_or_default();
                    for rv in parsed.iter().filter(|r| !r["name"].as_str().unwrap_or("").starts_with("[TEAM")) {
                        let vote = rv["vote"].as_i64().unwrap_or(0);
                        let badge = match vote {
                            10 => "Approved".green().to_string(),
                            5 => "Approved w/ suggestions".green().to_string(),
                            -5 => "Waiting".yellow().to_string(),
                            -10 => "Rejected".red().to_string(),
                            _ => "No vote".dimmed().to_string(),
                        };
                        println!("  {} {} — {}", "  ".dimmed(), rv["name"].as_str().unwrap_or(""), badge);
                    }
                }
                if let Some(url) = pr["url"].as_str() {
                    println!("  {} {}", "Link:".dimmed(), url.blue().underline());
                }
                println!();
            }
            Err(_) => break,
        }
    }
    Ok(())
}

fn interactive_builds(repo: Option<String>, failed: bool) -> Result<(), String> {
    use colored::Colorize;
    use inquire::Select;

    let conn = open_db()?;
    let mut sql = String::from(
        "SELECT b.*, r.name as repo_name FROM builds b JOIN repos r ON r.id = b.repo_id WHERE 1=1",
    );
    if failed { sql.push_str(" AND b.result = 'failed'"); }
    if let Some(ref r) = repo {
        sql.push_str(&format!(" AND r.name LIKE '%{}%'", r));
    }
    sql.push_str(" ORDER BY b.start_time DESC LIMIT 20");
    let rows = query_to_json(&conn, &sql, &[])?;
    if rows.is_empty() {
        println!("No builds found.");
        return Ok(());
    }

    let options: Vec<String> = rows.iter().map(|r| {
        let result = r["result"].as_str().unwrap_or(r["status"].as_str().unwrap_or(""));
        let icon = match result {
            "succeeded" => "✓",
            "failed" => "✗",
            _ => "·",
        };
        let start = r["start_time"].as_str().unwrap_or("");
        let finish = r["finish_time"].as_str().unwrap_or("");
        format!("{} {} — {} ({}) [{}]",
            icon,
            r["pipeline_name"].as_str().unwrap_or(""),
            r["build_number"].as_str().unwrap_or(""),
            duration_str(start, finish),
            r["repo_name"].as_str().unwrap_or(""),
        )
    }).collect();

    loop {
        let selection = Select::new("Select a build (Esc to quit):", options.clone()).prompt();
        match selection {
            Ok(chosen) => {
                let idx = options.iter().position(|o| o == &chosen).unwrap_or(0);
                let b = &rows[idx];
                let result = b["result"].as_str().unwrap_or("");
                let start = b["start_time"].as_str().unwrap_or("");
                let finish = b["finish_time"].as_str().unwrap_or("");
                println!();
                println!("  {} {}", "Build".bold(), b["build_number"].as_str().unwrap_or(""));
                println!("  {}", "─".repeat(50));
                println!("  {} {}", "Pipeline:".dimmed(), b["pipeline_name"].as_str().unwrap_or(""));
                println!("  {} {}", "Result:".dimmed(), match result {
                    "succeeded" => result.green().to_string(),
                    "failed" => result.red().to_string(),
                    _ => result.to_string(),
                });
                println!("  {} {}", "Branch:".dimmed(), b["source_branch"].as_str().unwrap_or("").cyan());
                if let Some(by) = b["requested_by"].as_str() {
                    println!("  {} {}", "Started by:".dimmed(), by);
                }
                println!("  {} {}", "Duration:".dimmed(), duration_str(start, finish));
                println!("  {} {}", "Started:".dimmed(), start);
                if let Some(url) = b["url"].as_str() {
                    println!("  {} {}", "Link:".dimmed(), url.blue().underline());
                }
                println!();
            }
            Err(_) => break,
        }
    }
    Ok(())
}

#[tokio::main]
async fn main() {
    let cli = Cli::parse();

    let result = match cli.command {
        Commands::Prs { repo, all, interactive, json } => {
            if interactive { interactive_prs(repo, all) } else { cmd_prs(repo, all, json) }
        }
        Commands::Branches { repo, interactive: _, json } => cmd_branches(repo, json),
        Commands::Builds { failed, repo, interactive, json } => {
            if interactive { interactive_builds(repo, failed) } else { cmd_builds(repo, failed, json) }
        }
        Commands::Board => cmd_board(),
        Commands::Status => cmd_status(),
        Commands::Ps { json } => cmd_ps(json),
        Commands::Logs { name, tail } => cmd_logs(&name, tail),
        Commands::Doctor => cmd_doctor(),
        Commands::Refresh => {
            let cfg_path = config::config_path();
            if !cfg_path.exists() {
                println!("No config.yaml found. Create one first.");
                return;
            }
            let cfg = match Config::load(&cfg_path) {
                Ok(c) => c,
                Err(e) => {
                    eprintln!("Config error: {e}");
                    return;
                }
            };
            println!("Refreshing...");
            match reflog_core::collectors::run_all_collectors(&cfg).await {
                Ok(()) => println!("Done."),
                Err(e) => eprintln!("Error: {e}"),
            }
            Ok(())
        }
        Commands::Watch { interval } => {
            cmd_watch(interval).await;
            Ok(())
        }
        Commands::Tui => {
            tui::run_tui().map_err(|e| format!("TUI error: {e}"))
        }
    };

    if let Err(e) = result {
        eprintln!("Error: {e}");
        std::process::exit(1);
    }
}

// ─── Level 2: Live Watch Mode ───

async fn cmd_watch(interval_secs: u64) {
    use crossterm::{
        event::{self, Event, KeyCode, KeyEvent},
        terminal::{self, ClearType},
        execute, cursor,
    };
    use colored::Colorize;
    use std::io::stdout;
    use std::time::{Duration, Instant};

    let _ = terminal::enable_raw_mode();
    let mut stdout = stdout();

    #[derive(Clone, Copy, PartialEq)]
    enum Tab { Prs, Branches, Builds, Board }
    let tabs = [Tab::Prs, Tab::Branches, Tab::Builds, Tab::Board];
    let tab_names = ["PRs", "Branches", "Builds", "Board"];
    let mut current_tab = 0usize;
    let mut last_refresh = Instant::now();
    let interval = Duration::from_secs(interval_secs);

    loop {
        // Clear screen and render
        let _ = execute!(stdout, cursor::MoveTo(0, 0), terminal::Clear(ClearType::All));

        // Header
        let tab_bar: String = tab_names.iter().enumerate().map(|(i, name)| {
            if i == current_tab {
                format!(" [{}] ", name).bold().to_string()
            } else {
                format!("  {}  ", name).dimmed().to_string()
            }
        }).collect::<Vec<_>>().join("│");

        println!("{} {}  {}", "reflog".bold(), "watch".dimmed(), tab_bar);
        let synced = last_refresh.elapsed().as_secs();
        println!("{}", format!("  Synced {}s ago  |  tab: switch  r: refresh  q: quit", synced).dimmed());
        println!();

        // Render current tab
        match tabs[current_tab] {
            Tab::Prs => { let _ = cmd_prs(None, false); }
            Tab::Branches => { let _ = cmd_branches(None); }
            Tab::Builds => { let _ = cmd_builds(None, false); }
            Tab::Board => { let _ = cmd_board(); }
        }

        // Wait for key or timeout (check every 200ms)
        let deadline = Instant::now() + Duration::from_millis(200);
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() { break; }

            if event::poll(remaining).unwrap_or(false) {
                if let Ok(Event::Key(KeyEvent { code, .. })) = event::read() {
                    match code {
                        KeyCode::Char('q') | KeyCode::Esc => {
                            let _ = terminal::disable_raw_mode();
                            let _ = execute!(stdout, cursor::Show);
                            return;
                        }
                        KeyCode::Tab | KeyCode::Right => {
                            current_tab = (current_tab + 1) % tabs.len();
                            break;
                        }
                        KeyCode::BackTab | KeyCode::Left => {
                            current_tab = if current_tab == 0 { tabs.len() - 1 } else { current_tab - 1 };
                            break;
                        }
                        KeyCode::Char('r') => {
                            println!("\n  {}...", "Refreshing".yellow());
                            let cfg_path = config::config_path();
                            if let Ok(cfg) = Config::load(&cfg_path) {
                                let _ = reflog_core::collectors::run_all_collectors(&cfg).await;
                            }
                            last_refresh = Instant::now();
                            break;
                        }
                        KeyCode::Char('1') => { current_tab = 0; break; }
                        KeyCode::Char('2') => { current_tab = 1; break; }
                        KeyCode::Char('3') => { current_tab = 2; break; }
                        KeyCode::Char('4') => { current_tab = 3; break; }
                        _ => {}
                    }
                }
            }
        }

        // Auto-refresh on interval
        if last_refresh.elapsed() >= interval {
            let cfg_path = config::config_path();
            if let Ok(cfg) = Config::load(&cfg_path) {
                let _ = reflog_core::collectors::run_all_collectors(&cfg).await;
            }
            last_refresh = Instant::now();
        }
    }
}
