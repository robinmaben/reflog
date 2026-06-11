use crate::config::{self, Config};
use crate::db::AppDb;
use crate::models::{OkResponse, StatusResponse};
use serde_json::json;
use tauri::State;

const DEMO_USER_ID: &str = "demo-user-001";

#[tauri::command]
pub fn get_status(_db: State<'_, AppDb>, demo: Option<bool>) -> Result<StatusResponse, String> {
    let demo = demo.unwrap_or(false);
    if demo {
        return Ok(StatusResponse {
            configured: true,
            db_exists: config::demo_db_path().exists(),
            needs_setup: false,
            current: json!({
                "display_name": "Alex Chen",
                "email": "alex.chen@contoso.com",
                "user_id": DEMO_USER_ID,
                "ado_org": "contoso",
                "ado_project": "project",
                "ado_project_id": "demo",
                "projects_root": "/projects",
                "todo_source": "",
                "todo_output": "",
            }),
            demo: Some(true),
        });
    }

    let cfg_path = config::config_path();
    let configured = cfg_path.exists();
    let db_exists = config::db_path().exists();
    let needs_setup = !configured;

    let current = if configured {
        match Config::load(&cfg_path) {
            Ok(cfg) => json!({
                "display_name": cfg.user.display_name,
                "email": cfg.user.email,
                "user_id": cfg.user.id,
                "ado_org": cfg.ado.org,
                "ado_project": cfg.ado.project,
                "ado_project_id": cfg.ado.project_id,
                "projects_root": cfg.projects_root,
                "todo_source": cfg.todo.source,
                "todo_output": cfg.todo.output,
            }),
            Err(_) => json!({}),
        }
    } else {
        json!({})
    };

    Ok(StatusResponse {
        configured,
        db_exists,
        needs_setup,
        current,
        demo: None,
    })
}

#[tauri::command]
pub fn setup_config(data: serde_json::Value) -> Result<OkResponse, String> {
    let cfg_path = config::config_path();
    let template_path = config::template_path();

    // Start from template or empty
    let _template: serde_yaml::Value = if template_path.exists() {
        let content = std::fs::read_to_string(&template_path)
            .map_err(|e| format!("Failed to read template: {e}"))?;
        serde_yaml::from_str(&content).unwrap_or(serde_yaml::Value::Mapping(Default::default()))
    } else {
        serde_yaml::Value::Mapping(Default::default())
    };

    // Build config from user input
    let ado_org = data["ado_org"].as_str().unwrap_or("");
    let ado_project = data["ado_project"].as_str().unwrap_or("");

    let cfg = Config {
        ado: config::AdoConfig {
            org: ado_org.to_string(),
            project: ado_project.to_string(),
            project_id: data["ado_project_id"].as_str().unwrap_or("").to_string(),
            base_url: format!(
                "https://{}.visualstudio.com/DefaultCollection/{}",
                ado_org, ado_project
            ),
            api_version: "7.0".to_string(),
        },
        user: config::UserConfig {
            display_name: data["display_name"].as_str().unwrap_or("").to_string(),
            id: data["user_id"].as_str().unwrap_or("").to_string(),
            email: data["email"].as_str().unwrap_or("").to_string(),
        },
        projects_root: data["projects_root"].as_str().unwrap_or("").to_string(),
        repos: std::collections::HashMap::new(),
        todo: config::TodoConfig {
            source: data["todo_source"].as_str().unwrap_or("").to_string(),
            output: data["todo_output"]
                .as_str()
                .unwrap_or("")
                .to_string(),
        },
        db: config::DbConfig {
            path: "control-center.db".to_string(),
        },
        dashboard: config::DashboardConfig {
            port: 8501,
            refresh_interval_seconds: 300,
        },
    };

    // If todo output is empty, use default
    let mut cfg = cfg;
    if cfg.todo.output.is_empty() {
        if let Some(home) = dirs::home_dir() {
            cfg.todo.output = home
                .join(".reflog")
                .join("tasks.md")
                .to_string_lossy()
                .to_string();
        }
    }

    cfg.save(&cfg_path)?;

    // Init DB
    let db_path = config::db_path();
    crate::db::init_db_with_config(&db_path, &cfg)?;

    Ok(OkResponse::ok())
}

#[tauri::command]
pub fn init_demo(db: State<'_, AppDb>, demo: Option<bool>) -> Result<OkResponse, String> {
    let demo = demo.unwrap_or(false);
    if !demo {
        return Ok(OkResponse::err("Demo init requires demo=true"));
    }
    db.ensure_demo_db()?;
    Ok(OkResponse {
        ok: true,
        error: None,
        path: Some(config::demo_db_path().to_string_lossy().to_string()),
        branch: None,
        stderr: None,
    })
}

#[tauri::command]
pub fn demo_status() -> Result<serde_json::Value, String> {
    Ok(json!({ "ready": config::demo_db_path().exists() }))
}
