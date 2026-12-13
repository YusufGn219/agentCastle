use portable_pty::{native_pty_system, Child, CommandBuilder, MasterPty, PtySize};
use serde::Serialize;
use std::collections::HashMap;
use std::ffi::OsString;
use std::io::{Read, Write};
use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};

const INHERITED_MARKERS: [&str; 13] = [
    "CLAUDECODE",
    "CLAUDE_PID",
    "CLAUDE_CODE_CHILD_SESSION",
    "CLAUDE_CODE_CHILD_NOTES_DIR",
    "CLAUDE_CODE_ENTRYPOINT",
    "CLAUDE_CODE_MESSAGING_SOCKET",
    "CLAUDE_CODE_MESSAGING_TOKEN",
    "CLAUDE_CODE_SESSION_ATTENDED",
    "CLAUDE_CODE_SESSION_ID",
    "CLAUDE_CODE_SSE_PORT",
    "TERM_PROGRAM",
    "TERM_PROGRAM_VERSION",
    "NO_COLOR",
];

const INHERITED_PREFIXES: [&str; 1] = ["VSCODE_"];

pub fn is_inherited_marker(key: &str) -> bool {
    let upper = key.to_ascii_uppercase();
    INHERITED_MARKERS.contains(&upper.as_str()) || INHERITED_PREFIXES.iter().any(|p| upper.starts_with(p))
}

enum Poll {
    Running,
    Exited(Option<u32>),
    Gone,
}

struct Session {
    writer: Box<dyn Write + Send>,
    master: Box<dyn MasterPty + Send>,
    child: Box<dyn Child + Send + Sync>,
}

#[derive(Default)]
pub struct PtyManager {
    sessions: Mutex<HashMap<u32, Session>>,
    next_id: AtomicU32,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct OutputEvent {
    id: u32,
    data: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ExitEvent {
    id: u32,
    code: Option<u32>,
}

pub struct Utf8Stream {
    pending: Vec<u8>,
}

impl Utf8Stream {
    pub fn new() -> Self {
        Self { pending: Vec::new() }
    }

    pub fn push(&mut self, bytes: &[u8]) -> String {
        self.pending.extend_from_slice(bytes);
        let mut out = String::new();
        loop {
            match std::str::from_utf8(&self.pending) {
                Ok(s) => {
                    out.push_str(s);
                    self.pending.clear();
                    return out;
                }
                Err(e) => {
                    let valid = e.valid_up_to();
                    out.push_str(std::str::from_utf8(&self.pending[..valid]).unwrap_or_default());
                    match e.error_len() {
                        Some(bad) => {
                            out.push('\u{FFFD}');
                            self.pending.drain(..valid + bad);
                        }
                        None => {
                            self.pending.drain(..valid);
                            return out;
                        }
                    }
                }
            }
        }
    }
}

fn size(cols: u16, rows: u16) -> PtySize {
    PtySize { rows: rows.max(2), cols: cols.max(10), pixel_width: 0, pixel_height: 0 }
}

impl PtyManager {
    pub fn spawn(
        self: &Arc<Self>,
        app: AppHandle,
        program: &Path,
        args: &[OsString],
        cwd: &Path,
        env: &[(String, String)],
        cols: u16,
        rows: u16,
    ) -> Result<u32, String> {
        let pair = native_pty_system().openpty(size(cols, rows)).map_err(|e| e.to_string())?;
        let mut cmd = CommandBuilder::new(program);
        cmd.args(args);
        cmd.cwd(cwd);
        for (key, _) in std::env::vars_os() {
            if is_inherited_marker(&key.to_string_lossy()) {
                cmd.env_remove(&key);
            }
        }
        cmd.env("COLORTERM", "truecolor");
        for (k, v) in env {
            cmd.env(k, v);
        }
        let child = pair.slave.spawn_command(cmd).map_err(|e| e.to_string())?;
        drop(pair.slave);
        let mut reader = pair.master.try_clone_reader().map_err(|e| e.to_string())?;
        let writer = pair.master.take_writer().map_err(|e| e.to_string())?;

        let id = self.next_id.fetch_add(1, Ordering::Relaxed) + 1;
        self.sessions
            .lock()
            .map_err(|e| e.to_string())?
            .insert(id, Session { writer, master: pair.master, child });

        let output_app = app.clone();
        std::thread::spawn(move || {
            let mut buf = [0u8; 16 * 1024];
            let mut stream = Utf8Stream::new();
            loop {
                match reader.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        let data = stream.push(&buf[..n]);
                        if !data.is_empty() {
                            let _ = output_app.emit("pty-output", OutputEvent { id, data });
                        }
                    }
                }
            }
        });

        let manager = Arc::clone(self);
        std::thread::spawn(move || {
            loop {
                std::thread::sleep(Duration::from_millis(250));
                match manager.poll_exit(id) {
                    Poll::Running => continue,
                    Poll::Gone => break,
                    Poll::Exited(code) => {
                        std::thread::sleep(Duration::from_millis(150));
                        manager.remove(id);
                        let _ = app.emit("pty-exit", ExitEvent { id, code });
                        break;
                    }
                }
            }
        });

        Ok(id)
    }

