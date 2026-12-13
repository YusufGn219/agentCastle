use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

pub fn is_session_id(id: &str) -> bool {
    id.len() <= 64
        && id.starts_with(|c: char| c.is_ascii_alphanumeric())
        && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

pub fn claude_dir() -> Option<PathBuf> {
    std::env::var_os("CLAUDE_CONFIG_DIR")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("USERPROFILE").map(|home| PathBuf::from(home).join(".claude")))
}

pub fn transcripts() -> Option<PathBuf> {
    claude_dir().map(|base| base.join("projects"))
}

pub fn has_transcript(root: &Path, id: &str) -> bool {
    let file = format!("{id}.jsonl");
    fs::read_dir(root).is_ok_and(|dirs| dirs.flatten().any(|dir| dir.path().join(&file).is_file()))
}

pub fn last_session(log: &str, project: &str, transcripts: &Path) -> Option<String> {
    log.lines()
        .rev()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .filter(|entry| entry["project"].as_str() == Some(project))
        .filter_map(|entry| entry["session"].as_str().map(str::to_string))
        .find(|id| is_session_id(id) && has_transcript(transcripts, id))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_session_needs_a_conversation_on_disk() {
        let root = std::env::temp_dir().join(format!("agentcastle-menu-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("bir-klasor")).unwrap();
        for id in ["a1", "b2", "c3"] {
            fs::write(root.join("bir-klasor").join(format!("{id}.jsonl")), "{}").unwrap();
        }
        let log = [
            r#"{"project":"Alfa","session":"a1"}"#,
            r#"{"project":"Alfa","session":"b2"}"#,
            r#"{"project":"Beta","session":"c3"}"#,
            r#"{"project":"Alfa","session":"bos"}"#,
            "bozuk",
        ]
        .join("\n");
        assert_eq!(last_session(&log, "Alfa", &root).as_deref(), Some("b2"));
        assert_eq!(last_session(&log, "Beta", &root).as_deref(), Some("c3"));
        assert_eq!(last_session(&log, "Yok", &root), None);
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn session_ids_cannot_smuggle_options_or_paths() {
        assert!(is_session_id("4429ef35-e80f-4fc9-b9d6-4eac0bc01eeb"));
        for bad in ["", "-x", "--help", "a/b", "a b", "a\"b"] {
            assert!(!is_session_id(bad), "{bad}");
        }
    }
}
