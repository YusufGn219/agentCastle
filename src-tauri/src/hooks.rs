use serde::Serialize;
use serde_json::{json, Value};
use crate::state::Tracker;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::sync::oneshot;
use tauri::{AppHandle, Emitter};

pub const HOOK_EXE: &str = "agentcastle-hook.exe";
const PERMISSION_TIMEOUT_SECS: u64 = 90;

pub const CATALOG: [(&str, bool); 31] = [
    ("SessionStart", true),
    ("SessionEnd", true),
    ("InstructionsLoaded", false),
    ("ConfigChange", false),
    ("UserPromptSubmit", true),
    ("UserPromptExpansion", false),
    ("Stop", true),
    ("StopFailure", true),
    ("PreToolUse", true),
    ("PostToolUse", true),
    ("PostToolUseFailure", true),
    ("PostToolBatch", false),
    ("PreSkillShellCommand", false),
    ("PermissionRequest", true),
    ("PermissionDenied", true),
    ("Notification", true),
    ("SubagentStart", true),
    ("SubagentStop", true),
    ("TaskCreated", false),
    ("TaskCompleted", false),
    ("TeammateIdle", false),
    ("PreCompact", true),
    ("PostCompact", true),
    ("PreModelSwitch", false),
    ("PostModelSwitch", false),
    ("CwdChanged", false),
    ("DirectoryAdded", false),
    ("FileChanged", false),
    ("WorktreeRemove", false),
    ("Elicitation", false),
    ("ElicitationResult", false),
];

pub const LOCKED: [&str; 3] = ["WorktreeCreate", "MessageDisplay", "Setup"];

