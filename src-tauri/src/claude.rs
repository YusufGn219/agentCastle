use serde::Serialize;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Command;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const NAMES: [&str; 2] = ["claude.exe", "claude.cmd"];

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClaudeInfo {
    pub path: Option<PathBuf>,
    pub version: Option<String>,
    pub error: Option<String>,
}

pub fn find(configured: Option<&Path>, path_var: Option<&OsStr>, home: Option<&Path>) -> Option<PathBuf> {
    if let Some(p) = configured {
        return Some(p.to_path_buf());
    }
    if let Some(var) = path_var {
        for dir in std::env::split_paths(var) {
            for name in NAMES {
                let candidate = dir.join(name);
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
    }
    let fallback = home?.join(".local").join("bin").join("claude.exe");
    fallback.is_file().then_some(fallback)
}

pub fn version(path: &Path) -> Result<String, String> {
    let mut cmd = Command::new(path);
    cmd.arg("--version");
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    let out = cmd.output().map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if text.is_empty() { Err("empty version output".into()) } else { Ok(text) }
}

pub const NOT_FOUND: &str = "claude-not-found";

pub fn locate(configured: Option<&Path>) -> Option<PathBuf> {
    let home = std::env::var_os("USERPROFILE").map(PathBuf::from);
    let path_var = std::env::var_os("PATH");
    find(configured, path_var.as_deref(), home.as_deref()).filter(|p| p.is_file())
}

pub fn inspect(configured: Option<&Path>) -> ClaudeInfo {
    let home = std::env::var_os("USERPROFILE").map(PathBuf::from);
    let path_var = std::env::var_os("PATH");
    let Some(path) = find(configured, path_var.as_deref(), home.as_deref()) else {
        return ClaudeInfo { path: None, version: None, error: Some("not found".into()) };
    };
    match version(&path) {
        Ok(v) => ClaudeInfo { path: Some(path), version: Some(v), error: None },
        Err(e) => ClaudeInfo { path: Some(path), version: None, error: Some(e) },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn sandbox(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("agentcastle-claude-{}-{}", name, std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn configured_path_wins() {
        let p = PathBuf::from("D:\\x\\claude.exe");
        assert_eq!(find(Some(&p), None, None), Some(p));
    }

    #[test]
    fn found_on_path() {
        let dir = sandbox("path");
        let bin = dir.join("bin");
        fs::create_dir_all(&bin).unwrap();
        fs::write(bin.join("claude.exe"), b"").unwrap();
        let var = std::env::join_paths([dir.join("empty"), bin.clone()]).unwrap();
        assert_eq!(find(None, Some(&var), None), Some(bin.join("claude.exe")));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn falls_back_to_local_bin() {
        let home = sandbox("home");
        let bin = home.join(".local").join("bin");
        fs::create_dir_all(&bin).unwrap();
        fs::write(bin.join("claude.exe"), b"").unwrap();
        assert_eq!(find(None, None, Some(&home)), Some(bin.join("claude.exe")));
        fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn nothing_found() {
        let home = sandbox("none");
        assert_eq!(find(None, None, Some(&home)), None);
        fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn a_configured_path_that_does_not_exist_is_not_located() {
        assert_eq!(locate(Some(Path::new("D:\\does\\not\\exist\\claude.exe"))), None);
        let dir = sandbox("locate");
        let exe = dir.join("claude.exe");
        fs::write(&exe, b"").unwrap();
        assert_eq!(locate(Some(&exe)), Some(exe.clone()));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn version_of_missing_binary_is_an_error() {
        assert!(version(Path::new("D:\\does\\not\\exist\\claude.exe")).is_err());
    }
}
