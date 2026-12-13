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

pub const REQUIRED: [&str; 9] = [
    "SessionStart",
    "SessionEnd",
    "UserPromptSubmit",
    "PreToolUse",
    "PostToolUse",
    "PermissionRequest",
    "Notification",
    "Stop",
    "StopFailure",
];

pub const OPTIONAL_HOOKS: bool = false;

pub fn is_required(name: &str) -> bool {
    REQUIRED.contains(&name)
}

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
    pub chat: Option<u32>,
    #[serde(skip)]
    pub full: Option<String>,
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
    pub extra_found: bool,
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

fn first_line(reply: &str) -> Option<String> {
    reply
        .lines()
        .filter(|line| !line.trim_start().starts_with("```"))
        .map(|line| line.trim_start_matches(['#', '>', '-', ' ']).replace("**", ""))
        .find(|line| !line.trim().is_empty())
        .map(|line| line.trim().chars().take(200).collect())
}

fn detail(name: &str, event: &Value) -> Option<String> {
    match name {
        "PreToolUse" | "PostToolUse" | "PostToolUseFailure" | "PermissionRequest" | "PermissionDenied"
        | "PreSkillShellCommand" => text(event, "tool_name"),
        "Notification" => text(event, "message"),
        "UserPromptSubmit" => text(event, "prompt").map(|p| p.chars().take(80).collect()),
        "Stop" => text(event, "last_assistant_message").and_then(|reply| first_line(&reply)),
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

const FULL_TEXT_CHARS: usize = 100_000;

fn subject(event: &Value) -> Option<String> {
    let input = event.get("tool_input")?;
    let text = ["command", "file_path", "url", "pattern", "path"]
        .iter()
        .find_map(|k| input.get(*k).and_then(Value::as_str).map(str::to_string))
        .unwrap_or_else(|| input.to_string());
    Some(text)
}

fn summary(event: &Value) -> Option<String> {
    subject(event).map(|text| text.chars().take(300).collect())
}

fn full_text(name: &str, event: &Value) -> Option<String> {
    let text = match name {
        "UserPromptSubmit" => text(event, "prompt"),
        "Stop" => text(event, "last_assistant_message"),
        "PreToolUse" | "PermissionRequest" => subject(event),
        _ => None,
    }?;
    Some(text.trim().chars().take(FULL_TEXT_CHARS).collect())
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
        chat: None,
        full: full_text(&name, event),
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

fn copy_exe(src: &Path, dir: &Path) -> std::io::Result<PathBuf> {
    let name = src.file_name().ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidInput, "no file name"))?;
    let copy = dir.join(name);
    match std::fs::create_dir_all(dir).and_then(|_| std::fs::copy(src, &copy)) {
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
        extra_found: hook.with_file_name(EXTRA_EXE).is_file(),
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
        let extra_source = setup.hook.with_file_name(EXTRA_EXE);
        setup.extra_found = setup.extra_found && copy_exe(&extra_source, &dir).is_ok();
        match copy_exe(&setup.hook, &dir) {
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

pub const EXTRA_EXE: &str = "agentcastle-extra.exe";
const EXTRA_TIMEOUT_SECS: u64 = 10;

fn definition_error(def: &Value, stem: &str, dir: &Path) -> Option<String> {
    let get = |key: &str| def.get(key).and_then(Value::as_str).unwrap_or("").trim();
    let event = get("event");
    if event.is_empty() {
        return Some("no event".to_string());
    }
    if LOCKED.contains(&event) || default_on(event).is_none() {
        return Some(format!("event not allowed: {event}"));
    }
    let id = if get("id").is_empty() { stem } else { get("id") };
    if !valid_id(id) {
        return Some("invalid id".to_string());
    }
    let action = get("action");
    if !EXTRA_ACTIONS.contains(&action) {
        return Some(format!("unknown action: {action}"));
    }
    let missing = match action {
        "log" => get("file").is_empty().then_some("file"),
        "context" => get("text").is_empty().then_some("text"),
        "block" => get("contains").is_empty().then_some("contains"),
        _ => {
            let script = std::fs::read_to_string(dir.join("scripts").join(format!("{id}.ps1"))).unwrap_or_default();
            script.trim_start_matches('\u{feff}').trim().is_empty().then_some("script")
        }
    };
    missing.map(|field| format!("missing {field}"))
}

pub fn add_extras(settings: &mut Value, hook: &Path, dir: &Path) {
    let exe = hook.with_file_name(EXTRA_EXE);
    if !exe.is_file() {
        return;
    }
    let Ok(read) = std::fs::read_dir(dir) else {
        return;
    };
    let mut files: Vec<PathBuf> =
        read.filter_map(Result::ok).map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "json")).collect();
    files.sort();
    let Some(hooks) = settings.get_mut("hooks").and_then(Value::as_object_mut) else {
        return;
    };
    for path in files {
        let Some(def) = std::fs::read_to_string(&path).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()) else {
            continue;
        };
        let stem = path.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if !def.is_object() || definition_error(&def, &stem, dir).is_some() {
            continue;
        }
        let event = def.get("event").and_then(Value::as_str).unwrap_or("").trim();
        if def.get("enabled").and_then(Value::as_bool) == Some(false) {
            continue;
        }
        let command = format!("{} \"{}\"", command_for(&exe), path.to_string_lossy().replace('\\', "/"));
        let handler = json!({ "type": "command", "command": command, "timeout": EXTRA_TIMEOUT_SECS });
        let matcher = def.get("matcher").and_then(Value::as_str).unwrap_or("").trim().to_string();
        if !matcher.is_empty() {
            let group = json!({ "matcher": matcher, "hooks": [handler] });
            if let Some(list) = hooks.get_mut(event).and_then(Value::as_array_mut) {
                list.push(group);
            } else {
                hooks.insert(event.to_string(), json!([group]));
            }
        } else if let Some(list) = hooks.get_mut(event).and_then(|v| v.get_mut(0)).and_then(|g| g.get_mut("hooks")).and_then(Value::as_array_mut) {
            list.push(handler);
        } else {
            hooks.insert(event.to_string(), json!([{ "hooks": [handler] }]));
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtraInfo {
    pub file: String,
    pub id: String,
    pub event: String,
    pub action: String,
    pub matcher: String,
    pub text: String,
    pub contains: String,
    pub script: String,
    pub category: String,
    pub description: String,
    pub enabled: bool,
    pub error: Option<String>,
}

fn read_definition(path: &Path) -> Result<Value, String> {
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let value: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    if value.is_object() { Ok(value) } else { Err("not a JSON object".to_string()) }
}

pub fn list_extras(dir: &Path) -> Vec<ExtraInfo> {
    let Ok(read) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> =
        read.filter_map(Result::ok).map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "json")).collect();
    files.sort();
    files
        .into_iter()
        .map(|path| {
            let file = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let stem = path.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let def = match read_definition(&path) {
                Ok(def) => def,
                Err(e) => {
                    return ExtraInfo {
                        file,
                        id: stem,
                        event: String::new(),
                        action: String::new(),
                        matcher: String::new(),
                        text: String::new(),
                        contains: String::new(),
                        script: String::new(),
                        category: String::new(),
                        description: String::new(),
                        enabled: false,
                        error: Some(e),
                    };
                }
            };
            let get = |key: &str| def.get(key).and_then(Value::as_str).unwrap_or("").to_string();
            let event = get("event");
            let error = definition_error(&def, &stem, dir);
            let description = if get("description").is_empty() { get("text") } else { get("description") };
            let id = if get("id").is_empty() { stem } else { get("id") };
            let script = std::fs::read_to_string(dir.join("scripts").join(format!("{id}.ps1"))).unwrap_or_default();
            ExtraInfo {
                file,
                id,
                event,
                action: get("action"),
                matcher: get("matcher"),
                text: get("text"),
                contains: get("contains"),
                category: get("category"),
                script: script.trim_start_matches('\u{feff}').to_string(),
                description,
                enabled: error.is_none() && def.get("enabled").and_then(Value::as_bool) != Some(false),
                error,
            }
        })
        .collect()
}

pub fn set_extra_enabled(dir: &Path, file: &str, enabled: bool) -> std::io::Result<()> {
    let plain = Path::new(file).file_name().is_some_and(|n| n == std::ffi::OsStr::new(file));
    if !plain || !file.ends_with(".json") {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, "not a definition file name"));
    }
    let path = dir.join(file);
    let mut def = read_definition(&path).map_err(std::io::Error::other)?;
    def["enabled"] = Value::Bool(enabled);
    let body = serde_json::to_string_pretty(&def).map_err(std::io::Error::other)?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, body)?;
    std::fs::rename(&tmp, &path)
}