pub fn default_on(name: &str) -> Option<bool> {
    CATALOG.iter().find(|(n, _)| *n == name).map(|(_, on)| *on)
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HookEvent {
    pub tab: String,
    pub project: Option<String>,
    pub name: String,
    pub session: Option<String>,
    pub detail: Option<String>,
    pub summary: Option<String>,
    pub kind: Option<String>,
    pub at: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PermissionAsk {
    pub id: u64,
    pub tab: String,
    pub tool: Option<String>,
    pub summary: Option<String>,
    pub reason: Option<String>,
}

#[derive(Default)]
pub struct Approvals {
    next: AtomicU64,
    pending: Mutex<HashMap<u64, oneshot::Sender<bool>>>,
    open: Mutex<HashMap<u64, (PermissionAsk, Option<String>)>>,
}

impl Approvals {
    pub fn register(&self) -> (u64, oneshot::Receiver<bool>) {
        let id = self.next.fetch_add(1, Ordering::Relaxed) + 1;
        let (tx, rx) = oneshot::channel();
        self.pending.lock().unwrap_or_else(|e| e.into_inner()).insert(id, tx);
        (id, rx)
    }

    pub fn decide(&self, id: u64, allow: bool) -> bool {
        let sender = self.pending.lock().unwrap_or_else(|e| e.into_inner()).remove(&id);
        sender.is_some_and(|tx| tx.send(allow).is_ok())
    }

    pub fn forget(&self, id: u64) {
        self.pending.lock().unwrap_or_else(|e| e.into_inner()).remove(&id);
        self.open.lock().unwrap_or_else(|e| e.into_inner()).remove(&id);
    }

    pub fn hold(&self, ask: PermissionAsk, project: Option<String>) {
        self.open.lock().unwrap_or_else(|e| e.into_inner()).insert(ask.id, (ask, project));
    }

    pub fn take_open(&self, id: u64) -> Option<(PermissionAsk, Option<String>)> {
        self.open.lock().unwrap_or_else(|e| e.into_inner()).remove(&id)
    }
}

pub type PipeStatus = Arc<Mutex<Option<String>>>;

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HookSetup {
    pub pipe: String,
    pub hook: PathBuf,
    pub hook_found: bool,
    pub settings_file: Option<PathBuf>,
    pub error: Option<String>,
}

pub fn command_for(hook: &Path) -> String {
    format!("\"{}\"", hook.to_string_lossy().replace('\\', "/"))
}

pub fn settings_json(hook: &Path, events: &[&str]) -> Value {
    let entry = |timeout: u64| json!([{ "hooks": [{ "type": "command", "command": command_for(hook), "timeout": timeout }] }]);
    let hooks: serde_json::Map<String, Value> = events
        .iter()
        .filter(|e| !LOCKED.contains(e))
        .map(|e| {
            let timeout = if *e == "PermissionRequest" { PERMISSION_TIMEOUT_SECS } else { 5 };
            (e.to_string(), entry(timeout))
        })
        .collect();
    json!({ "hooks": hooks })
}

fn text(event: &Value, key: &str) -> Option<String> {
    event.get(key).and_then(Value::as_str).map(str::to_string)
}

fn detail(name: &str, event: &Value) -> Option<String> {
    match name {
        "PreToolUse" | "PostToolUse" | "PostToolUseFailure" | "PermissionRequest" | "PermissionDenied"
        | "PreSkillShellCommand" => text(event, "tool_name"),
        "Notification" => text(event, "message"),
        "UserPromptSubmit" => text(event, "prompt").map(|p| p.chars().take(80).collect()),
        "UserPromptExpansion" => text(event, "command_name"),
        "SessionStart" => text(event, "source"),
        "SessionEnd" => text(event, "reason"),
        "StopFailure" => text(event, "error"),
        "SubagentStart" | "SubagentStop" => text(event, "agent_type"),
        "PreCompact" | "PostCompact" => text(event, "trigger"),
        "PreModelSwitch" | "PostModelSwitch" => text(event, "to_model"),
        "TaskCreated" | "TaskCompleted" => text(event, "task_subject"),
        "TeammateIdle" => text(event, "teammate_name"),
        "InstructionsLoaded" | "FileChanged" => text(event, "file_path"),
        "ConfigChange" => text(event, "source"),
        "CwdChanged" => text(event, "new_cwd"),
        "DirectoryAdded" => text(event, "directory"),
        "WorktreeRemove" => text(event, "worktree_path"),
        "Elicitation" | "ElicitationResult" => text(event, "mcp_server_name"),
        _ => None,
    }
}

fn summary(event: &Value) -> Option<String> {
    let input = event.get("tool_input")?;
    let text = ["command", "file_path", "url", "pattern", "path"]
        .iter()
        .find_map(|k| input.get(*k).and_then(Value::as_str).map(str::to_string))
        .unwrap_or_else(|| input.to_string());
    Some(text.chars().take(300).collect())
}

pub fn parse_line(line: &str, at: u64) -> Option<HookEvent> {
    let value: Value = serde_json::from_str(line).ok()?;
    let tab = value.get("tab")?.as_str()?.to_string();
    let event = value.get("event")?;
    let name = text(event, "hook_event_name")?;
    Some(HookEvent {
        tab,
        project: value.get("project").and_then(Value::as_str).map(str::to_string),
        session: text(event, "session_id"),
        detail: detail(&name, event),
        summary: summary(event),
        kind: text(event, "notification_type"),
        name,
        at,
    })
}

pub fn session_line(event: &HookEvent) -> Option<String> {
    if event.name != "SessionStart" {
        return None;
    }
    let session = event.session.as_ref()?;
    Some(
        json!({
            "session": session,
            "project": event.project,
            "tab": event.tab,
            "source": event.detail,
            "at": event.at,
        })
        .to_string(),
    )
}

fn append_line(path: &Path, line: &str) {
    use std::io::Write;
    if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(file, "{line}");
    }
}

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn is_packaged(path: &Path) -> bool {
    path.components().any(|c| c.as_os_str().eq_ignore_ascii_case("WindowsApps"))
}

fn copy_hook(hook: &Path, dir: &Path) -> std::io::Result<PathBuf> {
    let copy = dir.join(HOOK_EXE);
    match std::fs::create_dir_all(dir).and_then(|_| std::fs::copy(hook, &copy)) {
        Err(e) if !copy.is_file() => Err(e),
        _ => Ok(copy),
    }
}

pub fn prepare(dir: Option<PathBuf>, exe: Option<PathBuf>) -> HookSetup {
    let hook = exe
        .as_deref()
        .and_then(Path::parent)
        .map(|p| p.join(HOOK_EXE))
        .unwrap_or_else(|| PathBuf::from(HOOK_EXE));
    let mut setup = HookSetup {
        pipe: crate::pipe::pipe_name(std::process::id(), &crate::pipe::random_suffix()),
        hook_found: hook.is_file(),
        hook,
        settings_file: None,
        error: None,
    };
    if !setup.hook_found {
        return setup;
    }
    let Some(dir) = dir else {
        setup.error = Some("APPDATA is not set".to_string());
        return setup;
    };
    if is_packaged(&setup.hook) {
        match copy_hook(&setup.hook, &dir) {
            Ok(copy) => setup.hook = copy,
            Err(e) => {
                setup.error = Some(format!("{}: {}", dir.join(HOOK_EXE).display(), e));
                return setup;
            }
        }
    }
    let file = dir.join("hooks.json");
    let defaults = crate::settings::HookSettings::default().active();
    match std::fs::create_dir_all(&dir).and_then(|_| write_settings(&file, &setup.hook, &defaults)) {
        Ok(()) => setup.settings_file = Some(file),
        Err(e) => setup.error = Some(format!("{}: {}", file.display(), e)),
    }
    setup
}

pub fn write_settings(file: &Path, hook: &Path, events: &[&str]) -> std::io::Result<()> {
    let body = serde_json::to_string_pretty(&settings_json(hook, events)).map_err(std::io::Error::other)?;
    let tmp = file.with_extension("json.tmp");
    std::fs::write(&tmp, body)?;
    std::fs::rename(&tmp, file)
}

const PIPE_ATTEMPTS: u32 = 25;
const PIPE_PAUSE: Duration = Duration::from_millis(200);

async fn create_with_retry<T>(
    attempts: u32,
    pause: Duration,
    mut create: impl FnMut() -> std::io::Result<T>,
) -> std::io::Result<T> {
    let mut tries = 1;
    loop {
        match create() {
            Ok(value) => return Ok(value),
            Err(e) if tries >= attempts => return Err(e),
            Err(_) => {
                tries += 1;
                tokio::time::sleep(pause).await;
            }
        }
    }
}

#[cfg(windows)]
pub fn serve(
    app: AppHandle,
    name: String,
    tracker: Arc<Tracker>,
    approvals: Arc<Approvals>,
    log: Option<PathBuf>,
    status: PipeStatus,
) {
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    use tokio::net::windows::named_pipe::{NamedPipeServer, ServerOptions};

    let report = move |error: String| {
        *status.lock().unwrap_or_else(|e| e.into_inner()) = Some(error);
    };
    let attributes = match crate::pipe::owner_only_attributes() {
        Ok(a) => a,
        Err(e) => {
            report(format!("pipe security: {e}"));
            return;
        }
    };
    let create = move |first: bool| -> std::io::Result<NamedPipeServer> {
        let mut options = ServerOptions::new();
        options.first_pipe_instance(first).reject_remote_clients(true);
        unsafe { options.create_with_security_attributes_raw(&name, attributes as *mut std::ffi::c_void) }
    };

    tauri::async_runtime::spawn(async move {
        let mut server = match create(true) {
            Ok(s) => s,
            Err(e) => {
                report(format!("pipe: {e}"));
                return;
            }
        };
        loop {
            let connected = server.connect().await;
            let next = match create_with_retry(PIPE_ATTEMPTS, PIPE_PAUSE, || create(false)).await {
                Ok(s) => s,
                Err(e) => {
                    report(format!("pipe: {e}"));
                    return;
                }
            };
            let client = std::mem::replace(&mut server, next);
            if connected.is_err() {
                continue;
            }
            let app = app.clone();
            let tracker = Arc::clone(&tracker);
            let log = log.clone();
            let approvals = Arc::clone(&approvals);
            tauri::async_runtime::spawn(async move {
                let (read, mut write) = tokio::io::split(client);
                let mut lines = BufReader::new(read).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    let Some(event) = parse_line(&line, now_ms()) else {
                        continue;
                    };
                    if let (Some(path), Some(entry)) = (log.as_deref(), session_line(&event)) {
                        append_line(path, &entry);
                    }
                    if let Some(state) = tracker.apply(&event) {
                        let _ = app.emit("tab-state", state);
                    }
                    let asks = event.name == "PermissionRequest";
                    let project = event.project.clone();
                    let ask = PermissionAsk {
                        id: 0,
                        tab: event.tab.clone(),
                        tool: event.detail.clone(),
                        summary: event.summary.clone(),
                        reason: None,
                    };
                    let _ = app.emit("hook-event", event);
                    if !asks {
                        continue;
                    }
                    let (id, decision) = approvals.register();
                    let tab = ask.tab.clone();
                    let ask = PermissionAsk { id, ..ask };
                    approvals.hold(ask.clone(), project);
                    let _ = app.emit("permission-ask", ask);
                    tokio::select! {
                        allow = decision => {
                            if let Ok(allow) = allow {
                                let reply: &[u8] = if allow { b"allow\n" } else { b"deny\n" };
                                let _ = write.write_all(reply).await;
                                let _ = write.flush().await;
                                if let Some(state) = tracker.resume(&tab, now_ms()) {
                                    let _ = app.emit("tab-state", state);
                                }
                            }
                        }
                        _ = lines.next_line() => {}
                    }
                    approvals.forget(id);
                    let _ = app.emit("permission-closed", id);
                    break;
                }
            });
        }
    });
}

