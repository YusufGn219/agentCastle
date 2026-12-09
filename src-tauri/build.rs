use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=app.manifest");
    println!("cargo:rerun-if-changed=icons/icon.ico");
    let windows = tauri_build::WindowsAttributes::new().app_manifest(include_str!("app.manifest"));
    tauri_build::try_build(tauri_build::Attributes::new().windows_attributes(windows))
        .expect("failed to run tauri-build");
    hide_gnu_default_manifest();
}

fn hide_gnu_default_manifest() {
    let target = std::env::var("TARGET").unwrap_or_default();
    if !target.ends_with("windows-gnu") {
        return;
    }
    let Some(out) = std::env::var_os("OUT_DIR").map(PathBuf::from) else {
        return;
    };
    let source = out.join("empty.c");
    let object = out.join("default-manifest.o");
    let built = std::fs::write(&source, "")
        .ok()
        .and_then(|_| Command::new("gcc").arg("-c").arg(&source).arg("-o").arg(&object).status().ok())
        .is_some_and(|status| status.success());
    if built {
        println!("cargo:rustc-link-arg=-B{}", out.display().to_string().replace('\\', "/"));
    }
}
