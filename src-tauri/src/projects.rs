use serde::Serialize;
use std::fs;
use std::io;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Status {
    Active,
    Waiting,
    Closed,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    pub name: String,
    pub alias: Option<String>,
    pub summary: String,
    pub status: Status,
    pub last_session: Option<String>,
    pub code_dir: Option<String>,
    pub code_missing: bool,
    pub card: Option<String>,
}

const HEADINGS: [&str; 3] = ["## proje tablosu", "## projects", "## project table"];
const NO_CODE: [&str; 6] = ["yok", "none", "no", "-", "—", "n/a"];
const RESERVED: [&str; 8] = ["kararlar", "toplantilar", "con", "prn", "aux", "nul", "com1", "lpt1"];
const NAME_CHARS: usize = 60;

fn status_of(word: &str) -> Status {
    match word.to_lowercase().as_str() {
        "aktif" | "active" => Status::Active,
        "beklemede" | "on hold" | "waiting" => Status::Waiting,
        "kapalı" | "closed" => Status::Closed,
        _ => Status::Unknown,
    }
}

pub fn parse_card(folder: &str, markdown: &str) -> Option<Project> {
    let mut lines = markdown.trim_start_matches('\u{feff}').lines();
    if lines.next()?.trim() != "---" {
        return None;
    }
    let mut project = Project {
        name: String::new(),
        alias: None,
        summary: String::new(),
        status: Status::Active,
        last_session: None,
        code_dir: None,
        code_missing: false,
        card: Some(format!("{folder}/memory")),
    };
    for line in lines {
        if line.trim() == "---" {
            break;
        }
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let value = value.trim().trim_matches(['"', '\'', '`']);
        match key.trim() {
            "proje" | "project" => project.name = value.to_string(),
            "durum" | "status" => project.status = status_of(value),
            "ozet" | "summary" => project.summary = value.to_string(),
            "son_oturum" | "last_session" => project.last_session = (!value.is_empty()).then(|| value.to_string()),
            "kod" | "code" => {
                project.code_dir =
                    (!value.is_empty() && !NO_CODE.contains(&value.to_lowercase().as_str())).then(|| value.to_string())
            }
            _ => {}
        }
    }
    (!project.name.is_empty()).then_some(project)
}

