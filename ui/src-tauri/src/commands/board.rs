use chrono::Utc;
use rusqlite::params;
use crate::config;
use crate::db::query_to_json;
use crate::models::OkResponse;

const VALID_COLUMNS: &[&str] = &["inbox", "today", "in_progress", "to_be_released", "done"];

fn open_conn(demo: bool) -> Result<rusqlite::Connection, String> {
    let path = if demo {
        config::demo_db_path()
    } else {
        config::db_path()
    };
    rusqlite::Connection::open(&path).map_err(|e| format!("Failed to open DB: {e}"))
}

fn now_ts() -> String {
    Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string()
}

#[tauri::command]
pub fn get_board(demo: Option<bool>) -> Result<serde_json::Value, String> {
    let demo = demo.unwrap_or(false);
    let conn = open_conn(demo)?;
    let rows = query_to_json(&conn, "SELECT * FROM board_items ORDER BY id", &[])?;

    let mut board = serde_json::json!({
        "inbox": [],
        "today": [],
        "in_progress": [],
        "to_be_released": [],
        "done": [],
    });

    for row in rows {
        let col = row["board_column"].as_str().unwrap_or("inbox");
        let col = if VALID_COLUMNS.contains(&col) { col } else { "inbox" };
        if let Some(arr) = board[col].as_array_mut() {
            arr.push(row);
        }
    }

    Ok(board)
}

#[tauri::command]
pub fn move_board_item(
    item_id: i64,
    to_column: String,
    demo: Option<bool>,
) -> Result<OkResponse, String> {
    if !VALID_COLUMNS.contains(&to_column.as_str()) {
        return Ok(OkResponse::err("Invalid column"));
    }
    let demo = demo.unwrap_or(false);
    let conn = open_conn(demo)?;
    conn.execute(
        "UPDATE board_items SET board_column = ?1, updated_at = ?2 WHERE id = ?3",
        params![to_column, now_ts(), item_id],
    )
    .map_err(|e| format!("Failed to move item: {e}"))?;

    if !demo {
        let _ = sync_board_to_md(&conn);
    }
    Ok(OkResponse::ok())
}

#[tauri::command]
pub fn add_board_item(
    title: String,
    column: Option<String>,
    description: Option<String>,
    priority: Option<String>,
    demo: Option<bool>,
) -> Result<OkResponse, String> {
    let demo = demo.unwrap_or(false);
    let column = column.unwrap_or_else(|| "inbox".to_string());
    let column = if VALID_COLUMNS.contains(&column.as_str()) {
        column
    } else {
        "inbox".to_string()
    };
    let priority = priority.unwrap_or_else(|| "medium".to_string());
    let now = now_ts();

    let conn = open_conn(demo)?;
    conn.execute(
        "INSERT INTO board_items (board_column, type, title, description, priority, created_at, updated_at) VALUES (?1, 'todo', ?2, ?3, ?4, ?5, ?6)",
        params![column, title, description, priority, now, now],
    )
    .map_err(|e| format!("Failed to add item: {e}"))?;

    if !demo {
        let _ = sync_board_to_md(&conn);
    }
    Ok(OkResponse::ok())
}

#[tauri::command]
pub fn update_board_item(
    item_id: i64,
    data: serde_json::Value,
    demo: Option<bool>,
) -> Result<OkResponse, String> {
    let demo = demo.unwrap_or(false);
    let conn = open_conn(demo)?;

    let allowed = [
        "title",
        "description",
        "priority",
        "labels",
        "board_column",
        "type",
        "pr_id",
        "repo_name",
        "branch",
        "build_status",
        "assignee",
        "url",
    ];

    let obj = data.as_object().ok_or("Expected JSON object")?;
    let mut updates = Vec::new();
    let mut values: Vec<Box<dyn rusqlite::types::ToSql>> = Vec::new();

    for (key, val) in obj {
        if allowed.contains(&key.as_str()) {
            updates.push(format!("{} = ?", key));
            match val {
                serde_json::Value::String(s) => values.push(Box::new(s.clone())),
                serde_json::Value::Number(n) => {
                    if let Some(i) = n.as_i64() {
                        values.push(Box::new(i));
                    } else {
                        values.push(Box::new(n.to_string()));
                    }
                }
                serde_json::Value::Null => values.push(Box::new(Option::<String>::None)),
                _ => values.push(Box::new(val.to_string())),
            }
        }
    }

    if updates.is_empty() {
        return Ok(OkResponse::err("No valid fields to update"));
    }

    updates.push("updated_at = ?".to_string());
    values.push(Box::new(now_ts()));
    values.push(Box::new(item_id));

    let sql = format!(
        "UPDATE board_items SET {} WHERE id = ?",
        updates.join(", ")
    );

    let params: Vec<&dyn rusqlite::types::ToSql> = values.iter().map(|v| v.as_ref()).collect();
    conn.execute(&sql, params.as_slice())
        .map_err(|e| format!("Failed to update item: {e}"))?;

    if !demo {
        let _ = sync_board_to_md(&conn);
    }
    Ok(OkResponse::ok())
}

