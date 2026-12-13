#![allow(dead_code)]

use serde_json::Value;
use std::path::PathBuf;

pub const ENV_ON: &str = "AGENTCASTLE_GUARD";
pub const ENV_PATHS: &str = "AGENTCASTLE_PROTECT";

const READ_ONLY_TOOLS: [&str; 8] = ["Read", "Glob", "Grep", "LS", "WebFetch", "WebSearch", "TodoWrite", "TaskOutput"];
const FILE_TOOLS: [&str; 4] = ["Write", "Edit", "MultiEdit", "NotebookEdit"];
const FILE_KEYS: [&str; 3] = ["file_path", "notebook_path", "path"];
const NAMES: [&str; 4] = ["hooks.d", "hooks.json", "agentcastle-extra", "agentcastle-hook"];
const WILD_PREFIXES: [&str; 11] =
    ["hoo", "hook", "hooks", "hooks.", "hooks.d", "agent", "agentc", "agentca", "agentcas", "agentcast", "agentcastle"];
pub const ENV_LANG: &str = "AGENTCASTLE_LANG";

const WORDS: [(&str, &str, &str); 12] = [
    ("invoke-expression", "bir metni kod olarak çalıştırıyor", "runs a piece of text as code"),
    ("iex", "bir metni kod olarak çalıştırıyor", "runs a piece of text as code"),
    ("-encodedcommand", "kodlanmış komut çalıştırıyor", "runs an encoded command"),
    ("-enc", "kodlanmış komut çalıştırıyor", "runs an encoded command"),
    ("frombase64string", "kodlanmış metni çözüyor", "decodes encoded text"),
    ("icacls", "dosya izinlerini değiştiriyor", "changes file permissions"),
    ("takeown", "dosya sahipliğini değiştiriyor", "changes file ownership"),
    ("set-acl", "dosya izinlerini değiştiriyor", "changes file permissions"),
    ("attrib", "dosya özniteliklerini değiştiriyor", "changes file attributes"),
    ("mklink", "bağlantı klasörü oluşturuyor", "creates a folder link"),
    ("junction", "bağlantı klasörü oluşturuyor", "creates a folder link"),
    ("symboliclink", "bağlantı klasörü oluşturuyor", "creates a folder link"),
];

pub fn english() -> bool {
    std::env::var(ENV_LANG).ok().as_deref() == Some("en")
}

#[derive(Debug, Clone, PartialEq)]
pub enum Verdict {
    Allow,
    Ask(String),
}

pub struct Guard {
    paths: Vec<String>,
    english: bool,
}

pub fn encode(paths: &[PathBuf]) -> String {
    paths.iter().map(|p| p.to_string_lossy().into_owned()).collect::<Vec<_>>().join("|")
}

fn strip_verbatim(text: &str) -> &str {
    text.strip_prefix("\\\\?\\").unwrap_or(text)
}

fn lexical(text: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for part in text.split('\\') {
        match part {
            "" | "." => {}
            ".." => {
                if parts.len() > 1 {
                    parts.pop();
                }
            }
            other => parts.push(other),
        }
    }
    let joined = parts.join("\\");
    if text.starts_with("\\\\") { format!("\\\\{joined}") } else { joined }
}

fn resolve(text: &str) -> String {
    let mut base = PathBuf::from(text);
    let mut tail: Vec<std::ffi::OsString> = Vec::new();
    loop {
        if let Ok(real) = std::fs::canonicalize(&base) {
            let mut full = real;
            for part in tail.iter().rev() {
                full.push(part);
            }
            return strip_verbatim(&full.to_string_lossy()).to_string();
        }
        match base.file_name() {
            Some(name) => {
                tail.push(name.to_os_string());
                if !base.pop() {
                    break;
                }
            }
            None => break,
        }
    }
    text.to_string()
}

