use rusqlite::{params, Connection};
use std::path::Path;
use std::sync::Mutex;

use crate::config;

#[allow(dead_code)]
pub struct AppDb {
    pub conn: Mutex<Connection>,
    pub demo_conn: Mutex<Option<Connection>>,
}

impl AppDb {
    pub fn new() -> Result<Self, String> {
        let db_path = config::db_path();
        let conn = if db_path.exists() {
            Connection::open(&db_path).map_err(|e| format!("Failed to open DB: {e}"))?
        } else {
            let conn =
                Connection::open(&db_path).map_err(|e| format!("Failed to create DB: {e}"))?;
            conn.execute_batch(config::schema_sql())
                .map_err(|e| format!("Failed to init schema: {e}"))?;
            conn
        };
        Ok(Self {
            conn: Mutex::new(conn),
            demo_conn: Mutex::new(None),
        })
    }

    #[allow(dead_code)]
    pub fn get_conn(&self, demo: bool) -> std::sync::MutexGuard<'_, Connection> {
        if demo {
            // For demo mode, we'd need a separate approach.
            // But since demo_conn is Option, fall through to main for now.
            // Demo is handled by init_demo_db + swapping path.
        }
        self.conn.lock().unwrap()
    }

    pub fn ensure_demo_db(&self) -> Result<(), String> {
        let demo_path = config::demo_db_path();
        if demo_path.exists() {
            std::fs::remove_file(&demo_path)
                .map_err(|e| format!("Failed to remove old demo DB: {e}"))?;
        }
        let conn = Connection::open(&demo_path)
            .map_err(|e| format!("Failed to create demo DB: {e}"))?;
        conn.execute_batch(config::schema_sql())
            .map_err(|e| format!("Failed to init demo schema: {e}"))?;
        crate::demo::seed_demo_db(&conn)?;
        drop(conn);

        let demo_conn = Connection::open(&demo_path)
            .map_err(|e| format!("Failed to reopen demo DB: {e}"))?;
        *self.demo_conn.lock().unwrap() = Some(demo_conn);
        Ok(())
    }
}

pub fn init_db(path: &Path) -> Result<Connection, String> {
    let conn = Connection::open(path).map_err(|e| format!("Failed to open DB: {e}"))?;
    conn.execute_batch(config::schema_sql())
        .map_err(|e| format!("Failed to init schema: {e}"))?;
    Ok(conn)
}

pub fn init_db_with_config(db_path: &Path, cfg: &config::Config) -> Result<(), String> {
    let conn = init_db(db_path)?;
    // Seed repos from config
    for (name, repo_cfg) in &cfg.repos {
        let paths_json = serde_json::to_string(&repo_cfg.paths).unwrap_or_else(|_| "[]".into());
        conn.execute(
            "INSERT OR IGNORE INTO repos (name, paths, ado_repo_id, default_branch) VALUES (?1, ?2, ?3, ?4)",
            params![name, paths_json, repo_cfg.guid, repo_cfg.default_branch],
        ).map_err(|e| format!("Failed to seed repo {name}: {e}"))?;
    }
    Ok(())
}

/// Execute a query and return rows as Vec<serde_json::Value> (each row is a JSON object).
pub fn query_to_json(
    conn: &Connection,
    sql: &str,
    params: &[&dyn rusqlite::types::ToSql],
) -> Result<Vec<serde_json::Value>, String> {
    let mut stmt = conn
        .prepare(sql)
        .map_err(|e| format!("SQL prepare error: {e}"))?;
    let col_names: Vec<String> = stmt
        .column_names()
        .iter()
        .map(|s| s.to_string())
        .collect();
    let rows = stmt
        .query_map(params, |row| {
            let mut map = serde_json::Map::new();
            for (i, name) in col_names.iter().enumerate() {
                let val: rusqlite::types::Value = row.get_unwrap(i);
                let json_val = match val {
                    rusqlite::types::Value::Null => serde_json::Value::Null,
                    rusqlite::types::Value::Integer(n) => serde_json::Value::Number(n.into()),
                    rusqlite::types::Value::Real(f) => serde_json::json!(f),
                    rusqlite::types::Value::Text(s) => serde_json::Value::String(s),
                    rusqlite::types::Value::Blob(b) => {
                        serde_json::Value::String(String::from_utf8_lossy(&b).to_string())
                    }
                };
                map.insert(name.clone(), json_val);
            }
            Ok(serde_json::Value::Object(map))
        })
        .map_err(|e| format!("SQL query error: {e}"))?;

    let mut results = Vec::new();
    for row in rows {
        results.push(row.map_err(|e| format!("Row error: {e}"))?);
    }
    Ok(results)
}
