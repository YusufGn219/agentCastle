use serde::Serialize;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

const MAX_FILES: usize = 200;
const MAX_BYTES: u64 = 5 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Kit {
    pub id: String,
    pub name: String,
    pub description: String,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Kits {
    pub agents: Vec<Kit>,
    pub skills: Vec<Kit>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Agent,
    Skill,
}

impl Kind {
    pub fn parse(text: &str) -> Result<Kind, String> {
        match text {
            "agent" => Ok(Kind::Agent),
            "skill" => Ok(Kind::Skill),
            _ => Err("kind".to_string()),
        }
    }

    fn label(self) -> &'static str {
        match self {
            Kind::Agent => "agent",
            Kind::Skill => "skill",
        }
    }
}

pub struct Folders {
    pub agents: PathBuf,
    pub skills: PathBuf,
    pub removed: PathBuf,
}

impl Folders {
    fn entry(&self, kind: Kind, id: &str) -> PathBuf {
        match kind {
            Kind::Agent => self.agents.join(format!("{id}.md")),
            Kind::Skill => self.skills.join(id),
        }
    }
}

fn field(markdown: &str, key: &str) -> Option<String> {
    let mut lines = markdown.trim_start_matches('\u{feff}').lines();
    if lines.next()?.trim() != "---" {
        return None;
    }
    lines
        .take_while(|l| l.trim() != "---")
        .filter_map(|l| l.split_once(':'))
        .find(|(k, _)| k.trim() == key)
        .map(|(_, v)| v.trim().trim_matches(['"', '\'']).to_string())
}

fn kit(id: String, markdown: &str) -> Kit {
    Kit {
        name: field(markdown, "name").filter(|n| !n.is_empty()).unwrap_or_else(|| id.clone()),
        description: field(markdown, "description").unwrap_or_default(),
        id,
    }
}

pub fn list(folders: &Folders) -> io::Result<Kits> {
    let mut kits = Kits::default();
    for entry in fs::read_dir(&folders.agents)?.flatten() {
        let path = entry.path();
        if path.extension().is_some_and(|x| x == "md")
            && let (Some(id), Ok(text)) = (path.file_stem(), fs::read_to_string(&path))
        {
            kits.agents.push(kit(id.to_string_lossy().into_owned(), &text));
        }
    }
    for entry in fs::read_dir(&folders.skills)?.flatten() {
        if let Ok(text) = fs::read_to_string(entry.path().join("SKILL.md")) {
            kits.skills.push(kit(entry.file_name().to_string_lossy().into_owned(), &text));
        }
    }
    kits.agents.sort_by(|a, b| a.id.cmp(&b.id));
    kits.skills.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(kits)
}

fn free_id(folders: &Folders, kind: Kind, name: &str) -> Result<String, String> {
    let id = crate::projects::slug(name).replace('.', "-");
    if id.is_empty() || id.len() > 60 {
        return Err("name".to_string());
    }
    if folders.entry(kind, &id).exists() {
        return Err("exists".to_string());
    }
    Ok(id)
}

pub fn add(folders: &Folders, kind: Kind, name: &str, description: &str, body: &str) -> Result<(), String> {
    let description = description.split_whitespace().collect::<Vec<_>>().join(" ");
    if description.is_empty() || body.trim().is_empty() {
        return Err("empty".to_string());
    }
    let id = free_id(folders, kind, name)?;
    let quoted = serde_json::to_string(&description).map_err(|e| e.to_string())?;
    let text = format!("---\nname: {id}\ndescription: {quoted}\n---\n\n{}\n", body.trim());
    let target = folders.entry(kind, &id);
    let file = match kind {
        Kind::Agent => target,
        Kind::Skill => {
            fs::create_dir_all(&target).map_err(|e| e.to_string())?;
            target.join("SKILL.md")
        }
    };
    fs::write(&file, text).map_err(|e| format!("{}: {e}", file.display()))
}

fn files(root: &Path) -> Result<Vec<PathBuf>, String> {
    let mut found = Vec::new();
    let mut bytes = 0;
    let mut queue = vec![root.to_path_buf()];
    while let Some(dir) = queue.pop() {
        for entry in fs::read_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))?.flatten() {
            let meta = entry.path().symlink_metadata().map_err(|e| e.to_string())?;
            if meta.is_dir() {
                queue.push(entry.path());
            } else if meta.is_file() {
                bytes += meta.len();
                found.push(entry.path());
            }
            if found.len() > MAX_FILES || queue.len() > MAX_FILES || bytes > MAX_BYTES {
                return Err("too-large".to_string());
            }
        }
    }
    Ok(found)
}

pub fn import(folders: &Folders, kind: Kind, source: &Path) -> Result<(), String> {
    let manifest = match kind {
        Kind::Agent => source.to_path_buf(),
        Kind::Skill => source.join("SKILL.md"),
    };
    let text = fs::read_to_string(&manifest).map_err(|_| "not-found".to_string())?;
    if field(&text, "description").is_none_or(|d| d.is_empty()) {
        return Err("no-description".to_string());
    }
    let name = match kind {
        Kind::Agent => source.file_stem(),
        Kind::Skill => source.file_name(),
    };
    let id = free_id(folders, kind, &name.map(|n| n.to_string_lossy().into_owned()).unwrap_or_default())?;
    let target = folders.entry(kind, &id);
    match kind {
        Kind::Agent => fs::write(&target, text).map_err(|e| e.to_string()),
        Kind::Skill => {
            for file in files(source)? {
                let to = target.join(file.strip_prefix(source).map_err(|e| e.to_string())?);
                if let Some(parent) = to.parent() {
                    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                }
                fs::copy(&file, &to).map_err(|e| format!("{}: {e}", file.display()))?;
            }
            Ok(())
        }
    }
}

