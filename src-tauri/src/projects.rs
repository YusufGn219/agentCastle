use serde::Serialize;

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
    pub card: Option<String>,
}

const TABLE_HEADINGS: [&str; 3] = ["## proje tablosu", "## projects", "## project table"];

const NO_CODE: [&str; 6] = ["yok", "none", "no", "-", "—", "n/a"];

fn is_table_heading(line: &str) -> bool {
    let lower = line.to_lowercase();
    TABLE_HEADINGS.iter().any(|h| lower == *h)
}

pub fn parse_projects(markdown: &str) -> Vec<Project> {
    let mut in_section = false;
    let mut seen_header = false;
    let mut projects = Vec::new();

    for line in markdown.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("## ") {
            if in_section {
                break;
            }
            in_section = is_table_heading(trimmed);
            continue;
        }
        if !in_section || !trimmed.starts_with('|') {
            continue;
        }
        let cells = split_row(trimmed);
        if !seen_header {
            seen_header = true;
            continue;
        }
        if cells.iter().all(|c| c.chars().all(|ch| ch == '-' || ch == ':')) {
            continue;
        }
        if let Some(project) = parse_row(&cells) {
            projects.push(project);
        }
    }

    sort_projects(&mut projects);
    projects
}

pub fn sort_projects(projects: &mut [Project]) {
    projects.sort_by(|a, b| {
        a.status
            .cmp(&b.status)
            .then_with(|| b.last_session.cmp(&a.last_session))
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
}

fn split_row(line: &str) -> Vec<String> {
    let mut cells = Vec::new();
    let mut current = String::new();
    let mut chars = line.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\\' && chars.peek() == Some(&'|') {
            current.push('|');
            chars.next();
        } else if ch == '|' {
            cells.push(current.trim().to_string());
            current.clear();
        } else {
            current.push(ch);
        }
    }
    cells.push(current.trim().to_string());
    if cells.first().is_some_and(|c| c.is_empty()) {
        cells.remove(0);
    }
    if cells.last().is_some_and(|c| c.is_empty()) {
        cells.pop();
    }
    cells
}

fn parse_row(cells: &[String]) -> Option<Project> {
    if cells.len() < 4 {
        return None;
    }
    let (name, alias) = parse_name(&cells[0])?;
    let (summary, status, last_session) = parse_state(&cells[1]);
    Some(Project {
        name,
        alias,
        summary,
        status,
        last_session,
        code_dir: parse_code_dir(&cells[2]),
        card: parse_card(&cells[3]),
    })
}

fn parse_name(cell: &str) -> Option<(String, Option<String>)> {
    let start = cell.find("**")?;
    let rest = &cell[start + 2..];
    let end = rest.find("**")?;
    let name = rest[..end].trim().to_string();
    if name.is_empty() {
        return None;
    }
    let tail = rest[end + 2..].trim();
    let alias = tail
        .strip_prefix('(')
        .and_then(|t| t.strip_suffix(')'))
        .unwrap_or(tail)
        .trim();
    let alias = (!alias.is_empty()).then(|| alias.to_string());
    Some((name, alias))
}

fn parse_state(cell: &str) -> (String, Status, Option<String>) {
    let mut summary_parts = Vec::new();
    let mut status = Status::Unknown;
    let mut last_session = None;
    for part in cell.split(" · ").map(str::trim) {
        let lower = part.to_lowercase();
        match lower.as_str() {
            "aktif" | "active" => status = Status::Active,
            "beklemede" | "on hold" | "waiting" => status = Status::Waiting,
            "kapalı" | "closed" => status = Status::Closed,
            _ => {
                let date = ["son oturum ", "last session "].iter().find_map(|p| lower.strip_prefix(p));
                match date {
                    Some(date) => last_session = Some(date.trim().to_string()),
                    None => summary_parts.push(part),
                }
            }
        }
    }
    (summary_parts.join(" · "), status, last_session)
}

fn parse_code_dir(cell: &str) -> Option<String> {
    let text = cell.replace('`', "");
    let dir: String =
        text.trim_start().chars().take_while(|c| !c.is_whitespace() && !matches!(c, ';' | '(' | ')' | ',')).collect();
    let dir = dir.trim_end_matches(['\\', '/']).to_string();
    (!dir.is_empty() && !NO_CODE.contains(&dir.to_lowercase().as_str())).then_some(dir)
}

