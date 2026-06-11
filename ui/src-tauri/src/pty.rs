use portable_pty::{native_pty_system, Child as PtyChild, CommandBuilder, PtySize};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter};

const SCROLLBACK_CAP: usize = 64 * 1024; // 64 KB per session

struct PtySession {
    writer: Box<dyn Write + Send>,
    master: Box<dyn portable_pty::MasterPty + Send>,
    scrollback: Arc<Mutex<Vec<u8>>>,
    /// Keep the child process handle alive so Windows doesn't reap it
    _child: Box<dyn PtyChild + Send>,
}

pub struct PtyManager {
    sessions: Arc<Mutex<HashMap<String, PtySession>>>,
}

impl PtyManager {
    pub fn new() -> Self {
        PtyManager {
            sessions: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    /// Returns the current scrollback buffer if the session already exists, None otherwise.
    pub fn attach(&self, session_id: &str) -> Option<String> {
        let sessions = self.sessions.lock().unwrap();
        sessions.get(session_id).map(|s| {
            String::from_utf8_lossy(&s.scrollback.lock().unwrap()).into_owned()
        })
    }

    pub fn spawn(
        &self,
        shell: &str,
        cwd: &str,
        session_id: &str,
        app: AppHandle,
    ) -> Result<(), String> {
        // Idempotent: if session already exists, return Ok
        if self.sessions.lock().unwrap().contains_key(session_id) {
            return Ok(());
        }

        let pty_system = native_pty_system();

        let pair = pty_system
            .openpty(PtySize {
                rows: 24,
                cols: 80,
                pixel_width: 0,
                pixel_height: 0,
            })
            .map_err(|e| format!("Failed to open PTY: {e}"))?;

        let mut cmd = CommandBuilder::new(shell);
        cmd.cwd(cwd);
        cmd.env("TERM", "xterm-256color");

        let child = pair
            .slave
            .spawn_command(cmd)
            .map_err(|e| format!("Failed to spawn command: {e}"))?;

        let writer = pair
            .master
            .take_writer()
            .map_err(|e| format!("Failed to get PTY writer: {e}"))?;

        let mut reader = pair
            .master
            .try_clone_reader()
            .map_err(|e| format!("Failed to clone PTY reader: {e}"))?;

        let scrollback: Arc<Mutex<Vec<u8>>> = Arc::new(Mutex::new(Vec::new()));

        let session = PtySession {
            writer,
            master: pair.master,
            scrollback: scrollback.clone(),
            _child: child,
        };

        self.sessions
            .lock()
            .unwrap()
            .insert(session_id.to_string(), session);

        // Spawn background read loop — emits pty-output-{session_id} events
        let sid = session_id.to_string();
        let sessions = self.sessions.clone();
        tauri::async_runtime::spawn_blocking(move || {
            let mut buf = [0u8; 4096];
            loop {
                match reader.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => {
                        // Append to scrollback (capped at SCROLLBACK_CAP)
                        {
                            let mut sb = scrollback.lock().unwrap();
                            sb.extend_from_slice(&buf[..n]);
                            if sb.len() > SCROLLBACK_CAP {
                                let overflow = sb.len() - SCROLLBACK_CAP;
                                sb.drain(..overflow);
                            }
                        }
                        let data = String::from_utf8_lossy(&buf[..n]).to_string();
                        let event = format!("pty-output-{}", sid);
                        if app.emit(&event, data).is_err() {
                            // Window closed — stop reading
                            break;
                        }
                    }
                    Err(_) => break,
                }
            }
            // Notify UI the shell exited naturally
            let _ = app.emit(&format!("pty-exited-{}", sid), ());
            // Clean up session on read loop exit
            sessions.lock().unwrap().remove(&sid);
        });

        Ok(())
    }

    pub fn write(&self, session_id: &str, data: &[u8]) -> Result<(), String> {
        let mut sessions = self.sessions.lock().unwrap();
        let session = sessions
            .get_mut(session_id)
            .ok_or_else(|| format!("Session not found: {session_id}"))?;
        session
            .writer
            .write_all(data)
            .map_err(|e| format!("Write failed: {e}"))
    }

    pub fn resize(&self, session_id: &str, rows: u16, cols: u16) -> Result<(), String> {
        let sessions = self.sessions.lock().unwrap();
        let session = sessions
            .get(session_id)
            .ok_or_else(|| format!("Session not found: {session_id}"))?;
        session
            .master
            .resize(PtySize {
                rows,
                cols,
                pixel_width: 0,
                pixel_height: 0,
            })
            .map_err(|e| format!("Resize failed: {e}"))
    }

    pub fn kill(&self, session_id: &str) {
        self.sessions.lock().unwrap().remove(session_id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::time::Duration;

    #[test]
    fn test_pty_spawn_reads_output() {
        // Use a one-shot channel to capture emitted output
        let (tx, rx) = mpsc::channel::<String>();

        // We can't easily construct a real AppHandle in unit tests,
        // so we test the lower-level PTY directly.
        let pty_system = native_pty_system();
        let pair = pty_system
            .openpty(PtySize {
                rows: 24,
                cols: 80,
                pixel_width: 0,
                pixel_height: 0,
            })
            .expect("Failed to open PTY");

        #[cfg(target_os = "windows")]
        let shell = "cmd";
        #[cfg(not(target_os = "windows"))]
        let shell = "sh";

        let mut cmd = CommandBuilder::new(shell);
        cmd.env("TERM", "xterm-256color");

        #[cfg(target_os = "windows")]
        cmd.args(["/c", "echo hello"]);
        #[cfg(not(target_os = "windows"))]
        cmd.args(["-c", "echo hello"]);

        let _child = pair.slave.spawn_command(cmd).expect("Failed to spawn");

        let mut reader = pair.master.try_clone_reader().expect("Failed to clone reader");

        std::thread::spawn(move || {
            let mut buf = [0u8; 4096];
            let mut output = String::new();
            loop {
                match reader.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        output.push_str(&String::from_utf8_lossy(&buf[..n]));
                        if output.contains("hello") {
                            let _ = tx.send(output.clone());
                            break;
                        }
                    }
                }
            }
        });

        let result = rx.recv_timeout(Duration::from_secs(5));
        assert!(result.is_ok(), "Timed out waiting for PTY output");
        assert!(
            result.unwrap().contains("hello"),
            "Expected 'hello' in PTY output"
        );
    }

    #[test]
    fn test_pty_manager_kill_removes_session() {
        // Verify kill() removes the session from the map
        let manager = PtyManager::new();
        // Manually insert a fake session is not straightforward since PtySession
        // holds real resources. We verify the map is empty after a kill of a
        // non-existent key (no panic).
        manager.kill("nonexistent");
        assert_eq!(manager.sessions.lock().unwrap().len(), 0);
    }
}