pub fn normalize(raw: &str, cwd: Option<&str>) -> String {
    let cleaned = raw.trim().trim_matches(|c| c == '"' || c == '\'').replace('/', "\\");
    let text = strip_verbatim(&cleaned).to_string();
    let absolute = text.as_bytes().get(1) == Some(&b':') || text.starts_with("\\\\");
    let joined = match cwd {
        Some(dir) if !absolute => format!("{}\\{}", dir.replace('/', "\\"), text),
        _ => text,
    };
    resolve(&lexical(&joined)).to_lowercase()
}

fn within(path: &str, root: &str) -> bool {
    path == root || path.strip_prefix(root).is_some_and(|rest| rest.starts_with('\\'))
}

fn claude_settings(path: &str) -> bool {
    let parts: Vec<&str> = path.split('\\').collect();
    let n = parts.len();
    n >= 2 && parts[n - 2] == ".claude" && (parts[n - 1] == "settings.json" || parts[n - 1] == "settings.local.json")
}

fn loose(text: &str) -> String {
    text.chars()
        .filter(|c| !matches!(c, '\'' | '"' | '`' | '+' | '^' | ',' | '(' | ')' | '[' | ']' | '{' | '}' | ' ' | '\t' | '\r' | '\n'))
        .collect()
}

fn word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '-'
}

fn has_word(text: &str, word: &str) -> bool {
    let mut from = 0;
    while let Some(at) = text[from..].find(word) {
        let start = from + at;
        let end = start + word.len();
        let before = text[..start].chars().next_back().is_none_or(|c| !word_char(c));
        let after = text[end..].chars().next().is_none_or(|c| !word_char(c));
        if before && after {
            return true;
        }
        from = end;
    }
    false
}

fn wild(text: &str, prefix: &str) -> bool {
    let mut from = 0;
    while let Some(at) = text[from..].find(prefix) {
        let end = from + at + prefix.len();
        if text[end..].chars().next().is_some_and(|c| matches!(c, '*' | '?' | '[' | '~')) {
            return true;
        }
        from = end;
    }
    false
}

impl Guard {
    pub fn new(paths: &[String]) -> Guard {
        let paths = paths.iter().filter(|p| !p.trim().is_empty()).map(|p| normalize(p, None)).collect();
        Guard { paths, english: false }
    }

    pub fn in_english(mut self, english: bool) -> Guard {
        self.english = english;
        self
    }

    fn say(&self, tr: String, en: String) -> String {
        if self.english { en } else { tr }
    }

    pub fn from_env() -> Option<Guard> {
        if std::env::var(ENV_ON).ok().as_deref() != Some("1") {
            return None;
        }
        let list = std::env::var(ENV_PATHS).unwrap_or_default();
        let paths: Vec<String> = list.split('|').map(str::to_string).collect();
        Some(Guard::new(&paths).in_english(english()))
    }

    fn protected(&self, path: &str) -> bool {
        self.paths.iter().any(|root| within(path, root)) || claude_settings(path)
    }

    fn mentions(&self, flat: &str, tight: &str) -> Option<String> {
        for root in &self.paths {
            if flat.contains(root.as_str()) || tight.contains(loose(root).as_str()) {
                return Some(root.clone());
            }
        }
        for name in NAMES {
            if flat.contains(name) || tight.contains(name) {
                return Some(name.to_string());
            }
        }
        if (flat.contains("agentcastle") || tight.contains("agentcastle")) && (flat.contains("appdata") || flat.contains("roaming")) {
            return Some(self.say("AgentCastle veri klasörü".to_string(), "AgentCastle data folder".to_string()));
        }
        if flat.contains(".claude\\settings") || tight.contains(".claude\\settings") {
            return Some(self.say("Claude ayar dosyası".to_string(), "Claude settings file".to_string()));
        }
        None
    }