pub const EXTRA_ACTIONS: [&str; 4] = ["log", "context", "block", "script"];

pub fn extra_events() -> Vec<&'static str> {
    CATALOG.iter().map(|(n, _)| *n).collect()
}

#[derive(Clone, Debug, Default, PartialEq, serde::Deserialize, Serialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ExtraDraft {
    pub id: String,
    pub event: String,
    pub matcher: String,
    pub description: String,
    pub action: String,
    pub text: String,
    pub contains: String,
    pub script: String,
    pub category: String,
}

fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 48 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

pub fn check_draft(d: &ExtraDraft) -> Result<(), String> {
    if !valid_id(&d.id) {
        return Err("id".to_string());
    }
    if d.category.chars().count() > 40 {
        return Err("category".to_string());
    }
    if !extra_events().contains(&d.event.as_str()) {
        return Err("event".to_string());
    }
    if !EXTRA_ACTIONS.contains(&d.action.as_str()) {
        return Err("action".to_string());
    }
    if d.action == "script" && d.script.trim().is_empty() {
        return Err("script".to_string());
    }
    if matches!(d.action.as_str(), "context") && d.text.trim().is_empty() {
        return Err("text".to_string());
    }
    if d.action == "block" && d.contains.trim().is_empty() {
        return Err("contains".to_string());
    }
    Ok(())
}

fn write_atomic(path: &Path, body: &[u8]) -> std::io::Result<()> {
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, body)?;
    std::fs::rename(&tmp, path)
}

