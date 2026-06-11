pub mod board;
pub mod builds;
pub mod git;
pub mod prs;
pub mod sessions;

use crate::config::{self, Config};
use crate::models::OkResponse;

/// Run all collectors in sequence.
pub async fn run_all_collectors(config: &Config) -> Result<(), String> {
    let db_path = config::db_path();

    // Git collector
    if let Err(e) = git::collect(config, &db_path) {
        eprintln!("Git collector error: {e}");
    }

    // PR collector (async - needs ADO token)
    if let Err(e) = prs::collect(config, &db_path).await {
        eprintln!("PR collector error: {e}");
    }

    // Build collector (async - needs ADO token)
    if let Err(e) = builds::collect(config, &db_path).await {
        eprintln!("Build collector error: {e}");
    }

    // Session collector
    if let Err(e) = sessions::collect(config, &db_path) {
        eprintln!("Session collector error: {e}");
    }

    // Board collector
    if let Err(e) = board::collect(config, &db_path) {
        eprintln!("Board collector error: {e}");
    }

    Ok(())
}

#[tauri::command]
pub async fn trigger_refresh(demo: Option<bool>) -> Result<OkResponse, String> {
    let demo = demo.unwrap_or(false);
    if demo {
        return Ok(OkResponse::ok());
    }

    let cfg_path = config::config_path();
    if !cfg_path.exists() {
        return Ok(OkResponse::err("Config not found"));
    }
    let config = Config::load(&cfg_path)?;
    run_all_collectors(&config).await?;
    Ok(OkResponse::ok())
}
