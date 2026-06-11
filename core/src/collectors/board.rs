use chrono::Utc;
use regex::Regex;
use rusqlite::{params, Connection};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use crate::config::Config;

const COLUMNS: &[&str] = &["inbox", "today", "in_progress", "to_be_released", "done"];

fn now_ts() -> String {
    Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string()
}

#[derive(Debug, Clone)]
struct Card {
    title: String,
    card_type: String,
    pr_id: Option<i64>,
    repo_name: Option<String>,
    branch: Option<String>,
    session_id: Option<String>,
    url: Option<String>,
}

fn parse_metadata(comment: &str) -> HashMap<String, String> {
    let re = Regex::new(r"(\w+):(\S+)").unwrap();
    let mut meta = HashMap::new();
    for cap in re.captures_iter(comment) {
        meta.insert(cap[1].to_string(), cap[2].to_string());
    }
    meta
}

fn read_board_md(path: &Path) -> HashMap<String, Vec<Card>> {
    let mut board: HashMap<String, Vec<Card>> = HashMap::new();
    for col in COLUMNS {
        board.insert(col.to_string(), Vec::new());
    }

    if !path.exists() {
        return board;
    }

    let content = match std::fs::read_to_string(path) {
        Ok(c) => c,
        Err(_) => return board,
    };

    let heading_re = Regex::new(r"^##\s+(.+)").unwrap();
    let item_re = Regex::new(r"^\s*-\s*\[(.)\]\s+(.+)").unwrap();
    let meta_re = Regex::new(r"<!--\s*(.+?)\s*-->").unwrap();
    let meta_strip_re = Regex::new(r"\s*<!--.*?-->\s*$").unwrap();

    let column_names: HashMap<String, String> = vec![
        ("inbox".into(), "Inbox".into()),
        ("today".into(), "Today".into()),
        ("in progress".into(), "in_progress".into()),
        ("in_progress".into(), "in_progress".into()),
        ("to be released".into(), "to_be_released".into()),
        ("to_be_released".into(), "to_be_released".into()),
        ("done".into(), "Done".into()),
    ]
    .into_iter()
    .collect();

    let marker_to_col: HashMap<&str, &str> = vec![
        ("[ ]", "inbox"),
        ("[>]", "today"),
        ("[/]", "in_progress"),
        ("[~]", "to_be_released"),
        ("[x]", "done"),
    ]
    .into_iter()
    .collect();

    let mut current_col = "inbox".to_string();

    for line in content.lines() {
        if let Some(cap) = heading_re.captures(line) {
            let title = cap[1].trim().to_lowercase();
            if let Some(col) = column_names.get(&title) {
                current_col = col.clone();
            }
        } else if let Some(cap) = item_re.captures(line) {
            let marker = format!("[{}]", &cap[1]);
            let raw = cap[2].trim();

            let col = marker_to_col
                .get(marker.as_str())
                .map(|s| s.to_string())
                .unwrap_or_else(|| current_col.clone());

            let meta = if let Some(meta_cap) = meta_re.captures(raw) {
                parse_metadata(&meta_cap[1])
            } else {
                HashMap::new()
            };

            let title = meta_strip_re.replace(raw, "").trim().to_string();

            let card = Card {
                title,
                card_type: meta.get("type").cloned().unwrap_or_else(|| "todo".into()),
                pr_id: meta.get("pr").and_then(|s| s.parse().ok()),
                repo_name: meta.get("repo").cloned(),
                branch: meta.get("branch").cloned(),
                session_id: meta.get("session").cloned(),
                url: meta.get("url").cloned(),
            };

            if let Some(cards) = board.get_mut(&col) {
                cards.push(card);
            }
        }
    }

    board
}