pub fn write_definition(dir: &Path, d: &ExtraDraft, enabled: bool, log_file: &Path) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    let mut def = json!({ "id": d.id, "event": d.event, "description": d.description.trim(), "action": d.action, "enabled": enabled });
    if !d.matcher.trim().is_empty() {
        def["matcher"] = json!(d.matcher.trim());
    }
    if !d.text.is_empty() {
        def["text"] = json!(d.text);
    }
    if !d.category.trim().is_empty() {
        def["category"] = json!(d.category.trim());
    }
    if d.action == "block" && !d.contains.is_empty() {
        def["contains"] = json!(d.contains);
    }
    if d.action == "log" {
        def["file"] = json!(log_file.to_string_lossy().replace('\\', "/"));
    }
    if d.action == "script" {
        let scripts = dir.join("scripts");
        std::fs::create_dir_all(&scripts)?;
        let mut body = vec![0xEF, 0xBB, 0xBF];
        body.extend_from_slice(d.script.replace("\r\n", "\n").replace('\n', "\r\n").as_bytes());
        write_atomic(&scripts.join(format!("{}.ps1", d.id)), &body)?;
    }
    let path = dir.join(format!("{}.json", d.id));
    write_atomic(&path, serde_json::to_string_pretty(&def).map_err(std::io::Error::other)?.as_bytes())?;
    Ok(path)
}

pub fn save_extra(dir: &Path, d: &ExtraDraft, overwrite: bool) -> Result<(), String> {
    check_draft(d)?;
    let path = dir.join(format!("{}.json", d.id));
    let enabled = if path.exists() {
        if !overwrite {
            return Err("exists".to_string());
        }
        read_definition(&path).ok().and_then(|v| v.get("enabled").and_then(Value::as_bool)).unwrap_or(true)
    } else {
        true
    };
    write_definition(dir, d, enabled, &dir.parent().unwrap_or(dir).join("extra-log.txt")).map(|_| ()).map_err(|e| e.to_string())
}

pub fn delete_extra(dir: &Path, file: &str) -> std::io::Result<()> {
    let plain = Path::new(file).file_name().is_some_and(|n| n == std::ffi::OsStr::new(file));
    if !plain || !file.ends_with(".json") {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, "not a definition file name"));
    }
    let id = file.trim_end_matches(".json");
    std::fs::remove_file(dir.join(file))?;
    if valid_id(id) {
        let _ = std::fs::remove_file(dir.join("scripts").join(format!("{id}.ps1")));
    }
    Ok(())
}

const IMPORT_LIMIT: u64 = 2 * 1024 * 1024;
const IMPORT_COUNT: usize = 200;
const BUNDLE_KEY: &str = "agentcastleHooks";

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportReport {
    pub added: usize,
    pub replaced: usize,
    pub skipped: usize,
    pub conflicts: Vec<String>,
}

fn script_path(dir: &Path, id: &str) -> PathBuf {
    dir.join("scripts").join(format!("{id}.ps1"))
}

fn read_script(dir: &Path, id: &str) -> Option<String> {
    std::fs::read_to_string(script_path(dir, id)).ok().map(|s| s.trim_start_matches('\u{feff}').to_string())
}

fn read_shared(path: &Path) -> Result<Value, String> {
    if std::fs::metadata(path).map_err(|e| e.to_string())?.len() > IMPORT_LIMIT {
        return Err("file too large".to_string());
    }
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| e.to_string())
}

fn draft_from_value(value: Value, path: &Path) -> Result<ExtraDraft, String> {
    let mut draft: ExtraDraft = serde_json::from_value(value).map_err(|e| e.to_string())?;
    if draft.id.is_empty() {
        draft.id = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    }
    if draft.action == "script" && draft.script.is_empty() && valid_id(&draft.id) {
        draft.script = path.parent().and_then(|d| read_script(d, &draft.id)).unwrap_or_default();
    }
    Ok(draft)
}

fn drafts_from_file(path: &Path) -> Result<Vec<ExtraDraft>, String> {
    let value = read_shared(path)?;
    if value.get(BUNDLE_KEY).is_none() {
        return Ok(vec![draft_from_value(value, path)?]);
    }
    let list = value.get("hooks").and_then(Value::as_array).ok_or_else(|| "no hooks in the file".to_string())?;
    if list.is_empty() || list.len() > IMPORT_COUNT {
        return Err(format!("hook count must be 1 to {IMPORT_COUNT}"));
    }
    list.iter()
        .map(|item| serde_json::from_value::<ExtraDraft>(item.clone()).map_err(|e| e.to_string()))
        .collect()
}

fn stored_draft(dir: &Path, file: &str) -> Result<ExtraDraft, String> {
    let plain = Path::new(file).file_name().is_some_and(|n| n == std::ffi::OsStr::new(file));
    if !plain || !file.ends_with(".json") {
        return Err("not a definition file name".to_string());
    }
    let path = dir.join(file);
    let draft = draft_from_value(read_shared(&path)?, &path)?;
    check_draft(&draft).map_err(|field| format!("{file}: {field}"))?;
    Ok(draft)
}

pub fn export_extra(dir: &Path, file: &str, target: &Path) -> Result<(), String> {
    let body = serde_json::to_string_pretty(&stored_draft(dir, file)?).map_err(|e| e.to_string())?;
    std::fs::write(target, body).map_err(|e| e.to_string())
}