pub fn remove(folders: &Folders, kind: Kind, id: &str, stamp: u64) -> Result<(), String> {
    if id.is_empty() || id.contains(['/', '\\']) || id.starts_with('.') {
        return Err("name".to_string());
    }
    let from = folders.entry(kind, id);
    let to = folders.removed.join(format!("{}-{stamp}-{id}", kind.label()));
    fs::create_dir_all(&folders.removed).map_err(|e| e.to_string())?;
    let to = if kind == Kind::Agent { to.with_extension("md") } else { to };
    fs::rename(&from, &to).map_err(|e| format!("{}: {e}", from.display()))
}

fn mirror(from: &Path, to: &Path) -> io::Result<()> {
    fs::create_dir_all(to)?;
    let mut keep = Vec::new();
    for entry in fs::read_dir(from)?.flatten() {
        let kind = entry.file_type()?;
        let target = to.join(entry.file_name());
        if kind.is_dir() {
            if target.is_file() {
                fs::remove_file(&target)?;
            }
            mirror(&entry.path(), &target)?;
        } else if kind.is_file() {
            if target.is_dir() {
                fs::remove_dir_all(&target)?;
            }
            fs::copy(entry.path(), &target)?;
        } else {
            continue;
        }
        keep.push(entry.file_name());
    }
    for entry in fs::read_dir(to)?.flatten() {
        if keep.contains(&entry.file_name()) {
            continue;
        }
        if entry.file_type()?.is_dir() {
            fs::remove_dir_all(entry.path())?;
        } else {
            fs::remove_file(entry.path())?;
        }
    }
    Ok(())
}

pub fn write_plugin(folders: &Folders, plugin: &Path) -> io::Result<()> {
    mirror(&folders.agents, &plugin.join("agents"))?;
    mirror(&folders.skills, &plugin.join("skills"))?;
    let manifest = plugin.join(".claude-plugin");
    fs::create_dir_all(&manifest)?;
    fs::write(manifest.join("plugin.json"), serde_json::json!({ "name": "agentcastle", "version": "1.0.0" }).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> (PathBuf, Folders) {
        let root = std::env::temp_dir().join(format!("agentcastle-kits-{}-{}", name, std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let folders = Folders { agents: root.join("Ajanlar"), skills: root.join("Skiller"), removed: root.join("silinen") };
        fs::create_dir_all(&folders.agents).unwrap();
        fs::create_dir_all(&folders.skills).unwrap();
        (root, folders)
    }

    #[test]
    fn added_kits_are_listed_and_names_do_not_collide() {
        let (root, folders) = temp("add");
        add(&folders, Kind::Agent, "Kod İnceleyici", "kodu\nokur", "Sen incelersin.").unwrap();
        add(&folders, Kind::Skill, "Sürüm Notu", "not yazar", "Adımlar").unwrap();
        let kits = list(&folders).unwrap();
        assert_eq!((kits.agents[0].id.as_str(), kits.agents[0].description.as_str()), ("kod-inceleyici", "kodu okur"));
        assert_eq!(kits.skills[0].id, "surum-notu");
        assert_eq!(add(&folders, Kind::Agent, "kod inceleyici", "x", "y"), Err("exists".to_string()));
        assert_eq!(add(&folders, Kind::Agent, "..", "x", "y"), Err("name".to_string()));
        assert_eq!(add(&folders, Kind::Agent, "a", " ", "y"), Err("empty".to_string()));
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn imports_need_a_description_and_copy_the_whole_skill() {
        let (root, folders) = temp("import");
        let source = root.join("disari").join("Deneme Skill");
        fs::create_dir_all(source.join("betik")).unwrap();
        fs::write(source.join("SKILL.md"), "---\nname: x\n---\n").unwrap();
        assert_eq!(import(&folders, Kind::Skill, &source), Err("no-description".to_string()));
        fs::write(source.join("SKILL.md"), "---\ndescription: d\n---\n").unwrap();
        fs::write(source.join("betik").join("a.ps1"), "1").unwrap();
        import(&folders, Kind::Skill, &source).unwrap();
        assert!(folders.skills.join("deneme-skill").join("betik").join("a.ps1").is_file());
        assert_eq!(import(&folders, Kind::Skill, &source), Err("exists".to_string()));
        assert_eq!(import(&folders, Kind::Agent, &root.join("yok.md")), Err("not-found".to_string()));
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn removing_moves_to_the_archive() {
        let (root, folders) = temp("remove");
        add(&folders, Kind::Agent, "a", "d", "b").unwrap();
        remove(&folders, Kind::Agent, "a", 7).unwrap();
        assert!(!folders.agents.join("a.md").exists() && folders.removed.join("agent-7-a.md").is_file());
        assert_eq!(remove(&folders, Kind::Skill, "../x", 1), Err("name".to_string()));
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn the_plugin_mirrors_the_folders() {
        let (root, folders) = temp("plugin");
        let plugin = root.join("plugin");
        add(&folders, Kind::Agent, "a", "d", "b").unwrap();
        add(&folders, Kind::Skill, "s", "d", "b").unwrap();
        write_plugin(&folders, &plugin).unwrap();
        assert!(plugin.join("agents").join("a.md").is_file() && plugin.join("skills").join("s").join("SKILL.md").is_file());
        fs::write(plugin.join("agents").join("eski.md"), "x").unwrap();
        remove(&folders, Kind::Skill, "s", 1).unwrap();
        write_plugin(&folders, &plugin).unwrap();
        assert!(!plugin.join("agents").join("eski.md").exists() && !plugin.join("skills").join("s").exists());
        fs::remove_dir_all(&root).unwrap();
    }
}