    fn judge_command(&self, command: &str, cwd: Option<&str>) -> Verdict {
        let flat = command.to_lowercase().replace('/', "\\");
        let tight = loose(&flat);
        if let Some(what) = self.mentions(&flat, &tight) {
            return Verdict::Ask(self.say(
                format!("Komut hook dosyalarına ya da AgentCastle ayarlarına dokunabilir ({what})."),
                format!("The command may touch hook files or AgentCastle settings ({what})."),
            ));
        }
        for prefix in WILD_PREFIXES {
            if wild(&flat, prefix) {
                return Verdict::Ask(self.say(
                    "Komut joker karakterle hook dosyalarını ya da AgentCastle klasörünü hedefleyebilir.".to_string(),
                    "The command may target hook files or the AgentCastle folder with a wildcard.".to_string(),
                ));
            }
        }
        for (word, why, why_en) in WORDS {
            if has_word(&flat, word) {
                return Verdict::Ask(self.say(
                    format!("Komut {why}; korumayı aşmak için kullanılabilir."),
                    format!("The command {why_en}; this can be used to get around the protection."),
                ));
            }
        }
        if let Some(what) = cwd.and_then(|dir| self.walks_into(command, dir, 0)) {
            return Verdict::Ask(self.say(
                format!("Komut korunan bir klasöre dokunabilir: {what}"),
                format!("The command may touch a protected folder: {what}"),
            ));
        }
        Verdict::Allow
    }

    pub fn judge(&self, event: &Value) -> Verdict {
        let tool = event.get("tool_name").and_then(Value::as_str).unwrap_or("");
        if READ_ONLY_TOOLS.contains(&tool) {
            return Verdict::Allow;
        }
        let Some(input) = event.get("tool_input").filter(|i| i.is_object()) else {
            return Verdict::Allow;
        };
        if let Some(command) = input.get("command").and_then(Value::as_str) {
            return self.judge_command(command, event.get("cwd").and_then(Value::as_str));
        }
        let cwd = event.get("cwd").and_then(Value::as_str);
        for key in FILE_KEYS {
            if let Some(path) = input.get(key).and_then(Value::as_str) {
                let real = normalize(path, cwd);
                if self.protected(&real) {
                    return Verdict::Ask(self.say(
                        format!("{tool} korunan bir yola yazıyor: {path}"),
                        format!("{tool} is writing to a protected path: {path}"),
                    ));
                }
            }
        }
        if !FILE_TOOLS.contains(&tool) {
            let mut found = None;
            walk(input, &mut |text| {
                if found.is_none() {
                    let flat = text.to_lowercase().replace('/', "\\");
                    let tight = loose(&flat);
                    found = self.mentions(&flat, &tight);
                }
            });
            if let Some(what) = found {
                return Verdict::Ask(self.say(
                    format!("{tool} aracı hook dosyalarına ya da AgentCastle ayarlarına dokunabilir ({what})."),
                    format!("The {tool} tool may touch hook files or AgentCastle settings ({what})."),
                ));
            }
        }
        Verdict::Allow
    }
}

fn walk(value: &Value, visit: &mut dyn FnMut(&str)) {
    match value {
        Value::String(text) => visit(text),
        Value::Array(items) => items.iter().for_each(|item| walk(item, visit)),
        Value::Object(map) => map.values().for_each(|item| walk(item, visit)),
        _ => {}
    }
}

const CHANGE_DIR: [&str; 5] = ["cd", "chdir", "pushd", "set-location", "sl"];
const SKIPPED_PREFIXES: [&str; 4] = ["sudo", "command", "nohup", "time"];
const SHELLS: [&str; 6] = ["bash", "sh", "zsh", "cmd", "powershell", "pwsh"];
const REMOVERS: [&str; 13] =
    ["rm", "rmdir", "rd", "del", "erase", "remove-item", "ri", "mv", "move", "move-item", "ren", "rename", "rename-item"];
const READERS: [&str; 19] = [
    "ls", "dir", "cat", "type", "head", "tail", "grep", "rg", "findstr", "select-string", "get-content", "get-childitem", "gci",
    "test-path", "wc", "stat", "tree", "echo", "write-output",
];

