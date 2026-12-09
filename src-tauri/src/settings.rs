use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

pub const SOUNDS: [&str; 6] = ["none", "default", "mail", "sms", "reminder", "im"];
pub const DELAYS: [u32; 3] = [10, 20, 60];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct KindSetting {
    pub enabled: bool,
    pub sound: String,
}

impl KindSetting {
    fn new(sound: &str) -> Self {
        KindSetting { enabled: true, sound: sound.to_string() }
    }
}

impl Default for KindSetting {
    fn default() -> Self {
        KindSetting::new("default")
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Notifications {
    pub sound_on: bool,
    pub ask: KindSetting,
    pub your_turn: KindSetting,
    pub error: KindSetting,
    pub delay_seconds: u32,
    pub hide_details: bool,
}

impl Default for Notifications {
    fn default() -> Self {
        Notifications {
            sound_on: true,
            ask: KindSetting::new("reminder"),
            your_turn: KindSetting::new("default"),
            error: KindSetting::new("default"),
            delay_seconds: 20,
            hide_details: false,
        }
    }
}

impl Notifications {
    pub fn cleaned(self) -> Self {
        let kind = |k: KindSetting, fallback: &str| KindSetting {
            enabled: k.enabled,
            sound: if SOUNDS.contains(&k.sound.as_str()) { k.sound } else { fallback.to_string() },
        };
        Notifications {
            sound_on: self.sound_on,
            ask: kind(self.ask, "reminder"),
            your_turn: kind(self.your_turn, "default"),
            error: kind(self.error, "default"),
            delay_seconds: if DELAYS.contains(&self.delay_seconds) { self.delay_seconds } else { 20 },
            hide_details: self.hide_details,
        }
    }
}

pub const FONT_SIZES: std::ops::RangeInclusive<u32> = 10..=24;
pub const DEFAULT_FONT_SIZE: u32 = 14;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TerminalSettings {
    pub font_size: u32,
    pub composer: bool,
}

impl Default for TerminalSettings {
    fn default() -> Self {
        TerminalSettings { font_size: DEFAULT_FONT_SIZE, composer: false }
    }
}

impl TerminalSettings {
    pub fn cleaned(self) -> Self {
        TerminalSettings {
            font_size: self.font_size.clamp(*FONT_SIZES.start(), *FONT_SIZES.end()),
            composer: self.composer,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct HookSettings {
    pub enabled: bool,
    pub events: BTreeMap<String, bool>,
}

impl Default for HookSettings {
    fn default() -> Self {
        HookSettings { enabled: true, events: BTreeMap::new() }
    }
}

impl HookSettings {
    pub fn cleaned(self) -> Self {
        let events = self
            .events
            .into_iter()
            .filter(|(name, on)| crate::hooks::default_on(name).is_some_and(|d| d != *on))
            .collect();
        HookSettings { enabled: self.enabled, events }
    }

    pub fn active(&self) -> Vec<&'static str> {
        if !self.enabled {
            return Vec::new();
        }
        crate::hooks::CATALOG
            .iter()
            .filter(|(name, on)| self.events.get(*name).copied().unwrap_or(*on))
            .map(|(name, _)| *name)
            .collect()
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SessionDirMode {
    Project,
    Custom,
    #[default]
    #[serde(other)]
    Vault,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SessionSettings {
    pub mode: SessionDirMode,
    pub custom: Option<PathBuf>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub claude_path: Option<PathBuf>,
    pub vault_dir: Option<PathBuf>,
    pub root_dir: Option<PathBuf>,
    pub language: Option<String>,
    pub notifications: Notifications,
    pub terminal: TerminalSettings,
    pub hooks: HookSettings,
    pub session: SessionSettings,
}

pub fn clean_language(language: Option<String>) -> Option<String> {
    language.filter(|l| l == "tr" || l == "en")
}

impl Settings {
    pub fn project_map(&self) -> Option<PathBuf> {
        self.vault_dir.as_ref().map(|v| v.join("memory.md"))
    }
}

pub fn default_path() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|d| PathBuf::from(d).join("agentcastle").join("settings.json"))
}

pub fn load(path: &Path) -> io::Result<Settings> {
    match fs::read_to_string(path) {
        Ok(text) => serde_json::from_str(&text).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Settings::default()),
        Err(e) => Err(e),
    }
}

pub fn save(path: &Path, settings: &Settings) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let text = serde_json::to_string_pretty(settings).map_err(io::Error::other)?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, text)?;
    fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_file(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("agentcastle-test-{}-{}", name, std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir.join("settings.json")
    }

    #[test]
    fn missing_file_gives_defaults() {
        let path = temp_file("missing");
        assert_eq!(load(&path).unwrap(), Settings::default());
    }

    #[test]
    fn save_then_load_round_trips() {
        let path = temp_file("roundtrip");
        let settings = Settings {
            claude_path: Some(PathBuf::from("D:\\tools\\claude.exe")),
            vault_dir: Some(PathBuf::from("D:\\notes\\vault")),
            root_dir: Some(PathBuf::from("D:\\work")),
            language: Some("en".to_string()),
            notifications: Notifications { sound_on: false, delay_seconds: 60, hide_details: true, ..Default::default() },
            terminal: TerminalSettings { font_size: 18, composer: false },
            hooks: HookSettings { enabled: false, events: BTreeMap::from([("StopFailure".to_string(), false)]) },
            session: SessionSettings { mode: SessionDirMode::Custom, custom: Some(PathBuf::from("D:\\work\\x")) },
        };
        save(&path, &settings).unwrap();
        assert_eq!(load(&path).unwrap(), settings);
        fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[test]
    fn unknown_and_missing_keys_are_tolerated() {
        let path = temp_file("partial");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, r#"{"vaultDir":"D:\\notes","extra":1}"#).unwrap();
        let settings = load(&path).unwrap();
        assert_eq!(settings.vault_dir, Some(PathBuf::from("D:\\notes")));
        assert_eq!(settings.claude_path, None);
        assert_eq!(settings.language, None);
        assert_eq!(settings.notifications, Notifications::default());
        assert_eq!(settings.terminal, TerminalSettings::default());
        assert_eq!(settings.hooks, HookSettings::default());
        assert_eq!(settings.session, SessionSettings::default());
        assert_eq!(settings.session.mode, SessionDirMode::Vault);
        fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[test]
    fn session_mode_reads_known_values_and_unknown_as_vault() {
        let s: SessionSettings = serde_json::from_str(r#"{"mode":"project"}"#).unwrap();
        assert_eq!(s.mode, SessionDirMode::Project);
        let s: SessionSettings = serde_json::from_str(r#"{"mode":"custom","custom":"D:\\x"}"#).unwrap();
        assert_eq!((s.mode, s.custom), (SessionDirMode::Custom, Some(PathBuf::from("D:\\x"))));
        let s: SessionSettings = serde_json::from_str(r#"{"mode":"somewhere"}"#).unwrap();
        assert_eq!(s.mode, SessionDirMode::Vault);
    }

    #[test]
    fn hook_defaults_register_the_default_on_events_only() {
        let active = HookSettings::default().active();
        let expected: Vec<&str> = crate::hooks::CATALOG.iter().filter(|(_, on)| *on).map(|(n, _)| *n).collect();
        assert_eq!(active, expected);
        assert!(active.contains(&"PermissionRequest") && active.contains(&"StopFailure"));
        assert!(!active.contains(&"FileChanged"));
        for locked in crate::hooks::LOCKED {
            assert!(!active.contains(&locked));
        }
    }

    #[test]
    fn hook_choices_override_defaults_and_master_switch_turns_all_off() {
        let mut h = HookSettings::default();
        h.events.insert("Stop".into(), false);
        h.events.insert("FileChanged".into(), true);
        let active = h.active();
        assert!(!active.contains(&"Stop"));
        assert!(active.contains(&"FileChanged"));
        h.enabled = false;
        assert!(h.active().is_empty());
    }

    #[test]
    fn hook_cleaning_drops_unknown_locked_and_default_entries() {
        let h = HookSettings {
            enabled: true,
            events: BTreeMap::from([
                ("Stop".to_string(), false),
                ("Stop2".to_string(), true),
                ("WorktreeCreate".to_string(), true),
                ("PreToolUse".to_string(), true),
            ]),
        }
        .cleaned();
        assert_eq!(h.events, BTreeMap::from([("Stop".to_string(), false)]));
        assert!(!h.active().contains(&"WorktreeCreate"));
    }

    #[test]
    fn terminal_defaults_and_font_size_is_kept_in_range() {
        let t = TerminalSettings::default();
        assert_eq!((t.font_size, t.composer), (14, false));
        let small = TerminalSettings { font_size: 3, composer: false }.cleaned();
        assert_eq!((small.font_size, small.composer), (10, false));
        assert_eq!(TerminalSettings { font_size: 99, composer: true }.cleaned().font_size, 24);
        assert_eq!(TerminalSettings { font_size: 16, composer: true }.cleaned().font_size, 16);
    }

    #[test]
    fn notification_defaults_are_loud_for_approval_and_wait_twenty_seconds() {
        let n = Notifications::default();
        assert!(n.sound_on && n.ask.enabled && n.your_turn.enabled && n.error.enabled);
        assert_eq!((n.ask.sound.as_str(), n.your_turn.sound.as_str(), n.error.sound.as_str()), ("reminder", "default", "default"));
        assert_eq!((n.delay_seconds, n.hide_details), (20, false));
    }

    #[test]
    fn partial_notification_block_keeps_other_defaults() {
        let n: Notifications = serde_json::from_str(r#"{"ask":{"enabled":false},"delaySeconds":10}"#).unwrap();
        assert!(!n.ask.enabled);
        assert_eq!(n.ask.sound, "default");
        assert_eq!(n.delay_seconds, 10);
        assert!(n.sound_on);
    }

    #[test]
    fn cleaning_replaces_unknown_sounds_and_delays() {
        let mut n = Notifications::default();
        n.ask.sound = "klaxon".into();
        n.error.sound = "none".into();
        n.delay_seconds = 7;
        let n = n.cleaned();
        assert_eq!(n.ask.sound, "reminder");
        assert_eq!(n.error.sound, "none");
        assert_eq!(n.delay_seconds, 20);
    }

    #[test]
    fn only_known_languages_are_kept() {
        assert_eq!(clean_language(Some("tr".into())), Some("tr".into()));
        assert_eq!(clean_language(Some("en".into())), Some("en".into()));
        assert_eq!(clean_language(Some("system".into())), None);
        assert_eq!(clean_language(Some("de".into())), None);
        assert_eq!(clean_language(None), None);
    }

    #[test]
    fn broken_json_is_an_error_not_defaults() {
        let path = temp_file("broken");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "{ not json").unwrap();
        assert!(load(&path).is_err());
        fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[test]
    fn project_map_is_inside_vault() {
        let settings = Settings { vault_dir: Some(PathBuf::from("D:\\v")), ..Default::default() };
        assert_eq!(settings.project_map(), Some(PathBuf::from("D:\\v").join("memory.md")));
    }
}
