use crate::hooks::{Approvals, PermissionAsk};
use crate::settings::{self, KindSetting, Notifications};
use serde::Deserialize;
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, Manager};

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Texts {
    pub ask_title: String,
    pub approve: String,
    pub deny: String,
    pub focus_tab: String,
    pub no_project: String,
    pub your_turn: String,
    pub your_turn_body: String,
    pub error: String,
    pub error_body: String,
}

impl Default for Texts {
    fn default() -> Self {
        Texts {
            ask_title: "Needs approval".into(),
            approve: "Approve".into(),
            deny: "Deny".into(),
            focus_tab: "Go to tab".into(),
            no_project: "No project".into(),
            your_turn: "Your turn".into(),
            your_turn_body: "The answer is ready and waiting for your message".into(),
            error: "Error".into(),
            error_body: "The session closed with an error".into(),
        }
    }
}

#[derive(Default)]
pub struct TextStore(Mutex<Texts>);

impl TextStore {
    pub fn get(&self) -> Texts {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn set(&self, texts: Texts) {
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) = texts;
    }
}

#[derive(Debug, PartialEq)]
pub enum Action {
    Allow,
    Deny,
    Focus,
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Turn {
    YourTurn,
    Error,
}

pub fn action(argument: Option<&str>) -> Action {
    match argument {
        Some("allow") => Action::Allow,
        Some("deny") => Action::Deny,
        _ => Action::Focus,
    }
}

fn name<'a>(project: Option<&'a str>, texts: &'a Texts) -> &'a str {
    project.unwrap_or(&texts.no_project)
}

pub fn ask_texts(project: Option<&str>, ask: &PermissionAsk, texts: &Texts, hide_details: bool) -> (String, String) {
    let title = format!("{} · {}", name(project, texts), texts.ask_title);
    let tool = ask.tool.as_deref().unwrap_or("?");
    let body = match ask.summary.as_deref() {
        Some(summary) if !hide_details => format!("{tool}: {summary}"),
        _ => tool.to_string(),
    };
    (title, body)
}

pub fn sound_src(name: &str) -> Option<&'static str> {
    match name {
        "default" => Some("ms-winsoundevent:Notification.Default"),
        "mail" => Some("ms-winsoundevent:Notification.Mail"),
        "sms" => Some("ms-winsoundevent:Notification.SMS"),
        "reminder" => Some("ms-winsoundevent:Notification.Reminder"),
        "im" => Some("ms-winsoundevent:Notification.IM"),
        _ => None,
    }
}

pub fn sound_for(options: &Notifications, kind: &KindSetting) -> Option<&'static str> {
    if options.sound_on { sound_src(&kind.sound) } else { None }
}

fn turn_setting(options: &Notifications, turn: Turn) -> &KindSetting {
    match turn {
        Turn::YourTurn => &options.your_turn,
        Turn::Error => &options.error,
    }
}

pub fn options() -> Notifications {
    settings::default_path()
        .and_then(|path| settings::load(&path).ok())
        .map(|s| s.notifications.cleaned())
        .unwrap_or_default()
}

pub fn turn_enabled(turn: Turn) -> bool {
    turn_setting(&options(), turn).enabled
}

pub fn turn_texts(project: Option<&str>, turn: Turn, texts: &Texts) -> (String, String) {
    let (state, body) = match turn {
        Turn::YourTurn => (&texts.your_turn, &texts.your_turn_body),
        Turn::Error => (&texts.error, &texts.error_body),
    };
    (format!("{} · {}", name(project, texts), state), body.clone())
}

