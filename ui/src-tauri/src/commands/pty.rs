use crate::pty::PtyManager;
use tauri::{AppHandle, State};

#[tauri::command]
pub async fn pty_spawn(
    shell: String,
    cwd: String,
    session_id: String,
    app: AppHandle,
    state: State<'_, PtyManager>,
) -> Result<String, String> {
    state.spawn(&shell, &cwd, &session_id, app)?;
    Ok(session_id)
}

#[tauri::command]
pub async fn pty_write(
    session_id: String,
    data: String,
    state: State<'_, PtyManager>,
) -> Result<(), String> {
    state.write(&session_id, data.as_bytes())
}

#[tauri::command]
pub async fn pty_resize(
    session_id: String,
    rows: u16,
    cols: u16,
    state: State<'_, PtyManager>,
) -> Result<(), String> {
    state.resize(&session_id, rows, cols)
}

#[tauri::command]
pub async fn pty_attach(
    session_id: String,
    state: State<'_, PtyManager>,
) -> Result<Option<String>, String> {
    Ok(state.attach(&session_id))
}

#[tauri::command]
pub async fn pty_kill(
    session_id: String,
    state: State<'_, PtyManager>,
) -> Result<(), String> {
    state.kill(&session_id);
    Ok(())
}