fn parse_card(cell: &str) -> Option<String> {
    if let Some(start) = cell.find("[[").map(|i| i + 2) {
        let end = start + cell[start..].find("]]")?;
        let target = cell[start..end].split('|').next()?.trim();
        return (!target.is_empty()).then(|| target.to_string());
    }
    cell.replace('`', "")
        .split_whitespace()
        .find(|w| w.to_lowercase().ends_with(".md"))
        .map(str::to_string)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "\
# Vault

## Çalışma ortamı
| Ayar | Değer |
|---|---|
| **Yanlış** | bu tablo okunmaz · aktif · son oturum 2026-01-01 | `kod\\yanlis` | [[yanlis/memory]] |

## Proje tablosu

| Proje | Durum (tarih) | Kod | Hafıza |
|---|---|---|---|
| **Alfa** (eski ad Beta) | Örnek uygulama… · aktif · son oturum 2026-11-26 | `kod\\Alfa` | [[alfa/memory]] |
| **Gama** | İkinci örnek · beklemede · son oturum 2026-10-01 | `yok (yalnız vault)` | [[gama/memory]] |
| **Delta** | Üçüncü örnek · aktif · son oturum 2026-12-01 | `kod\\delta (dal dev, GitHub ornek/delta)` | [[delta/memory\\|Delta]] |
| **Epsilon** | Kapanmış örnek · kapalı · son oturum 2026-08-08 | `kod\\eps` | [[eps/memory]] |
| **Zeta** | Ara · nokta · içeren özet · beklemede · son oturum 2026-10-02 | `kod\\zeta; şablon depo` | [[zeta/memory]] |
| bozuk satır | ad yok | x | y |

## Ortak altyapı
| **Sonra** | okunmaz · aktif · son oturum 2026-12-31 | `kod\\sonra` | [[sonra/memory]] |
";

    fn names(projects: &[Project]) -> Vec<&str> {
        projects.iter().map(|p| p.name.as_str()).collect()
    }

    #[test]
    fn reads_only_the_project_table() {
        let projects = parse_projects(SAMPLE);
        assert_eq!(names(&projects), ["Delta", "Alfa", "Zeta", "Gama", "Epsilon"]);
    }

    #[test]
    fn parses_all_fields_of_a_row() {
        let projects = parse_projects(SAMPLE);
        let alfa = projects.iter().find(|p| p.name == "Alfa").unwrap();
        assert_eq!(alfa.alias.as_deref(), Some("eski ad Beta"));
        assert_eq!(alfa.summary, "Örnek uygulama…");
        assert_eq!(alfa.status, Status::Active);
        assert_eq!(alfa.last_session.as_deref(), Some("2026-11-26"));
        assert_eq!(alfa.code_dir.as_deref(), Some("kod\\Alfa"));
        assert_eq!(alfa.card.as_deref(), Some("alfa/memory"));
    }

    #[test]
    fn code_dir_is_none_when_the_cell_says_none() {
        let projects = parse_projects(SAMPLE);
        let gama = projects.iter().find(|p| p.name == "Gama").unwrap();
        assert_eq!(gama.code_dir, None);
        assert_eq!(gama.alias, None);
    }

    #[test]
    fn code_dir_stops_at_notes_and_separators() {
        let projects = parse_projects(SAMPLE);
        let delta = projects.iter().find(|p| p.name == "Delta").unwrap();
        assert_eq!(delta.code_dir.as_deref(), Some("kod\\delta"));
        let zeta = projects.iter().find(|p| p.name == "Zeta").unwrap();
        assert_eq!(zeta.code_dir.as_deref(), Some("kod\\zeta"));
    }

    #[test]
    fn escaped_pipe_in_wikilink_does_not_split_cells() {
        let projects = parse_projects(SAMPLE);
        let delta = projects.iter().find(|p| p.name == "Delta").unwrap();
        assert_eq!(delta.card.as_deref(), Some("delta/memory"));
    }

    #[test]
    fn summary_keeps_inner_separators() {
        let projects = parse_projects(SAMPLE);
        let zeta = projects.iter().find(|p| p.name == "Zeta").unwrap();
        assert_eq!(zeta.summary, "Ara · nokta · içeren özet");
        assert_eq!(zeta.status, Status::Waiting);
    }

    #[test]
    fn active_first_then_newest_session() {
        let projects = parse_projects(SAMPLE);
        let statuses: Vec<Status> = projects.iter().map(|p| p.status).collect();
        assert_eq!(
            statuses,
            [Status::Active, Status::Active, Status::Waiting, Status::Waiting, Status::Closed]
        );
    }

    #[test]
    fn english_table_with_plain_folders_and_md_cards() {
        let md = "\
# Notes

## Projects

| Project | State | Code | Card |
|---|---|---|---|
| **weather-app** (forecast) | Forecast app · Active · last session 2026-12-08 | `weather-app` | `weather-app/status.md` |
| **blog** | Static blog · on hold · Last Session 2026-11-01 | `Code\\blog (branch dev)` | [[blog/memory]] |
| **api** | REST API · closed | none | — |
| **notes-only** | Only notes · active | - | |
";
        let projects = parse_projects(md);
        assert_eq!(names(&projects), ["weather-app", "notes-only", "blog", "api"]);
        let weather = &projects[0];
        assert_eq!((weather.status, weather.last_session.as_deref()), (Status::Active, Some("2026-12-08")));
        assert_eq!(weather.code_dir.as_deref(), Some("weather-app"));
        assert_eq!(weather.card.as_deref(), Some("weather-app/status.md"));
        assert_eq!(weather.alias.as_deref(), Some("forecast"));
        let blog = projects.iter().find(|p| p.name == "blog").unwrap();
        assert_eq!((blog.status, blog.code_dir.as_deref()), (Status::Waiting, Some("Code\\blog")));
        assert_eq!(blog.last_session.as_deref(), Some("2026-11-01"));
        let api = projects.iter().find(|p| p.name == "api").unwrap();
        assert_eq!((api.status, api.code_dir.clone(), api.card.clone()), (Status::Closed, None, None));
        assert_eq!(projects.iter().find(|p| p.name == "notes-only").unwrap().code_dir, None);
    }

    #[test]
    fn missing_table_gives_empty_list() {
        assert!(parse_projects("# Boş\n\n## Başka\n| a | b |\n").is_empty());
    }
}
