use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PersonalHook {
    pub key: String,
    pub event: String,
    pub matcher: String,
    pub command: String,
    pub kind: String,
    pub enabled: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Parked {
    event: String,
    group: Value,
    handler: Value,
    group_index: usize,
    handler_index: usize,
}

pub struct Paths {
    pub settings: PathBuf,
    pub parked: PathBuf,
    pub backups: PathBuf,
}

struct Style {
    bom: bool,
    crlf: bool,
    newline: bool,
}

fn matcher_of(group: &Value) -> &str {
    group.get("matcher").and_then(Value::as_str).unwrap_or("")
}

fn key_of(event: &str, matcher: &str, handler: &Value) -> String {
    json!([event, matcher, handler]).to_string()
}

fn describe(event: &str, matcher: &str, handler: &Value, enabled: bool) -> PersonalHook {
    let command = ["command", "url", "prompt"]
        .iter()
        .find_map(|key| handler.get(*key).and_then(Value::as_str))
        .unwrap_or("")
        .to_string();
    PersonalHook {
        key: key_of(event, matcher, handler),
        event: event.to_string(),
        matcher: matcher.to_string(),
        command,
        kind: handler.get("type").and_then(Value::as_str).unwrap_or("command").to_string(),
        enabled,
    }
}

fn read_settings(file: &Path) -> Result<(Value, Style), String> {
    let text = std::fs::read_to_string(file).map_err(|e| format!("{}: {e}", file.display()))?;
    let body = text.strip_prefix('\u{feff}').unwrap_or(&text);
    let style = Style { bom: body.len() != text.len(), crlf: body.contains("\r\n"), newline: body.ends_with('\n') };
    let value: Value = serde_json::from_str(body).map_err(|e| format!("{}: {e}", file.display()))?;
    if !value.is_object() {
        return Err(format!("{}: not a JSON object", file.display()));
    }
    Ok((value, style))
}

fn replace_file(file: &Path, body: &str) -> Result<(), String> {
    let tmp = file.with_extension("agentcastle-tmp");
    std::fs::write(&tmp, body).map_err(|e| format!("{}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, file).map_err(|e| format!("{}: {e}", file.display()))
}

fn write_settings(paths: &Paths, value: &Value, style: &Style) -> Result<(), String> {
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).map(|t| t.as_nanos()).unwrap_or(0);
    std::fs::create_dir_all(&paths.backups).map_err(|e| format!("{}: {e}", paths.backups.display()))?;
    let backup = paths.backups.join(format!("settings-{stamp}.json"));
    std::fs::copy(&paths.settings, &backup).map_err(|e| format!("{}: {e}", backup.display()))?;
    let mut body = serde_json::to_string_pretty(value).map_err(|e| e.to_string())?;
    if style.newline {
        body.push('\n');
    }
    if style.crlf {
        body = body.replace('\n', "\r\n");
    }
    if style.bom {
        body.insert(0, '\u{feff}');
    }
    let linked = std::fs::symlink_metadata(&paths.settings).is_ok_and(|m| m.file_type().is_symlink());
    let target = if linked {
        std::fs::canonicalize(&paths.settings).map_err(|e| e.to_string())?
    } else {
        paths.settings.clone()
    };
    replace_file(&target, &body)
}

fn load_parked(file: &Path) -> Result<Vec<Parked>, String> {
    match std::fs::read_to_string(file) {
        Ok(text) => serde_json::from_str(&text).map_err(|e| format!("{}: {e}", file.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(format!("{}: {e}", file.display())),
    }
}

fn save_parked(file: &Path, list: &[Parked]) -> Result<(), String> {
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    replace_file(file, &serde_json::to_string_pretty(list).map_err(|e| e.to_string())?)
}

fn active(root: &Value) -> Vec<(String, usize, usize, PersonalHook)> {
    let mut found = Vec::new();
    let Some(events) = root.get("hooks").and_then(Value::as_object) else {
        return found;
    };
    for (event, groups) in events {
        for (g, group) in groups.as_array().into_iter().flatten().enumerate() {
            for (h, handler) in group.get("hooks").and_then(Value::as_array).into_iter().flatten().enumerate() {
                found.push((event.clone(), g, h, describe(event, matcher_of(group), handler, true)));
            }
        }
    }
    found
}

pub fn list(paths: &Paths) -> Vec<PersonalHook> {
    let mut hooks: Vec<PersonalHook> = read_settings(&paths.settings)
        .map(|(root, _)| active(&root).into_iter().map(|(_, _, _, hook)| hook).collect())
        .unwrap_or_default();
    for parked in load_parked(&paths.parked).unwrap_or_default() {
        let hook = describe(&parked.event, matcher_of(&parked.group), &parked.handler, false);
        if !hooks.iter().any(|h| h.key == hook.key) {
            hooks.push(hook);
        }
    }
    hooks.sort_by(|a, b| (&a.event, &a.command, &a.matcher).cmp(&(&b.event, &b.command, &b.matcher)));
    hooks
}

fn switch_off(paths: &Paths, key: &str) -> Result<(), String> {
    let (mut root, style) = read_settings(&paths.settings)?;
    let (event, g, h, _) = active(&root)
        .into_iter()
        .find(|(_, _, _, hook)| hook.key == key)
        .ok_or_else(|| "hook not found in the settings file".to_string())?;
    let groups = root["hooks"][&event].as_array_mut().ok_or("unexpected settings shape")?;
    let mut group = groups[g].as_object().cloned().ok_or("unexpected settings shape")?;
    group.remove("hooks");
    let handlers = groups[g]["hooks"].as_array_mut().ok_or("unexpected settings shape")?;
    let handler = handlers.remove(h);
    if handlers.is_empty() {
        groups.remove(g);
    }
    let mut parked = load_parked(&paths.parked)?;
    parked.retain(|p| key_of(&p.event, matcher_of(&p.group), &p.handler) != key);
    let group = Value::Object(group);
    let mut earlier: Vec<usize> =
        parked.iter().filter(|p| p.event == event && p.group == group).map(|p| p.handler_index).collect();
    earlier.sort_unstable();
    let handler_index = earlier.into_iter().fold(h, |at, other| if other <= at { at + 1 } else { at });
    parked.push(Parked { event, group, handler, group_index: g, handler_index });
    save_parked(&paths.parked, &parked)?;
    write_settings(paths, &root, &style)
}

fn switch_on(paths: &Paths, key: &str) -> Result<(), String> {
    let mut parked = load_parked(&paths.parked)?;
    let at = parked
        .iter()
        .position(|p| key_of(&p.event, matcher_of(&p.group), &p.handler) == key)
        .ok_or_else(|| "hook not found among the switched off ones".to_string())?;
    let (mut root, style) = read_settings(&paths.settings)?;
    if !active(&root).iter().any(|(_, _, _, hook)| hook.key == key) {
        let entry = parked[at].clone();
        let still_off = parked
            .iter()
            .filter(|p| p.event == entry.event && p.group == entry.group && p.handler_index < entry.handler_index)
            .count();
        let position = entry.handler_index.saturating_sub(still_off);
        let hooks = root
            .as_object_mut()
            .ok_or("unexpected settings shape")?
            .entry("hooks")
            .or_insert_with(|| Value::Object(Map::new()));
        let groups = hooks
            .as_object_mut()
            .ok_or("unexpected settings shape")?
            .entry(entry.event.clone())
            .or_insert_with(|| Value::Array(Vec::new()))
            .as_array_mut()
            .ok_or("unexpected settings shape")?;
        let same = |group: &Value| {
            group.as_object().is_some_and(|o| {
                let mut rest = o.clone();
                rest.remove("hooks");
                Value::Object(rest) == entry.group
            })
        };
        let found = if groups.get(entry.group_index).is_some_and(&same) {
            Some(entry.group_index)
        } else {
            groups.iter().position(&same)
        };
        match found {
            Some(g) => {
                let handlers = groups[g]["hooks"].as_array_mut().ok_or("unexpected settings shape")?;
                handlers.insert(position.min(handlers.len()), entry.handler);
            }
            None => {
                let mut group = entry.group.as_object().cloned().unwrap_or_default();
                group.insert("hooks".to_string(), Value::Array(vec![entry.handler]));
                groups.insert(entry.group_index.min(groups.len()), Value::Object(group));
            }
        }
        write_settings(paths, &root, &style)?;
    }
    parked.remove(at);
    save_parked(&paths.parked, &parked)
}

pub fn set(paths: &Paths, key: &str, enabled: bool) -> Result<(), String> {
    if enabled { switch_on(paths, key) } else { switch_off(paths, key) }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"{
  "model": "opus",
  "hooks": {
    "PreToolUse": [
      {
        "matcher": "Bash|Edit",
        "hooks": [
          {
            "type": "command",
            "command": "C:/x/guard.exe"
          }
        ]
      }
    ],
    "SessionEnd": [
      {
        "hooks": [
          {
            "type": "command",
            "command": "python a.py"
          },
          {
            "type": "command",
            "command": "python b.py",
            "timeout": 5
          }
        ]
      }
    ]
  },
  "cleanupPeriodDays": 90
}
"#;

    fn setup(name: &str, body: &str) -> (PathBuf, Paths) {
        let dir = std::env::temp_dir().join(format!("agentcastle-personal-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let paths = Paths { settings: dir.join("settings.json"), parked: dir.join("data").join("off.json"), backups: dir.join("data").join("backups") };
        std::fs::write(&paths.settings, body).unwrap();
        (dir, paths)
    }

    fn key(paths: &Paths, command: &str) -> String {
        list(paths).into_iter().find(|h| h.command == command).unwrap().key
    }

    #[test]
    fn hooks_are_read_with_their_event_and_matcher() {
        let (dir, paths) = setup("read", SAMPLE);
        let hooks = list(&paths);
        assert_eq!(hooks.len(), 3);
        assert!(hooks.iter().all(|h| h.enabled));
        assert!(hooks.iter().any(|h| h.event == "PreToolUse" && h.matcher == "Bash|Edit" && h.command == "C:/x/guard.exe"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn switching_off_removes_only_that_hook_and_switching_on_restores_the_file_exactly() {
        let (dir, paths) = setup("toggle", SAMPLE);
        for command in ["python a.py", "C:/x/guard.exe"] {
            let k = key(&paths, command);
            set(&paths, &k, false).unwrap();
            let text = std::fs::read_to_string(&paths.settings).unwrap();
            assert!(!text.contains(command), "{text}");
            assert!(text.contains("python b.py") && text.contains("cleanupPeriodDays"));
            assert!(text.find("\"model\"").unwrap() < text.find("\"hooks\"").unwrap());
            let hooks = list(&paths);
            assert_eq!((hooks.len(), hooks.iter().find(|h| h.command == command).unwrap().enabled), (3, false));
            set(&paths, &k, true).unwrap();
            assert_eq!(std::fs::read_to_string(&paths.settings).unwrap(), SAMPLE);
        }
        assert_eq!(std::fs::read_dir(&paths.backups).unwrap().count(), 4);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn two_switched_off_hooks_both_come_back() {
        let (dir, paths) = setup("two", SAMPLE);
        let a = key(&paths, "python a.py");
        let b = key(&paths, "python b.py");
        for off in [[&a, &b], [&b, &a]] {
            for on in [[&a, &b], [&b, &a]] {
                for k in off {
                    set(&paths, k, false).unwrap();
                }
                for k in on {
                    set(&paths, k, true).unwrap();
                }
                assert_eq!(std::fs::read_to_string(&paths.settings).unwrap(), SAMPLE);
            }
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn separate_groups_with_the_same_matcher_keep_every_hook() {
        let body = r#"{"hooks":{"SessionStart":[
            {"matcher":"startup","hooks":[{"type":"command","command":"one"}]},
            {"matcher":"startup","hooks":[{"type":"command","command":"two"}]},
            {"matcher":"compact","hooks":[{"type":"command","command":"three"}]}]}}"#;
        let (dir, paths) = setup("twins", body);
        let before = list(&paths);
        let one = key(&paths, "one");
        let two = key(&paths, "two");
        set(&paths, &one, false).unwrap();
        set(&paths, &two, false).unwrap();
        assert_eq!(list(&paths).iter().filter(|h| h.enabled).count(), 1);
        set(&paths, &two, true).unwrap();
        set(&paths, &one, true).unwrap();
        assert_eq!(list(&paths), before);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn windows_line_endings_and_a_byte_order_mark_are_kept() {
        let body = format!("\u{feff}{}", SAMPLE.replace('\n', "\r\n"));
        let (dir, paths) = setup("crlf", &body);
        let k = key(&paths, "python a.py");
        set(&paths, &k, false).unwrap();
        set(&paths, &k, true).unwrap();
        assert_eq!(std::fs::read_to_string(&paths.settings).unwrap(), body);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_broken_file_is_never_overwritten() {
        let (dir, paths) = setup("broken", SAMPLE);
        let k = key(&paths, "python a.py");
        std::fs::write(&paths.settings, "{ kırık").unwrap();
        assert!(list(&paths).is_empty());
        assert!(set(&paths, &k, false).is_err());
        assert_eq!(std::fs::read_to_string(&paths.settings).unwrap(), "{ kırık");
        std::fs::write(&paths.settings, SAMPLE).unwrap();
        std::fs::create_dir_all(paths.parked.parent().unwrap()).unwrap();
        std::fs::write(&paths.parked, "kırık").unwrap();
        assert!(set(&paths, &k, false).is_err());
        assert_eq!(std::fs::read_to_string(&paths.settings).unwrap(), SAMPLE);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