#[derive(Debug, PartialEq)]
enum Token {
    Word(String),
    Redirect,
    Break,
}

fn tokens(command: &str) -> Vec<Token> {
    let mut out = Vec::new();
    let mut word = String::new();
    let mut quote = None;
    for c in command.chars() {
        if let Some(open) = quote {
            if c == open { quote = None } else { word.push(c) }
            continue;
        }
        let mark = match c {
            '"' | '\'' => {
                quote = Some(c);
                continue;
            }
            ';' | '|' | '&' | '\n' | '\r' | '(' | ')' | '`' => Some(Token::Break),
            '>' | '<' => Some(Token::Redirect),
            ' ' | '\t' | ',' | '{' | '}' => None,
            other => {
                word.push(other);
                continue;
            }
        };
        if !word.is_empty() {
            out.push(Token::Word(std::mem::take(&mut word)));
        }
        out.extend(mark);
    }
    if !word.is_empty() {
        out.push(Token::Word(word));
    }
    out
}

fn verb_name(word: &str) -> String {
    let lower = word.to_lowercase();
    let last = lower.rsplit(['/', '\\']).next().unwrap_or("");
    last.strip_suffix(".exe").unwrap_or(last).to_string()
}

fn argument_path(word: &str) -> Option<&str> {
    if let Some(flag) = word.strip_prefix('-') {
        return flag.split_once(['=', ':']).map(|(_, value)| value);
    }
    Some(word)
}

fn from_git_bash(path: &str) -> String {
    let b = path.as_bytes();
    if b.len() >= 2 && b[0] == b'/' && b[1].is_ascii_alphabetic() && (b.len() == 2 || b[2] == b'/') {
        return format!("{}:\\{}", b[1] as char, path.get(3..).unwrap_or(""));
    }
    path.to_string()
}

fn glob(pattern: &str, name: &str) -> bool {
    let (p, n): (Vec<char>, Vec<char>) = (pattern.chars().collect(), name.chars().collect());
    let (mut i, mut j, mut star) = (0, 0, None);
    while j < n.len() {
        if i < p.len() && (p[i] == '?' || p[i] == n[j]) {
            i += 1;
            j += 1;
        } else if i < p.len() && p[i] == '*' {
            star = Some((i, j));
            i += 1;
        } else if let Some((at, from)) = star {
            i = at + 1;
            j = from + 1;
            star = Some((at, from + 1));
        } else {
            return false;
        }
    }
    p[i..].iter().all(|c| *c == '*')
}

impl Guard {
    fn reaches(&self, target: &str, removes: bool) -> bool {
        let (parent, last) = target.rsplit_once('\\').unwrap_or(("", target));
        if last.contains(['*', '?']) {
            return self.protected(parent)
                || self.paths.iter().any(|root| {
                    root.strip_prefix(parent)
                        .and_then(|rest| rest.strip_prefix('\\'))
                        .is_some_and(|rest| removes && glob(last, rest.split('\\').next().unwrap_or("")))
                });
        }
        self.protected(target) || (removes && self.paths.iter().any(|root| within(root, target)))
    }

