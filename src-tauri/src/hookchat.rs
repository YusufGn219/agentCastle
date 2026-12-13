use crate::hooks::{check_draft, extra_events, ExtraDraft};
use crate::kits::Kind;
use serde::Serialize;
use serde_json::Value;
use std::ffi::OsString;
use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const TIMEOUT: Duration = Duration::from_secs(150);
const BUDGET_USD: &str = "0.25";
const MODEL: &str = "sonnet";
const CATEGORIES: [&str; 5] = ["security", "notify", "context", "log", "other"];

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatReply {
    pub reply: String,
    pub draft: Option<ExtraDraft>,
    pub cost: f64,
}

pub fn system_prompt(language: &str) -> String {
    let speak = if language == "en" { "English" } else { "Türkçe" };
    format!(
        "Sen AgentCastle uygulamasının hook yazıcısısın. Kullanıcıyla {speak} sohbet edip bir Claude Code hook tanımı yazarsın. Cevapların kısa ve net olsun.\n\
Kurallar:\n\
- İstek belirsizse önce en fazla bir iki kısa soru sor ve ready=false döndür. Yeterince açıksa ready=true ile tanımı ver.\n\
- Olaylar: {events}.\n\
- matcher yalnızca PreToolUse, PostToolUse, PostToolUseFailure, PermissionRequest, PermissionDenied için anlamlıdır: araç adı (Bash, Edit, Write...) ya da Bash|Edit gibi seçenek listesi. Yoksa boş bırak.\n\
- Windows'ta Claude komutları Bash ya da PowerShell aracıyla çalıştırır. Komut inceleyen bir hook için matcher'ı Bash|PowerShell yaz, yalnızca Bash yazma; yoksa PowerShell komutları kaçar.\n\
- Hook stdin'den olay JSON'u alır. Araç olaylarında alanlar: tool_name, tool_input (Bash için tool_input.command). UserPromptSubmit olayında prompt alanı vardır.\n\
- Engellemek için stderr'e nedeni yazıp exit 2 ile çık. Geçirmek için exit 0. Claude'a bağlam eklemek için stdout'a {{\"hookSpecificOutput\":{{\"hookEventName\":\"<olay>\",\"additionalContext\":\"<metin>\"}}}} yaz.\n\
- action değerleri: block (contains: komutta ya da istemde büyük/küçük harf fark etmeden aranan düz ifade, boşsa her seferinde engeller; text: engel nedeni), context (text: Claude'a eklenecek bağlam), log (text: kayda yazılacak metin), script (PowerShell betiği, script alanı).\n\
- Basit bir ifade yetiyorsa block kullan. Birden çok koşul, düzenli ifade, dosya ya da JSON incelemesi gerekiyorsa script yaz.\n\
- Betik kısa ve güvenli olsun: dosya silme, ağ çağrısı, kayıt defteri yazma, Invoke-Expression yok. Girdiyi şöyle oku: $olay = [Console]::In.ReadToEnd() | ConvertFrom-Json.\n\
- Önceki denemenin sonucu verilirse (örnek komut, çıkış kodu, çıktı) betiği ona göre düzelt ve yeni tam tanımı ver.\n\
- Tanımın sınırlarını reply içinde dürüstçe söyle (ör. yalnızca metin eşleştirmesi, dolaylı çağrıları yakalamaz).\n\
- name: küçük harf, rakam ve tire; en çok 48 karakter. description: tek cümle.\n\
- category: security (koruma, engelleme), notify (bildirim, ses), context (Claude'a bilgi ekleme), log (kayıt tutma) ya da other.\n\
- ready=false iken diğer alanları boş metin yap.",
        events = extra_events().join(", "),
    )
}

pub const SCHEMA: &str = r#"{"type":"object","properties":{"reply":{"type":"string"},"ready":{"type":"boolean"},"name":{"type":"string"},"description":{"type":"string"},"event":{"type":"string"},"matcher":{"type":"string"},"action":{"type":"string","enum":["block","context","log","script",""]},"text":{"type":"string"},"contains":{"type":"string"},"script":{"type":"string"},"category":{"type":"string","enum":["security","notify","context","log","other",""]}},"required":["reply","ready","name","description","event","matcher","action","text","contains","script","category"]}"#;

