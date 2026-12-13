#[path = "../pipe_client.rs"]
mod pipe_client;

use serde_json::{json, Value};
use std::fs::OpenOptions;
use std::io::{Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

fn now_ms() -> u128 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0)
}

fn text<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value.get(key).and_then(Value::as_str)
}

fn append(file: &str, line: &str) -> std::io::Result<()> {
    let mut handle = OpenOptions::new().create(true).append(true).open(file)?;
    writeln!(handle, "{line}")
}

fn subject(event: &Value) -> String {
    let input = event.get("tool_input").filter(|i| !i.is_null());
    if let Some(command) = input.and_then(|i| i.get("command")).and_then(Value::as_str) {
        return command.to_string();
    }
    for key in ["file_path", "path", "notebook_path"] {
        if let Some(path) = input.and_then(|i| i.get(key)).and_then(Value::as_str) {
            return path.to_string();
        }
    }
    if let Some(input) = input {
        return input.to_string();
    }
    text(event, "prompt").unwrap_or("").to_string()
}

fn run_script(path: &Path, input: &str) -> Result<i32, String> {
    let mut command = Command::new("powershell.exe");
    command
        .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-File"])
        .arg(path)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    let mut child = command.spawn().map_err(|e| format!("powershell: {e}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(input.as_bytes());
    }
    let output = child.wait_with_output().map_err(|e| e.to_string())?;
    let _ = std::io::stdout().write_all(&output.stdout);
    let _ = std::io::stderr().write_all(&output.stderr);
    Ok(output.status.code().unwrap_or(1))
}

fn run(id: &str, def: &Value, event: &Value, input: &str, dir: &Path, started: Instant) -> Result<i32, String> {
    let action = text(def, "action").unwrap_or("");
    let message = text(def, "text").unwrap_or("");
    let name = text(event, "hook_event_name").or_else(|| text(def, "event")).unwrap_or("?");
    match action {
        "log" => {
            let file = text(def, "file").ok_or("the definition has no file")?;
            let line = format!("{} {} {} {}ms {}", now_ms(), id, name, started.elapsed().as_millis(), message);
            append(file, &line).map_err(|e| format!("{file}: {e}"))?;
            Ok(0)
        }
        "context" => {
            println!("{}", json!({ "hookSpecificOutput": { "hookEventName": name, "additionalContext": message } }));
            Ok(0)
        }
        "block" => {
            if event.is_null() {
                eprintln!("{id}: event could not be read, blocked for safety");
                return Ok(2);
            }
            let needle = text(def, "contains").unwrap_or("").to_lowercase();
            if needle.is_empty() || subject(event).to_lowercase().contains(&needle) {
                eprintln!("{}", if message.is_empty() { "blocked" } else { message });
                Ok(2)
            } else {
                Ok(0)
            }
        }
        "script" => {
            let path = dir.join("scripts").join(format!("{id}.ps1"));
            if !path.is_file() {
                return Err(format!("script not found: {}", path.display()));
            }
            run_script(&path, input)
        }
        other => Err(format!("unknown action: {other}")),
    }
}

fn outcome(action: &str, result: &Result<i32, String>) -> Option<&'static str> {
    match result {
        Ok(0) => None,
        Ok(2) => Some("blocked"),
        Err(_) if action == "block" => Some("blocked"),
        _ => Some("failed"),
    }
}

fn report(id: &str, result: &str, event: &Value) {
    let Ok(pipe) = std::env::var("AGENTCASTLE_PIPE") else {
        return;
    };
    let what: String = subject(event).chars().take(300).collect();
    let line = json!({
        "tab": std::env::var("AGENTCASTLE_TAB").unwrap_or_default(),
        "project": std::env::var("AGENTCASTLE_PROJECT").ok(),
        "hook": { "id": id, "result": result, "session": text(event, "session_id"), "text": what },
    })
    .to_string()
        + "\n";
    if let Some(mut file) = pipe_client::open_pipe(&pipe) {
        let _ = file.write_all(line.as_bytes());
    }
}

fn broken_code(missing: bool, event: &Value) -> i32 {
    if !missing && text(event, "hook_event_name") == Some("PreToolUse") { 2 } else { 1 }
}

