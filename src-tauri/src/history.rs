use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::hooks::HookEvent;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub at: u64,
    pub session: String,
    pub project: Option<String>,
    pub kind: String,
    pub text: String,
}

#[derive(Serialize)]
pub struct Row {
    #[serde(flatten)]
    pub entry: Entry,
    pub chat: Option<u32>,
    pub resumable: bool,
}

pub struct Book {
    dir: PathBuf,
    reserved: Mutex<HashMap<String, u32>>,
}

pub fn label(project: Option<&str>, chat: Option<u32>) -> Option<String> {
    project.map(|name| match chat {
        Some(n) if n >= 2 => format!("{name} · {n}"),
        _ => name.to_string(),
    })
}

fn month(at_ms: u64) -> String {
    let days = (at_ms / 86_400_000) as i64 + 719_468;
    let era = days / 146_097;
    let of_era = days - era * 146_097;
    let year = (of_era - of_era / 1460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year + year / 4 - year / 100);
    let shifted = (5 * of_year + 2) / 153;
    let month = if shifted < 10 { shifted + 3 } else { shifted - 9 };
    format!("{:04}-{month:02}", year + era * 400 + i64::from(month <= 2))
}

fn what(event: &HookEvent) -> Option<(&'static str, String)> {
    let tool = event.detail.as_deref();
    let full = event.full.clone().filter(|text| !text.is_empty());
    match event.name.as_str() {
        "UserPromptSubmit" => Some(("message", full.or_else(|| event.detail.clone())?)),
        "Stop" => Some(("reply", full.or_else(|| event.detail.clone())?)),
        "PreToolUse" => {
            let kind = match tool? {
                "Bash" | "PowerShell" => "command",
                "Edit" | "Write" | "MultiEdit" | "NotebookEdit" => "edit",
                _ => return None,
            };
            Some((kind, full.or_else(|| event.summary.clone())?))
        }
        "PermissionRequest" => Some(("asked", full.or_else(|| event.summary.clone()).or_else(|| event.detail.clone())?)),
        _ => None,
    }
}