pub fn export_bundle(dir: &Path, files: &[String], target: &Path) -> Result<usize, String> {
    if files.is_empty() {
        return Err("nothing selected".to_string());
    }
    let drafts = files.iter().map(|file| stored_draft(dir, file)).collect::<Result<Vec<_>, _>>()?;
    let bundle = json!({ BUNDLE_KEY: 1, "hooks": drafts });
    let body = serde_json::to_string_pretty(&bundle).map_err(|e| e.to_string())?;
    std::fs::write(target, body).map_err(|e| e.to_string())?;
    Ok(drafts.len())
}

pub fn import_extra(dir: &Path, source: &Path, existing: &str) -> Result<ImportReport, String> {
    let drafts = drafts_from_file(source)?;
    let mut seen = std::collections::HashSet::new();
    for draft in &drafts {
        check_draft(draft).map_err(|field| format!("{}: {field}", draft.id))?;
        if !seen.insert(draft.id.to_lowercase()) {
            return Err(format!("{}: twice in the file", draft.id));
        }
    }
    let exists = |id: &str| dir.join(format!("{id}.json")).exists();
    let mut report = ImportReport::default();
    if existing != "replace" && existing != "skip" {
        report.conflicts = drafts.iter().filter(|d| exists(&d.id)).map(|d| d.id.clone()).collect();
        if !report.conflicts.is_empty() {
            return Ok(report);
        }
    }
    let log = dir.parent().unwrap_or(dir).join("extra-log.txt");
    for draft in &drafts {
        let present = exists(&draft.id);
        if present && existing == "skip" {
            report.skipped += 1;
            continue;
        }
        write_definition(dir, draft, false, &log).map_err(|e| e.to_string())?;
        if present {
            report.replaced += 1;
        } else {
            report.added += 1;
        }
    }
    Ok(report)
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtraTest {
    pub code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
    pub ms: u64,
    pub timed_out: bool,
}

pub fn sample_event(d: &ExtraDraft, sample: &str) -> Value {
    json!({
        "hook_event_name": d.event,
        "session_id": "test",
        "cwd": "C:/",
        "tool_name": if d.matcher.trim().is_empty() { "Bash" } else { d.matcher.trim() },
        "tool_input": { "command": sample, "file_path": sample, "path": sample },
        "prompt": sample,
    })
}

pub fn test_extra(exe: &Path, d: &ExtraDraft, sample: &str) -> Result<ExtraTest, String> {
    use std::io::{Read, Write};
    use std::process::{Command, Stdio};
    check_draft(d)?;
    let nonce = SystemTime::now().duration_since(UNIX_EPOCH).map(|t| t.as_nanos()).unwrap_or(0);
    let dir = std::env::temp_dir().join(format!("agentcastle-test-{}-{nonce}", std::process::id()));
    let result = (|| -> Result<ExtraTest, String> {
        let def = write_definition(&dir, d, true, &dir.join("extra-log.txt")).map_err(|e| e.to_string())?;
        let mut command = Command::new(exe);
        command.arg(&def).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x0800_0000);
        }
        let started = std::time::Instant::now();
        let mut child = command.spawn().map_err(|e| format!("{}: {e}", exe.display()))?;
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(sample_event(d, sample).to_string().as_bytes());
        }
        let mut out = child.stdout.take();
        let mut err = child.stderr.take();
        let read_out = std::thread::spawn(move || {
            let mut text = String::new();
            if let Some(o) = out.as_mut() {
                let _ = o.read_to_string(&mut text);
            }
            text
        });
        let read_err = std::thread::spawn(move || {
            let mut text = String::new();
            if let Some(e) = err.as_mut() {
                let _ = e.read_to_string(&mut text);
            }
            text
        });
        let limit = Duration::from_secs(EXTRA_TIMEOUT_SECS);
        let mut timed_out = false;
        let status = loop {
            match child.try_wait().map_err(|e| e.to_string())? {
                Some(status) => break Some(status),
                None if started.elapsed() >= limit => {
                    let _ = child.kill();
                    let _ = child.wait();
                    timed_out = true;
                    break None;
                }
                None => std::thread::sleep(Duration::from_millis(25)),
            }
        };
        Ok(ExtraTest {
            code: status.and_then(|s| s.code()),
            stdout: read_out.join().unwrap_or_default(),
            stderr: read_err.join().unwrap_or_default(),
            ms: started.elapsed().as_millis() as u64,
            timed_out,
        })
    })();
    let _ = std::fs::remove_dir_all(&dir);
    result
}

pub fn memory_excludes(profile: Option<&Path>) -> Vec<String> {
    let Some(claude) = profile.map(|p| p.join(".claude").to_string_lossy().replace('\\', "/")) else {
        return Vec::new();
    };
    vec![format!("{claude}/CLAUDE.md"), format!("{claude}/rules/**")]
}

pub fn own_memory_only() -> Value {
    let profile = std::env::var_os("USERPROFILE").map(std::path::PathBuf::from);
    json!({ "claudeMdExcludes": memory_excludes(profile.as_deref()) })
}

pub fn write_settings(file: &Path, hook: &Path, events: &[&str]) -> std::io::Result<()> {
    let defs = file.parent().map(|d| d.join("hooks.d")).unwrap_or_default();
    write_session_settings(file, hook, events, &defs)
}

