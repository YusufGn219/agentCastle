mod claude;
mod clipboard;
mod context;
mod guard;
mod history;
mod home;
mod hookchat;
mod hooks;
mod kits;
mod menu;
mod notify;
mod personal;
pub mod pipe;
mod projects;
mod pty;
mod screen;
mod settings;
mod state;

use claude::ClaudeInfo;
use home::Home;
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
    Error { message: String },
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SettingsView {
    settings: Settings,
    claude: ClaudeInfo,
    home: String,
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

fn app_home() -> Result<Home, String> {
    home::home_from(std::env::var_os(settings::DATA_DIR_ENV), std::env::var_os("USERPROFILE"))
        .map(|root| Home { root })
        .ok_or_else(|| "USERPROFILE is not set".to_string())
}

fn ready_home(english: bool) -> Result<Home, String> {
    let home = app_home()?;
    home.ensure(english).map_err(|e| format!("{}: {}", home.root.display(), e))?;
    if let Some(old) = settings_path()?.parent().map(|d| d.join("hooks.d")) {
        let new = home.hooks().join("hooks.d");
        hooks::copy_extras(&old, &new).map_err(|e| format!("{}: {e}", new.display()))?;
    }
    Ok(home)
}

fn root_ok(s: &Settings) -> bool {
    s.root_dir.as_deref().is_some_and(Path::is_dir)
}

fn view(settings: Settings) -> Result<SettingsView, String> {
    Ok(SettingsView {
        claude: claude::inspect(settings.claude_path.as_deref()),
        home: app_home()?.root.display().to_string(),
        root_ok: root_ok(&settings),
        file: settings_path()?.display().to_string(),
        settings,
    })
}

fn clean(path: Option<PathBuf>) -> Option<PathBuf> {
    path.map(|p| PathBuf::from(p.to_string_lossy().trim().trim_matches('"')))
        .filter(|p| !p.as_os_str().is_empty())
}

fn read_projects(home: &Home, today: &str) -> Result<Vec<Project>, String> {
    let vault = home.vault();
    let mut list = projects::refresh(&vault, today)?;
    projects::mark_missing(&home.root, &mut list);
    projects::sync_table(&vault, &list).map_err(|e| format!("{}: {e}", home.project_map().display()))?;
    Ok(list)
}

#[tauri::command]
fn list_projects(today: String, language: String) -> ProjectList {
    match ready_home(language == "en").and_then(|home| read_projects(&home, &today)) {
        Ok(projects) => ProjectList::Ok { projects },
        Err(message) => ProjectList::Error { message },
    }
}

#[tauri::command]
fn create_project(name: String, with_code: bool, today: String, language: String) -> Result<ProjectList, String> {
    let home = ready_home(language == "en")?;
    let root = home.code_root(load_settings()?.root_dir.as_deref());
    let new = projects::NewProject { home: &home.root, code_root: &root, name: &name, with_code, today: &today };
    projects::create(&home.vault(), &new)?;
    Ok(ProjectList::Ok { projects: read_projects(&home, &today)? })
}

#[tauri::command]
fn touch_project(name: String, today: String, language: String) -> Result<ProjectList, String> {
    let home = ready_home(language == "en")?;
    projects::touch(&home.vault(), &name, &today)?;
    Ok(ProjectList::Ok { projects: read_projects(&home, &today)? })
}

#[derive(Serialize)]
struct ProjectMenu {
    resume: Option<String>,
    code: bool,
}

fn find_project(home: &Home, name: &str) -> Result<Project, String> {
    let vault = home.vault();
    let list = projects::load(&vault).map_err(|e| format!("{}: {e}", vault.display()))?;
    list.into_iter().find(|p| p.name == name).ok_or_else(|| "not-found".to_string())
}

#[tauri::command]
fn project_menu(name: String, language: String) -> Result<ProjectMenu, String> {
    let home = ready_home(language == "en")?;
    let project = find_project(&home, &name)?;
    let log = fs::read_to_string(settings_path()?.with_file_name("sessions.jsonl")).unwrap_or_default();
    Ok(ProjectMenu {
        resume: menu::transcripts().and_then(|root| menu::last_session(&log, &name, &root)),
        code: project.code_dir.is_some_and(|dir| home.root.join(dir).is_dir()),
    })
}

#[tauri::command]
fn project_open(name: String, target: String, language: String) -> Result<(), String> {
    let home = ready_home(language == "en")?;
    let project = find_project(&home, &name)?;
    let (path, found) = match target.as_str() {
        "code" => {
            let path = home.root.join(project.code_dir.ok_or_else(|| "not-found".to_string())?);
            let found = path.is_dir();
            (path, found)
        }
        "card" => {
            let card = project.card.ok_or_else(|| "not-found".to_string())?;
            let path = home.vault().join(format!("{card}.md"));
            let found = path.is_file();
            (path, found)
        }
        _ => return Err("target".to_string()),
    };
    if !found {
        return Err(format!("{}: not-found", path.display()));
    }
    let path: PathBuf = path.components().collect();
    let program = if target == "card" { "notepad" } else { "explorer" };
    std::process::Command::new(program).arg(&path).spawn().map(|_| ()).map_err(|e| format!("{}: {e}", path.display()))
}

struct ChatBook(Option<Arc<history::Book>>);

#[tauri::command]
fn history_list(book: tauri::State<'_, ChatBook>, limit: usize) -> Result<Vec<history::Row>, String> {
    let book = book.0.clone().ok_or_else(|| "not-found".to_string())?;
    let transcripts = menu::transcripts();
    let mut known = std::collections::HashMap::new();
    let rows = book.rows(limit.min(2000));
    Ok(rows
        .into_iter()
        .map(|(entry, chat)| {
            let resumable = *known.entry(entry.session.clone()).or_insert_with(|| {
                menu::is_session_id(&entry.session)
                    && transcripts.as_ref().is_some_and(|root| menu::has_transcript(root, &entry.session))
            });
            history::Row { entry, chat, resumable }
        })
        .collect())
}

#[derive(Serialize)]
struct ChatNumbers {
    own: Option<u32>,
    used: Vec<u32>,
}

#[tauri::command]
fn chat_numbers(book: tauri::State<'_, ChatBook>, project: Option<String>, session: Option<String>) -> ChatNumbers {
    let (own, used) = book.0.as_ref().map_or_else(Default::default, |b| b.numbers(project.as_deref(), session.as_deref()));
    ChatNumbers { own, used }
}

#[tauri::command]
fn clipboard_text() -> String {
    clipboard::read_text().unwrap_or_default()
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
    };
    let path = settings_path()?;
    settings::save(&path, &settings).map_err(|e| format!("{}: {}", path.display(), e))?;
    view(settings)
}

