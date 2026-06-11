use crate::config::workspace_config_path;
use crate::supervisor::{ProcessInfo, Supervisor};
use tauri::{AppHandle, State};

/// Load process definitions from reflog.yaml.
/// If path is empty, defaults to the per-repo reflog.yaml.
#[tauri::command]
pub async fn supervisor_load_config(
    path: Option<String>,
    state: State<'_, Supervisor>,
) -> Result<Vec<String>, String> {
    let p = path
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| workspace_config_path().to_string_lossy().to_string());
    state.load_config(&p)
}

#[tauri::command]
pub async fn supervisor_list(state: State<'_, Supervisor>) -> Result<Vec<ProcessInfo>, String> {
    Ok(state.list())
}

#[tauri::command]
pub async fn supervisor_start(
    name: String,
    app: AppHandle,
    state: State<'_, Supervisor>,
) -> Result<(), String> {
    state.start(&name, app)
}

#[tauri::command]
pub async fn supervisor_stop(
    name: String,
    state: State<'_, Supervisor>,
) -> Result<(), String> {
    state.stop(&name)
}

#[tauri::command]
pub async fn supervisor_restart(
    name: String,
    app: AppHandle,
    state: State<'_, Supervisor>,
) -> Result<(), String> {
    state.restart(&name, app)
}

#[tauri::command]
pub async fn supervisor_get_logs(
    name: String,
    state: State<'_, Supervisor>,
) -> Result<Vec<String>, String> {
    Ok(state.get_logs(&name))
}

/// Phase 8: run a named command from the process's commands map
#[tauri::command]
pub async fn supervisor_run_command(
    name: String,
    key: String,
    state: State<'_, Supervisor>,
) -> Result<String, String> {
    state.run_command(&name, &key)
}