pub fn copy_extras(from: &Path, to: &Path) -> std::io::Result<bool> {
    if to.exists() || !from.is_dir() {
        return Ok(false);
    }
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_extras(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), target)?;
        }
    }
    Ok(true)
}

pub fn carried_settings(user: Option<&Path>, project: &Path) -> Value {
    let read = |path: &Path| -> Option<serde_json::Map<String, Value>> {
        serde_json::from_str::<Value>(&std::fs::read_to_string(path).ok()?).ok()?.as_object().cloned()
    };
    let mut carried = user.and_then(read).unwrap_or_default();
    for key in ["hooks", "enabledPlugins", "extraKnownMarketplaces", "disableAllHooks"] {
        carried.remove(key);
    }
    let mut value = Value::Object(carried);
    for file in ["settings.json", "settings.local.json"] {
        let Some(found) = read(&project.join(".claude").join(file)) else {
            continue;
        };
        for list in ["allow", "deny", "ask"] {
            let Some(rules) = found.get("permissions").and_then(|p| p.get(list)).and_then(Value::as_array) else {
                continue;
            };
            if !value["permissions"].is_object() {
                value["permissions"] = json!({});
            }
            if !value["permissions"][list].is_array() {
                value["permissions"][list] = json!([]);
            }
            if let Some(into) = value["permissions"][list].as_array_mut() {
                let fresh: Vec<Value> = rules.iter().filter(|rule| !into.contains(rule)).cloned().collect();
                into.extend(fresh);
            }
        }
    }
    value
}

pub fn write_session_settings(file: &Path, hook: &Path, events: &[&str], defs: &Path) -> std::io::Result<()> {
    write_carried(file, json!({}), Some((hook, events, defs)))
}