fn protected_paths(hook: &Path) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    if let Some(data) = settings_path().ok().and_then(|p| p.parent().map(Path::to_path_buf)) {
        paths.push(data);
    }
    paths.push(hook.to_path_buf());
    paths.push(hook.with_file_name(hooks::EXTRA_EXE));
    if let Some(home) = std::env::var_os("USERPROFILE").map(PathBuf::from) {
        paths.push(home.join(".claude").join("settings.json"));
        paths.push(home.join(".claude").join("settings.local.json"));
    }
    paths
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
    resume: Option<String>,
    chat: Option<u32>,
    language: String,
) -> Result<u32, String> {
    if let (Some(book), Some(n)) = (&app.state::<ChatBook>().0, chat) {
        book.reserve(&tab, n);
    }
    let settings = load_settings()?;
    let program = claude::locate(settings.claude_path.as_deref()).ok_or_else(|| claude::NOT_FOUND.to_string())?;
    let settings_name: String = tab.chars().filter(char::is_ascii_alphanumeric).collect();
    let mut env = vec![
        ("AGENTCASTLE_TAB".to_string(), tab),
        ("AGENTCASTLE_PIPE".to_string(), hooks.pipe.clone()),
        (guard::ENV_LANG.to_string(), language),
    ];
    let home = ready_home(env.iter().any(|(k, v)| k == guard::ENV_LANG && v == "en"))?;
    let root = home.code_root(settings.root_dir.as_deref());
    env.push(("AGENTCASTLE_HOME".to_string(), home.root.display().to_string()));
    env.push(("AGENTCASTLE_VAULT".to_string(), home.vault().display().to_string()));
    env.push(("AGENTCASTLE_ROOT".to_string(), root.display().to_string()));
    if let Some(p) = project {
        env.extend(context::project_env(&home.root, &home.vault(), &p));
        env.push(("AGENTCASTLE_PROJECT".to_string(), p));
    }
    let english = env.iter().any(|(k, v)| k == guard::ENV_LANG && v == "en");
    let cwd = env.iter().find(|(k, _)| k == "AGENTCASTLE_CODE").map_or_else(|| home.root.clone(), |(_, v)| PathBuf::from(v));
    let memory = settings_path()?.with_file_name("session-memory.md");
    let plugin = memory.with_file_name("plugin");
    home.session_memory(english)
        .and_then(|text| fs::write(&memory, text))
        .and_then(|_| kits::write_plugin(&home.kit_folders(), &plugin))
        .map_err(|e| format!("{}: {e}", home.root.display()))?;
    if settings.hooks.enabled && settings.hooks.guard {
        let mut protected = protected_paths(&hooks.hook);
        protected.extend([home.hooks(), home.archive(), home.agents(), home.skills()]);
        env.push((guard::ENV_ON.to_string(), "1".to_string()));
        env.push((guard::ENV_PATHS.to_string(), guard::encode(&protected)));
    }
    let mut args: Vec<std::ffi::OsString> = Vec::new();
    args.extend(["--setting-sources".into(), "".into()]);
    if let Some(id) = resume.filter(|id| menu::is_session_id(id)) {
        args.extend(["--resume".into(), id.into()]);
    }
    args.extend(["--append-system-prompt-file".into(), memory.into_os_string()]);
    args.extend(["--plugin-dir".into(), plugin.into_os_string()]);
    if cwd != home.root {
        args.extend(["--add-dir".into(), home.root.clone().into_os_string()]);
    } else if !root.starts_with(&home.root) {
        args.extend(["--add-dir".into(), root.into_os_string()]);
    }
    let user = if settings::sandboxed() {
        settings_path().ok().map(|p| p.with_file_name("user-settings.json"))
    } else {
        menu::claude_dir().map(|d| d.join("settings.json"))
    };
    let file = settings_path()?.with_file_name("session-settings").join(format!("{settings_name}.json"));
    let defs = home.hooks().join("hooks.d");
    let events = settings.hooks.active();
    let ours = settings.hooks.enabled.then(|| (hooks.hook.as_path(), events.as_slice(), defs.as_path()));
    hooks::write_carried(&file, hooks::carried_settings(user.as_deref(), &cwd), ours)
        .map_err(|e| format!("{}: {e}", file.display()))?;
    args.extend(["--settings".into(), file.into_os_string()]);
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
    required: bool,
}

