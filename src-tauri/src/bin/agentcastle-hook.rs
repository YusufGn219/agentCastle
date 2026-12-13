#[path = "../guard.rs"]
mod guard;
#[path = "../pipe_client.rs"]
mod pipe_client;

use pipe_client::{PIPE_PREFIX, open_pipe};
use std::fs::File;
use std::io::{BufRead, BufReader, Read, Write};
use std::sync::mpsc;
use std::time::Duration;

const MAX_CARD_CHARS: usize = 8000;
const DECISION_WAIT: Duration = Duration::from_secs(60);

fn cut(text: &str, max: usize) -> (&str, bool) {
    match text.char_indices().nth(max) {
        Some((i, _)) => (&text[..i], true),
        None => (text, false),
    }
}

#[derive(Default)]
struct Places<'a> {
    home: Option<&'a str>,
    vault: Option<&'a str>,
    root: Option<&'a str>,
    code: Option<&'a str>,
    missing: Option<&'a str>,
    card_path: Option<&'a str>,
}

fn context(project: Option<&str>, places: &Places, card: Option<&str>, english: bool) -> String {
    let say = |tr: &'static str, en: &'static str| if english { en } else { tr };
    let mut text = match project {
        Some(name) if english => format!("This session was opened in AgentCastle for the project \"{name}\"."),
        Some(name) => format!("Bu oturum AgentCastle'da \"{name}\" projesi için açıldı."),
        None => say(
            "Bu oturum AgentCastle'da proje seçmeden açıldı.",
            "This session was opened in AgentCastle without a project.",
        )
        .to_string(),
    };
    if let Some(home) = places.home {
        text += &format!("\n{}: {home}", say("Oturum klasörü", "Session folder"));
    }
    if let Some(vault) = places.vault {
        text += &format!("\nVault: {vault}");
    }
    if let Some(root) = places.root {
        let label = say(
            "Kök klasör (yeni proje klasörleri burada açılır; proje tablosundaki yollar buraya göredir)",
            "Root folder (new project folders go here; paths in the project table are relative to it)",
        );
        text += &format!("\n{label}: {root}");
    }
    if let Some(code) = places.code {
        text += &format!("\n{}: {code}", say("Kod klasörü", "Code folder"));
        text += say("\nBu projenin komutlarını kod klasöründe çalıştır.", "\nRun this project's commands in the code folder.");
    }
    if let Some(missing) = places.missing {
        let note = say(
            "Kod klasörü bulunamadı. Kendiliğinden klasör açma; kullanıcıya sor",
            "Code folder not found. Do not create one on your own; ask the user",
        );
        text += &format!("\n{note}: {missing}");
    }
    if let Some(path) = places.card_path {
        text += &format!("\n{}: {path}", say("Durum kartı", "Status card"));
    }
    if let Some(card) = card {
        let (body, truncated) = cut(card.trim(), MAX_CARD_CHARS);
        text += say("\n\nDurum kartının içeriği:\n", "\n\nStatus card contents:\n");
        text += body;
        if truncated {
            text += say("\n[Kart kısaltıldı; tamamı için dosyayı okuyun.]", "\n[Card truncated; read the file for the rest.]");
        }
    }
    text
}

fn session_start_output(project: Option<&str>, places: &Places, card: Option<&str>, english: bool) -> String {
    serde_json::json!({
        "hookSpecificOutput": {
            "hookEventName": "SessionStart",
            "additionalContext": context(project, places, card, english),
        }
    })
    .to_string()
}

fn decision_output(reply: &str, english: bool) -> Option<String> {
    let denied = if english { "The user denied this in AgentCastle." } else { "Kullanıcı AgentCastle'dan reddetti." };
    let decision = match reply.trim() {
        "allow" => serde_json::json!({ "behavior": "allow" }),
        "deny" => serde_json::json!({ "behavior": "deny", "message": denied }),
        _ => return None,
    };
    Some(
        serde_json::json!({
            "hookSpecificOutput": { "hookEventName": "PermissionRequest", "decision": decision }
        })
        .to_string(),
    )
}