fn write_board_md(path: &Path, board: &HashMap<String, Vec<Card>>) -> Result<(), String> {
    let headers = [
        ("inbox", "Inbox"),
        ("today", "Today"),
        ("in_progress", "In Progress"),
        ("to_be_released", "To Be Released"),
        ("done", "Done"),
    ];
    let markers: HashMap<&str, &str> = vec![
        ("inbox", "- [ ]"),
        ("today", "- [>]"),
        ("in_progress", "- [/]"),
        ("to_be_released", "- [~]"),
        ("done", "- [x]"),
    ]
    .into_iter()
    .collect();

    let today = chrono::Local::now().format("%Y-%m-%d").to_string();
    let mut lines = vec![
        "# Control Center".to_string(),
        format!("_Updated {today}_"),
        String::new(),
    ];

    for (col, header) in &headers {
        lines.push(format!("## {header}"));
        let marker = markers.get(col).unwrap_or(&"- [ ]");
        if let Some(cards) = board.get(*col) {
            for card in cards {
                let mut meta_parts = vec![format!("type:{}", card.card_type)];
                if let Some(pr_id) = card.pr_id {
                    meta_parts.push(format!("pr:{pr_id}"));
                }
                if let Some(ref repo) = card.repo_name {
                    meta_parts.push(format!("repo:{repo}"));
                }
                if let Some(ref branch) = card.branch {
                    meta_parts.push(format!("branch:{branch}"));
                }
                if let Some(ref session) = card.session_id {
                    meta_parts.push(format!("session:{session}"));
                }
                let comment = format!(" <!-- {} -->", meta_parts.join(" "));
                lines.push(format!("{marker} {}{comment}", card.title));
            }
        }
        lines.push(String::new());
    }

    // Ensure parent dir exists
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }

    std::fs::write(path, lines.join("\n"))
        .map_err(|e| format!("Failed to write board MD: {e}"))?;

    Ok(())
}

fn get_board_keys(board: &HashMap<String, Vec<Card>>) -> HashSet<String> {
    let mut keys = HashSet::new();
    for col in COLUMNS {
        if let Some(cards) = board.get(*col) {
            for card in cards {
                if let (Some(pr_id), Some(ref repo)) = (card.pr_id, &card.repo_name) {
                    keys.insert(format!("pr:{repo}:{pr_id}"));
                } else if let Some(ref sid) = card.session_id {
                    keys.insert(format!("session:{sid}"));
                } else {
                    keys.insert(format!("todo:{}", card.title));
                }
            }
        }
    }
    keys
}

fn auto_populate(board: &mut HashMap<String, Vec<Card>>, conn: &Connection, user_id: &str) {
    let mut keys = get_board_keys(board);

    // Build branch->col index for linking
    let mut branch_to_col: HashMap<String, String> = HashMap::new();
    for col in COLUMNS {
        if let Some(cards) = board.get(*col) {
            for card in cards {
                if let Some(ref branch) = card.branch {
                    branch_to_col.insert(branch.clone(), col.to_string());
                }
            }
        }
    }

    // My active PRs
    let mut stmt = conn
        .prepare(
            "SELECT p.*, r.name as repo_name FROM pull_requests p JOIN repos r ON r.id = p.repo_id WHERE p.author_id = ?1 AND p.status = 'active'",
        )
        .unwrap();
    let pr_rows: Vec<(i64, String, String, Option<String>, Option<String>)> = stmt
        .query_map(params![user_id], |row| {
            Ok((
                row.get::<_, i64>("pr_id")?,
                row.get::<_, String>("title")?,
                row.get::<_, String>("repo_name")?,
                row.get::<_, Option<String>>("source_branch")?,
                row.get::<_, Option<String>>("url")?,
            ))
        })
        .unwrap()
        .filter_map(|r| r.ok())
        .collect();

    for (pr_id, title, repo_name, branch, url) in pr_rows {
        let key = format!("pr:{repo_name}:{pr_id}");
        if keys.contains(&key) {
            continue;
        }

        // Try branch match
        let matched = branch
            .as_ref()
            .and_then(|b| branch_to_col.get(b))
            .is_some();

        if !matched {
            // Add to inbox
            if let Some(inbox) = board.get_mut("inbox") {
                inbox.push(Card {
                    title,
                    card_type: "todo".to_string(),
                    pr_id: Some(pr_id),
                    repo_name: Some(repo_name.clone()),
                    branch,
                    session_id: None,
                    url,
                });
            }
        }
        keys.insert(key);
    }

    // Auto-move merged PRs
    for col_name in &["inbox", "today", "in_progress"] {
        let cards = match board.get_mut(*col_name) {
            Some(c) => c,
            None => continue,
        };
        let mut to_move = Vec::new();
        for (i, card) in cards.iter().enumerate() {
            if let Some(pr_id) = card.pr_id {
                let status: Option<String> = conn
                    .query_row(
                        "SELECT status FROM pull_requests WHERE pr_id = ?1",
                        params![pr_id],
                        |r| r.get(0),
                    )
                    .ok();
                if status.as_deref() == Some("completed") {
                    to_move.push(i);
                }
            }
        }
        let mut moved = Vec::new();
        for i in to_move.into_iter().rev() {
            moved.push(cards.remove(i));
        }
        if let Some(released) = board.get_mut("to_be_released") {
            released.extend(moved);
        }
    }
}

