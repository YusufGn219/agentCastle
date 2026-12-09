use crate::projects::{self, Project};
use crate::settings::Settings;
use std::path::{Path, PathBuf};

pub fn card_path(vault: &Path, card: &str) -> PathBuf {
    let mut path = card.split('/').fold(vault.to_path_buf(), |p, part| p.join(part));
    if path.extension().is_none() {
        path.set_extension("md");
    }
    path
}

pub fn paths(project: &Project, vault: Option<&Path>, root: Option<&Path>) -> (Option<PathBuf>, Option<PathBuf>) {
    let code = root.zip(project.code_dir.as_deref()).map(|(r, c)| r.join(c));
    let card = vault.zip(project.card.as_deref()).map(|(v, c)| card_path(v, c));
    (code, card)
}

pub fn project_env(settings: &Settings, name: &str) -> Vec<(String, String)> {
    let Some(map) = settings.project_map() else {
        return Vec::new();
    };
    let Ok(text) = std::fs::read_to_string(map) else {
        return Vec::new();
    };
    let Some(project) = projects::parse_projects(&text).into_iter().find(|p| p.name == name) else {
        return Vec::new();
    };
    let (code, card) = paths(&project, settings.vault_dir.as_deref(), settings.root_dir.as_deref());
    let mut env = Vec::new();
    if let Some(code) = code.filter(|p| p.is_dir()) {
        env.push(("AGENTCASTLE_CODE".to_string(), code.display().to_string()));
    }
    if let Some(card) = card.filter(|p| p.is_file()) {
        env.push(("AGENTCASTLE_CARD".to_string(), card.display().to_string()));
    }
    env
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::projects::Status;

    fn project(code: Option<&str>, card: Option<&str>) -> Project {
        Project {
            name: "Alfa".into(),
            alias: None,
            summary: String::new(),
            status: Status::Active,
            last_session: None,
            code_dir: code.map(Into::into),
            card: card.map(Into::into),
        }
    }

    #[test]
    fn card_link_becomes_markdown_file_under_vault() {
        let vault = Path::new("vault");
        assert_eq!(card_path(vault, "alfa/memory"), vault.join("alfa").join("memory.md"));
        assert_eq!(card_path(vault, "alfa/notes.md"), vault.join("alfa").join("notes.md"));
    }

    #[test]
    fn paths_join_code_to_root_and_card_to_vault() {
        let (code, card) = paths(&project(Some("kod\\Alfa"), Some("alfa/memory")), Some(Path::new("v")), Some(Path::new("r")));
        assert_eq!(code, Some(Path::new("r").join("kod\\Alfa")));
        assert_eq!(card, Some(Path::new("v").join("alfa").join("memory.md")));
    }

    #[test]
    fn missing_parts_give_no_paths() {
        assert_eq!(paths(&project(None, None), Some(Path::new("v")), Some(Path::new("r"))), (None, None));
        assert_eq!(paths(&project(Some("kod\\Alfa"), Some("a/b")), None, None), (None, None));
    }

    #[test]
    fn project_env_keeps_only_existing_paths() {
        let dir = std::env::temp_dir().join(format!("agentcastle-context-test-{}", std::process::id()));
        let vault = dir.join("vault");
        std::fs::create_dir_all(vault.join("alfa")).unwrap();
        std::fs::create_dir_all(dir.join("kod").join("Alfa")).unwrap();
        std::fs::write(vault.join("alfa").join("memory.md"), "kart").unwrap();
        std::fs::write(
            vault.join("memory.md"),
            "## Proje tablosu\n| Proje | Durum | Kod | Kart |\n|---|---|---|---|\n\
             | **Alfa** | x · aktif | `kod\\Alfa` | [[alfa/memory]] |\n\
             | **Beta** | y · aktif | `kod\\Beta` | [[beta/memory]] |\n",
        )
        .unwrap();
        let settings = Settings { vault_dir: Some(vault.clone()), root_dir: Some(dir.clone()), ..Default::default() };
        let env = project_env(&settings, "Alfa");
        assert_eq!(env.len(), 2);
        assert_eq!(env[0], ("AGENTCASTLE_CODE".into(), dir.join("kod\\Alfa").display().to_string()));
        assert_eq!(env[1], ("AGENTCASTLE_CARD".into(), vault.join("alfa").join("memory.md").display().to_string()));
        assert!(project_env(&settings, "Beta").is_empty());
        assert!(project_env(&settings, "Yok").is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
