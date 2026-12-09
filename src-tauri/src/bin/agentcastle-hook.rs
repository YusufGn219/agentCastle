use std::fs::File;
use std::io::{BufRead, BufReader, Read, Write};
use std::sync::mpsc;
use std::time::Duration;

const PIPE_PREFIX: &str = r"\\.\pipe\agentcastle-";
const MAX_CARD_CHARS: usize = 8000;
const DECISION_WAIT: Duration = Duration::from_secs(60);

fn cut(text: &str, max: usize) -> (&str, bool) {
    match text.char_indices().nth(max) {
        Some((i, _)) => (&text[..i], true),
        None => (text, false),
    }
}

fn context(project: &str, code: Option<&str>, card_path: Option<&str>, card: Option<&str>) -> String {
    let mut text = format!("Bu oturum AgentCastle'da \"{project}\" projesi için açıldı.");
    if let Some(code) = code {
        text += &format!("\nKod klasörü: {code}");
    }
    if let Some(path) = card_path {
        text += &format!("\nDurum kartı: {path}");
    }
    if let Some(card) = card {
        let (body, truncated) = cut(card.trim(), MAX_CARD_CHARS);
        text += "\n\nDurum kartının içeriği:\n";
        text += body;
        if truncated {
            text += "\n[Kart kısaltıldı; tamamı için dosyayı okuyun.]";
        }
    }
    text
}

fn session_start_output(project: &str, code: Option<&str>, card_path: Option<&str>, card: Option<&str>) -> String {
    serde_json::json!({
        "hookSpecificOutput": {
            "hookEventName": "SessionStart",
            "additionalContext": context(project, code, card_path, card),
        }
    })
    .to_string()
}

fn decision_output(reply: &str) -> Option<String> {
    let decision = match reply.trim() {
        "allow" => serde_json::json!({ "behavior": "allow" }),
        "deny" => serde_json::json!({ "behavior": "deny", "message": "Kullanıcı AgentCastle'dan reddetti." }),
        _ => return None,
    };
    Some(
        serde_json::json!({
            "hookSpecificOutput": { "hookEventName": "PermissionRequest", "decision": decision }
        })
        .to_string(),
    )
}

fn expected_server(pipe: &str) -> Option<u32> {
    pipe.strip_prefix(PIPE_PREFIX)?.split('-').next()?.parse().ok()
}

#[cfg(windows)]
fn served_by(file: &File, pid: u32) -> bool {
    use std::os::windows::io::AsRawHandle;
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::System::Pipes::GetNamedPipeServerProcessId;
    let mut server = 0u32;
    unsafe { GetNamedPipeServerProcessId(HANDLE(file.as_raw_handle()), &mut server) }.is_ok() && server == pid
}

#[cfg(not(windows))]
fn served_by(_file: &File, _pid: u32) -> bool {
    false
}

fn open_pipe(pipe: &str) -> Option<File> {
    let pid = expected_server(pipe)?;
    for _ in 0..20 {
        match std::fs::OpenOptions::new().read(true).write(true).open(pipe) {
            Ok(file) => return served_by(&file, pid).then_some(file),
            Err(_) => std::thread::sleep(Duration::from_millis(25)),
        }
    }
    None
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
    let mut input = String::new();
    if std::io::stdin().read_to_string(&mut input).is_err() {
        return;
    }
    let Ok(event) = serde_json::from_str::<serde_json::Value>(&input) else {
        return;
    };
    if let Some(name) = project.as_deref()
        && event.get("hook_event_name").and_then(|v| v.as_str()) == Some("SessionStart")
    {
        let code = std::env::var("AGENTCASTLE_CODE").ok();
        let card_path = std::env::var("AGENTCASTLE_CARD").ok();
        let card = card_path.as_deref().and_then(|p| std::fs::read_to_string(p).ok());
        print(&session_start_output(name, code.as_deref(), card_path.as_deref(), card.as_deref()));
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
        && let Some(out) = decision_output(&reply)
    {
        print(&out);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn context_lists_what_is_known() {
        let text = context("Alfa", Some(r"C:\kod\Alfa"), Some(r"C:\v\alfa\memory.md"), Some("# alfa\nŞu an: test\n"));
        assert!(text.starts_with("Bu oturum AgentCastle'da \"Alfa\" projesi için açıldı."));
        assert!(text.contains(r"Kod klasörü: C:\kod\Alfa"));
        assert!(text.contains(r"Durum kartı: C:\v\alfa\memory.md"));
        assert!(text.ends_with("Durum kartının içeriği:\n# alfa\nŞu an: test"));
    }

    #[test]
    fn context_without_paths_names_only_the_project() {
        assert_eq!(context("Alfa", None, None, None), "Bu oturum AgentCastle'da \"Alfa\" projesi için açıldı.");
    }

    #[test]
    fn long_card_is_cut_on_a_char_boundary() {
        let card = "ş".repeat(MAX_CARD_CHARS + 5);
        let text = context("Alfa", None, None, Some(&card));
        assert!(text.ends_with("[Kart kısaltıldı; tamamı için dosyayı okuyun.]"));
        assert_eq!(text.matches('ş').count(), MAX_CARD_CHARS);
        assert_eq!(cut("abc", 3), ("abc", false));
        assert_eq!(cut("abcd", 3), ("abc", true));
    }

    #[test]
    fn replies_become_permission_decisions() {
        let allow: serde_json::Value = serde_json::from_str(&decision_output("allow\n").unwrap()).unwrap();
        assert_eq!(allow["hookSpecificOutput"]["hookEventName"], "PermissionRequest");
        assert_eq!(allow["hookSpecificOutput"]["decision"]["behavior"], "allow");
        let deny: serde_json::Value = serde_json::from_str(&decision_output("deny").unwrap()).unwrap();
        assert_eq!(deny["hookSpecificOutput"]["decision"]["behavior"], "deny");
        assert!(deny["hookSpecificOutput"]["decision"]["message"].is_string());
        assert_eq!(decision_output(""), None);
        assert_eq!(decision_output("yes"), None);
    }

    #[test]
    fn server_pid_comes_from_the_pipe_name() {
        assert_eq!(expected_server(r"\\.\pipe\agentcastle-4321-00ff"), Some(4321));
        assert_eq!(expected_server(r"\\.\pipe\agentcastle-x-00ff"), None);
        assert_eq!(expected_server(r"\\.\pipe\other-4321-00ff"), None);
    }

    #[test]
    fn output_is_session_start_hook_json() {
        let out: serde_json::Value = serde_json::from_str(&session_start_output("Alfa", None, None, None)).unwrap();
        assert_eq!(out["hookSpecificOutput"]["hookEventName"], "SessionStart");
        assert_eq!(out["hookSpecificOutput"]["additionalContext"], context("Alfa", None, None, None));
    }
}