fn sync_to_db(board: &HashMap<String, Vec<Card>>, conn: &Connection) -> Result<(), String> {
    let now = now_ts();
    conn.execute("DELETE FROM board_items", [])
        .map_err(|e| format!("clear board: {e}"))?;

    for col in COLUMNS {
        if let Some(cards) = board.get(*col) {
            for card in cards {
                let _ = conn.execute(
                    "INSERT INTO board_items (board_column, type, title, pr_id, repo_name, branch, session_id, url, created_at, updated_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",
                    params![
                        col, card.card_type, card.title, card.pr_id,
                        card.repo_name, card.branch, card.session_id, card.url,
                        now, now,
                    ],
                );
            }
        }
    }

    Ok(())
}

pub fn collect(config: &Config, db_path: &Path) -> Result<(), String> {
    let conn =
        Connection::open(db_path).map_err(|e| format!("Board collector DB open error: {e}"))?;

    let md_path = PathBuf::from(&config.todo.output);
    let mut board = read_board_md(&md_path);

    let total: usize = board.values().map(|v| v.len()).sum();
    if total == 0 {
        // First run: try to extract from source
        let source = PathBuf::from(&config.todo.source);
        if source.exists() {
            let items = extract_from_source(&source);
            board.insert("inbox".to_string(), items);
        }
    }

    auto_populate(&mut board, &conn, &config.user.id);
    write_board_md(&md_path, &board)?;
    sync_to_db(&board, &conn)?;

    Ok(())
}

fn extract_from_source(source: &Path) -> Vec<Card> {
    let content = match std::fs::read_to_string(source) {
        Ok(c) => c,
        Err(_) => return Vec::new(),
    };

    let done_re = Regex::new(r"(?i)^\s*-\s*\[x\]").unwrap();
    let heading_re = Regex::new(r"^#{1,3}\s+").unwrap();
    let checkbox_re = Regex::new(r"^\s*-\s*\[[ /]\]\s+(.+)").unwrap();
    let numbered_re = Regex::new(r"^\s*\d+\.\s+(.+)").unwrap();

    let mut items = Vec::new();
    for line in content.lines() {
        if done_re.is_match(line) || heading_re.is_match(line) {
            continue;
        }
        if let Some(cap) = checkbox_re.captures(line) {
            items.push(Card {
                title: cap[1].trim().to_string(),
                card_type: "todo".to_string(),
                pr_id: None,
                repo_name: None,
                branch: None,
                session_id: None,
                url: None,
            });
        } else if let Some(cap) = numbered_re.captures(line) {
            let text = cap[1].trim();
            if !text.is_empty() && !text.to_lowercase().contains("[x]") {
                items.push(Card {
                    title: text.to_string(),
                    card_type: "todo".to_string(),
                    pr_id: None,
                    repo_name: None,
                    branch: None,
                    session_id: None,
                    url: None,
                });
            }
        }
    }
    items
}