    fn walks_into(&self, command: &str, cwd: &str, depth: u8) -> Option<String> {
        let all = tokens(command);
        let mut dir = cwd.to_string();
        for part in all.split(|t| *t == Token::Break) {
            let mut words = Vec::new();
            let mut targets = Vec::new();
            let mut redirected = false;
            for token in part {
                match token {
                    Token::Word(w) if redirected => {
                        targets.push(w.as_str());
                        redirected = false;
                    }
                    Token::Word(w) => words.push(w.as_str()),
                    _ => redirected = true,
                }
            }
            let start = words.iter().position(|w| !w.contains('=') && !SKIPPED_PREFIXES.contains(&verb_name(w).as_str()));
            let (verb, args) = match start {
                Some(at) => (verb_name(words[at]), &words[at + 1..]),
                None => (String::new(), &words[..0]),
            };
            let at = |word: &str| normalize(&from_git_bash(word), Some(&dir));
            for target in targets {
                if self.reaches(&at(target), false) {
                    return Some(target.to_string());
                }
            }
            if CHANGE_DIR.contains(&verb.as_str()) {
                if let Some(to) = args.iter().filter(|a| !a.eq_ignore_ascii_case("/d")).find_map(|a| argument_path(a)) {
                    dir = at(to);
                }
                continue;
            }
            if SHELLS.contains(&verb.as_str()) && depth < 3 {
                let flag = args.iter().position(|a| ["-c", "-lc", "/c", "-command"].iter().any(|f| a.eq_ignore_ascii_case(f)));
                if let Some(found) = flag.and_then(|i| self.walks_into(&args[i + 1..].join(" "), &dir, depth + 1)) {
                    return Some(found);
                }
            }
            let has = |flags: &[&str]| args.iter().any(|a| flags.iter().any(|f| a.starts_with(f)));
            let finds_and_changes = verb == "find" && has(&["-delete", "-exec", "-ok", "-fprint"]);
            let reads = READERS.contains(&verb.as_str()) || (verb == "find" && !finds_and_changes) || (verb == "sed" && !has(&["-i"]));
            if reads {
                continue;
            }
            let removes = finds_and_changes || REMOVERS.contains(&verb.as_str());
            for word in args.iter().filter_map(|a| argument_path(a)) {
                if self.reaches(&at(word), removes) {
                    return Some(word.to_string());
                }
            }
        }
        None
    }
}