#[tauri::command]
fn hook_catalog() -> Vec<HookCatalogEntry> {
    let open = hooks::CATALOG.iter().map(|(name, on)| HookCatalogEntry {
        name,
        default_on: *on,
        locked: false,
        required: hooks::is_required(name),
    });
    let locked = hooks::LOCKED.iter().map(|name| HookCatalogEntry { name, default_on: false, locked: true, required: false });
    open.chain(locked).filter(|e| hooks::OPTIONAL_HOOKS || e.required).collect()
}

fn extras_dir() -> Result<PathBuf, String> {
    Ok(ready_home(false)?.hooks().join("hooks.d"))
}

#[tauri::command]
fn extra_hooks() -> Vec<hooks::ExtraInfo> {
    extras_dir().map(|d| hooks::list_extras(&d)).unwrap_or_default()
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct PersonalView {
    hooks: Vec<personal::PersonalHook>,
    active: bool,
    file: String,
}

fn personal_paths() -> Result<personal::Paths, String> {
    let data = settings_path()?.parent().map(Path::to_path_buf).ok_or_else(|| "no data folder".to_string())?;
    let settings = if settings::sandboxed() {
        data.join("claude-settings.json")
    } else {
        std::env::var_os("USERPROFILE")
            .map(|h| PathBuf::from(h).join(".claude").join("settings.json"))
            .ok_or_else(|| "USERPROFILE is not set".to_string())?
    };
    Ok(personal::Paths { settings, parked: data.join("personal-off.json"), backups: data.join("claude-settings-backups") })
}

fn personal_view(paths: &personal::Paths) -> PersonalView {
    PersonalView {
        hooks: personal::list(paths),
        active: !settings::sandboxed(),
        file: paths.settings.to_string_lossy().into_owned(),
    }
}

#[tauri::command]
fn personal_hooks() -> Result<PersonalView, String> {
    Ok(personal_view(&personal_paths()?))
}

#[tauri::command]
fn personal_hook_set(key: String, enabled: bool) -> Result<PersonalView, String> {
    let paths = personal_paths()?;
    personal::set(&paths, &key, enabled)?;
    Ok(personal_view(&paths))
}

#[tauri::command]
fn extra_events() -> Vec<&'static str> {
    hooks::extra_events()
}

