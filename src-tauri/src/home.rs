use std::ffi::OsString;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

pub const FOLDER: &str = "AgentCastle";

const MAP_TR: &str = "# AgentCastle haritası

- Bu klasör AgentCastle ana klasörüdür. Notlar yalnız `Vault/` altına yazılır.
- Her projenin durum kartı `Vault/<klasör>/memory.md` dosyasıdır. Bir proje adı geçince kartını oku.
- `Vault/memory.md` içindeki proje tablosunu uygulama kartlardan üretir; elle düzenleme.
- Kartın başındaki alanlar: `proje`, `durum`, `ozet`, `son_oturum`, `kod`. Özet değişirse `ozet` alanını güncelle.
- `durum` ve `son_oturum` alanlarını uygulama yönetir: son 30 günde çalışılan proje aktif, daha eskisi beklemede olur. Bunları kendiliğinden değiştirme.
- Kullanıcı bir projenin bittiğini söylerse (ör. \"Alfa projesi bitti\") o projenin kartında `durum: kapalı` yap. Yeniden açmasını isterse `durum: aktif` yap ve `son_oturum` alanına bugünün tarihini yaz. Hangi proje olduğu belli değilse sor.
- Yeni proje istenirse önce soldaki \"Yeni proje\" düğmesini öner. Kendin açacaksan klasörü oturum başında verilen kök klasörün altında aç ve kartı bu alanlarla yaz; `kod` alanına klasörün tam yolunu koy (kodsuzsa boş bırak).
- Projeleri aşan kararlar `Vault/Kararlar/`, uzun tartışmalar `Vault/Toplantılar/` altında tutulur.
";

const MAP_EN: &str = "# AgentCastle map

- This folder is the AgentCastle home folder. Notes are written only under `Vault/`.
- Each project's status card is `Vault/<folder>/memory.md`. When a project is mentioned, read its card.
- The app builds the project table in `Vault/memory.md` from the cards; do not edit it by hand.
- Card header fields: `proje`, `durum`, `ozet`, `son_oturum`, `kod`. Update `ozet` when the summary changes.
- The app manages `durum` and `son_oturum`: a project worked on in the last 30 days is active (`aktif`), an older one is on hold (`beklemede`). Do not edit them on your own.
- When the user says a project is finished (for example \"project Alfa is done\"), set `durum: kapalı` in that project's card. When asked to reopen it, set `durum: aktif` and write today's date in `son_oturum`. If it is unclear which project is meant, ask.
- If a new project is wanted, first suggest the \"New project\" button on the left. If you create it yourself, make the folder under the root folder given at session start and write the card with these fields; put the folder's full path in `kod` (leave it empty without code).
- Decisions that span projects go to `Vault/Kararlar/`, long discussions to `Vault/Toplantılar/`.
";

const RULES_TR: &str = "# Genel kurallar

1. Açık bir \"başla\" gelmeden koda dokunma.
2. Commit, push ve yayına alma yalnız açık komutla.
3. Silmeden önce bak ve ayrıca onay iste. Proje, not ya da dosya silinmesi istenirse kalıcı silme: ana klasördeki `Arşiv/` altına taşı ve nereye taşıdığını söyle. Kullanıcı açıkça kalıcı silmek isterse sil.
4. Her not girdisi tarihli olsun; eski tarih uydurma.
5. \"Düzeldi\" demeden önce doğrula; doğrulayamadıysan söyle.
";

const RULES_EN: &str = "# General rules

1. Do not touch code before an explicit \"start\".
2. Commit, push and deploy only on an explicit command.
3. Look before deleting and ask for separate approval. When asked to delete a project, note or file, do not delete it for good: move it under `Arşiv/` in the home folder and say where it went. Delete permanently only if the user clearly asks for that.
4. Date every note entry; never invent an old date.
5. Verify before saying \"fixed\"; if you could not, say so.
";

const PROJECTS_TR: &str = "# Notlar\n\n## Proje tablosu\n\n| Proje | Durum | Kod | Hafıza |\n|---|---|---|---|\n";

const PROJECTS_EN: &str = "# Notes\n\n## Projects\n\n| Project | State | Code | Card |\n|---|---|---|---|\n";

pub fn home_from(sandbox: Option<OsString>, profile: Option<OsString>) -> Option<PathBuf> {
    match sandbox.filter(|v| !v.is_empty()) {
        Some(data) => PathBuf::from(data).parent().map(|p| p.join("home")),
        None => profile.map(|p| PathBuf::from(p).join(FOLDER)),
    }
}

#[derive(Debug, Clone)]
pub struct Home {
    pub root: PathBuf,
}

impl Home {
    pub fn vault(&self) -> PathBuf {
        self.root.join("Vault")
    }

    pub fn hooks(&self) -> PathBuf {
        self.root.join("Hooklar")
    }

    pub fn archive(&self) -> PathBuf {
        self.root.join("Arşiv")
    }

    pub fn projects(&self) -> PathBuf {
        self.root.join("Projeler")
    }

    pub fn project_map(&self) -> PathBuf {
        self.vault().join("memory.md")
    }

    pub fn code_root(&self, chosen: Option<&Path>) -> PathBuf {
        chosen.filter(|p| p.is_dir()).map_or_else(|| self.projects(), Path::to_path_buf)
    }

    pub fn agents(&self) -> PathBuf {
        self.root.join("Ajanlar")
    }

    pub fn skills(&self) -> PathBuf {
        self.root.join("Skiller")
    }

    pub fn session_memory(&self, english: bool) -> io::Result<String> {
        let root = self.root.display();
        let mut text = if english {
            format!("# AgentCastle instructions\n\nPaths below that start with `Vault/` are relative to the home folder `{root}`.\n")
        } else {
            format!("# AgentCastle talimatları\n\nAşağıda `Vault/` ile başlayan yollar ana klasöre göredir: `{root}`.\n")
        };
        for name in ["harita.md", "kurallar.md"] {
            match fs::read_to_string(self.vault().join(name)) {
                Ok(body) => {
                    text.push('\n');
                    text.push_str(body.trim_end());
                    text.push('\n');
                }
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => return Err(e),
            }
        }
        Ok(text)
    }

    pub fn kit_folders(&self) -> crate::kits::Folders {
        crate::kits::Folders { agents: self.agents(), skills: self.skills(), removed: self.archive().join("silinen") }
    }

    pub fn ensure(&self, english: bool) -> io::Result<()> {
        let vault = self.vault();
        let folders = [
            vault.join("Kararlar"),
            vault.join("Toplantılar"),
            self.hooks(),
            self.agents(),
            self.skills(),
            self.archive(),
            self.projects(),
        ];
        for folder in folders {
            fs::create_dir_all(folder)?;
        }
        let (map, rules, projects) =
            if english { (MAP_EN, RULES_EN, PROJECTS_EN) } else { (MAP_TR, RULES_TR, PROJECTS_TR) };
        seed(&vault.join("harita.md"), map)?;
        seed(&vault.join("kurallar.md"), rules)?;
        seed(&self.project_map(), projects)
    }
}

fn seed(path: &Path, text: &str) -> io::Result<()> {
    match OpenOptions::new().write(true).create_new(true).open(path) {
        Ok(mut file) => file.write_all(text.as_bytes()),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Ok(()),
        Err(e) => Err(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_home(name: &str) -> Home {
        let root = std::env::temp_dir().join(format!("agentcastle-home-{}-{}", name, std::process::id()));
        let _ = fs::remove_dir_all(&root);
        Home { root }
    }

    #[test]
    fn home_is_in_the_profile_or_beside_the_sandbox_data() {
        let os = |s: &str| Some(OsString::from(s));
        assert_eq!(home_from(None, os("C:\\u")), Some(PathBuf::from("C:\\u").join(FOLDER)));
        assert_eq!(home_from(os(""), os("C:\\u")), Some(PathBuf::from("C:\\u").join(FOLDER)));
        assert_eq!(home_from(os("D:\\test\\data"), os("C:\\u")), Some(PathBuf::from("D:\\test").join("home")));
    }

    #[test]
    fn ensure_builds_the_layout_and_an_empty_project_table() {
        let home = temp_home("new");
        home.ensure(false).unwrap();
        for folder in [home.vault(), home.hooks(), home.archive(), home.projects()] {
            assert!(folder.is_dir(), "{}", folder.display());
        }
        assert!(crate::projects::load(&home.vault()).unwrap().is_empty());
        fs::remove_dir_all(&home.root).unwrap();
    }

    #[test]
    fn existing_files_are_never_overwritten() {
        let home = temp_home("keep");
        home.ensure(false).unwrap();
        fs::write(home.project_map(), "benim notlarım").unwrap();
        home.ensure(true).unwrap();
        assert_eq!(fs::read_to_string(home.project_map()).unwrap(), "benim notlarım");
        assert_eq!(fs::read_to_string(home.vault().join("harita.md")).unwrap(), MAP_TR);
        fs::remove_dir_all(&home.root).unwrap();
    }

    #[test]
    fn session_memory_joins_the_map_and_the_rules() {
        let home = temp_home("memory");
        home.ensure(false).unwrap();
        let text = home.session_memory(false).unwrap();
        assert!(text.contains(&home.root.display().to_string()));
        assert!(text.contains("# AgentCastle haritası") && text.contains("# Genel kurallar"));
        fs::remove_dir_all(&home.root).unwrap();
    }

    #[test]
    fn code_root_is_the_chosen_folder_or_projects() {
        let home = temp_home("root");
        home.ensure(false).unwrap();
        let chosen = home.vault();
        assert_eq!(home.code_root(Some(&chosen)), chosen);
        assert_eq!(home.code_root(Some(&home.root.join("missing"))), home.projects());
        assert_eq!(home.code_root(None), home.projects());
        fs::remove_dir_all(&home.root).unwrap();
    }
}