fn read_event(mut source: impl Read) -> Option<serde_json::Value> {
    let mut input = String::new();
    source.read_to_string(&mut input).ok()?;
    serde_json::from_str::<serde_json::Value>(&input).ok().filter(serde_json::Value::is_object)
}

fn unreadable_output(english: bool) -> String {
    let reason = if english {
        "The protection could not read this request, so it asks you."
    } else {
        "Koruma bu isteği okuyamadı, bu yüzden size soruyor."
    };
    guard::ask_output(reason, english)
}

fn wait_reply(file: File, wait: Duration) -> Option<String> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut line = String::new();
        if BufReader::new(file).read_line(&mut line).is_ok() {
            let _ = tx.send(line);
        }
    });
    rx.recv_timeout(wait).ok()
}

fn print(text: &str) {
    let mut stdout = std::io::stdout();
    let _ = stdout.write_all(text.as_bytes());
    let _ = stdout.flush();
}

fn main() {
    let Ok(pipe) = std::env::var("AGENTCASTLE_PIPE") else {
        return;
    };
    if !pipe.starts_with(PIPE_PREFIX) {
        return;
    }
    let tab = std::env::var("AGENTCASTLE_TAB").unwrap_or_default();
    let project = std::env::var("AGENTCASTLE_PROJECT").ok();
    let Some(event) = read_event(std::io::stdin()) else {
        if guard::Guard::from_env().is_some() {
            print(&unreadable_output(guard::english()));
        }
        return;
    };
    if event.get("hook_event_name").and_then(|v| v.as_str()) == Some("PreToolUse")
        && let Some(found) = guard::Guard::from_env()
        && let guard::Verdict::Ask(reason) = found.judge(&event)
    {
        print(&guard::ask_output(&reason, guard::english()));
    }
    let home = std::env::var("AGENTCASTLE_HOME").ok();
    if (project.is_some() || home.is_some())
        && event.get("hook_event_name").and_then(|v| v.as_str()) == Some("SessionStart")
    {
        let vault = std::env::var("AGENTCASTLE_VAULT").ok();
        let code = std::env::var("AGENTCASTLE_CODE").ok();
        let card_path = std::env::var("AGENTCASTLE_CARD").ok();
        let card = card_path.as_deref().and_then(|p| std::fs::read_to_string(p).ok());
        let root = std::env::var("AGENTCASTLE_ROOT").ok();
        let missing = std::env::var("AGENTCASTLE_CODE_MISSING").ok();
        let places = Places {
            home: home.as_deref(),
            vault: vault.as_deref(),
            root: root.as_deref(),
            code: code.as_deref(),
            missing: missing.as_deref(),
            card_path: card_path.as_deref(),
        };
        print(&session_start_output(project.as_deref(), &places, card.as_deref(), guard::english()));
    }
    let asks = event.get("hook_event_name").and_then(|v| v.as_str()) == Some("PermissionRequest");
    let line = serde_json::json!({ "tab": tab, "project": project, "event": event }).to_string() + "\n";
    let Some(mut file) = open_pipe(&pipe) else {
        return;
    };
    if file.write_all(line.as_bytes()).is_err() || !asks {
        return;
    }
    if let Some(reply) = wait_reply(file, DECISION_WAIT)
        && let Some(out) = decision_output(&reply, guard::english())
    {
        print(&out);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pipe_client::expected_server;

    #[test]
    fn context_lists_what_is_known() {
        let places = Places {
            home: Some(r"C:\ac"),
            vault: Some(r"C:\ac\Vault"),
            root: Some(r"C:\kod"),
            code: Some(r"C:\kod\Alfa"),
            missing: None,
            card_path: Some(r"C:\v\alfa\memory.md"),
        };
        let text = context(Some("Alfa"), &places, Some("# alfa\nŞu an: test\n"), false);
        assert!(text.starts_with("Bu oturum AgentCastle'da \"Alfa\" projesi için açıldı."));
        assert!(text.contains("Oturum klasörü: C:\\ac\nVault: C:\\ac\\Vault"));
        assert!(text.contains(r"Kod klasörü: C:\kod\Alfa"));
        assert!(text.contains(r"Durum kartı: C:\v\alfa\memory.md"));
        assert!(text.ends_with("Durum kartının içeriği:\n# alfa\nŞu an: test"));
    }

    #[test]
    fn context_without_paths_names_only_the_project() {
        let none = Places::default();
        assert_eq!(context(Some("Alfa"), &none, None, false), "Bu oturum AgentCastle'da \"Alfa\" projesi için açıldı.");
        assert_eq!(context(None, &none, None, false), "Bu oturum AgentCastle'da proje seçmeden açıldı.");
    }

    #[test]
    fn english_sessions_get_english_text() {
        let places = Places { code: Some(r"C:\code\Alfa"), ..Default::default() };
        let text = context(Some("Alfa"), &places, Some("x"), true);
        assert!(text.starts_with("This session was opened in AgentCastle for the project \"Alfa\"."));
        assert!(text.contains(r"Code folder: C:\code\Alfa"));
        assert!(text.ends_with("Status card contents:\nx"));
        let deny: serde_json::Value = serde_json::from_str(&decision_output("deny", true).unwrap()).unwrap();
        assert_eq!(deny["hookSpecificOutput"]["decision"]["message"], "The user denied this in AgentCastle.");
    }

    #[test]
    fn long_card_is_cut_on_a_char_boundary() {
        let card = "ş".repeat(MAX_CARD_CHARS + 5);
        let text = context(Some("Alfa"), &Places::default(), Some(&card), false);
        assert!(text.ends_with("[Kart kısaltıldı; tamamı için dosyayı okuyun.]"));
        assert_eq!(text.matches('ş').count(), MAX_CARD_CHARS);
        assert_eq!(cut("abc", 3), ("abc", false));
        assert_eq!(cut("abcd", 3), ("abc", true));
    }

    #[test]
    fn replies_become_permission_decisions() {
        let allow: serde_json::Value = serde_json::from_str(&decision_output("allow\n", false).unwrap()).unwrap();
        assert_eq!(allow["hookSpecificOutput"]["hookEventName"], "PermissionRequest");
        assert_eq!(allow["hookSpecificOutput"]["decision"]["behavior"], "allow");
        let deny: serde_json::Value = serde_json::from_str(&decision_output("deny", false).unwrap()).unwrap();
        assert_eq!(deny["hookSpecificOutput"]["decision"]["behavior"], "deny");
        assert!(deny["hookSpecificOutput"]["decision"]["message"].is_string());
        assert_eq!(decision_output("", false), None);
        assert_eq!(decision_output("yes", false), None);
    }

    #[test]
    fn unreadable_input_is_put_to_the_user() {
        assert!(read_event(&b"{\"hook_event_name\":\"PreToolUse\"}"[..]).is_some());
        for bad in [&b"{\"tool_name\":\"Bash\""[..], b"", b"[1]", b"\"x\"", b"\xff\xfe", b"{\"c\":\"\\ud800\"}"] {
            assert!(read_event(bad).is_none(), "{bad:?}");
        }
        let out: serde_json::Value = serde_json::from_str(&unreadable_output(false)).unwrap();
        assert_eq!(out["hookSpecificOutput"]["permissionDecision"], "ask");
        assert_eq!(out["hookSpecificOutput"]["hookEventName"], "PreToolUse");
    }

    #[test]
    fn server_pid_comes_from_the_pipe_name() {
        assert_eq!(expected_server(r"\\.\pipe\agentcastle-4321-00ff"), Some(4321));
        assert_eq!(expected_server(r"\\.\pipe\agentcastle-x-00ff"), None);
        assert_eq!(expected_server(r"\\.\pipe\other-4321-00ff"), None);
    }

    #[test]
    fn output_is_session_start_hook_json() {
        let none = Places::default();
        let out: serde_json::Value = serde_json::from_str(&session_start_output(Some("Alfa"), &none, None, false)).unwrap();
        assert_eq!(out["hookSpecificOutput"]["hookEventName"], "SessionStart");
        assert_eq!(out["hookSpecificOutput"]["additionalContext"], context(Some("Alfa"), &none, None, false));
    }
}
