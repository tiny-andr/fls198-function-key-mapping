//! Embed ../icon.ico into the executable as resource ID 1 (zero third-party crates).

use std::path::{Path, PathBuf};
use std::process::Command;

fn newest_rc(bin: &Path) -> Option<PathBuf> {
    let mut versions: Vec<PathBuf> = std::fs::read_dir(bin)
        .ok()?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    versions.sort();
    versions.reverse();
    for v in versions {
        let candidate = v.join("x64").join("rc.exe");
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

fn find_rc_exe() -> PathBuf {
    if let Ok(dir) = std::env::var("WindowsSdkDir") {
        if let Some(exe) = newest_rc(&Path::new(&dir).join("bin")) {
            return exe;
        }
    }
    for root in [
        r"C:\Program Files (x86)\Windows Kits\10\bin",
        r"C:\Program Files\Windows Kits\10\bin",
    ] {
        if let Some(exe) = newest_rc(Path::new(root)) {
            return exe;
        }
    }
    PathBuf::from("rc.exe")
}

fn main() {
    println!("cargo:rerun-if-changed=../icon.ico");
    println!("cargo:rerun-if-changed=icon.rc");
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("icon.res");
    let status = Command::new(find_rc_exe())
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .args(["/nologo", "/fo"])
        .arg(&out)
        .arg("icon.rc")
        .status()
        .expect("failed to run rc.exe");
    assert!(status.success(), "rc.exe failed to compile icon.rc");
    println!("cargo:rustc-link-arg={}", out.display());
}