fn current(app: &AppHandle) -> Texts {
    app.try_state::<TextStore>().map(|s| s.get()).unwrap_or_default()
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

pub fn toast_xml(lines: &[&str], buttons: &[(&str, &str)], sound: Option<&str>) -> String {
    let audio = match sound {
        Some(src) => format!(r#"<audio src="{}"/>"#, escape(src)),
        None => r#"<audio silent="true"/>"#.to_string(),
    };
    let texts: String = lines
        .iter()
        .filter(|l| !l.is_empty())
        .map(|l| format!("<text>{}</text>", escape(l)))
        .collect();
    let actions: String = buttons
        .iter()
        .map(|(label, argument)| format!(r#"<action content="{}" arguments="{}"/>"#, escape(label), escape(argument)))
        .collect();
    format!(
        r#"<toast launch="focus"><visual><binding template="ToastGeneric">{texts}</binding></visual>{audio}<actions>{actions}</actions></toast>"#
    )
}

pub fn window_focused(app: &AppHandle) -> bool {
    app.get_webview_window("main").is_some_and(|w| {
        w.is_focused().unwrap_or(false) && w.is_visible().unwrap_or(false) && !w.is_minimized().unwrap_or(true)
    })
}

pub fn focus_tab(app: &AppHandle, tab: &str) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
    let _ = app.emit("focus-tab", tab.to_string());
}

#[cfg(windows)]
mod win {
    use windows::core::{IInspectable, Interface, HSTRING};
    use windows::Data::Xml::Dom::XmlDocument;
    use windows::Foundation::TypedEventHandler;
    use windows::UI::Notifications::{ToastActivatedEventArgs, ToastNotification, ToastNotificationManager};

    const POWERSHELL_APP_ID: &str = "{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\\WindowsPowerShell\\v1.0\\powershell.exe";
    const GROUP: &str = "agentcastle";
    const PACKAGE_APP: &str = "App";

    pub fn app_id(identifier: &str) -> String {
        if let Some(id) = package_app_id() {
            return id;
        }
        if cfg!(debug_assertions) { POWERSHELL_APP_ID.to_string() } else { identifier.to_string() }
    }

    fn package_app_id() -> Option<String> {
        let family = windows::ApplicationModel::Package::Current().ok()?.Id().ok()?.FamilyName().ok()?;
        Some(format!("{family}!{PACKAGE_APP}"))
    }

    fn argument(args: &Option<IInspectable>) -> Option<String> {
        let args = args.as_ref()?.cast::<ToastActivatedEventArgs>().ok()?;
        let text = args.Arguments().ok()?.to_string();
        (!text.is_empty()).then_some(text)
    }

    pub fn show<F>(app_id: &str, tag: &str, xml: &str, on_click: F) -> windows::core::Result<()>
    where
        F: Fn(Option<String>) + Send + 'static,
    {
        let doc = XmlDocument::new()?;
        doc.LoadXml(&HSTRING::from(xml))?;
        let toast = ToastNotification::CreateToastNotification(&doc)?;
        toast.SetTag(&HSTRING::from(tag))?;
        toast.SetGroup(&HSTRING::from(GROUP))?;
        toast.Activated(&TypedEventHandler::new(move |_, args| {
            on_click(argument(&args));
            Ok(())
        }))?;
        let result = ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(app_id))?.Show(&toast);
        std::thread::sleep(std::time::Duration::from_millis(10));
        result
    }

    pub fn remove(app_id: &str, tag: &str) -> windows::core::Result<()> {
        ToastNotificationManager::History()?.RemoveGroupedTagWithId(
            &HSTRING::from(tag),
            &HSTRING::from(GROUP),
            &HSTRING::from(app_id),
        )
    }
}

#[cfg(windows)]
pub fn permission(app: &AppHandle, approvals: &Arc<Approvals>, project: Option<&str>, ask: &PermissionAsk) {
    let options = options();
    if !options.ask.enabled {
        return;
    }
    let texts = current(app);
    let (title, body) = ask_texts(project, ask, &texts, options.hide_details);
    let reason = if options.hide_details { "" } else { ask.reason.as_deref().unwrap_or("") };
    let xml = toast_xml(
        &[&title, &body, reason],
        &[(&texts.approve, "allow"), (&texts.deny, "deny"), (&texts.focus_tab, "focus")],
        sound_for(&options, &options.ask),
    );
    let app_id = win::app_id(&app.config().identifier);
    let app = app.clone();
    let approvals = Arc::clone(approvals);
    let id = ask.id;
    let tab = ask.tab.clone();
    let _ = win::show(&app_id, &ask.tab, &xml, move |argument| match action(argument.as_deref()) {
        Action::Allow => {
            approvals.decide(id, true);
        }
        Action::Deny => {
            approvals.decide(id, false);
        }
        Action::Focus => focus_tab(&app, &tab),
    });
}

#[cfg(windows)]
pub fn turn(app: &AppHandle, tab: &str, project: Option<&str>, turn: Turn) {
    let options = options();
    let setting = turn_setting(&options, turn);
    if !setting.enabled {
        return;
    }
    let texts = current(app);
    let (title, body) = turn_texts(project, turn, &texts);
    let xml = toast_xml(&[&title, &body], &[(&texts.focus_tab, "focus")], sound_for(&options, setting));
    let app_id = win::app_id(&app.config().identifier);
    let app = app.clone();
    let target = tab.to_string();
    let _ = win::show(&app_id, tab, &xml, move |_| focus_tab(&app, &target));
}

#[cfg(windows)]
pub fn clear(app: &AppHandle, tab: &str) {
    let _ = win::remove(&win::app_id(&app.config().identifier), tab);
}

#[cfg(not(windows))]
pub fn permission(_app: &AppHandle, _approvals: &Arc<Approvals>, _project: Option<&str>, _ask: &PermissionAsk) {}

#[cfg(not(windows))]
pub fn turn(_app: &AppHandle, _tab: &str, _project: Option<&str>, _turn: Turn) {}

#[cfg(not(windows))]
pub fn clear(_app: &AppHandle, _tab: &str) {}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask(tool: Option<&str>, summary: Option<&str>) -> PermissionAsk {
        PermissionAsk { id: 1, tab: "t".into(), tool: tool.map(Into::into), summary: summary.map(Into::into), reason: None }
    }

    #[test]
    fn buttons_map_to_actions_and_body_click_focuses() {
        assert_eq!(action(Some("allow")), Action::Allow);
        assert_eq!(action(Some("deny")), Action::Deny);
        assert_eq!(action(Some("focus")), Action::Focus);
        assert_eq!(action(None), Action::Focus);
        assert_eq!(action(Some("other")), Action::Focus);
    }

    fn turkish() -> Texts {
        serde_json::from_str(
            r#"{"askTitle":"Onay istiyor","approve":"Onayla","deny":"Reddet","focusTab":"Sekmeye git",
                "noProject":"Projesiz oturum","yourTurn":"Sıra sizde","yourTurnBody":"Cevap hazır",
                "error":"Hata","errorBody":"Oturum hatayla kapandı"}"#,
        )
        .unwrap()
    }

    #[test]
    fn ask_texts_name_project_tool_and_what_it_does() {
        let tr = turkish();
        assert_eq!(
            ask_texts(Some("Tryess"), &ask(Some("Bash"), Some("git push")), &tr, false),
            ("Tryess · Onay istiyor".to_string(), "Bash: git push".to_string())
        );
        assert_eq!(ask_texts(None, &ask(None, None), &tr, false), ("Projesiz oturum · Onay istiyor".to_string(), "?".to_string()));
    }

    #[test]
    fn hidden_details_keep_only_the_tool_name() {
        let tr = turkish();
        assert_eq!(
            ask_texts(Some("Tryess"), &ask(Some("Bash"), Some("git push origin main")), &tr, true),
            ("Tryess · Onay istiyor".to_string(), "Bash".to_string())
        );
    }

    #[test]
    fn sound_names_map_to_windows_sound_events() {
        assert_eq!(sound_src("reminder"), Some("ms-winsoundevent:Notification.Reminder"));
        assert_eq!(sound_src("default"), Some("ms-winsoundevent:Notification.Default"));
        assert_eq!(sound_src("mail"), Some("ms-winsoundevent:Notification.Mail"));
        assert_eq!(sound_src("sms"), Some("ms-winsoundevent:Notification.SMS"));
        assert_eq!(sound_src("im"), Some("ms-winsoundevent:Notification.IM"));
        assert_eq!(sound_src("none"), None);
        assert_eq!(sound_src("klaxon"), None);
    }

    #[test]
    fn master_switch_silences_every_kind() {
        let mut options = Notifications::default();
        assert_eq!(sound_for(&options, &options.ask), Some("ms-winsoundevent:Notification.Reminder"));
        assert_eq!(sound_for(&options, &options.error), Some("ms-winsoundevent:Notification.Default"));
        options.sound_on = false;
        assert_eq!(sound_for(&options, &options.ask), None);
    }

    #[test]
    fn turn_texts_follow_the_given_language() {
        let tr = turkish();
        assert_eq!(turn_texts(Some("Tryess"), Turn::YourTurn, &tr), ("Tryess · Sıra sizde".to_string(), "Cevap hazır".to_string()));
        assert_eq!(turn_texts(None, Turn::Error, &tr).0, "Projesiz oturum · Hata");
        assert_eq!(turn_texts(None, Turn::YourTurn, &Texts::default()).0, "No project · Your turn");
    }

    #[test]
    fn store_starts_in_english_and_takes_new_texts() {
        let store = TextStore::default();
        assert_eq!(store.get().approve, "Approve");
        store.set(turkish());
        assert_eq!(store.get().approve, "Onayla");
    }

    #[test]
    fn turn_kind_reads_frontend_names() {
        assert_eq!(serde_json::from_str::<Turn>("\"yourTurn\"").unwrap(), Turn::YourTurn);
        assert_eq!(serde_json::from_str::<Turn>("\"error\"").unwrap(), Turn::Error);
    }

    #[test]
    fn toast_xml_escapes_text_and_skips_empty_lines() {
        let xml = toast_xml(&["a & b", "", "<x> \"q\""], &[("Onayla", "allow")], None);
        assert!(xml.contains("<text>a &amp; b</text><text>&lt;x&gt; &quot;q&quot;</text></binding>"));
        assert!(xml.contains(r#"<action content="Onayla" arguments="allow"/>"#));
        assert!(xml.starts_with(r#"<toast launch="focus">"#));
        assert_eq!(xml.matches("<text>").count(), 2);
    }

    #[test]
    fn toast_audio_is_silent_or_a_sound_event() {
        assert!(toast_xml(&["a"], &[], None).contains(r#"<audio silent="true"/>"#));
        let loud = toast_xml(&["a"], &[], Some("ms-winsoundevent:Notification.Mail"));
        assert!(loud.contains(r#"<audio src="ms-winsoundevent:Notification.Mail"/>"#));
        assert!(!loud.contains("silent"));
    }
}