fn valid_session(id: &str) -> bool {
    id.len() == 36 && id.chars().all(|c| c.is_ascii_hexdigit() || c == '-')
}

pub fn build_args(session: &str, resume: bool, message: &str, language: &str) -> Vec<OsString> {
    chat_args(session, resume, message, &system_prompt(language), SCHEMA)
}

fn chat_args(session: &str, resume: bool, message: &str, system: &str, schema: &str) -> Vec<OsString> {
    let mut args: Vec<OsString> = Vec::new();
    for part in [
        "-p",
        message,
        "--model",
        MODEL,
        "--tools",
        "",
        "--setting-sources",
        "",
        "--strict-mcp-config",
        "--disable-slash-commands",
        "--output-format",
        "json",
        "--max-budget-usd",
        BUDGET_USD,
        "--json-schema",
        schema,
        "--system-prompt",
    ] {
        args.push(part.into());
    }
    args.push(system.into());
    args.push("--settings".into());
    args.push(crate::hooks::own_memory_only().to_string().into());
    args.push(if resume { "--resume" } else { "--session-id" }.into());
    args.push(session.into());
    args
}

fn slug(name: &str) -> String {
    let mut out = String::new();
    for c in name.trim().to_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    out.trim_matches('-').chars().take(48).collect::<String>().trim_matches('-').to_string()
}

fn structured(stdout: &str) -> Result<(Value, f64), String> {
    let outer: Value = serde_json::from_str(stdout.trim()).map_err(|e| format!("answer: {e}"))?;
    let cost = outer.get("total_cost_usd").and_then(Value::as_f64).unwrap_or(0.0);
    if outer.get("is_error").and_then(Value::as_bool) == Some(true) {
        let why = outer.get("result").and_then(Value::as_str).unwrap_or("error");
        return Err(why.to_string());
    }
    let inner: Value = match outer.get("structured_output").filter(|v| v.is_object()) {
        Some(v) => v.clone(),
        None => {
            let text = outer.get("result").and_then(Value::as_str).unwrap_or("");
            serde_json::from_str(text).map_err(|_| format!("unexpected answer: {}", text.chars().take(200).collect::<String>()))?
        }
    };
    Ok((inner, cost))
}

pub fn parse_answer(stdout: &str) -> Result<ChatReply, String> {
    let (inner, cost) = structured(stdout)?;
    let get = |key: &str| inner.get(key).and_then(Value::as_str).unwrap_or("").to_string();
    let mut reply = get("reply");
    let ready = inner.get("ready").and_then(Value::as_bool) == Some(true);
    let mut draft = None;
    if ready {
        let candidate = ExtraDraft {
            id: slug(&get("name")),
            event: get("event"),
            matcher: get("matcher"),
            description: get("description"),
            action: get("action"),
            text: get("text"),
            contains: get("contains"),
            script: get("script"),
            category: Some(get("category")).filter(|c| CATEGORIES.contains(&c.as_str())).unwrap_or_default(),
        };
        match check_draft(&candidate) {
            Ok(()) => draft = Some(candidate),
            Err(field) => reply = format!("{reply}\n\n({field}: the definition is incomplete, ask me to fix it)"),
        }
    }
    Ok(ChatReply { reply, draft, cost })
}