impl Book {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir, reserved: Mutex::new(HashMap::new()) }
    }

    fn chats(&self) -> Vec<(String, Option<String>, u32)> {
        fs::read_to_string(self.dir.join("chats.jsonl"))
            .unwrap_or_default()
            .lines()
            .filter_map(|line| serde_json::from_str::<Value>(line).ok())
            .filter_map(|chat| {
                let session = chat["session"].as_str()?.to_string();
                let project = chat["project"].as_str().map(str::to_string);
                Some((session, project, u32::try_from(chat["n"].as_u64()?).ok()?))
            })
            .collect()
    }

    fn append(path: PathBuf, line: &str) {
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
            let _ = writeln!(file, "{line}");
        }
    }

    fn used(chats: &[(String, Option<String>, u32)], project: Option<&str>) -> Vec<u32> {
        chats.iter().filter(|(_, p, _)| p.as_deref() == project).map(|(.., n)| *n).collect()
    }

    fn assign(&self, session: &str, project: Option<&str>, wanted: Option<u32>) -> u32 {
        let used = Self::used(&self.chats(), project);
        let n = wanted.filter(|n| !used.contains(n)).unwrap_or_else(|| (1..).find(|n| !used.contains(n)).unwrap_or(1));
        let line = json!({ "session": session, "project": project, "n": n }).to_string();
        Self::append(self.dir.join("chats.jsonl"), &line);
        n
    }

    pub fn reserve(&self, tab: &str, n: u32) {
        self.reserved.lock().unwrap_or_else(|e| e.into_inner()).insert(tab.to_string(), n);
    }

    pub fn numbers(&self, project: Option<&str>, session: Option<&str>) -> (Option<u32>, Vec<u32>) {
        let _guard = self.reserved.lock().unwrap_or_else(|e| e.into_inner());
        let chats = self.chats();
        let own = session.and_then(|id| chats.iter().find(|(s, ..)| s == id).map(|(.., n)| *n));
        (own, Self::used(&chats, project))
    }

    fn write(&self, entry: &Entry) {
        if let Ok(line) = serde_json::to_string(entry) {
            let file = format!("{}.jsonl", month(entry.at));
            Self::append(self.dir.join("history").join(file), &line);
        }
    }

    pub fn record(&self, event: &HookEvent) -> Option<u32> {
        let session = event.session.as_deref()?;
        let mut reserved = self.reserved.lock().unwrap_or_else(|e| e.into_inner());
        let saved = self.chats().iter().find(|(s, ..)| s == session).map(|(.., n)| *n);
        let chat = match saved {
            Some(n) => Some(n),
            None if event.name == "UserPromptSubmit" => {
                Some(self.assign(session, event.project.as_deref(), reserved.remove(&event.tab)))
            }
            None => reserved.get(&event.tab).copied(),
        };
        if let Some((kind, text)) = what(event) {
            self.write(&Entry {
                at: event.at,
                session: session.to_string(),
                project: event.project.clone(),
                kind: kind.to_string(),
                text,
            });
        }
        chat
    }

    pub fn hook(&self, at: u64, line: &str) -> bool {
        let Some((project, hook)) = serde_json::from_str::<Value>(line).ok().and_then(|value| {
            let hook = value.get("hook")?.clone();
            Some((value["project"].as_str().map(str::to_string), hook))
        }) else {
            return false;
        };
        let (Some(id), Some(session)) = (hook["id"].as_str(), hook["session"].as_str()) else {
            return false;
        };
        let kind = if hook["result"] == "blocked" { "blocked" } else { "hookfailed" };
        let what = hook["text"].as_str().unwrap_or_default();
        let _guard = self.reserved.lock().unwrap_or_else(|e| e.into_inner());
        let text = format!("{id} → {what}");
        self.write(&Entry { at, session: session.to_string(), project, kind: kind.to_string(), text });
        true
    }

    pub fn decision(&self, at: u64, session: &str, project: Option<String>, allow: bool, text: String) {
        let _guard = self.reserved.lock().unwrap_or_else(|e| e.into_inner());
        let kind = if allow { "allowed" } else { "denied" }.to_string();
        self.write(&Entry { at, session: session.to_string(), project, kind, text });
    }

    pub fn rows(&self, limit: usize) -> Vec<(Entry, Option<u32>)> {
        let _guard = self.reserved.lock().unwrap_or_else(|e| e.into_inner());
        let chats = self.chats();
        let mut files: Vec<PathBuf> = fs::read_dir(self.dir.join("history"))
            .map(|dir| dir.flatten().map(|f| f.path()).collect())
            .unwrap_or_default();
        files.sort();
        let mut rows = Vec::new();
        for file in files.iter().rev() {
            let text = fs::read_to_string(file).unwrap_or_default();
            for entry in text.lines().rev().filter_map(|line| serde_json::from_str::<Entry>(line).ok()) {
                if rows.len() == limit {
                    return rows;
                }
                let chat = chats.iter().find(|(s, ..)| *s == entry.session).map(|(.., n)| *n);
                rows.push((entry, chat));
            }
        }
        rows
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(name: &str, session: &str, project: &str, detail: &str, summary: Option<&str>, at: u64) -> HookEvent {
        HookEvent {
            tab: "t".into(),
            project: Some(project.into()),
            name: name.into(),
            session: Some(session.into()),
            detail: Some(detail.into()),
            summary: summary.map(str::to_string),
            kind: None,
            chat: None,
            full: None,
            at,
        }
    }

    #[test]
    fn chats_are_numbered_per_project_at_their_first_message() {
        let dir = std::env::temp_dir().join(format!("agentcastle-history-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let book = Book::new(dir.clone());
        assert_eq!(book.record(&event("SessionStart", "s1", "Alfa", "startup", None, 1)), None);
        assert_eq!(book.record(&event("UserPromptSubmit", "s2", "Alfa", "merhaba", None, 2)), Some(1));
        assert_eq!(book.record(&event("UserPromptSubmit", "s1", "Alfa", "selam", None, 3)), Some(2));
        assert_eq!(book.record(&event("UserPromptSubmit", "s3", "Beta", "a", None, 4)), Some(1));
        assert_eq!(book.record(&event("SessionStart", "s1", "Alfa", "resume", None, 5)), Some(2));
        assert_eq!(book.record(&event("PreToolUse", "s1", "Alfa", "Bash", Some("ls"), 2_700_000_000)), Some(2));
        assert_eq!(book.record(&event("PreToolUse", "s1", "Alfa", "Read", Some("a.txt"), 2_700_000_001)), Some(2));
        book.decision(2_700_000_002, "s1", Some("Alfa".into()), false, "ls".into());
        book.record(&event("Stop", "s1", "Alfa", "bitti", None, 2_700_000_003));

        let rows = book.rows(10);
        let seen: Vec<(&str, &str, Option<u32>)> =
            rows.iter().map(|(e, n)| (e.kind.as_str(), e.text.as_str(), *n)).collect();
        assert_eq!(
            seen,
            vec![
                ("reply", "bitti", Some(2)),
                ("denied", "ls", Some(2)),
                ("command", "ls", Some(2)),
                ("message", "a", Some(1)),
                ("message", "selam", Some(2)),
                ("message", "merhaba", Some(1)),
            ]
        );
        assert_eq!(book.rows(1).len(), 1);
        let line = r#"{"tab":"t","project":"Alfa","hook":{"id":"yasak","result":"blocked","session":"s1","text":"echo x"}}"#;
        assert!(book.hook(2_700_000_004, line));
        assert!(!book.hook(1, r#"{"tab":"t","event":{}}"#));
        assert_eq!((book.rows(1)[0].0.kind.as_str(), book.rows(1)[0].0.text.as_str()), ("blocked", "yasak → echo x"));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_tab_keeps_its_reserved_number() {
        let dir = std::env::temp_dir().join(format!("agentcastle-reserve-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let book = Book::new(dir.clone());
        let tab = |id: &str, mut e: HookEvent| {
            e.tab = id.into();
            e
        };
        book.reserve("a", 1);
        book.reserve("b", 2);
        assert_eq!(book.record(&tab("b", event("SessionStart", "sb", "Alfa", "startup", None, 1))), Some(2));
        assert_eq!(book.numbers(Some("Alfa"), None), (None, vec![]));
        assert_eq!(book.record(&tab("b", event("UserPromptSubmit", "sb", "Alfa", "x", None, 2))), Some(2));
        assert_eq!(book.record(&tab("b", event("UserPromptSubmit", "sb2", "Alfa", "temizlendi", None, 3))), Some(1));
        assert_eq!(book.record(&tab("a", event("UserPromptSubmit", "sa", "Alfa", "y", None, 4))), Some(3));
        assert_eq!(book.numbers(Some("Alfa"), Some("sb")), (Some(2), vec![2, 1, 3]));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn labels_and_months() {
        assert_eq!(label(Some("Alfa"), Some(1)).as_deref(), Some("Alfa"));
        assert_eq!(label(Some("Alfa"), Some(3)).as_deref(), Some("Alfa · 3"));
        assert_eq!(label(None, Some(3)), None);
        assert_eq!(month(0), "1970-01");
        assert_eq!(month(1_709_164_800_000), "2024-02");
        assert_eq!(month(1_709_251_200_000), "2024-03");
        assert_eq!(month(1_798_761_600_000), "2027-01");
    }
}
