use crate::projects;
use std::path::{Path, PathBuf};

pub fn card_path(vault: &Path, card: &str) -> PathBuf {
    let mut path = card.split('/').fold(vault.to_path_buf(), |p, part| p.join(part));
    if path.extension().is_none() {
        path.set_extension("md");
    }
    path
}

pub fn project_env(home: &Path, vault: &Path, name: &str) -> Vec<(String, String)> {
    let Some(project) = projects::load(vault).unwrap_or_default().into_iter().find(|p| p.name == name) else {
        return Vec::new();
    };
    let mut env = Vec::new();
    if let Some(dir) = project.code_dir.as_deref() {
        let code = home.join(dir);
        let key = if code.is_dir() { "AGENTCASTLE_CODE" } else { "AGENTCASTLE_CODE_MISSING" };
        env.push((key.to_string(), code.display().to_string()));
    }
    if let Some(card) = project.card.as_deref().map(|c| card_path(vault, c)).filter(|p| p.is_file()) {
        env.push(("AGENTCASTLE_CARD".to_string(), card.display().to_string()));
    }
    env
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn card_link_becomes_markdown_file_under_vault() {
        let vault = Path::new("vault");
        assert_eq!(card_path(vault, "alfa/memory"), vault.join("alfa").join("memory.md"));
        assert_eq!(card_path(vault, "alfa/notes.md"), vault.join("alfa").join("notes.md"));
    }

    #[test]
    fn project_env_reports_the_code_folder_and_the_card() {
        let home = std::env::temp_dir().join(format!("agentcastle-context-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        let vault = home.join("Vault");
        std::fs::create_dir_all(vault.join("alfa")).unwrap();
        std::fs::create_dir_all(vault.join("beta")).unwrap();
        std::fs::create_dir_all(home.join("Projeler").join("alfa")).unwrap();
        std::fs::write(vault.join("alfa").join("memory.md"), "---\nproje: Alfa\nkod: Projeler/alfa\n---\n").unwrap();
        std::fs::write(vault.join("beta").join("memory.md"), "---\nproje: Beta\nkod: Projeler/beta\n---\n").unwrap();
        let env = project_env(&home, &vault, "Alfa");
        assert_eq!(env[0], ("AGENTCASTLE_CODE".into(), home.join("Projeler/alfa").display().to_string()));
        assert_eq!(env[1], ("AGENTCASTLE_CARD".into(), vault.join("alfa").join("memory.md").display().to_string()));
        assert_eq!(project_env(&home, &vault, "Beta")[0].0, "AGENTCASTLE_CODE_MISSING");
        assert!(project_env(&home, &vault, "Yok").is_empty());
        std::fs::remove_dir_all(&home).unwrap();
    }
}
