mod claude;
mod context;
mod hooks;
mod notify;
pub mod pipe;
mod projects;
mod pty;
mod screen;
mod settings;
mod state;

use claude::ClaudeInfo;
use hooks::{Approvals, HookSetup};
use state::Tracker;
use tauri::Emitter;
use projects::Project;
use pty::PtyManager;
use std::sync::{Arc, Mutex};
use serde::Serialize;
use settings::Settings;
use std::fs;
use std::path::{Path, PathBuf};
use tauri::Manager;

#[derive(Serialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
enum ProjectList {
    Ok { projects: Vec<Project> },
    NeedsVault,
    Error { message: String },
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SettingsView {
    settings: Settings,
    claude: ClaudeInfo,
    vault_ok: bool,
    root_ok: bool,
    file: String,
}

fn settings_path() -> Result<PathBuf, String> {
    settings::default_path().ok_or_else(|| "APPDATA is not set".to_string())
}

fn load_settings() -> Result<Settings, String> {
    let path = settings_path()?;
    settings::load(&path).map_err(|e| format!("{}: {}", path.display(), e))
}

fn vault_ok(s: &Settings) -> bool {
    s.project_map().is_some_and(|m| m.is_file())
}

fn root_ok(s: &Settings) -> bool {
    s.root_dir.as_deref().is_some_and(Path::is_dir)
}

fn view(settings: Settings) -> Result<SettingsView, String> {
    Ok(SettingsView {
        claude: claude::inspect(settings.claude_path.as_deref()),
        vault_ok: vault_ok(&settings),
        root_ok: root_ok(&settings),
        file: settings_path()?.display().to_string(),
        settings,
    })
}

fn clean(path: Option<PathBuf>) -> Option<PathBuf> {
    path.map(|p| PathBuf::from(p.to_string_lossy().trim().trim_matches('"')))
        .filter(|p| !p.as_os_str().is_empty())
}

#[tauri::command]
fn list_projects() -> ProjectList {
    let settings = match load_settings() {
        Ok(s) => s,
        Err(message) => return ProjectList::Error { message },
    };
    let Some(map) = settings.project_map() else {
        return ProjectList::NeedsVault;
    };
    match fs::read_to_string(&map) {
        Ok(text) => ProjectList::Ok { projects: projects::parse_projects(&text) },
        Err(e) => ProjectList::Error { message: format!("{}: {}", map.display(), e) },
    }
}

#[tauri::command]
async fn get_settings() -> Result<SettingsView, String> {
    view(load_settings()?)
}

#[tauri::command]
async fn save_settings(settings: Settings) -> Result<SettingsView, String> {
    let settings = Settings {
        claude_path: clean(settings.claude_path),
        vault_dir: clean(settings.vault_dir),
        root_dir: clean(settings.root_dir),
        language: settings::clean_language(settings.language),
        notifications: settings.notifications.cleaned(),
        terminal: settings.terminal.cleaned(),
        hooks: settings.hooks.cleaned(),
        session: settings::SessionSettings { mode: settings.session.mode, custom: clean(settings.session.custom) },
    };
    let path = settings_path()?;
    settings::save(&path, &settings).map_err(|e| format!("{}: {}", path.display(), e))?;
    view(settings)
}

fn session_dir(s: &Settings, code: Option<&Path>) -> Result<PathBuf, String> {
    let chosen = match s.session.mode {
        settings::SessionDirMode::Project => code.map(Path::to_path_buf),
        settings::SessionDirMode::Custom => s.session.custom.clone(),
        settings::SessionDirMode::Vault => None,
    };
    chosen
        .filter(|p| p.is_dir())
        .or_else(|| s.vault_dir.as_deref().and_then(Path::parent).filter(|p| p.is_dir()).map(Path::to_path_buf))
        .or_else(|| s.root_dir.clone().filter(|p| p.is_dir()))
        .or_else(|| std::env::var_os("USERPROFILE").map(PathBuf::from))
        .ok_or_else(|| "no session directory".to_string())
}

#[tauri::command]
async fn pty_spawn(
    app: tauri::AppHandle,
    manager: tauri::State<'_, Arc<PtyManager>>,
    hooks: tauri::State<'_, HookSetup>,
    cols: u16,
    rows: u16,
    tab: String,
    project: Option<String>,
) -> Result<u32, String> {
    let settings = load_settings()?;
    let program = claude::locate(settings.claude_path.as_deref()).ok_or_else(|| claude::NOT_FOUND.to_string())?;
    let mut env = vec![
        ("AGENTCASTLE_TAB".to_string(), tab),
        ("AGENTCASTLE_PIPE".to_string(), hooks.pipe.clone()),
    ];
    if let Some(p) = project {
        env.extend(context::project_env(&settings, &p));
        env.push(("AGENTCASTLE_PROJECT".to_string(), p));
    }
    let code = env.iter().find(|(k, _)| k == "AGENTCASTLE_CODE").map(|(_, v)| PathBuf::from(v));
    let cwd = session_dir(&settings, code.as_deref())?;
    let args = match &hooks.settings_file {
        Some(file) if settings.hooks.enabled => {
            let _ = hooks::write_settings(file, &hooks.hook, &settings.hooks.active());
            vec!["--settings".into(), file.clone().into_os_string()]
        }
        _ => Vec::new(),
    };
    manager.spawn(app, &program, &args, &cwd, &env, cols, rows)
}

#[tauri::command]
fn tab_interrupt(app: tauri::AppHandle, tracker: tauri::State<'_, Arc<Tracker>>, tab: String) {
    if let Some(state) = tracker.interrupt(&tab, hooks::now_ms()) {
        let _ = app.emit("tab-state", state);
    }
}

#[tauri::command]
fn permission_decide(approvals: tauri::State<'_, Arc<Approvals>>, id: u64, allow: bool) -> bool {
    approvals.decide(id, allow)
}

#[tauri::command]
fn permission_screen(
    app: tauri::AppHandle,
    approvals: tauri::State<'_, Arc<Approvals>>,
    id: u64,
    lines: Vec<String>,
    last: bool,
) -> Option<String> {
    let reason = screen::reason_from_screen(&lines);
    if reason.is_none() && !last {
        return None;
    }
    let (mut ask, project) = approvals.take_open(id)?;
    ask.reason = reason.clone();
    let _ = app.emit("permission-reason", &ask);
    if !notify::window_focused(&app) {
        notify::permission(&app, approvals.inner(), project.as_deref(), &ask);
    }
    Some(reason.unwrap_or_default())
}

#[tauri::command]
fn notify_turn(app: tauri::AppHandle, tab: String, project: Option<String>, kind: notify::Turn, force: bool) -> bool {
    if !notify::turn_enabled(kind) {
        return true;
    }
    if !force && notify::window_focused(&app) {
        return false;
    }
    notify::turn(&app, &tab, project.as_deref(), kind);
    true
}

#[tauri::command]
fn notify_texts(store: tauri::State<'_, notify::TextStore>, texts: notify::Texts) {
    store.set(texts);
}

#[tauri::command]
fn notify_clear(app: tauri::AppHandle, tab: String) {
    notify::clear(&app, &tab);
}

#[tauri::command]
fn hook_info(hooks: tauri::State<'_, HookSetup>, status: tauri::State<'_, hooks::PipeStatus>) -> HookSetup {
    let mut setup = hooks.inner().clone();
    if let Some(error) = status.lock().ok().and_then(|s| s.clone()) {
        setup.error = Some(error);
    }
    setup
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct HookCatalogEntry {
    name: &'static str,
    default_on: bool,
    locked: bool,
}

#[tauri::command]
fn hook_catalog() -> Vec<HookCatalogEntry> {
    let open = hooks::CATALOG.iter().map(|(name, on)| HookCatalogEntry { name, default_on: *on, locked: false });
    let locked = hooks::LOCKED.iter().map(|name| HookCatalogEntry { name, default_on: false, locked: true });
    open.chain(locked).collect()
}

#[tauri::command]
fn windows_build() -> Option<u32> {
    #[cfg(windows)]
    {
        let text = windows::System::Profile::AnalyticsInfo::VersionInfo().ok()?.DeviceFamilyVersion().ok()?;
        build_from_family_version(&text.to_string())
    }
    #[cfg(not(windows))]
    None
}

fn build_from_family_version(text: &str) -> Option<u32> {
    let v: u64 = text.trim().parse().ok()?;
    Some(((v >> 16) & 0xFFFF) as u32).filter(|b| *b > 0)
}

#[tauri::command]
fn pty_write(manager: tauri::State<'_, Arc<PtyManager>>, id: u32, data: String) -> Result<(), String> {
    manager.write(id, &data)
}

#[tauri::command]
fn pty_resize(manager: tauri::State<'_, Arc<PtyManager>>, id: u32, cols: u16, rows: u16) -> Result<(), String> {
    manager.resize(id, cols, rows)
}

#[tauri::command]
fn pty_close(manager: tauri::State<'_, Arc<PtyManager>>, id: u32) -> Result<(), String> {
    manager.close(id)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let manager = Arc::new(PtyManager::default());
    let on_exit = Arc::clone(&manager);
    let data_dir = settings::default_path().and_then(|p| p.parent().map(Path::to_path_buf));
    let session_log = data_dir.as_ref().map(|d| d.join("sessions.jsonl"));
    let hooks = hooks::prepare(data_dir, std::env::current_exe().ok());
    let tracker = Arc::new(Tracker::default());
    let serve_tracker = Arc::clone(&tracker);
    let approvals = Arc::new(Approvals::default());
    let serve_approvals = Arc::clone(&approvals);
    let pipe_status: hooks::PipeStatus = Arc::new(Mutex::new(None));
    let serve_status = Arc::clone(&pipe_status);
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(manager)
        .manage(hooks)
        .manage(tracker)
        .manage(approvals)
        .manage(pipe_status)
        .manage(notify::TextStore::default())
        .setup(move |app| {
            let pipe = app.state::<HookSetup>().pipe.clone();
            hooks::serve(
                app.handle().clone(),
                pipe,
                serve_tracker.clone(),
                serve_approvals.clone(),
                session_log.clone(),
                serve_status.clone(),
            );
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            list_projects,
            get_settings,
            save_settings,
            pty_spawn,
            hook_info,
            windows_build,
            hook_catalog,
            tab_interrupt,
            permission_decide,
            permission_screen,
            notify_turn,
            notify_texts,
            notify_clear,
            pty_write,
            pty_resize,
            pty_close
        ])
        .build(tauri::generate_context!())
        .expect("error while building AgentCastle")
        .run(move |_, event| {
            if let tauri::RunEvent::Exit = event {
                on_exit.close_all();
            }
        });
}

#[cfg(test)]
mod tests {
    use super::{build_from_family_version, session_dir};
    use crate::settings::{SessionDirMode, SessionSettings, Settings};
    use std::path::PathBuf;

    #[test]
    fn session_dir_follows_the_mode_and_falls_back_to_the_vault_parent() {
        let base = std::env::temp_dir().join(format!("agentcastle-session-{}", std::process::id()));
        let (vault, code, custom) = (base.join("notes").join("vault"), base.join("code"), base.join("custom"));
        for d in [&vault, &code, &custom] {
            std::fs::create_dir_all(d).unwrap();
        }
        let with = |mode, custom: Option<PathBuf>| Settings {
            vault_dir: Some(vault.clone()),
            session: SessionSettings { mode, custom },
            ..Default::default()
        };
        let parent = base.join("notes");
        assert_eq!(session_dir(&with(SessionDirMode::Vault, None), Some(&code)).unwrap(), parent);
        assert_eq!(session_dir(&with(SessionDirMode::Project, None), Some(&code)).unwrap(), code);
        assert_eq!(session_dir(&with(SessionDirMode::Project, None), None).unwrap(), parent);
        assert_eq!(session_dir(&with(SessionDirMode::Custom, Some(custom.clone())), None).unwrap(), custom);
        assert_eq!(session_dir(&with(SessionDirMode::Custom, Some(base.join("missing"))), None).unwrap(), parent);
        assert_eq!(session_dir(&with(SessionDirMode::Custom, None), None).unwrap(), parent);
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn build_number_is_the_third_16_bit_field() {
        let v: u64 = (10 << 48) | (26300 << 16) | 1;
        assert_eq!(build_from_family_version(&v.to_string()), Some(26300));
        assert_eq!(build_from_family_version("not a number"), None);
        assert_eq!(build_from_family_version("0"), None);
    }
}