    fn poll_exit(&self, id: u32) -> Poll {
        let Ok(mut sessions) = self.sessions.lock() else {
            return Poll::Gone;
        };
        let Some(session) = sessions.get_mut(&id) else {
            return Poll::Gone;
        };
        match session.child.try_wait() {
            Ok(Some(status)) => Poll::Exited(Some(status.exit_code())),
            Ok(None) => Poll::Running,
            Err(_) => Poll::Exited(None),
        }
    }

    fn remove(&self, id: u32) {
        if let Ok(mut sessions) = self.sessions.lock() {
            sessions.remove(&id);
        }
    }

    pub fn write(&self, id: u32, data: &str) -> Result<(), String> {
        let mut sessions = self.sessions.lock().map_err(|e| e.to_string())?;
        let session = sessions.get_mut(&id).ok_or("no such session")?;
        session.writer.write_all(data.as_bytes()).map_err(|e| e.to_string())?;
        session.writer.flush().map_err(|e| e.to_string())
    }

    pub fn resize(&self, id: u32, cols: u16, rows: u16) -> Result<(), String> {
        let sessions = self.sessions.lock().map_err(|e| e.to_string())?;
        let session = sessions.get(&id).ok_or("no such session")?;
        session.master.resize(size(cols, rows)).map_err(|e| e.to_string())
    }

    fn take(&self, id: u32) -> Option<Session> {
        self.sessions.lock().ok()?.remove(&id)
    }

    pub fn close(&self, id: u32) -> Result<(), String> {
        let session = self.take(id).ok_or("no such session")?;
        std::thread::spawn(move || shut_down(session, Duration::from_secs(3)));
        Ok(())
    }

    pub fn close_all(&self) {
        let sessions: Vec<Session> = match self.sessions.lock() {
            Ok(mut map) => map.drain().map(|(_, s)| s).collect(),
            Err(_) => return,
        };
        let handles: Vec<_> = sessions
            .into_iter()
            .map(|s| std::thread::spawn(move || shut_down(s, Duration::from_secs(2))))
            .collect();
        for h in handles {
            let _ = h.join();
        }
    }
}

fn shut_down(session: Session, grace: Duration) {
    let Session { writer, master, mut child } = session;
    drop(writer);
    drop(master);
    let deadline = Instant::now() + grace;
    while Instant::now() < deadline {
        if matches!(child.try_wait(), Ok(Some(_))) {
            return;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let _ = child.kill();
    let _ = child.wait();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whole_text_passes_through() {
        let mut s = Utf8Stream::new();
        assert_eq!(s.push("çğış ok".as_bytes()), "çğış ok");
    }

    #[test]
    fn split_multibyte_char_is_held_until_complete() {
        let bytes = "aş".as_bytes();
        let mut s = Utf8Stream::new();
        assert_eq!(s.push(&bytes[..2]), "a");
        assert_eq!(s.push(&bytes[2..]), "ş");
    }

    #[test]
    fn split_four_byte_char_across_three_reads() {
        let bytes = "x🙂y".as_bytes();
        let mut s = Utf8Stream::new();
        assert_eq!(s.push(&bytes[..2]), "x");
        assert_eq!(s.push(&bytes[2..4]), "");
        assert_eq!(s.push(&bytes[4..]), "🙂y");
    }

    #[test]
    fn invalid_byte_becomes_replacement_and_stream_continues() {
        let mut s = Utf8Stream::new();
        assert_eq!(s.push(&[b'a', 0xFF, b'b']), "a\u{FFFD}b");
        assert_eq!(s.push("ç".as_bytes()), "ç");
    }

    #[test]
    fn session_markers_are_stripped_but_user_settings_kept() {
        assert!(is_inherited_marker("CLAUDE_CODE_SESSION_ID"));
        assert!(is_inherited_marker("claude_code_sse_port"));
        assert!(is_inherited_marker("VSCODE_GIT_IPC_HANDLE"));
        assert!(is_inherited_marker("TERM_PROGRAM"));
        assert!(is_inherited_marker("NO_COLOR"));
        assert!(!is_inherited_marker("CLAUDE_AUTOCOMPACT_PCT_OVERRIDE"));
        assert!(!is_inherited_marker("CLAUDE_CODE_MAX_OUTPUT_TOKENS"));
        assert!(!is_inherited_marker("ANTHROPIC_API_KEY"));
        assert!(!is_inherited_marker("PATH"));
    }

    #[test]
    fn size_has_a_floor() {
        let s = size(0, 0);
        assert_eq!((s.cols, s.rows), (10, 2));
    }
}
