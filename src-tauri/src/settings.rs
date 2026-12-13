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
    pub guard: bool,
    pub events: BTreeMap<String, bool>,
}

impl Default for HookSettings {
    fn default() -> Self {
        HookSettings { enabled: true, guard: true, events: BTreeMap::new() }
    }
}

impl HookSettings {
    pub fn cleaned(self) -> Self {
        let events = self
            .events
            .into_iter()
            .filter(|(name, on)| !crate::hooks::is_required(name) && crate::hooks::default_on(name).is_some_and(|d| d != *on))
            .collect();
        HookSettings { enabled: self.enabled, guard: self.guard, events }
    }

    pub fn active(&self) -> Vec<&'static str> {
        self.active_with(crate::hooks::OPTIONAL_HOOKS)
    }

    pub fn active_with(&self, optional: bool) -> Vec<&'static str> {
        if !self.enabled {
            return Vec::new();
        }
        crate::hooks::CATALOG
            .iter()
            .filter(|(name, on)| {
                crate::hooks::is_required(name) || (optional && self.events.get(*name).copied().unwrap_or(*on))
            })
            .map(|(name, _)| *name)
            .collect()
    }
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
}

pub fn clean_language(language: Option<String>) -> Option<String> {
    language.filter(|l| l == "tr" || l == "en")
}

pub const DATA_DIR_ENV: &str = "AGENTCASTLE_DATA_DIR";

pub fn data_dir_from(sandbox: Option<std::ffi::OsString>, appdata: Option<std::ffi::OsString>) -> Option<PathBuf> {
    match sandbox.filter(|v| !v.is_empty()) {
        Some(dir) => Some(PathBuf::from(dir)),
        None => appdata.map(|d| PathBuf::from(d).join("agentcastle")),
    }
}

pub fn sandboxed() -> bool {
    std::env::var_os(DATA_DIR_ENV).is_some_and(|v| !v.is_empty())
}

pub fn default_path() -> Option<PathBuf> {
    data_dir_from(std::env::var_os(DATA_DIR_ENV), std::env::var_os("APPDATA")).map(|d| d.join("settings.json"))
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
            hooks: HookSettings { enabled: false, guard: true, events: BTreeMap::from([("StopFailure".to_string(), false)]) },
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
        fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[test]
    fn hook_defaults_register_the_default_on_events_only() {
        let active = HookSettings::default().active_with(true);
        let expected: Vec<&str> = crate::hooks::CATALOG.iter().filter(|(_, on)| *on).map(|(n, _)| *n).collect();
        assert_eq!(active, expected);
        assert!(active.contains(&"PermissionRequest") && active.contains(&"StopFailure"));
        assert!(!active.contains(&"FileChanged"));
        for locked in crate::hooks::LOCKED {
            assert!(!active.contains(&locked));
        }
    }

    #[test]
    fn data_dir_follows_the_sandbox_variable_and_falls_back_to_appdata() {
        let os = |s: &str| Some(std::ffi::OsString::from(s));
        assert_eq!(data_dir_from(os("D:\\test\\data"), os("C:\\a")), Some(PathBuf::from("D:\\test\\data")));
        assert_eq!(data_dir_from(os(""), os("C:\\a")), Some(PathBuf::from("C:\\a").join("agentcastle")));
        assert_eq!(data_dir_from(None, os("C:\\a")), Some(PathBuf::from("C:\\a").join("agentcastle")));
        assert_eq!(data_dir_from(None, None), None);
    }

    #[test]
    fn required_hooks_stay_active_whatever_the_choices() {
        let mut h = HookSettings::default();
        for name in crate::hooks::REQUIRED {
            h.events.insert(name.into(), false);
        }
        h.events.insert("PreCompact".into(), false);
        let active = h.active_with(true);
        for name in crate::hooks::REQUIRED {
            assert!(active.contains(&name), "{name}");
        }
        assert!(!active.contains(&"PreCompact"));
        let cleaned = h.cleaned();
        assert_eq!(cleaned.events, BTreeMap::from([("PreCompact".to_string(), false)]));
    }

    #[test]
    fn hook_choices_override_defaults_and_master_switch_turns_all_off() {
        let mut h = HookSettings::default();
        h.events.insert("PreCompact".into(), false);
        h.events.insert("FileChanged".into(), true);
        let active = h.active_with(true);
        assert!(!active.contains(&"PreCompact"));
        assert!(active.contains(&"FileChanged"));
        h.enabled = false;
        assert!(h.active_with(true).is_empty());
    }

    #[test]
    fn only_required_hooks_run_while_optional_ones_are_off() {
        let mut h = HookSettings::default();
        h.events.insert("FileChanged".into(), true);
        let mut active = h.active_with(false);
        active.sort();
        let mut required: Vec<&str> = crate::hooks::REQUIRED.to_vec();
        required.sort();
        assert_eq!(active, required);
    }

    #[test]
    fn hook_cleaning_drops_unknown_locked_and_default_entries() {
        let h = HookSettings {
            enabled: true,
            guard: true,
            events: BTreeMap::from([
                ("PreCompact".to_string(), false),
                ("Stop2".to_string(), true),
                ("WorktreeCreate".to_string(), true),
                ("PreToolUse".to_string(), true),
            ]),
        }
        .cleaned();
        assert_eq!(h.events, BTreeMap::from([("PreCompact".to_string(), false)]));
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
}