pub fn ask_output(reason: &str, english: bool) -> String {
    let title = if english { "AgentCastle protection" } else { "AgentCastle koruması" };
    serde_json::json!({
        "hookSpecificOutput": {
            "hookEventName": "PreToolUse",
            "permissionDecision": "ask",
            "permissionDecisionReason": format!("{title}: {reason}"),
        }
    })
    .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn setup(name: &str) -> (PathBuf, Guard) {
        let root = std::env::temp_dir().join(format!("agentcastle-guard-{name}-{}", std::process::id()));
        std::fs::create_dir_all(root.join("data").join("hooks.d")).unwrap();
        std::fs::create_dir_all(root.join("data2")).unwrap();
        std::fs::create_dir_all(root.join("work")).unwrap();
        let guard = Guard::new(&[root.join("data").to_string_lossy().into_owned()]);
        (root, guard)
    }

    fn file(tool: &str, path: &str) -> Value {
        json!({ "tool_name": tool, "tool_input": { "file_path": path } })
    }

    fn shell(tool: &str, command: &str) -> Value {
        json!({ "tool_name": tool, "tool_input": { "command": command } })
    }

    fn asks(v: Verdict) -> bool {
        matches!(v, Verdict::Ask(_))
    }

    #[test]
    fn file_tools_ask_for_protected_paths_however_they_are_written() {
        let (root, guard) = setup("files");
        let data = root.join("data").to_string_lossy().into_owned();
        let upper = data.to_uppercase();
        let slashes = data.replace('\\', "/");
        for tool in ["Write", "Edit", "MultiEdit", "NotebookEdit"] {
            assert!(asks(guard.judge(&file(tool, &format!("{data}\\hooks.d\\x.json")))));
            assert!(asks(guard.judge(&file(tool, &format!("{upper}\\HOOKS.D\\new.json")))));
            assert!(asks(guard.judge(&file(tool, &format!("{slashes}/hooks.d/../settings.json")))));
            assert!(asks(guard.judge(&file(tool, &format!("{data}\\work\\..\\hooks.json")))));
        }
        assert!(asks(guard.judge(&json!({ "tool_name": "Edit", "cwd": data, "tool_input": { "file_path": "hooks.d\\a.json" } }))));
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn nearby_paths_reading_and_content_are_not_touched() {
        let (root, guard) = setup("near");
        let data = root.join("data").to_string_lossy().into_owned();
        let other = root.join("data2").join("a.txt").to_string_lossy().into_owned();
        let work = root.join("work").join("not.txt").to_string_lossy().into_owned();
        assert_eq!(guard.judge(&file("Write", &other)), Verdict::Allow);
        assert_eq!(guard.judge(&file("Edit", &work)), Verdict::Allow);
        assert_eq!(guard.judge(&file("Read", &format!("{data}\\hooks.d\\x.json"))), Verdict::Allow);
        assert_eq!(guard.judge(&json!({ "tool_name": "Grep", "tool_input": { "path": data, "pattern": "x" } })), Verdict::Allow);
        let edit = json!({ "tool_name": "Edit", "tool_input": { "file_path": work, "new_string": "see hooks.d and hooks.json here" } });
        assert_eq!(guard.judge(&edit), Verdict::Allow);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn claude_settings_files_are_protected_everywhere() {
        let (root, guard) = setup("settings");
        std::fs::create_dir_all(root.join("work").join(".claude")).unwrap();
        let project = root.join("work").join(".claude").join("settings.json").to_string_lossy().into_owned();
        let local = root.join("work").join(".claude").join("settings.local.json").to_string_lossy().into_owned();
        let other = root.join("work").join(".claude").join("notes.md").to_string_lossy().into_owned();
        assert!(asks(guard.judge(&file("Write", &project))));
        assert!(asks(guard.judge(&file("Edit", &local))));
        assert_eq!(guard.judge(&file("Write", &other)), Verdict::Allow);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn shell_commands_that_name_or_disguise_the_protected_places_ask() {
        let (root, guard) = setup("shell");
        let data = root.join("data").to_string_lossy().into_owned();
        let cases = [
            format!("Set-Content {data}\\hooks.d\\x.json x"),
            format!("Remove-Item {}\\hooks.d", data.replace('\\', "/")),
            "Set-Content ('C:\\a\\hooks' + '.d\\x.json') x".to_string(),
            "Set-Content \"C:\\a\\ho\"\"oks.d\\x\" x".to_string(),
            "Remove-Item -Recurse C:\\a\\hooks.*".to_string(),
            "Set-Content C:\\a\\hooks.?\\x.json x".to_string(),
            "Set-Content C:\\a\\HOOKS~1\\x.json x".to_string(),
            "cd C:\\a; Remove-Item -Recurse .\\hoo*".to_string(),
            "cat $env:APPDATA\\agentcastle\\settings.json".to_string(),
            "Remove-Item $env:APPDATA\\agent*".to_string(),
            "Set-Content ~\\.claude\\settings.json x".to_string(),
            "iex $payload".to_string(),
            "powershell -EncodedCommand AAAA".to_string(),
            "icacls C:\\a /grant everyone:F".to_string(),
            "attrib -r C:\\a\\x.json".to_string(),
            "cmd /c mklink /J C:\\x C:\\y".to_string(),
            "[IO.File]::WriteAllText([Text.Encoding]::UTF8.GetString([Convert]::FromBase64String('AAAA')), 'x')".to_string(),
        ];
        for command in &cases {
            for tool in ["Bash", "PowerShell"] {
                assert!(asks(guard.judge(&shell(tool, command))), "{command}");
            }
        }
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn ordinary_commands_pass() {
        let (root, guard) = setup("plain");
        for command in [
            "git status",
            "git commit -m \"duzeltme\"",
            "cargo test --offline",
            "echo merhaba",
            "ls -la ./src",
            "npm run build",
            "Get-ChildItem -Recurse -Filter *.rs",
            "python -m pytest tests/test_x.py",
            "rm -rf ./build",
        ] {
            assert_eq!(guard.judge(&shell("Bash", command)), Verdict::Allow, "{command}");
        }
        std::fs::remove_dir_all(&root).unwrap();
    }

    fn inside(cwd: &std::path::Path, command: &str) -> Value {
        json!({ "tool_name": "Bash", "cwd": cwd, "tool_input": { "command": command } })
    }

    #[test]
    fn short_names_of_protected_folders_ask_when_a_command_can_change_them() {
        let (root, guard) = setup("short");
        for command in [
            "rm -rf data",
            "rm -rf data/scripts",
            "mv data eski",
            "Remove-Item -Recurse -Force .\\DATA",
            "Remove-Item -Path:data",
            "cd data && rm -rf scripts",
            "cd work; rm -rf ../data",
            "echo x > data/a.txt",
            "cat work/a > data/a",
            "rm -rf .",
            "rm -rf *",
            "rm -rf dat*",
            "find data -delete",
            "bash -c \"rm -rf data\"",
            "echo $(rm -rf data)",
            "FOO=1 sudo /bin/rm -rf data",
        ] {
            assert!(asks(guard.judge(&inside(&root, command))), "{command}");
        }
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn reading_and_unrelated_commands_stay_quiet_in_the_same_folder() {
        let (root, guard) = setup("quiet");
        for command in [
            "ls data",
            "cat data/a.txt",
            "grep -r x data",
            "find data -name a",
            "sed -n 1p data/a",
            "echo data",
            "cd data && ls",
            "rm -rf build",
            "rm -rf data2",
            "rm *.log",
            "cd work && rm -rf data",
            "cp work/a work/b",
            "git status",
        ] {
            assert_eq!(guard.judge(&inside(&root, command)), Verdict::Allow, "{command}");
        }
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn git_bash_drive_paths_are_recognised() {
        let guard = Guard::new(&["C:\\zz\\home\\Hooklar".to_string()]);
        assert!(asks(guard.judge(&inside(std::path::Path::new("C:\\zz"), "rm -rf /c/zz/home/Hooklar"))));
        assert!(asks(guard.judge(&inside(std::path::Path::new("C:\\zz\\other"), "rm -rf /c/zz/home"))));
        assert_eq!(guard.judge(&inside(std::path::Path::new("C:\\zz"), "rm -rf /c/zz/home2")), Verdict::Allow);
    }

    #[test]
    fn other_tools_that_mention_protected_places_ask() {
        let (root, guard) = setup("mcp");
        let data = root.join("data").to_string_lossy().into_owned();
        let write = json!({ "tool_name": "mcp__files__write", "tool_input": { "target": { "name": format!("{data}\\hooks.d\\a.json") }, "text": "x" } });
        assert!(asks(guard.judge(&write)));
        let fine = json!({ "tool_name": "mcp__files__write", "tool_input": { "target": "C:\\work\\a.txt", "text": "x" } });
        assert_eq!(guard.judge(&fine), Verdict::Allow);
        assert_eq!(guard.judge(&json!({ "tool_name": "Task", "tool_input": "x" })), Verdict::Allow);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn the_guard_exists_only_when_the_app_switches_it_on() {
        unsafe {
            std::env::remove_var(ENV_ON);
        }
        assert!(Guard::from_env().is_none());
        let english: Value = serde_json::from_str(&ask_output("why", true)).unwrap();
        assert_eq!(english["hookSpecificOutput"]["permissionDecisionReason"], "AgentCastle protection: why");
        assert_eq!(
            Guard::new(&[]).in_english(true).judge(&json!({ "tool_name": "Bash", "tool_input": { "command": "iex $x" } })),
            Verdict::Ask("The command runs a piece of text as code; this can be used to get around the protection.".to_string())
        );
        let out: Value = serde_json::from_str(&ask_output("neden", false)).unwrap();
        assert_eq!(out["hookSpecificOutput"]["permissionDecision"], "ask");
        assert!(out["hookSpecificOutput"]["permissionDecisionReason"].as_str().unwrap().contains("neden"));
        assert_eq!(encode(&[PathBuf::from("C:\\a"), PathBuf::from("C:\\b")]), "C:\\a|C:\\b");
    }
}