#[cfg(not(windows))]
pub fn serve(
    _app: AppHandle,
    _name: String,
    _tracker: Arc<Tracker>,
    _approvals: Arc<Approvals>,
    _log: Option<PathBuf>,
    _status: PipeStatus,
) {
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_register_every_event_with_quoted_forward_slash_command() {
        let events: Vec<&str> = CATALOG.iter().map(|(n, _)| *n).collect();
        let value = settings_json(Path::new(r"C:\Program Files\AgentCastle\agentcastle-hook.exe"), &events);
        let hooks = value["hooks"].as_object().unwrap();
        assert_eq!(hooks.len(), CATALOG.len());
        for name in events {
            let command = &hooks[name][0]["hooks"][0]["command"];
            assert_eq!(command, "\"C:/Program Files/AgentCastle/agentcastle-hook.exe\"");
            let timeout = hooks[name][0]["hooks"][0]["timeout"].as_u64().unwrap();
            assert_eq!(timeout, if name == "PermissionRequest" { PERMISSION_TIMEOUT_SECS } else { 5 });
            assert!(hooks[name][0].get("matcher").is_none());
        }
    }

    #[test]
    fn settings_hold_only_the_given_events_and_never_locked_ones() {
        let value = settings_json(Path::new("h.exe"), &["Stop", "WorktreeCreate", "MessageDisplay"]);
        let hooks = value["hooks"].as_object().unwrap();
        assert_eq!(hooks.keys().collect::<Vec<_>>(), vec!["Stop"]);
        assert!(settings_json(Path::new("h.exe"), &[])["hooks"].as_object().unwrap().is_empty());
    }

    #[test]
    fn catalog_and_locked_list_cover_34_distinct_events() {
        let mut names: Vec<&str> = CATALOG.iter().map(|(n, _)| *n).chain(LOCKED).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), 34);
    }

    #[test]
    fn new_event_details() {
        let d = |event: Value| parse_line(&json!({"tab":"a","event":event}).to_string(), 0).unwrap().detail;
        assert_eq!(d(json!({"hook_event_name":"StopFailure","error":"rate_limit"})).as_deref(), Some("rate_limit"));
        assert_eq!(d(json!({"hook_event_name":"SubagentStart","agent_type":"Explore"})).as_deref(), Some("Explore"));
        assert_eq!(d(json!({"hook_event_name":"PreCompact","trigger":"auto"})).as_deref(), Some("auto"));
        assert_eq!(d(json!({"hook_event_name":"PostToolUseFailure","tool_name":"Bash"})).as_deref(), Some("Bash"));
    }

    #[test]
    fn parses_tool_event() {
        let line = r#"{"tab":"t1","event":{"hook_event_name":"PreToolUse","session_id":"s1","tool_name":"Bash","tool_input":{"command":"ls"}}}"#;
        let event = parse_line(line, 7).unwrap();
        assert_eq!(
            event,
            HookEvent {
                tab: "t1".into(),
                project: None,
                name: "PreToolUse".into(),
                session: Some("s1".into()),
                detail: Some("Bash".into()),
                summary: Some("ls".into()),
                kind: None,
                at: 7
            }
        );
    }

    #[test]
    fn notification_and_prompt_details() {
        let n = parse_line(
            r#"{"tab":"a","event":{"hook_event_name":"Notification","message":"needs permission","notification_type":"permission_prompt"}}"#,
            0,
        )
        .unwrap();
        assert_eq!(n.detail.as_deref(), Some("needs permission"));
        assert_eq!(n.kind.as_deref(), Some("permission_prompt"));
        let long = "ç".repeat(200);
        let line = json!({"tab":"a","event":{"hook_event_name":"UserPromptSubmit","prompt":long}}).to_string();
        assert_eq!(parse_line(&line, 0).unwrap().detail.unwrap().chars().count(), 80);
        let stop = parse_line(r#"{"tab":"a","event":{"hook_event_name":"Stop"}}"#, 0).unwrap();
        assert_eq!(stop.detail, None);
    }

    #[test]
    fn session_start_is_logged_with_its_project() {
        let line = r#"{"tab":"t1","project":"Alfa","event":{"hook_event_name":"SessionStart","session_id":"s1","source":"resume"}}"#;
        let event = parse_line(line, 9).unwrap();
        assert_eq!(event.project.as_deref(), Some("Alfa"));
        let entry: Value = serde_json::from_str(&session_line(&event).unwrap()).unwrap();
        assert_eq!(entry, json!({"session":"s1","project":"Alfa","tab":"t1","source":"resume","at":9}));
        let stop = parse_line(r#"{"tab":"t1","event":{"hook_event_name":"Stop","session_id":"s1"}}"#, 0).unwrap();
        assert_eq!(session_line(&stop), None);
        let anonymous = parse_line(r#"{"tab":"t1","event":{"hook_event_name":"SessionStart"}}"#, 0).unwrap();
        assert_eq!(session_line(&anonymous), None);
    }

    #[test]
    fn summary_prefers_command_or_path_then_raw_input() {
        let ev = |input: &str| {
            let line = format!(r#"{{"tab":"a","event":{{"hook_event_name":"PermissionRequest","tool_name":"X","tool_input":{input}}}}}"#);
            parse_line(&line, 0).unwrap().summary
        };
        assert_eq!(ev(r#"{"file_path":"C:/a/.env"}"#).as_deref(), Some("C:/a/.env"));
        assert_eq!(ev(r#"{"command":"git push","description":"d"}"#).as_deref(), Some("git push"));
        assert_eq!(ev(r#"{"x":1}"#).as_deref(), Some(r#"{"x":1}"#));
        assert_eq!(ev(&format!(r#"{{"command":"{}"}}"#, "a".repeat(400))).unwrap().len(), 300);
    }

    #[test]
    fn open_asks_are_taken_once_and_forgotten_with_the_request() {
        let approvals = Approvals::default();
        let ask = |id| PermissionAsk { id, tab: "t".into(), tool: None, summary: None, reason: None };
        approvals.hold(ask(1), Some("Alfa".into()));
        approvals.hold(ask(2), None);
        assert_eq!(approvals.take_open(1).map(|(a, p)| (a.id, p)), Some((1, Some("Alfa".into()))));
        assert!(approvals.take_open(1).is_none());
        approvals.forget(2);
        assert!(approvals.take_open(2).is_none());
    }

    #[test]
    fn approvals_deliver_one_decision_per_request() {
        let approvals = Approvals::default();
        let (a, mut rx_a) = approvals.register();
        let (b, rx_b) = approvals.register();
        assert_ne!(a, b);
        assert!(approvals.decide(a, true));
        assert_eq!(rx_a.try_recv(), Ok(true));
        assert!(!approvals.decide(a, false));
        approvals.forget(b);
        assert!(!approvals.decide(b, true));
        drop(rx_b);
        assert!(!approvals.decide(999, true));
    }

    #[test]
    fn rejects_malformed_lines() {
        assert!(parse_line("not json", 0).is_none());
        assert!(parse_line(r#"{"event":{"hook_event_name":"Stop"}}"#, 0).is_none());
        assert!(parse_line(r#"{"tab":"a","event":{}}"#, 0).is_none());
    }

    #[test]
    fn prepared_pipe_name_is_random_and_names_this_process() {
        let setup = prepare(None, None);
        assert_eq!(crate::pipe::server_pid(&setup.pipe), Some(std::process::id()));
        assert_ne!(setup.pipe, prepare(None, None).pipe);
    }

    #[test]
    fn prepare_skips_settings_when_hook_missing() {
        let dir = std::env::temp_dir().join("agentcastle-hooks-test-missing");
        let setup = prepare(Some(dir.clone()), Some(dir.join("nope").join("app.exe")));
        assert!(!setup.hook_found);
        assert!(setup.settings_file.is_none());
    }

    #[test]
    fn create_with_retry_keeps_trying_until_it_works() {
        let mut calls = 0;
        let result = tauri::async_runtime::block_on(create_with_retry(5, Duration::from_millis(1), || {
            calls += 1;
            if calls < 3 { Err(std::io::Error::other("busy")) } else { Ok(calls) }
        }));
        assert_eq!(result.unwrap(), 3);
    }

    #[test]
    fn create_with_retry_gives_up_after_the_attempts() {
        let mut calls = 0;
        let result: std::io::Result<u32> = tauri::async_runtime::block_on(create_with_retry(3, Duration::from_millis(1), || {
            calls += 1;
            Err(std::io::Error::other("busy"))
        }));
        assert!(result.is_err());
        assert_eq!(calls, 3);
    }

    #[test]
    fn prepare_copies_a_packaged_hook_into_the_data_dir() {
        let dir = std::env::temp_dir().join(format!("agentcastle-packaged-{}", std::process::id()));
        let package = dir.join("WindowsApps").join("pkg");
        std::fs::create_dir_all(&package).unwrap();
        std::fs::write(package.join(HOOK_EXE), b"hook").unwrap();
        let setup = prepare(Some(dir.join("conf")), Some(package.join("app.exe")));
        let copy = dir.join("conf").join(HOOK_EXE);
        assert_eq!(setup.hook, copy);
        assert_eq!(std::fs::read(&copy).unwrap(), b"hook");
        let written: Value = serde_json::from_str(&std::fs::read_to_string(setup.settings_file.unwrap()).unwrap()).unwrap();
        assert_eq!(written, settings_json(&copy, &crate::settings::HookSettings::default().active()));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn prepare_writes_settings_beside_found_hook() {
        let dir = std::env::temp_dir().join(format!("agentcastle-hooks-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(HOOK_EXE), b"").unwrap();
        let setup = prepare(Some(dir.join("conf")), Some(dir.join("app.exe")));
        let file = setup.settings_file.clone().unwrap();
        let written: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        assert_eq!(written, settings_json(&dir.join(HOOK_EXE), &crate::settings::HookSettings::default().active()));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