#[tauri::command]
fn extra_hook_save(draft: hooks::ExtraDraft, overwrite: bool) -> Result<Vec<hooks::ExtraInfo>, String> {
    let dir = extras_dir()?;
    hooks::save_extra(&dir, &draft, overwrite)?;
    Ok(hooks::list_extras(&dir))
}

#[tauri::command]
fn extra_hook_delete(file: String) -> Result<Vec<hooks::ExtraInfo>, String> {
    let dir = extras_dir()?;
    hooks::delete_extra(&dir, &file).map_err(|e| format!("{file}: {e}"))?;
    Ok(hooks::list_extras(&dir))
}

#[tauri::command]
async fn extra_hook_test(
    hooks: tauri::State<'_, HookSetup>,
    draft: hooks::ExtraDraft,
    sample: String,
) -> Result<hooks::ExtraTest, String> {
    let exe = hooks.hook.with_file_name(hooks::EXTRA_EXE);
    if !exe.is_file() {
        return Err(format!("{}: not found", exe.display()));
    }
    tauri::async_runtime::spawn_blocking(move || hooks::test_extra(&exe, &draft, &sample))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn hook_chat_send(
    session: String,
    message: String,
    resume: bool,
    language: String,
) -> Result<hookchat::ChatReply, String> {
    let settings = load_settings()?;
    let program = claude::locate(settings.claude_path.as_deref()).ok_or_else(|| claude::NOT_FOUND.to_string())?;
    let cwd = settings_path()?.parent().map(|d| d.join("hookchat")).ok_or_else(|| "no data folder".to_string())?;
    tauri::async_runtime::spawn_blocking(move || hookchat::send(&program, &cwd, &session, resume, &message, &language))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
fn extra_hook_export(file: String, target: PathBuf) -> Result<(), String> {
    hooks::export_extra(&extras_dir()?, &file, &target)
}

#[tauri::command]
fn extra_hook_export_many(files: Vec<String>, target: PathBuf) -> Result<usize, String> {
    hooks::export_bundle(&extras_dir()?, &files, &target)
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct Imported {
    report: hooks::ImportReport,
    hooks: Vec<hooks::ExtraInfo>,
}

#[tauri::command]
fn extra_hook_import(source: PathBuf, existing: String) -> Result<Imported, String> {
    let dir = extras_dir()?;
    let report = hooks::import_extra(&dir, &source, &existing)?;
    Ok(Imported { report, hooks: hooks::list_extras(&dir) })
}

#[tauri::command]
fn extra_hook_set(file: String, enabled: bool) -> Result<Vec<hooks::ExtraInfo>, String> {
    let dir = extras_dir()?;
    hooks::set_extra_enabled(&dir, &file, enabled).map_err(|e| format!("{file}: {e}"))?;
    Ok(hooks::list_extras(&dir))
}

fn read_kits(home: &Home) -> Result<kits::Kits, String> {
    kits::list(&home.kit_folders()).map_err(|e| format!("{}: {e}", home.root.display()))
}

#[tauri::command]
fn kits_list(language: String) -> Result<kits::Kits, String> {
    read_kits(&ready_home(language == "en")?)
}

#[tauri::command]
fn kit_add(kind: String, name: String, description: String, body: String, language: String) -> Result<kits::Kits, String> {
    let home = ready_home(language == "en")?;
    kits::add(&home.kit_folders(), kits::Kind::parse(&kind)?, &name, &description, &body)?;
    read_kits(&home)
}

#[tauri::command]
fn kit_import(kind: String, source: PathBuf, language: String) -> Result<kits::Kits, String> {
    let home = ready_home(language == "en")?;
    kits::import(&home.kit_folders(), kits::Kind::parse(&kind)?, &source)?;
    read_kits(&home)
}

#[tauri::command]
fn kit_remove(kind: String, id: String, language: String) -> Result<kits::Kits, String> {
    let home = ready_home(language == "en")?;
    kits::remove(&home.kit_folders(), kits::Kind::parse(&kind)?, &id, hooks::now_ms())?;
    read_kits(&home)
}

#[tauri::command]
async fn kit_chat_send(
    kind: String,
    session: String,
    message: String,
    resume: bool,
    language: String,
) -> Result<hookchat::KitReply, String> {
    let settings = load_settings()?;
    let program = claude::locate(settings.claude_path.as_deref()).ok_or_else(|| claude::NOT_FOUND.to_string())?;
    let cwd = settings_path()?.parent().map(|d| d.join("hookchat")).ok_or_else(|| "no data folder".to_string())?;
    let kind = kits::Kind::parse(&kind)?;
    tauri::async_runtime::spawn_blocking(move || {
        hookchat::send_kit(&program, &cwd, &session, resume, &message, kind, &language)
    })
    .await
    .map_err(|e| e.to_string())?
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
    let book = data_dir.clone().map(|dir| Arc::new(history::Book::new(dir)));
    let serve_book = book.clone();
    if let Some(dir) = &data_dir {
        let _ = fs::remove_dir_all(dir.join("session-settings"));
    }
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
        .manage(ChatBook(book))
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
                serve_book.clone(),
                serve_status.clone(),
            );
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            list_projects,
            create_project,
            touch_project,
            history_list,
            clipboard_text,
            chat_numbers,
            project_menu,
            project_open,
            kits_list,
            kit_chat_send,
            kit_add,
            kit_import,
            kit_remove,
            get_settings,
            save_settings,
            pty_spawn,
            hook_info,
            extra_hooks,
            extra_hook_set,
            extra_hook_export,
            extra_hook_import,
            extra_hook_export_many,
            extra_events,
            personal_hooks,
            personal_hook_set,
            extra_hook_save,
            extra_hook_delete,
            extra_hook_test,
            hook_chat_send,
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
    use super::build_from_family_version;

    #[test]
    fn build_number_is_the_third_16_bit_field() {
        let v: u64 = (10 << 48) | (26300 << 16) | 1;
        assert_eq!(build_from_family_version(&v.to_string()), Some(26300));
        assert_eq!(build_from_family_version("not a number"), None);
        assert_eq!(build_from_family_version("0"), None);
    }
}
