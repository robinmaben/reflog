use rusqlite::params;
use crate::config::{self, Config};
use crate::db::query_to_json;

fn open_conn(demo: bool) -> Result<rusqlite::Connection, String> {
    let path = if demo {
        config::demo_db_path()
    } else {
        config::db_path()
    };
    rusqlite::Connection::open(&path).map_err(|e| format!("Failed to open DB: {e}"))
}

fn get_defaults() -> Result<serde_json::Value, String> {
    let cfg_path = config::config_path();
    if !cfg_path.exists() {
        return Ok(serde_json::json!({}));
    }
    let cfg = Config::load(&cfg_path)?;
    let email_prefix = cfg.user.email.split('@').next().unwrap_or("user");
    Ok(serde_json::json!({
        "branch_prefix": format!("users/{email_prefix}/"),
        "theme": "day",
        "force_wide": "false",
        "user_display_name": cfg.user.display_name,
        "user_email": cfg.user.email,
        "projects_root": cfg.projects_root,
    }))
}

fn demo_defaults() -> serde_json::Value {
    serde_json::json!({
        "branch_prefix": "users/alex.chen/",
        "theme": "day",
        "force_wide": "false",
        "user_display_name": "Alex Chen",
        "user_email": "alex.chen@contoso.com",
        "projects_root": "/projects",
    })
}

#[tauri::command]
pub fn get_settings(demo: Option<bool>) -> Result<serde_json::Value, String> {
    let demo = demo.unwrap_or(false);
    let conn = open_conn(demo)?;

    // Ensure settings table exists
    conn.execute_batch("CREATE TABLE IF NOT EXISTS settings (key TEXT PRIMARY KEY, value TEXT NOT NULL)")
        .map_err(|e| format!("settings table: {e}"))?;

    let rows = query_to_json(&conn, "SELECT key, value FROM settings", &[])?;

    let mut result = if demo {
        demo_defaults()
    } else {
        get_defaults()?
    };

    if let Some(obj) = result.as_object_mut() {
        for row in &rows {
            if let (Some(key), Some(value)) = (row["key"].as_str(), row["value"].as_str()) {
                obj.insert(key.to_string(), serde_json::Value::String(value.to_string()));
            }
        }
    }

    Ok(result)
}

#[tauri::command]
pub fn update_settings(
    data: serde_json::Value,
    demo: Option<bool>,
) -> Result<serde_json::Value, String> {
    let demo = demo.unwrap_or(false);
    let conn = open_conn(demo)?;

    conn.execute_batch("CREATE TABLE IF NOT EXISTS settings (key TEXT PRIMARY KEY, value TEXT NOT NULL)")
        .map_err(|e| format!("settings table: {e}"))?;

    if let Some(obj) = data.as_object() {
        for (key, value) in obj {
            let val_str = match value {
                serde_json::Value::String(s) => s.clone(),
                _ => value.to_string(),
            };
            conn.execute(
                "INSERT INTO settings (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                params![key, val_str],
            )
            .map_err(|e| format!("update setting: {e}"))?;
        }
    }

    Ok(serde_json::json!({ "ok": true }))
}