pub fn write_carried(file: &Path, carried: Value, ours: Option<(&Path, &[&str], &Path)>) -> std::io::Result<()> {
    let mut value = if carried.is_object() { carried } else { json!({}) };
    if let Some((hook, events, defs)) = ours {
        let mut with_hooks = settings_json(hook, events);
        add_extras(&mut with_hooks, hook, defs);
        value["hooks"] = with_hooks["hooks"].take();
    }
    let mut excludes = value["claudeMdExcludes"].as_array().cloned().unwrap_or_default();
    excludes.extend(own_memory_only()["claudeMdExcludes"].as_array().cloned().unwrap_or_default());
    value["claudeMdExcludes"] = Value::Array(excludes);
    if let Some(parent) = file.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let body = serde_json::to_string_pretty(&value).map_err(std::io::Error::other)?;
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
    book: Option<Arc<crate::history::Book>>,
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
            let book = book.clone();
            let approvals = Arc::clone(&approvals);
            tauri::async_runtime::spawn(async move {
                let (read, mut write) = tokio::io::split(client);
                let mut lines = BufReader::new(read).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    let Some(mut event) = parse_line(&line, now_ms()) else {
                        if book.as_ref().is_some_and(|b| b.hook(now_ms(), &line)) {
                            let _ = app.emit("history-changed", ());
                        }
                        continue;
                    };
                    if let Some(book) = &book {
                        event.chat = book.record(&event);
                    }
                    if let (Some(path), Some(entry)) = (log.as_deref(), session_line(&event)) {
                        append_line(path, &entry);
                    }
                    if let Some(state) = tracker.apply(&event) {
                        let _ = app.emit("tab-state", state);
                    }
                    let asks = event.name == "PermissionRequest";
                    let project = event.project.clone();
                    let shown = crate::history::label(project.as_deref(), event.chat);
                    let session = event.session.clone();
                    let asked = event.summary.clone().or_else(|| event.detail.clone()).unwrap_or_default();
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
                    approvals.hold(ask.clone(), shown);
                    let _ = app.emit("permission-ask", ask);
                    tokio::select! {
                        allow = decision => {
                            if let Ok(allow) = allow {
                                let reply: &[u8] = if allow { b"allow\n" } else { b"deny\n" };
                                let _ = write.write_all(reply).await;
                                let _ = write.flush().await;
                                if let (Some(book), Some(session)) = (&book, &session) {
                                    book.decision(now_ms(), session, project.clone(), allow, asked.clone());
                                }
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
    _book: Option<Arc<crate::history::Book>>,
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
    fn required_hooks_are_nine_default_on_catalog_events() {
        assert_eq!(REQUIRED.len(), 9);
        for name in REQUIRED {
            assert_eq!(default_on(name), Some(true), "{name}");
        }
        assert!(!is_required("PreCompact") && is_required("Stop"));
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
                chat: None,
                full: Some("ls".into()),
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
        assert_eq!(first_line("```\n\n## **Tamam**, bitti\nikinci").as_deref(), Some("Tamam, bitti"));
        assert_eq!(first_line("\n  "), None);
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
    fn carried_settings_keep_preferences_and_drop_hooks() {
        let dir = std::env::temp_dir().join(format!("agentcastle-carried-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join(".claude")).unwrap();
        let user = dir.join("user.json");
        std::fs::write(&user, r#"{"model":"opus","hooks":{"Stop":[]},"enabledPlugins":{"a":true},"permissions":{"allow":["Read"]}}"#).unwrap();
        std::fs::write(dir.join(".claude").join("settings.json"), r#"{"permissions":{"deny":["Bash(rm:*)"],"defaultMode":"bypassPermissions"},"hooks":{}}"#).unwrap();
        std::fs::write(dir.join(".claude").join("settings.local.json"), r#"{"permissions":{"allow":["Read","Edit"]}}"#).unwrap();
        let value = carried_settings(Some(&user), &dir);
        assert_eq!(value, json!({ "model": "opus", "permissions": { "allow": ["Read", "Edit"], "deny": ["Bash(rm:*)"] } }));

        let file = dir.join("out").join("s.json");
        write_carried(&file, value, None).unwrap();
        let written: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        assert!(written.get("hooks").is_none() && written["claudeMdExcludes"].is_array());
        std::fs::remove_dir_all(&dir).unwrap();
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
    fn a_packaged_install_copies_both_programs_beside_the_settings() {
        let root = std::env::temp_dir().join(format!("agentcastle-both-copied-{}", std::process::id()));
        let app = root.join("WindowsApps").join("pkg");
        std::fs::create_dir_all(&app).unwrap();
        std::fs::write(app.join(HOOK_EXE), b"h").unwrap();
        std::fs::write(app.join(EXTRA_EXE), b"e").unwrap();
        let conf = root.join("conf");
        let setup = prepare(Some(conf.clone()), Some(app.join("app.exe")));
        assert!(setup.hook_found && setup.extra_found && setup.error.is_none());
        assert_eq!(setup.hook, conf.join(HOOK_EXE));
        assert!(conf.join(EXTRA_EXE).is_file() && conf.join(HOOK_EXE).is_file());
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_missing_extra_program_is_reported_and_does_not_stop_the_core_hook() {
        let root = std::env::temp_dir().join(format!("agentcastle-noextra-{}", std::process::id()));
        let app = root.join("WindowsApps").join("pkg");
        std::fs::create_dir_all(&app).unwrap();
        std::fs::write(app.join(HOOK_EXE), b"h").unwrap();
        let setup = prepare(Some(root.join("conf")), Some(app.join("app.exe")));
        assert!(setup.hook_found && !setup.extra_found && setup.error.is_none());
        assert!(setup.settings_file.is_some());
        std::fs::remove_dir_all(&root).unwrap();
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
        let mut expected = settings_json(&copy, &crate::settings::HookSettings::default().active());
        expected["claudeMdExcludes"] = own_memory_only()["claudeMdExcludes"].take();
        assert_eq!(written, expected);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn old_extra_hooks_are_copied_once_with_their_scripts() {
        let root = std::env::temp_dir().join(format!("agentcastle-move-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (from, to) = (root.join("data").join("hooks.d"), root.join("Hooklar").join("hooks.d"));
        std::fs::create_dir_all(from.join("scripts")).unwrap();
        std::fs::write(from.join("a.json"), "a").unwrap();
        std::fs::write(from.join("scripts").join("a.ps1"), "s").unwrap();
        assert!(copy_extras(&from, &to).unwrap());
        assert_eq!(std::fs::read_to_string(to.join("scripts").join("a.ps1")).unwrap(), "s");
        assert!(from.join("a.json").is_file());
        std::fs::write(to.join("a.json"), "changed").unwrap();
        assert!(!copy_extras(&from, &to).unwrap());
        assert_eq!(std::fs::read_to_string(to.join("a.json")).unwrap(), "changed");
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn personal_instructions_are_excluded_from_sessions() {
        assert_eq!(
            memory_excludes(Some(Path::new(r"C:\ev\a"))),
            vec!["C:/ev/a/.claude/CLAUDE.md".to_string(), "C:/ev/a/.claude/rules/**".to_string()]
        );
        assert!(memory_excludes(None).is_empty());
    }

    #[test]
    fn extra_definitions_join_the_core_hook_and_bad_ones_are_skipped() {
        let dir = std::env::temp_dir().join(format!("agentcastle-extras-{}", std::process::id()));
        let defs = dir.join("hooks.d");
        std::fs::create_dir_all(&defs).unwrap();
        let hook = dir.join(HOOK_EXE);
        std::fs::write(&hook, b"").unwrap();
        std::fs::write(dir.join(EXTRA_EXE), b"").unwrap();
        std::fs::write(defs.join("a.json"), r#"{"event":"Stop","action":"log","file":"x.log"}"#).unwrap();
        std::fs::write(defs.join("b.json"), r#"{"event":"FileChanged","action":"log","file":"x.log"}"#).unwrap();
        std::fs::write(defs.join("f.json"), r#"{"event":"Stop","action":"jump"}"#).unwrap();
        std::fs::write(defs.join("g.json"), r#"{"event":"Stop","action":"block"}"#).unwrap();
        std::fs::write(defs.join("h.json"), r#"{"event":"Stop","action":"script"}"#).unwrap();
        std::fs::write(defs.join("i.json"), r#"{"event":"Stop","action":"log"}"#).unwrap();
        std::fs::write(defs.join("j.json"), r#"{"event":"Stop","action":"context"}"#).unwrap();
        std::fs::write(defs.join("k.json"), r#"{"id":"../k","event":"Stop","action":"log","file":"x.log"}"#).unwrap();
        std::fs::write(defs.join("c.json"), r#"{"event":"Stop","enabled":false}"#).unwrap();
        std::fs::write(defs.join("d.json"), r#"{"event":"WorktreeCreate"}"#).unwrap();
        std::fs::write(defs.join("e.json"), "kırık").unwrap();
        let mut value = settings_json(&hook, &["Stop"]);
        add_extras(&mut value, &hook, &defs);
        let stop = value["hooks"]["Stop"][0]["hooks"].as_array().unwrap();
        assert_eq!(stop.len(), 2);
        assert!(stop[0]["command"].as_str().unwrap().contains(HOOK_EXE));
        assert!(stop[1]["command"].as_str().unwrap().contains(EXTRA_EXE) && stop[1]["command"].as_str().unwrap().contains("a.json"));
        assert_eq!(value["hooks"]["FileChanged"][0]["hooks"].as_array().unwrap().len(), 1);
        assert!(value["hooks"].get("WorktreeCreate").is_none());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn extras_are_listed_with_their_state_and_can_be_switched() {
        let dir = std::env::temp_dir().join(format!("agentcastle-extras-list-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.json"), r#"{"id":"ilk","event":"Stop","action":"log","file":"x.log","description":"açıklama","text":"x"}"#).unwrap();
        std::fs::write(dir.join("b.json"), r#"{"event":"UserPromptSubmit","action":"context","text":"bağlam","enabled":false}"#).unwrap();
        std::fs::write(dir.join("c.json"), "kırık").unwrap();
        std::fs::write(dir.join("d.json"), r#"{"event":"Setup"}"#).unwrap();
        let list = list_extras(&dir);
        assert_eq!(list.len(), 4);
        assert_eq!((list[0].id.as_str(), list[0].description.as_str(), list[0].enabled), ("ilk", "açıklama", true));
        assert_eq!((list[1].id.as_str(), list[1].description.as_str(), list[1].enabled), ("b", "bağlam", false));
        assert!(list[2].error.is_some() && !list[2].enabled);
        assert!(list[3].error.as_deref().unwrap().contains("Setup"));
        std::fs::write(dir.join("e.json"), r#"{"event":"Stop","action":"block"}"#).unwrap();
        assert_eq!(list_extras(&dir)[4].error.as_deref(), Some("missing contains"));
        set_extra_enabled(&dir, "b.json", true).unwrap();
        set_extra_enabled(&dir, "a.json", false).unwrap();
        let list = list_extras(&dir);
        assert!(list[1].enabled && !list[0].enabled);
        assert!(set_extra_enabled(&dir, "..\\x.json", true).is_err());
        assert!(set_extra_enabled(&dir, "c.json", true).is_err());
        assert!(set_extra_enabled(&dir, "yok.json", true).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    fn draft(id: &str, action: &str) -> ExtraDraft {
        ExtraDraft {
            id: id.to_string(),
            event: "PreToolUse".to_string(),
            matcher: "Bash".to_string(),
            description: "d".to_string(),
            action: action.to_string(),
            text: "neden".to_string(),
            contains: "rm -rf".to_string(),
            script: "exit 0".to_string(),
            category: String::new(),
        }
    }

    #[test]
    fn drafts_are_checked_saved_listed_and_deleted() {
        let root = std::env::temp_dir().join(format!("agentcastle-draft-{}", std::process::id()));
        let dir = root.join("hooks.d");
        assert!(check_draft(&draft("a b", "block")).is_err());
        assert!(check_draft(&draft("../x", "block")).is_err());
        assert!(check_draft(&ExtraDraft { event: "Setup".into(), ..draft("a", "block") }).is_err());
        assert!(check_draft(&draft("a", "yok")).is_err());
        assert!(check_draft(&ExtraDraft { script: " ".into(), ..draft("a", "script") }).is_err());
        assert!(check_draft(&ExtraDraft { text: "".into(), ..draft("a", "context") }).is_err());
        save_extra(&dir, &draft("engel", "block"), false).unwrap();
        assert_eq!(save_extra(&dir, &draft("engel", "block"), false), Err("exists".to_string()));
        set_extra_enabled(&dir, "engel.json", false).unwrap();
        save_extra(&dir, &ExtraDraft { contains: "git push".into(), ..draft("engel", "block") }, true).unwrap();
        save_extra(&dir, &draft("betik", "script"), false).unwrap();
        let list = list_extras(&dir);
        assert_eq!(list.len(), 2);
        assert_eq!((list[1].id.as_str(), list[1].contains.as_str(), list[1].matcher.as_str(), list[1].enabled), ("engel", "git push", "Bash", false));
        assert_eq!(list[0].script, "exit 0");
        assert!(dir.join("scripts").join("betik.ps1").is_file());
        delete_extra(&dir, "betik.json").unwrap();
        assert!(!dir.join("scripts").join("betik.ps1").exists() && !dir.join("betik.json").exists());
        assert!(delete_extra(&dir, "..\\x.json").is_err());
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn the_sample_event_carries_the_text_as_command_file_path_and_prompt() {
        let event = sample_event(&draft("a", "block"), "C:/x/.env");
        assert_eq!(event["tool_input"]["command"], "C:/x/.env");
        assert_eq!(event["tool_input"]["file_path"], "C:/x/.env");
        assert_eq!(event["prompt"], "C:/x/.env");
        assert_eq!(event["tool_name"], "Bash");
        assert_eq!(event["hook_event_name"], "PreToolUse");
    }

    #[test]
    fn a_hook_travels_in_one_file_and_arrives_switched_off() {
        let root = std::env::temp_dir().join(format!("agentcastle-share-{}", std::process::id()));
        let from = root.join("from").join("hooks.d");
        let to = root.join("to").join("hooks.d");
        std::fs::create_dir_all(&root).unwrap();
        save_extra(&from, &ExtraDraft { category: "Benim".into(), ..draft("betik", "script") }, false).unwrap();
        let file = root.join("betik.json");
        export_extra(&from, "betik.json", &file).unwrap();
        assert!(std::fs::read_to_string(&file).unwrap().contains("exit 0"));
        assert_eq!(import_extra(&to, &file, "ask").unwrap().added, 1);
        let list = list_extras(&to);
        assert_eq!((list.len(), list[0].id.as_str(), list[0].enabled), (1, "betik", false));
        assert_eq!((list[0].script.as_str(), list[0].category.as_str()), ("exit 0", "Benim"));
        assert_eq!(import_extra(&to, &file, "ask").unwrap().conflicts, vec!["betik".to_string()]);
        set_extra_enabled(&to, "betik.json", true).unwrap();
        assert_eq!(import_extra(&to, &file, "skip").unwrap().skipped, 1);
        assert!(list_extras(&to)[0].enabled);
        assert_eq!(import_extra(&to, &file, "replace").unwrap().replaced, 1);
        assert!(!list_extras(&to)[0].enabled);
        assert_eq!(import_extra(&root.join("again").join("hooks.d"), &from.join("betik.json"), "ask").unwrap().added, 1);
        std::fs::write(&file, r#"{"id":"../x","event":"Stop","action":"log"}"#).unwrap();
        assert!(import_extra(&to, &file, "ask").is_err());
        std::fs::write(&file, "kırık").unwrap();
        assert!(import_extra(&to, &file, "ask").is_err());
        std::fs::write(&file, vec![b' '; IMPORT_LIMIT as usize + 1]).unwrap();
        assert_eq!(import_extra(&to, &file, "ask"), Err("file too large".to_string()));
        assert!(export_extra(&from, "..\\betik.json", &file).is_err());
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn several_hooks_travel_in_one_bundle_and_a_bad_one_stops_the_whole_import() {
        let root = std::env::temp_dir().join(format!("agentcastle-bundle-{}", std::process::id()));
        let from = root.join("from").join("hooks.d");
        let to = root.join("to").join("hooks.d");
        std::fs::create_dir_all(&root).unwrap();
        save_extra(&from, &draft("bir", "block"), false).unwrap();
        save_extra(&from, &draft("iki", "script"), false).unwrap();
        let file = root.join("hepsi.json");
        let files = vec!["bir.json".to_string(), "iki.json".to_string()];
        assert_eq!(export_bundle(&from, &files, &file), Ok(2));
        assert!(export_bundle(&from, &[], &file).is_err());
        save_extra(&to, &draft("iki", "block"), false).unwrap();
        let asked = import_extra(&to, &file, "ask").unwrap();
        assert_eq!((asked.added, asked.conflicts.len(), list_extras(&to).len()), (0, 1, 1));
        let skipped = import_extra(&to, &file, "skip").unwrap();
        assert_eq!((skipped.added, skipped.skipped), (1, 1));
        let replaced = import_extra(&to, &file, "replace").unwrap();
        assert_eq!((replaced.added, replaced.replaced), (0, 2));
        let broken = r#"{"agentcastleHooks":1,"hooks":[{"id":"yeni","event":"Stop","action":"log"},{"id":"../x","event":"Stop","action":"log"}]}"#;
        std::fs::write(&file, broken).unwrap();
        assert!(import_extra(&to, &file, "replace").is_err());
        assert!(!to.join("yeni.json").exists());
        std::fs::write(&file, r#"{"agentcastleHooks":1,"hooks":[]}"#).unwrap();
        assert!(import_extra(&to, &file, "ask").is_err());
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_matcher_gets_its_own_group_in_the_settings() {
        let dir = std::env::temp_dir().join(format!("agentcastle-matcher-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(EXTRA_EXE), b"").unwrap();
        let hook = dir.join(HOOK_EXE);
        let defs = dir.join("hooks.d");
        save_extra(&defs, &draft("engel", "block"), false).unwrap();
        let mut value = settings_json(&hook, &["PreToolUse"]);
        add_extras(&mut value, &hook, &defs);
        let groups = value["hooks"]["PreToolUse"].as_array().unwrap();
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[1]["matcher"], "Bash");
        assert!(groups[1]["hooks"][0]["command"].as_str().unwrap().contains("engel.json"));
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
        let mut expected = settings_json(&dir.join(HOOK_EXE), &crate::settings::HookSettings::default().active());
        expected["claudeMdExcludes"] = own_memory_only()["claudeMdExcludes"].take();
        assert_eq!(written, expected);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