#[tauri::command]
pub fn delete_board_item(item_id: i64, demo: Option<bool>) -> Result<OkResponse, String> {
    let demo = demo.unwrap_or(false);
    let conn = open_conn(demo)?;
    conn.execute("DELETE FROM board_items WHERE id = ?1", params![item_id])
        .map_err(|e| format!("Failed to delete item: {e}"))?;

    if !demo {
        let _ = sync_board_to_md(&conn);
    }
    Ok(OkResponse::ok())
}

/// Sync board_items back to control-center.md
fn sync_board_to_md(conn: &rusqlite::Connection) -> Result<(), String> {
    let cfg_path = config::config_path();
    if !cfg_path.exists() {
        return Ok(());
    }
    let cfg = crate::config::Config::load(&cfg_path)?;
    let md_path = std::path::PathBuf::from(&cfg.todo.output);
    if md_path.to_string_lossy().is_empty() {
        return Ok(());
    }

    // Ensure parent directory exists
    if let Some(parent) = md_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }

    let rows = query_to_json(conn, "SELECT * FROM board_items ORDER BY id", &[])?;

    let columns = ["inbox", "today", "in_progress", "to_be_released", "done"];
    let headers = [
        ("inbox", "Inbox"),
        ("today", "Today"),
        ("in_progress", "In Progress"),
        ("to_be_released", "To Be Released"),
        ("done", "Done"),
    ];
    let markers = [
        ("inbox", "- [ ]"),
        ("today", "- [>]"),
        ("in_progress", "- [/]"),
        ("to_be_released", "- [~]"),
        ("done", "- [x]"),
    ];

    let mut col_items: std::collections::HashMap<&str, Vec<String>> = std::collections::HashMap::new();
    for col in &columns {
        col_items.insert(col, Vec::new());
    }

    for row in &rows {
        let col = row["board_column"].as_str().unwrap_or("inbox");
        let col = if columns.contains(&col) { col } else { "inbox" };
        let title = row["title"].as_str().unwrap_or("");
        let item_type = row["type"].as_str().unwrap_or("todo");

        let mut meta_parts = vec![format!("type:{item_type}")];
        if let Some(pr_id) = row["pr_id"].as_i64() {
            meta_parts.push(format!("pr:{pr_id}"));
        }
        if let Some(repo) = row["repo_name"].as_str() {
            meta_parts.push(format!("repo:{repo}"));
        }
        if let Some(branch) = row["branch"].as_str() {
            meta_parts.push(format!("branch:{branch}"));
        }
        if let Some(session) = row["session_id"].as_str() {
            meta_parts.push(format!("session:{session}"));
        }

        let marker = markers.iter().find(|(c, _)| *c == col).map(|(_, m)| *m).unwrap_or("- [ ]");
        let comment = format!(" <!-- {} -->", meta_parts.join(" "));
        let line = format!("{marker} {title}{comment}");

        if let Some(items) = col_items.get_mut(col) {
            items.push(line);
        }
    }

    let today = chrono::Local::now().format("%Y-%m-%d").to_string();
    let mut lines = vec![
        "# Control Center".to_string(),
        format!("_Updated {today}_"),
        String::new(),
    ];
    for (col, header) in &headers {
        lines.push(format!("## {header}"));
        if let Some(items) = col_items.get(col) {
            lines.extend(items.iter().cloned());
        }
        lines.push(String::new());
    }

    std::fs::write(&md_path, lines.join("\n"))
        .map_err(|e| format!("Failed to write board MD: {e}"))?;

    Ok(())
}