pub const KIT_SCHEMA: &str = r#"{"type":"object","properties":{"reply":{"type":"string"},"ready":{"type":"boolean"},"name":{"type":"string"},"description":{"type":"string"},"body":{"type":"string"}},"required":["reply","ready","name","description","body"]}"#;

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KitDraft {
    pub name: String,
    pub description: String,
    pub body: String,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KitReply {
    pub reply: String,
    pub draft: Option<KitDraft>,
    pub cost: f64,
}

pub fn kit_prompt(kind: Kind, language: &str) -> String {
    let speak = if language == "en" { "English" } else { "Türkçe" };
    let (what, shape) = match kind {
        Kind::Agent => (
            "alt ajan (subagent)",
            "body ajanın sistem talimatıdır: rolü, ne yapacağı, ne yapmayacağı, neyi nasıl raporlayacağı.",
        ),
        Kind::Skill => (
            "skill",
            "body skill'in talimatıdır: ne zaman uygulanacağı, sıralı adımlar, dikkat edilecekler ve çıktının biçimi.",
        ),
    };
    format!(
        "Sen AgentCastle uygulamasının {what} yazıcısısın. Kullanıcıyla {speak} sohbet edip bir Claude Code {what} tanımı yazarsın. Cevapların kısa ve net olsun.\n\
Kurallar:\n\
- İstek belirsizse önce en fazla bir iki kısa soru sor ve ready=false döndür. Yeterince açıksa ready=true ile tanımı ver.\n\
- name: kısa bir ad. description: Claude'un bunu ne zaman kullanacağını anlatan bir iki cümle.\n\
- {shape}\n\
- body içine frontmatter, araç izni, hook ya da model ayarı yazma; yalnız düz Markdown talimat yaz.\n\
- Talimat silme, commit, push ya da canlı sisteme yazma gibi işler içeriyorsa kullanıcıdan onay istemesini yaz.\n\
- ready=false iken diğer alanları boş metin yap."
    )
}

pub fn parse_kit_answer(stdout: &str) -> Result<KitReply, String> {
    let (inner, cost) = structured(stdout)?;
    let get = |key: &str| inner.get(key).and_then(Value::as_str).unwrap_or("").trim().to_string();
    let draft = KitDraft { name: get("name"), description: get("description"), body: get("body") };
    let ready = inner.get("ready").and_then(Value::as_bool) == Some(true)
        && !draft.name.is_empty()
        && !draft.description.is_empty()
        && !draft.body.is_empty();
    Ok(KitReply { reply: get("reply"), draft: ready.then_some(draft), cost })
}

pub fn send_kit(
    program: &Path,
    cwd: &Path,
    session: &str,
    resume: bool,
    message: &str,
    kind: Kind,
    language: &str,
) -> Result<KitReply, String> {
    let args = chat_args(session, resume, message, &kit_prompt(kind, language), KIT_SCHEMA);
    parse_kit_answer(&run(program, cwd, session, message, args)?)
}

pub fn send(program: &Path, cwd: &Path, session: &str, resume: bool, message: &str, language: &str) -> Result<ChatReply, String> {
    parse_answer(&run(program, cwd, session, message, build_args(session, resume, message, language))?)
}

fn run(program: &Path, cwd: &Path, session: &str, message: &str, args: Vec<OsString>) -> Result<String, String> {
    if !valid_session(session) {
        return Err("session id".to_string());
    }
    if message.trim().is_empty() {
        return Err("empty message".to_string());
    }
    std::fs::create_dir_all(cwd).map_err(|e| format!("{}: {e}", cwd.display()))?;
    let mut command = Command::new(program);
    command
        .args(args)
        .current_dir(cwd)
        .env_remove("NO_COLOR")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    let mut child = command.spawn().map_err(|e| format!("{}: {e}", program.display()))?;
    let mut out = child.stdout.take();
    let mut err = child.stderr.take();
    let read_out = std::thread::spawn(move || {
        let mut text = String::new();
        if let Some(o) = out.as_mut() {
            let _ = o.read_to_string(&mut text);
        }
        text
    });
    let read_err = std::thread::spawn(move || {
        let mut text = String::new();
        if let Some(e) = err.as_mut() {
            let _ = e.read_to_string(&mut text);
        }
        text
    });
    let started = Instant::now();
    let status = loop {
        match child.try_wait().map_err(|e| e.to_string())? {
            Some(status) => break status,
            None if started.elapsed() >= TIMEOUT => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("timed out".to_string());
            }
            None => std::thread::sleep(Duration::from_millis(50)),
        }
    };
    let stdout = read_out.join().unwrap_or_default();
    let stderr = read_err.join().unwrap_or_default();
    if stdout.trim().is_empty() {
        let why = if stderr.trim().is_empty() { format!("exit {:?}", status.code()) } else { stderr.trim().chars().take(400).collect() };
        return Err(why);
    }
    Ok(stdout)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn answer(inner: Value) -> String {
        json!({ "is_error": false, "total_cost_usd": 0.012, "result": inner.to_string() }).to_string()
    }

    #[test]
    fn a_ready_answer_becomes_a_checked_draft_with_a_clean_id() {
        let inner = json!({
            "reply": "Hazır.", "ready": true, "name": " Git Push Engelle! ", "description": "d", "event": "PreToolUse",
            "matcher": "Bash", "action": "block", "text": "neden", "contains": "git push", "script": "", "category": "security"
        });
        let reply = parse_answer(&answer(inner)).unwrap();
        let draft = reply.draft.unwrap();
        assert_eq!((draft.id.as_str(), draft.contains.as_str(), draft.matcher.as_str()), ("git-push-engelle", "git push", "Bash"));
        assert_eq!(reply.cost, 0.012);
        assert_eq!(draft.category, "security");
    }

    #[test]
    fn a_question_or_a_broken_definition_gives_no_draft() {
        let ask = json!({ "reply": "Hangi dal?", "ready": false, "name": "", "description": "", "event": "", "matcher": "", "action": "", "text": "", "contains": "", "script": "" });
        let reply = parse_answer(&answer(ask)).unwrap();
        assert!(reply.draft.is_none() && reply.reply == "Hangi dal?");
        let broken = json!({ "reply": "x", "ready": true, "name": "a", "description": "", "event": "Setup", "matcher": "", "action": "block", "text": "", "contains": "", "script": "" });
        let reply = parse_answer(&answer(broken)).unwrap();
        assert!(reply.draft.is_none() && reply.reply.contains("event"));
    }

    #[test]
    fn a_kit_draft_needs_every_field() {
        let full = json!({ "reply": "Hazır.", "ready": true, "name": "İnceleyici", "description": "d", "body": "b" });
        let reply = parse_kit_answer(&answer(full)).unwrap();
        assert_eq!(reply.draft.unwrap().name, "İnceleyici");
        let empty = json!({ "reply": "?", "ready": true, "name": "a", "description": "d", "body": " " });
        assert!(parse_kit_answer(&answer(empty)).unwrap().draft.is_none());
        assert!(kit_prompt(Kind::Skill, "en").contains("English"));
    }

    #[test]
    fn errors_and_garbage_are_reported() {
        let failed = json!({ "is_error": true, "result": "Not logged in" }).to_string();
        assert_eq!(parse_answer(&failed), Err("Not logged in".to_string()));
        assert!(parse_answer("kırık").is_err());
        assert!(parse_answer(&json!({ "is_error": false, "result": "düz metin" }).to_string()).is_err());
    }

    #[test]
    fn the_first_message_opens_a_session_and_later_ones_resume_it() {
        let id = "123e4567-e89b-12d3-a456-426614174000";
        let first = build_args(id, false, "merhaba", "tr");
        let later = build_args(id, true, "devam", "tr");
        assert!(first.iter().any(|a| a == "--session-id") && !first.iter().any(|a| a == "--resume"));
        assert!(later.iter().any(|a| a == "--resume") && !later.iter().any(|a| a == "--session-id"));
        for args in [&first, &later] {
            assert!(args.iter().any(|a| a == "--strict-mcp-config") && args.iter().any(|a| a == "--disable-slash-commands"));
            assert!(!args.iter().any(|a| a == "--bare"));
        }
        assert!(valid_session(id) && !valid_session("../x") && !valid_session(""));
        assert_eq!(slug("--A  b--"), "a-b");
    }
}