pub fn sort_projects(projects: &mut [Project]) {
    projects.sort_by(|a, b| {
        a.status
            .cmp(&b.status)
            .then_with(|| b.last_session.cmp(&a.last_session))
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
}

pub fn load(vault: &Path) -> io::Result<Vec<Project>> {
    let mut projects = Vec::new();
    for entry in fs::read_dir(vault)?.flatten() {
        let Ok(text) = fs::read_to_string(entry.path().join("memory.md")) else {
            continue;
        };
        if let Some(project) = parse_card(&entry.file_name().to_string_lossy(), &text) {
            projects.push(project);
        }
    }
    sort_projects(&mut projects);
    Ok(projects)
}

fn cell(text: &str) -> String {
    text.replace('|', "\\|")
}

fn table(projects: &[Project], english: bool) -> String {
    let mut text = String::from(if english {
        "| Project | State | Code | Card |\n|---|---|---|---|\n"
    } else {
        "| Proje | Durum | Kod | Hafıza |\n|---|---|---|---|\n"
    });
    for p in projects {
        let word = match (p.status, english) {
            (Status::Active, false) => "aktif",
            (Status::Waiting, false) => "beklemede",
            (Status::Closed, false) => "kapalı",
            (Status::Unknown, false) => "bilinmiyor",
            (Status::Active, true) => "active",
            (Status::Waiting, true) => "on hold",
            (Status::Closed, true) => "closed",
            (Status::Unknown, true) => "unknown",
        };
        let mut state: Vec<String> = Vec::new();
        if !p.summary.is_empty() {
            state.push(p.summary.clone());
        }
        state.push(word.to_string());
        if let Some(date) = &p.last_session {
            state.push(format!("{} {date}", if english { "last session" } else { "son oturum" }));
        }
        let code = match &p.code_dir {
            Some(dir) => format!("`{dir}`"),
            None => String::from(if english { "none" } else { "yok" }),
        };
        let card = p.card.as_deref().map(|c| format!("[[{c}]]")).unwrap_or_default();
        text.push_str(&format!("| **{}** | {} | {} | {card} |\n", cell(&p.name), cell(&state.join(" · ")), cell(&code)));
    }
    text
}

fn with_table(markdown: &str, projects: &[Project]) -> String {
    let lines: Vec<&str> = markdown.lines().collect();
    let found = lines.iter().position(|l| HEADINGS.contains(&l.trim().to_lowercase().as_str()));
    let (before, heading, after): (&[&str], &str, &[&str]) = match found {
        Some(at) => {
            let rest = &lines[at + 1..];
            let end = rest.iter().position(|l| l.starts_with("## ")).unwrap_or(rest.len());
            (&lines[..at], lines[at].trim(), &rest[end..])
        }
        None => (&lines[..], "## Proje tablosu", &[]),
    };
    let english = !heading.eq_ignore_ascii_case("## proje tablosu");
    let mut text = String::new();
    for line in before {
        text.push_str(line);
        text.push('\n');
    }
    text.push_str(heading);
    text.push_str("\n\n");
    text.push_str(&table(projects, english));
    if !after.is_empty() {
        text.push('\n');
        for line in after {
            text.push_str(line);
            text.push('\n');
        }
    }
    text
}

pub fn sync_table(vault: &Path, projects: &[Project]) -> io::Result<()> {
    let map = vault.join("memory.md");
    let current = fs::read_to_string(&map)?;
    let next = with_table(&current, projects);
    if next != current.replace("\r\n", "\n") {
        fs::write(&map, next)?;
    }
    Ok(())
}

pub fn slug(name: &str) -> String {
    let mut out = String::new();
    for c in name.trim().chars() {
        let c = match c {
            'ç' | 'Ç' => 'c',
            'ğ' | 'Ğ' => 'g',
            'ı' | 'İ' => 'i',
            'ö' | 'Ö' => 'o',
            'ş' | 'Ş' => 's',
            'ü' | 'Ü' => 'u',
            other => other.to_ascii_lowercase(),
        };
        if c.is_ascii_alphanumeric() || c == '_' || c == '.' {
            out.push(c);
        } else if (c == ' ' || c == '-') && !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
    }
    out.trim_matches(['-', '.']).to_string()
}

pub fn mark_missing(home: &Path, projects: &mut [Project]) {
    for project in projects {
        project.code_missing = project.code_dir.as_deref().is_some_and(|dir| !home.join(dir).is_dir());
    }
}

const WAITING_AFTER_DAYS: i64 = 30;

fn day_number(date: &str) -> Option<i64> {
    let mut parts = date.get(..10)?.split('-').map(|part| part.parse::<i64>().ok());
    let (year, month, day) = (parts.next()??, parts.next()??, parts.next()??);
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let year = if month <= 2 { year - 1 } else { year };
    let of_era = year.rem_euclid(400);
    let of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    Some(year.div_euclid(400) * 146097 + of_era * 365 + of_era / 4 - of_era / 100 + of_year)
}

fn status_by_rule(current: Status, last_session: Option<&str>, today: &str) -> Status {
    if current == Status::Closed {
        return Status::Closed;
    }
    match (last_session.and_then(day_number), day_number(today)) {
        (Some(last), Some(now)) if now - last > WAITING_AFTER_DAYS => Status::Waiting,
        _ => Status::Active,
    }
}

fn with_field(card: &str, turkish: &str, english: &str, value: impl Fn(bool) -> String) -> Option<String> {
    let newline = if card.contains("\r\n") { "\r\n" } else { "\n" };
    let mut lines: Vec<String> = card.trim_start_matches('\u{feff}').lines().map(str::to_string).collect();
    if lines.first()?.trim() != "---" {
        return None;
    }
    let end = 1 + lines.iter().skip(1).position(|l| l.trim() == "---")?;
    let key = |line: &str| line.split_once(':').map(|(k, _)| k.trim().to_string());
    let found = lines[1..end].iter().position(|l| key(l).is_some_and(|k| k == turkish || k == english));
    let in_english = match found {
        Some(at) => key(&lines[at + 1]).is_some_and(|k| k == english),
        None => lines[1..end].iter().any(|l| key(l).is_some_and(|k| k == "project")),
    };
    let line = format!("{}: {}", if in_english { english } else { turkish }, value(in_english));
    match found {
        Some(at) => lines[at + 1] = line,
        None => lines.insert(end, line),
    }
    Some(lines.join(newline) + newline)
}

fn write_field(vault: &Path, project: &Project, turkish: &str, english: &str, value: impl Fn(bool) -> String) -> Result<(), String> {
    let Some(card) = &project.card else {
        return Ok(());
    };
    let file = vault.join(format!("{card}.md"));
    let text = fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
    match with_field(&text, turkish, english, value) {
        Some(next) if next != text => fs::write(&file, next).map_err(|e| format!("{}: {e}", file.display())),
        _ => Ok(()),
    }
}

fn write_status(vault: &Path, project: &Project, status: Status) -> Result<(), String> {
    write_field(vault, project, "durum", "status", |english| {
        match (status, english) {
            (Status::Closed, false) => "kapalı",
            (Status::Closed, true) => "closed",
            (Status::Waiting, false) => "beklemede",
            (Status::Waiting, true) => "on hold",
            (_, false) => "aktif",
            (_, true) => "active",
        }
        .to_string()
    })
}

fn find(vault: &Path, name: &str) -> Result<Project, String> {
    let list = load(vault).map_err(|e| e.to_string())?;
    list.into_iter().find(|p| p.name == name).ok_or_else(|| "not-found".to_string())
}

pub fn refresh(vault: &Path, today: &str) -> Result<Vec<Project>, String> {
    let mut list = load(vault).map_err(|e| format!("{}: {e}", vault.display()))?;
    for project in &mut list {
        let status = status_by_rule(project.status, project.last_session.as_deref(), today);
        if status != project.status {
            write_status(vault, project, status)?;
            project.status = status;
        }
    }
    sort_projects(&mut list);
    Ok(list)
}

pub fn touch(vault: &Path, name: &str, today: &str) -> Result<(), String> {
    if day_number(today).is_none() {
        return Err("date".to_string());
    }
    let project = find(vault, name)?;
    if project.status == Status::Closed {
        return Ok(());
    }
    if project.last_session.as_deref().and_then(|d| d.get(..10)) != Some(today) {
        write_field(vault, &project, "son_oturum", "last_session", |_| today.to_string())?;
    }
    write_status(vault, &project, Status::Active)
}

pub struct NewProject<'a> {
    pub home: &'a Path,
    pub code_root: &'a Path,
    pub name: &'a str,
    pub with_code: bool,
    pub today: &'a str,
}

pub fn create(vault: &Path, new: &NewProject) -> Result<(), String> {
    let name = new.name.trim();
    let folder = slug(name);
    let bad = name.chars().count() > NAME_CHARS
        || name.chars().any(|c| c.is_control() || "|[]*`\\/:".contains(c))
        || folder.is_empty()
        || RESERVED.contains(&folder.as_str());
    if bad {
        return Err("name".to_string());
    }
    let card_dir = vault.join(&folder);
    let taken = load(vault).map_err(|e| e.to_string())?.iter().any(|p| p.name.to_lowercase() == name.to_lowercase());
    if taken || card_dir.exists() {
        return Err("exists".to_string());
    }
    let code = if new.with_code {
        let dir = new.code_root.join(&folder);
        if dir.exists() {
            return Err("code-exists".to_string());
        }
        fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        match dir.strip_prefix(new.home) {
            Ok(relative) => relative.to_string_lossy().replace('\\', "/"),
            Err(_) => dir.display().to_string(),
        }
    } else {
        String::new()
    };
    fs::create_dir_all(&card_dir).map_err(|e| format!("{}: {e}", card_dir.display()))?;
    let card = format!(
        "---\nproje: {name}\ndurum: aktif\nozet: \nson_oturum: {}\nkod: {code}\n---\n# {name}\n\n## Şu an\n",
        new.today
    );
    let file = card_dir.join("memory.md");
    fs::write(&file, card).map_err(|e| format!("{}: {e}", file.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("agentcastle-projects-{}-{}", name, std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("Vault")).unwrap();
        fs::write(dir.join("Vault").join("memory.md"), "# Notlar\n\n## Proje tablosu\n\nelle yazılan\n\n## Dersler\n- bir\n").unwrap();
        dir
    }

    fn new<'a>(home: &'a Path, code_root: &'a Path, name: &'a str, with_code: bool) -> NewProject<'a> {
        NewProject { home, code_root, name, with_code, today: "2026-12-12" }
    }

    #[test]
    fn a_card_needs_a_project_name() {
        assert!(parse_card("x", "# no frontmatter").is_none());
        assert!(parse_card("x", "---\ndurum: aktif\n---\n").is_none());
        let p = parse_card("x", "---\nproject: Alfa\nstatus: on hold\nsummary: kısa\ncode: none\n---\n").unwrap();
        assert_eq!((p.name.as_str(), p.status, p.summary.as_str(), p.code_dir), ("Alfa", Status::Waiting, "kısa", None));
    }

    #[test]
    fn slug_is_safe_for_folders() {
        assert_eq!(slug("  İkinci Deneme Şöyle  "), "ikinci-deneme-soyle");
        assert_eq!(slug("a - b"), "a-b");
        assert_eq!(slug("..."), "");
    }

    #[test]
    fn creating_makes_the_card_and_the_code_folder() {
        let home = temp("create");
        let (vault, root) = (home.join("Vault"), home.join("Projeler"));
        create(&vault, &new(&home, &root, "Yeni İş", true)).unwrap();
        create(&vault, &new(&home, &root, "Kodsuz", false)).unwrap();
        assert!(root.join("yeni-is").is_dir() && !root.join("kodsuz").exists());
        let list = load(&vault).unwrap();
        let found: Vec<(&str, Option<&str>)> = list.iter().map(|p| (p.name.as_str(), p.code_dir.as_deref())).collect();
        assert_eq!(found, vec![("Kodsuz", None), ("Yeni İş", Some("Projeler/yeni-is"))]);
        fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn existing_names_and_folders_are_refused() {
        let home = temp("refuse");
        let (vault, root) = (home.join("Vault"), home.join("Projeler"));
        create(&vault, &new(&home, &root, "Alfa", false)).unwrap();
        assert_eq!(create(&vault, &new(&home, &root, "alfa", true)), Err("exists".to_string()));
        fs::create_dir_all(root.join("var")).unwrap();
        assert_eq!(create(&vault, &new(&home, &root, "Var", true)), Err("code-exists".to_string()));
        for name in ["", "a/b", "..", "Kararlar", "x|y"] {
            assert_eq!(create(&vault, &new(&home, &root, name, false)), Err("name".to_string()), "{name}");
        }
        fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn status_follows_the_last_work_date() {
        let rule = |last: &str, today: &str| status_by_rule(Status::Active, Some(last), today);
        assert_eq!(rule("2026-11-13", "2026-12-13"), Status::Active);
        assert_eq!(rule("2026-11-12", "2026-12-13"), Status::Waiting);
        assert_eq!(rule("2026-12-20 (abcd1234)", "2027-01-19"), Status::Active);
        assert_eq!(rule("2024-02-28", "2024-03-30"), Status::Waiting);
        assert_eq!(rule("bozuk", "2026-12-13"), Status::Active);
        assert_eq!(status_by_rule(Status::Waiting, None, "2026-12-13"), Status::Active);
        assert_eq!(status_by_rule(Status::Closed, Some("2026-12-13"), "2026-12-13"), Status::Closed);
    }

    #[test]
    fn work_updates_the_card_but_never_reopens_a_closed_project() {
        let home = temp("status");
        let (vault, root) = (home.join("Vault"), home.join("Projeler"));
        create(&vault, &new(&home, &root, "Alfa", true)).unwrap();
        let file = vault.join("alfa").join("memory.md");
        let card = || fs::read_to_string(&file).unwrap();

        assert_eq!(refresh(&vault, "2027-03-01").unwrap()[0].status, Status::Waiting);
        assert!(card().contains("durum: beklemede") && card().contains("son_oturum: 2026-12-12"));

        touch(&vault, "Alfa", "2027-03-01").unwrap();
        assert!(card().contains("durum: aktif") && card().contains("son_oturum: 2027-03-01"));

        fs::write(&file, card().replace("durum: aktif", "durum: kapalı")).unwrap();
        touch(&vault, "Alfa", "2027-03-02").unwrap();
        assert_eq!(refresh(&vault, "2027-03-02").unwrap()[0].status, Status::Closed);
        assert!(card().contains("son_oturum: 2027-03-01") && card().contains("## Şu an"));

        assert_eq!(touch(&vault, "Yok", "2027-03-01"), Err("not-found".to_string()));
        assert_eq!(touch(&vault, "Alfa", "dün"), Err("date".to_string()));
        fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn missing_code_folders_are_marked() {
        let home = temp("missing");
        let (vault, root) = (home.join("Vault"), home.join("Projeler"));
        create(&vault, &new(&home, &root, "Alfa", true)).unwrap();
        let mut list = load(&vault).unwrap();
        mark_missing(&home, &mut list);
        assert!(!list[0].code_missing);
        fs::remove_dir_all(root.join("alfa")).unwrap();
        mark_missing(&home, &mut list);
        assert!(list[0].code_missing);
        fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn the_table_is_rebuilt_from_cards_and_other_text_stays() {
        let home = temp("table");
        let (vault, root) = (home.join("Vault"), home.join("Projeler"));
        create(&vault, &new(&home, &root, "Alfa", true)).unwrap();
        sync_table(&vault, &load(&vault).unwrap()).unwrap();
        let text = fs::read_to_string(vault.join("memory.md")).unwrap();
        assert!(text.contains("| **Alfa** | aktif · son oturum 2026-12-12 | `Projeler/alfa` | [[alfa/memory]] |"));
        assert!(text.contains("## Dersler\n- bir") && !text.contains("elle yazılan"));
        sync_table(&vault, &load(&vault).unwrap()).unwrap();
        assert_eq!(fs::read_to_string(vault.join("memory.md")).unwrap(), text);
        fs::remove_dir_all(&home).unwrap();
    }
}
