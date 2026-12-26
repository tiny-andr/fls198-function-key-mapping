//! Embed ../icon.ico (resource ID 1) and a real VERSIONINFO resource into the
//! executable. Zero third-party crates; uses the Windows SDK rc.exe like before.

use std::path::{Path, PathBuf};
use std::process::Command;

const COMPANY: &str = "tiny-andr";
const PRODUCT_NAME: &str = "S198 Keymapper";
const FILE_DESCRIPTION: &str = "S198 Keymapper";
const INTERNAL_NAME: &str = "keymapper";
const ORIGINAL_FILENAME: &str = "keymapper.exe";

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

fn numeric_version(v: &str) -> [u32; 4] {
    let mut out = [0u32; 4];
    for (i, part) in v.split('.').take(4).enumerate() {
        out[i] = part.parse::<u32>().unwrap_or_else(|_| panic!("Cargo version component is not numeric: {v}"));
    }
    out
}

fn run_rc(rc: &Path, out: &Path, source: &Path) {
    let status = Command::new(rc)
        .arg("/nologo")
        .arg("/fo")
        .arg(out)
        .arg(source)
        .status()
        .expect("failed to run rc.exe");
    assert!(status.success(), "rc.exe failed to compile {}", source.display());
}

fn main() {
    println!("cargo:rerun-if-changed=../icon.ico");
    println!("cargo:rerun-if-changed=icon.rc");
    println!("cargo:rerun-if-env-changed=CARGO_PKG_VERSION");

    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let out_dir = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let rc = find_rc_exe();

    // Original icon resource.
    let icon_res = out_dir.join("icon.res");
    run_rc(&rc, &icon_res, &Path::new(&manifest_dir).join("icon.rc"));
    println!("cargo:rustc-link-arg={}", icon_res.display());

    // VERSIONINFO is derived from the single version source, Cargo.toml.
    let version = env!("CARGO_PKG_VERSION");
    let nums = numeric_version(version);
    let version_text = format!("{}.{}.{}.{}", nums[0], nums[1], nums[2], nums[3]);
    let escaped_desc = FILE_DESCRIPTION.replace('"', "''");
    let rc_text = format!(
        "1 VERSIONINFO\r\n\
         FILEVERSION {},{},{},{}\r\n\
         PRODUCTVERSION {},{},{},{}\r\n\
         FILEFLAGSMASK 0x3fL\r\n\
         FILEFLAGS 0x0L\r\n\
         FILEOS 0x40004L\r\n\
         FILETYPE 0x1L\r\n\
         FILESUBTYPE 0x0L\r\n\
         BEGIN\r\n\
           BLOCK \"StringFileInfo\"\r\n\
           BEGIN\r\n\
             BLOCK \"040904B0\"\r\n\
             BEGIN\r\n\
               VALUE \"CompanyName\", \"{company}\"\r\n\
               VALUE \"FileDescription\", \"{desc}\"\r\n\
               VALUE \"FileVersion\", \"{file_version}\"\r\n\
               VALUE \"InternalName\", \"{internal}\"\r\n\
               VALUE \"OriginalFilename\", \"{original}\"\r\n\
               VALUE \"ProductName\", \"{product}\"\r\n\
               VALUE \"ProductVersion\", \"{version}\"\r\n\
             END\r\n\
           END\r\n\
           BLOCK \"VarFileInfo\"\r\n\
           BEGIN\r\n\
             VALUE \"Translation\", 0x409, 1200\r\n\
           END\r\n\
         END\r\n",
        nums[0], nums[1], nums[2], nums[3],
        nums[0], nums[1], nums[2], nums[3],
        company = COMPANY,
        desc = escaped_desc,
        version = version,
        file_version = version_text,
        internal = INTERNAL_NAME,
        original = ORIGINAL_FILENAME,
        product = PRODUCT_NAME,
    );
    let version_rc = out_dir.join("version.rc");
    std::fs::write(&version_rc, rc_text.as_bytes()).expect("write generated version.rc");
    let version_res = out_dir.join("version.res");
    run_rc(&rc, &version_res, &version_rc);
    println!("cargo:rustc-link-arg={}", version_res.display());
}