fn main() {
    let started = Instant::now();
    let Some(path) = std::env::args().nth(1) else {
        eprintln!("usage: agentcastle-extra <definition.json>");
        std::process::exit(2);
    };
    let mut input = String::new();
    let _ = std::io::stdin().read_to_string(&mut input);
    let event: Value = serde_json::from_str(&input).unwrap_or(Value::Null);
    let read = std::fs::read_to_string(&path);
    let missing = read.as_ref().is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound);
    let parsed = read.map_err(|e| e.to_string()).and_then(|t| serde_json::from_str::<Value>(&t).map_err(|e| e.to_string()));
    let def: Value = match parsed {
        Ok(def) => def,
        Err(e) => {
            eprintln!("{path}: {e}");
            std::process::exit(broken_code(missing, &event));
        }
    };
    let id = text(&def, "id").map(str::to_string).unwrap_or_else(|| {
        std::path::Path::new(&path).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
    });
    let dir = Path::new(&path).parent().map(Path::to_path_buf).unwrap_or_default();
    let result = run(&id, &def, &event, &input, &dir, started);
    if let Some(what) = outcome(text(&def, "action").unwrap_or(""), &result) {
        report(&id, what, &event);
    }
    match result {
        Ok(0) => {}
        Ok(code) => std::process::exit(code),
        Err(e) => {
            eprintln!("{id}: {e}");
            std::process::exit(if text(&def, "action") == Some("block") { 2 } else { 1 });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn go(id: &str, def: &Value, event: &Value) -> Result<i32, String> {
        run(id, def, event, &event.to_string(), Path::new("."), Instant::now())
    }

    #[test]
    fn a_broken_definition_stops_only_tool_calls() {
        let tool = json!({ "hook_event_name": "PreToolUse" });
        assert_eq!(broken_code(false, &tool), 2);
        assert_eq!(broken_code(true, &tool), 1);
        assert_eq!(broken_code(false, &json!({ "hook_event_name": "Stop" })), 1);
        assert_eq!(broken_code(false, &Value::Null), 1);
    }

    #[test]
    fn only_interventions_are_reported() {
        assert_eq!(outcome("block", &Ok(0)), None);
        assert_eq!(outcome("block", &Ok(2)), Some("blocked"));
        assert_eq!(outcome("block", &Err("x".into())), Some("blocked"));
        assert_eq!(outcome("script", &Ok(1)), Some("failed"));
        assert_eq!(outcome("log", &Err("x".into())), Some("failed"));
    }

    #[test]
    fn context_action_succeeds_and_unknown_actions_fail() {
        let def = json!({ "action": "context", "text": "merhaba" });
        assert_eq!(go("a", &def, &json!({ "hook_event_name": "UserPromptSubmit" })), Ok(0));
        assert!(go("b", &json!({ "action": "xyz" }), &Value::Null).is_err());
    }

    #[test]
    fn log_action_appends_a_line_with_the_event_name() {
        let file = std::env::temp_dir().join(format!("agentcastle-extra-{}.txt", std::process::id()));
        let _ = std::fs::remove_file(&file);
        let def = json!({ "action": "log", "file": file.to_string_lossy(), "text": "x" });
        go("kayit", &def, &json!({ "hook_event_name": "Stop" })).unwrap();
        let line = std::fs::read_to_string(&file).unwrap();
        assert!(line.contains(" kayit Stop ") && line.trim_end().ends_with(" x"), "{line}");
        std::fs::remove_file(&file).unwrap();
    }

    #[test]
    fn block_action_matches_the_command_case_insensitively_and_lets_the_rest_pass() {
        let def = json!({ "action": "block", "contains": "RM -RF", "text": "no" });
        let hit = json!({ "tool_input": { "command": "sudo rm -rf /x" } });
        let miss = json!({ "tool_input": { "command": "ls -la" } });
        assert_eq!(go("b", &def, &hit), Ok(2));
        assert_eq!(go("b", &def, &miss), Ok(0));
        assert_eq!(go("b", &json!({ "action": "block" }), &miss), Ok(2));
        assert_eq!(go("b", &def, &json!({ "prompt": "please rm -rf it" })), Ok(2));
        let guard = json!({ "action": "block", "contains": "hooks.d", "text": "no" });
        let inside = json!({ "tool_input": { "file_path": "C:/x/hooks.d/a.json", "new_string": "x" } });
        let outside = json!({ "tool_input": { "file_path": "C:/x/main.rs", "new_string": "see hooks.d here" } });
        assert_eq!(go("g", &guard, &inside), Ok(2));
        assert_eq!(go("g", &guard, &outside), Ok(0));
    }

    #[cfg(windows)]
    #[test]
    fn block_action_stops_when_the_event_cannot_be_read() {
        let def = json!({ "action": "block", "contains": "git push" });
        assert_eq!(go("b", &def, &Value::Null).unwrap(), 2);
        assert_eq!(go("b", &def, &json!({ "tool_input": { "command": "git status" } })).unwrap(), 0);
    }

    #[test]
    fn script_action_forwards_stdin_and_the_exit_code() {
        let dir = std::env::temp_dir().join(format!("agentcastle-extra-script-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("scripts")).unwrap();
        std::fs::write(
            dir.join("scripts").join("s.ps1"),
            "$o = [Console]::In.ReadToEnd() | ConvertFrom-Json
if ($o.tool_input.command -like '*zzz*') { exit 2 }
exit 0
",
        )
        .unwrap();
        let def = json!({ "action": "script" });
        let hit = json!({ "tool_input": { "command": "echo zzz" } });
        let miss = json!({ "tool_input": { "command": "echo ok" } });
        let call = |e: &Value| run("s", &def, e, &e.to_string(), &dir, Instant::now());
        assert_eq!(call(&hit), Ok(2));
        assert_eq!(call(&miss), Ok(0));
        assert!(run("yok", &def, &miss, "{}", &dir, Instant::now()).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
