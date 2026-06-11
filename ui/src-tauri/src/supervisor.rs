use crate::config::{app_root, supervisor_status_path, ProcessDef, WorkspaceConfig};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};
use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::{AppHandle, Emitter};

const LOG_BUFFER: usize = 1000;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum ProcessState {
    Stopped,
    Running { pid: u32 },
    Crashed { exit_code: i32 },
    Restarting,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProcessInfo {
    pub name: String,
    pub command: String,
    pub status: ProcessState,
    pub restart_count: u32,
    /// Named commands from reflog.yaml (Phase 8)
    pub commands: Vec<String>,
}

struct ProcessInner {
    def: ProcessDef,
    state: ProcessState,
    restart_count: u32,
    log_buffer: VecDeque<String>,
    /// Handle to the running child process — allows immediate kill from stop()
    child_handle: Option<Arc<Mutex<Option<Child>>>>,
}

pub struct Supervisor {
    inner: Arc<Mutex<HashMap<String, ProcessInner>>>,
}

impl Supervisor {
    pub fn new() -> Self {
        Supervisor {
            inner: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    pub fn load_config(&self, path: &str) -> Result<Vec<String>, String> {
        use std::path::Path;
        let cfg = WorkspaceConfig::load(Path::new(path))?;
        let mut map = self.inner.lock().unwrap();
        let mut names = Vec::new();
        for def in cfg.processes {
            let name = def.name.clone();
            map.entry(name.clone()).or_insert_with(|| ProcessInner {
                def,
                state: ProcessState::Stopped,
                restart_count: 0,
                log_buffer: VecDeque::with_capacity(LOG_BUFFER),
                child_handle: None,
            });
            names.push(name);
        }
        Ok(names)
    }

    pub fn start(&self, name: &str, app: AppHandle) -> Result<(), String> {
        let def = {
            let map = self.inner.lock().unwrap();
            let entry = map.get(name).ok_or_else(|| format!("Process not found: {name}"))?;
            if matches!(entry.state, ProcessState::Running { .. }) {
                return Err(format!("Process '{name}' is already running"));
            }
            entry.def.clone()
        };

        spawn_process(def, self.inner.clone(), app);
        Ok(())
    }

    pub fn stop(&self, name: &str) -> Result<(), String> {
        let mut map = self.inner.lock().unwrap();
        let entry = map.get_mut(name).ok_or_else(|| format!("Process not found: {name}"))?;
        entry.state = ProcessState::Stopped;
        // Kill immediately via the shared child handle
        if let Some(ref handle) = entry.child_handle {
            if let Ok(mut guard) = handle.lock() {
                if let Some(ref mut child) = *guard {
                    let _ = child.kill();
                }
            }
        }
        Ok(())
    }

    pub fn restart(&self, name: &str, app: AppHandle) -> Result<(), String> {
        self.stop(name)?;
        // Wait for the monitoring thread to notice the kill and clean up (up to 3s)
        for _ in 0..30 {
            let is_stopped = {
                let map = self.inner.lock().unwrap();
                matches!(
                    map.get(name).map(|e| &e.state),
                    Some(ProcessState::Stopped)
                )
            };
            if is_stopped {
                // Verify child handle is cleared (monitor thread finished)
                let handle_empty = {
                    let map = self.inner.lock().unwrap();
                    map.get(name)
                        .and_then(|e| e.child_handle.as_ref())
                        .map(|h| h.lock().unwrap().is_none())
                        .unwrap_or(true)
                };
                if handle_empty {
                    break;
                }
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        self.start(name, app)
    }

    pub fn list(&self) -> Vec<ProcessInfo> {
        let map = self.inner.lock().unwrap();
        map.values()
            .map(|e| ProcessInfo {
                name: e.def.name.clone(),
                command: if e.def.args.is_empty() {
                    e.def.command.clone()
                } else {
                    format!("{} {}", e.def.command, e.def.args.join(" "))
                },
                status: e.state.clone(),
                restart_count: e.restart_count,
                commands: e.def.commands.keys().cloned().collect(),
            })
            .collect()
    }

    pub fn get_logs(&self, name: &str) -> Vec<String> {
        let map = self.inner.lock().unwrap();
        map.get(name)
            .map(|e| e.log_buffer.iter().cloned().collect())
            .unwrap_or_default()
    }

    /// Run a named command from reflog.yaml (Phase 8)
    pub fn run_command(&self, name: &str, key: &str) -> Result<String, String> {
        let def = {
            let map = self.inner.lock().unwrap();
            let entry = map.get(name).ok_or_else(|| format!("Process not found: {name}"))?;
            entry.def.clone()
        };
        let cmd_str = def.commands.get(key)
            .ok_or_else(|| format!("Command '{}' not found on process '{}'" , key, name))?;
        let cwd = {
            let p = std::path::PathBuf::from(&def.cwd);
            if p.is_absolute() { p } else { crate::config::app_root().join(p) }
        };
        let output = std::process::Command::new(if cfg!(windows) { "cmd" } else { "sh" })
            .args(if cfg!(windows) { vec!["/C", cmd_str.as_str()] } else { vec!["-c", cmd_str.as_str()] })
            .current_dir(&cwd)
            .output()
            .map_err(|e| format!("Failed to run command: {e}"))?;
        Ok(String::from_utf8_lossy(&output.stdout).to_string()
            + &String::from_utf8_lossy(&output.stderr))
    }
}

/// Append a line to the on-disk log file for a process.
fn append_log_file(name: &str, line: &str) {
    use std::io::Write;
    let path = app_root().join(format!("supervisor-{}.log", name));
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
        let _ = writeln!(f, "{}", line);
    }
}

/// Free function — spawned in a blocking thread, owns the child process.
fn spawn_process(def: ProcessDef, inner: Arc<Mutex<HashMap<String, ProcessInner>>>, app: AppHandle) {
    tauri::async_runtime::spawn_blocking(move || {
        // Resolve cwd relative to app_root when it's a relative path
        let cwd = {
            let p = std::path::PathBuf::from(&def.cwd);
            if p.is_absolute() {
                p
            } else {
                crate::config::app_root().join(p)
            }
        };

        // ── Phase 6: run on_start hooks before main process ───────────────
        for hook in &def.on_start {
            let status = Command::new(if cfg!(windows) { "cmd" } else { "sh" })
                .args(if cfg!(windows) { vec!["/C", hook.as_str()] } else { vec!["-c", hook.as_str()] })
                .current_dir(&cwd)
                .envs(&def.env)
                .status();
            if let Ok(s) = status {
                if !s.success() {
                    eprintln!("[supervisor] on_start hook failed for '{}': {hook}", def.name);
                }
            }
        }

        let mut cmd = Command::new(&def.command);
        cmd.args(&def.args);
        cmd.current_dir(&cwd);
        cmd.envs(&def.env);
        cmd.stdout(Stdio::piped());
        cmd.stderr(Stdio::piped());

        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(e) => {
                let mut map = inner.lock().unwrap();
                if let Some(entry) = map.get_mut(&def.name) {
                    entry.state = ProcessState::Crashed { exit_code: -1 };
                }
                let _ = app.emit("supervisor-update", &def.name);
                eprintln!("[supervisor] Failed to spawn '{}': {e}", def.name);
                return;
            }
        };

        let pid = child.id();

        // Take stdout/stderr handles before wrapping child in shared Arc
        let stdout_handle = child.stdout.take();
        let stderr_handle = child.stderr.take();

        // Wrap child in shared handle so stop() can kill it immediately
        let child_handle: Arc<Mutex<Option<Child>>> = Arc::new(Mutex::new(Some(child)));

        {
            let mut map = inner.lock().unwrap();
            if let Some(entry) = map.get_mut(&def.name) {
                entry.state = ProcessState::Running { pid };
                entry.child_handle = Some(child_handle.clone());
            }
        }

        let _ = app.emit("supervisor-update", &def.name);
        persist_status(&inner);

        // ── stdout reader ──────────────────────────────────────────────
        let inner_out = inner.clone();
        let app_out = app.clone();
        let name_out = def.name.clone();
        if let Some(stdout) = stdout_handle {
            let event = format!("supervisor-log-{}", name_out);
            std::thread::spawn(move || {
                for line in BufReader::new(stdout).lines() {
                    let line = line.unwrap_or_default();
                    let _ = app_out.emit(&event, &line);
                    append_log_file(&name_out, &line);
                    let mut map = inner_out.lock().unwrap();
                    if let Some(e) = map.get_mut(&name_out) {
                        if e.log_buffer.len() >= LOG_BUFFER {
                            e.log_buffer.pop_front();
                        }
                        e.log_buffer.push_back(line);
                    }
                }
            });
        }

        // ── stderr reader ──────────────────────────────────────────────
        let inner_err = inner.clone();
        let app_err = app.clone();
        let name_err = def.name.clone();
        if let Some(stderr) = stderr_handle {
            let event = format!("supervisor-log-{}", name_err);
            std::thread::spawn(move || {
                for line in BufReader::new(stderr).lines() {
                    let line = format!("[stderr] {}", line.unwrap_or_default());
                    let _ = app_err.emit(&event, &line);
                    append_log_file(&name_err, &line);
                    let mut map = inner_err.lock().unwrap();
                    if let Some(e) = map.get_mut(&name_err) {
                        if e.log_buffer.len() >= LOG_BUFFER {
                            e.log_buffer.pop_front();
                        }
                        e.log_buffer.push_back(line);
                    }
                }
            });
        }

        // ── wait loop — also detects stop requests ─────────────────────
        loop {
            // Check if UI requested a stop
            let stop_requested = {
                let map = inner.lock().unwrap();
                matches!(
                    map.get(&def.name).map(|e| &e.state),
                    Some(ProcessState::Stopped)
                )
            };
            if stop_requested {
                // stop() already killed the child — just wait for it to finish
                if let Ok(mut guard) = child_handle.lock() {
                    if let Some(ref mut c) = *guard {
                        let _ = c.kill(); // idempotent if already killed
                        let _ = c.wait();
                    }
                    *guard = None;
                }
                // ── Phase 6: run on_stop hooks ─────────────────────────
                for hook in &def.on_stop {
                    let _ = Command::new(if cfg!(windows) { "cmd" } else { "sh" })
                        .args(if cfg!(windows) { vec!["/C", hook.as_str()] } else { vec!["-c", hook.as_str()] })
                        .current_dir(&cwd)
                        .envs(&def.env)
                        .status();
                }
                // Clear the handle from ProcessInner
                {
                    let mut map = inner.lock().unwrap();
                    if let Some(entry) = map.get_mut(&def.name) {
                        entry.child_handle = None;
                    }
                }
                persist_status(&inner);
                return;
            }

            // Check child exit status via the shared handle
            let try_wait_result = {
                let mut guard = child_handle.lock().unwrap();
                guard.as_mut().and_then(|c| c.try_wait().ok())
            };

            match try_wait_result {
                Some(Some(status)) => {
                    // Child exited — clear the handle
                    *child_handle.lock().unwrap() = None;
                    {
                        let mut map = inner.lock().unwrap();
                        if let Some(entry) = map.get_mut(&def.name) {
                            entry.child_handle = None;
                        }
                    }

                    let exit_code = status.code().unwrap_or(-1);
                    let should_restart = {
                        let mut map = inner.lock().unwrap();
                        let entry = match map.get_mut(&def.name) {
                            Some(e) => e,
                            None => return,
                        };
                        let restart = match def.restart.as_str() {
                            "always" => true,
                            "on-crash" => exit_code != 0,
                            _ => false,
                        };
                        if !restart {
                            entry.state = ProcessState::Crashed { exit_code };
                        } else {
                            entry.state = ProcessState::Restarting;
                            entry.restart_count += 1;
                        }
                        restart
                    };
                    let _ = app.emit("supervisor-update", &def.name);
                    persist_status(&inner);

                    if should_restart {
                        std::thread::sleep(Duration::from_secs(1));
                        // Check if stop was requested during the sleep
                        let still_want_restart = !matches!(
                            inner.lock().unwrap().get(&def.name).map(|e| &e.state),
                            Some(ProcessState::Stopped)
                        );
                        if still_want_restart {
                            spawn_process(def, inner, app);
                        }
                    }
                    return;
                }
                Some(None) => {
                    // Still running — poll again shortly
                    std::thread::sleep(Duration::from_secs(2));
                }
                None => {
                    // Child handle was already taken — exit loop
                    return;
                }
            }
        }
    });
}

/// Write current process status to disk so `reflog ps` can read it without the app running.
fn persist_status(inner: &Arc<Mutex<HashMap<String, ProcessInner>>>) {
    let list: Vec<serde_json::Value> = {
        let map = inner.lock().unwrap();
        map.values()
            .map(|e| {
                serde_json::json!({
                    "name": e.def.name,
                    "command": if e.def.args.is_empty() {
                        e.def.command.clone()
                    } else {
                        format!("{} {}", e.def.command, e.def.args.join(" "))
                    },
                    "status": e.state,
                    "restartCount": e.restart_count,
                })
            })
            .collect()
    };
    let path = supervisor_status_path();
    let _ = std::fs::write(&path, serde_json::to_string_pretty(&list).unwrap_or_default());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_supervisor_new() {
        let s = Supervisor::new();
        assert!(s.list().is_empty());
    }

    #[test]
    fn test_supervisor_load_config_file_not_found() {
        let s = Supervisor::new();
        let result = s.load_config("/nonexistent/reflog.yaml");
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("Failed to read"));
    }

    #[test]
    fn test_process_state_serialization() {
        let running = ProcessState::Running { pid: 1234 };
        let json = serde_json::to_string(&running).unwrap();
        assert!(json.contains("running"));
        assert!(json.contains("1234"));

        let crashed = ProcessState::Crashed { exit_code: 1 };
        let json = serde_json::to_string(&crashed).unwrap();
        assert!(json.contains("crashed"));

        let stopped = ProcessState::Stopped;
        let json = serde_json::to_string(&stopped).unwrap();
        assert!(json.contains("stopped"));
    }
}
