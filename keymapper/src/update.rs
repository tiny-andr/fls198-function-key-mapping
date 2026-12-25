//! Update check against a static update manifest.
//!
//! Flow: read a fixed HTTPS manifest -> pick the entry for this platform/arch ->
//! compare versions -> on user confirmation download the payload to a temp file ->
//! verify size then sha256 -> hand the verified file to the system installer.
//!
//! The manifest is the trust root: an entry without a usable size or sha256 is
//! rejected outright, and nothing is ever installed before both checks pass.

use crate::config::{self, Json};
use crate::net;
use crate::sha256;
use crate::win;
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

pub const APP_VERSION: &str = "0.0.3";
pub const MANIFEST_URL: &str = "https://github.com/tiny-andr/fls198-function-key-mapping/releases/latest/download/latest.json";

const MAX_MANIFEST: usize = 512 * 1024;
const MAX_PAYLOAD: u64 = 200 * 1024 * 1024;
const MAX_NOTES: usize = 8 * 1024;

#[derive(Clone, Debug)]
pub struct Release {
    pub version: String,
    pub notes: String,
    pub name: String,
    pub size: u64,
    pub url: String,
    pub sha256: String,
}

impl PartialEq for Release {
    fn eq(&self, other: &Self) -> bool {
        self.version == other.version && self.name == other.name && self.sha256 == other.sha256
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Manifest {
    Newer(Release),
    /// Manifest is valid but does not offer anything newer for this build.
    UpToDate(String),
}

#[derive(Clone, Debug, PartialEq)]
pub enum State {
    /// Automatic check has not run yet, or is running in the background.
    Idle,
    /// No update: up to date, skipped by the user, or none for this platform.
    UpToDate(String),
    Available(Release),
    Downloading(u8),
    /// Downloaded and verified; the installer has been started.
    Launching(Release),
    Failed(String),
}

#[derive(Clone, Debug, Default)]
pub struct Prefs {
    /// Automatic check at startup. Turning it off only stops the automatic path.
    pub auto_check: bool,
    /// A single version the user asked to be left alone.
    pub skip_version: String,
    /// Version the user deferred with "later" during this session.
    pub later_version: String,
}

pub struct Updater {
    pub state: Arc<Mutex<State>>,
    pub prefs: Arc<Mutex<Prefs>>,
    /// Set when the user pressed "update"; the worker only downloads after this.
    go: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
}

impl Updater {
    pub fn new() -> Updater {
        Updater {
            state: Arc::new(Mutex::new(State::Idle)),
            prefs: Arc::new(Mutex::new(load_prefs())),
            go: Arc::new(AtomicBool::new(false)),
            stop: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn state(&self) -> State {
        self.state.lock().unwrap().clone()
    }

    pub fn set_state(&self, s: State) {
        *self.state.lock().unwrap() = s;
    }

    pub fn prefs(&self) -> Prefs {
        self.prefs.lock().unwrap().clone()
    }

    pub fn set_auto_check(&self, on: bool) {
        self.prefs.lock().unwrap().auto_check = on;
        save_prefs(&self.prefs());
    }

    pub fn skip(&self, version: &str) {
        self.prefs.lock().unwrap().skip_version = version.to_string();
        save_prefs(&self.prefs());
    }

    pub fn later(&self, version: &str) {
        self.prefs.lock().unwrap().later_version = version.to_string();
        save_prefs(&self.prefs());
    }

    /// Starts a check off the UI thread. `manual` decides whether failures are surfaced.
    pub fn check(&self, hwnd: usize, manual: bool) -> bool {
        let st = Arc::clone(&self.state);
        let prefs = Arc::clone(&self.prefs);
        let stop = Arc::clone(&self.stop);
        std::thread::Builder::new()
            .name("update-check".into())
            .spawn(move || {
                let result = fetch_manifest(&stop);
                match &result {
                    Ok(Manifest::Newer(r)) => win::log(&format!("更新检查：发现 {}（手动={}）", r.version, manual)),
                    Ok(Manifest::UpToDate(m)) => win::log(&format!("更新检查：{}", m)),
                    Err(e) => win::log(&format!("更新检查失败（手动={}）：{}", manual, e)),
                }
                let next = match result {
                    Ok(Manifest::Newer(rel)) => {
                        let p = prefs.lock().unwrap().clone();
                        if p.skip_version == rel.version {
                            State::UpToDate(format!("{} 已被跳过", rel.version))
                        } else {
                            State::Available(rel)
                        }
                    }
                    Ok(Manifest::UpToDate(msg)) => State::UpToDate(msg),
                    Err(e) => {
                        if manual {
                            State::Failed(e)
                        } else {
                            // Startup checks fail silently: a flaky network must not
                            // interrupt the user or show an error box.
                            State::UpToDate(format!("启动检查未完成：{}", e))
                        }
                    }
                };
                *st.lock().unwrap() = next;
                unsafe {
                    win::PostMessageW(hwnd as win::HWND, win::WM_APP + 4, 0, 0);
                }
            })
            .is_ok()
    }

    /// Starts the download of the currently offered release after user confirmation.
    pub fn begin_download(&self, hwnd: usize) -> bool {
        let rel = match self.state() {
            State::Available(r) => r,
            _ => return false,
        };
        self.go.store(true, Ordering::SeqCst);
        self.set_state(State::Downloading(0));
        let st = Arc::clone(&self.state);
        let prefs = Arc::clone(&self.prefs);
        let stop = Arc::clone(&self.stop);
        std::thread::Builder::new()
            .name("update-download".into())
            .spawn(move || {
                let outcome = download_and_verify(&rel, &st, &stop);
                let next = match outcome {
                    Ok(path) => {
                        if launch_installer(&path) {
                            let mut r = rel.clone();
                            r.name = path.to_string_lossy().to_string();
                            State::Launching(r)
                        } else {
                            std::fs::remove_file(&path).ok();
                            State::Failed("无法启动安装程序".into())
                        }
                    }
                    Err(e) => State::Failed(e),
                };
                let _ = prefs;
                *st.lock().unwrap() = next;
                unsafe {
                    win::PostMessageW(hwnd as win::HWND, win::WM_APP + 4, 0, 0);
                }
            })
            .is_ok()
    }
}

// ------------------------------------------------------------------ manifest

fn fetch_manifest(stop: &AtomicBool) -> Result<Manifest, String> {
    let body = net::get(MANIFEST_URL, MAX_MANIFEST).map_err(|e| e.detail)?;
    if stop.load(Ordering::SeqCst) {
        return Ok(Manifest::UpToDate("已取消".into()));
    }
    let text = String::from_utf8(body).map_err(|_| "清单不是 UTF-8".to_string())?;
    let root = config::parse_json(&text).ok_or_else(|| "清单不是合法 JSON".to_string())?;
    parse_manifest(&root)
}

/// Validates the manifest and returns the entry for this platform. An equal or older
/// version, or a manifest with no entry for this platform, is not an error: both mean
/// "nothing to do for this build".
pub fn parse_manifest(root: &Json) -> Result<Manifest, String> {
    let version = root
        .get("version")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "清单缺少 version".to_string())?
        .trim()
        .to_string();
    if version.is_empty() || version.len() > 64 {
        return Err("清单 version 无效".into());
    }
    if !is_newer(&version, APP_VERSION) {
        return Ok(Manifest::UpToDate(format!("已是最新版本 {}（清单 {}", APP_VERSION, version)));
    }

    let notes = root.get("notes").and_then(|v| v.as_str()).unwrap_or("").to_string();
    if notes.len() > MAX_NOTES {
        return Err("清单 notes 过长".into());
    }

    let assets = root
        .get("assets")
        .and_then(|v| v.as_arr())
        .ok_or_else(|| "清单缺少 assets".to_string())?;

    for a in assets {
        let plat = a.get("platform").and_then(|v| v.as_str()).unwrap_or("");
        let arch = a.get("arch").and_then(|v| v.as_str()).unwrap_or("");
        if !matches_platform(plat, arch) {
            continue;
        }
        let name = a
            .get("name")
            .and_then(|v| v.as_str())
            .ok_or_else(|| "条目缺少 name".to_string())?
            .to_string();
        let url = a
            .get("url")
            .and_then(|v| v.as_str())
            .ok_or_else(|| "条目缺少 url".to_string())?
            .to_string();
        let size = a
            .get("size")
            .and_then(|v| v.as_num())
            .ok_or_else(|| "条目缺少 size".to_string())?;
        let hash = a
            .get("sha256")
            .and_then(|v| v.as_str())
            .ok_or_else(|| "条目缺少 sha256".to_string())?
            .trim()
            .to_string();

        if name.is_empty() || name.len() > 255 || name.contains('/') || name.contains('\\') {
            return Err("条目 name 无效".into());
        }
        if net::split_https(&url).is_none() {
            return Err("安装包地址必须是 https".into());
        }
        if !(size.is_finite() && size > 0.0 && size <= MAX_PAYLOAD as f64) {
            return Err("条目 size 超出允许范围".into());
        }
        if hash.len() != 64 || !hash.bytes().all(|c| c.is_ascii_hexdigit()) {
            return Err("条目 sha256 格式无效".into());
        }

        return Ok(Manifest::Newer(Release {
            version,
            notes,
            name,
            size: size as u64,
            url,
            sha256: hash,
        }));
    }

    // No entry for this platform/arch is "nothing to do", never a cross-platform fallback.
    Ok(Manifest::UpToDate(format!("{} 没有适用于本机的安装包", version)))
}

fn matches_platform(plat: &str, arch: &str) -> bool {
    let p = plat.trim().to_ascii_lowercase();
    let a = arch.trim().to_ascii_lowercase();
    if !(p == "windows" || p == "win32" || p == "windows-x64") {
        return false;
    }
    let arch_ok = a.is_empty() || matches!(a.as_str(), "x64" | "x86_64" | "amd64");
    arch_ok && cfg!(target_arch = "x86_64")
}

/// Compares dotted numeric versions. Unparsable segments compare as 0.
pub fn is_newer(candidate: &str, current: &str) -> bool {
    let a = numeric_parts(candidate);
    let b = numeric_parts(current);
    let n = a.len().max(b.len());
    for i in 0..n {
        let x = a.get(i).copied().unwrap_or(0);
        let y = b.get(i).copied().unwrap_or(0);
        if x != y {
            return x > y;
        }
    }
    false
}

fn numeric_parts(v: &str) -> Vec<u64> {
    v.trim_start_matches('v')
        .split(|c| c == '.' || c == '-' || c == '+')
        .take(4)
        .map(|seg| {
            let digits: String = seg.chars().take_while(|c| c.is_ascii_digit()).collect();
            digits.parse::<u64>().unwrap_or(0)
        })
        .collect()
}

// ------------------------------------------------------------------ download

fn download_and_verify(rel: &Release, state: &Arc<Mutex<State>>, stop: &AtomicBool) -> Result<PathBuf, String> {
    let dir = config::config_dir().join("updates");
    std::fs::create_dir_all(&dir).map_err(|e| format!("无法创建临时目录：{}", e))?;
    let tmp = dir.join(format!("{}.part", rel.name));
    let final_path = dir.join(&rel.name);

    let body = match net::get(&rel.url, MAX_PAYLOAD as usize) {
        Ok(b) => b,
        Err(e) => return Err(e.detail),
    };
    if stop.load(Ordering::SeqCst) {
        return Err("已取消".into());
    }

    // Size first: it is cheap and catches truncated or oversized bodies before hashing.
    if body.len() as u64 != rel.size {
        return Err(format!("大小不符：清单 {} 字节，实际 {} 字节", rel.size, body.len()));
    }
    *state.lock().unwrap() = State::Downloading(60);

    let digest = sha256::sha256(&body).ok_or_else(|| "计算 sha256 失败".to_string())?;
    if !sha256::hex_eq(&digest, &rel.sha256) {
        return Err("sha256 校验失败，已删除下载文件".into());
    }
    *state.lock().unwrap() = State::Downloading(90);

    // Write only after verification passes, and rename atomically.
    {
        let mut f = std::fs::File::create(&tmp).map_err(|e| format!("无法写入临时文件：{}", e))?;
        f.write_all(&body).map_err(|e| format!("写入失败：{}", e))?;
        f.sync_all().ok();
    }
    std::fs::remove_file(&final_path).ok();
    std::fs::rename(&tmp, &final_path).map_err(|e| {
        std::fs::remove_file(&tmp).ok();
        format!("重命名失败：{}", e)
    })?;
    Ok(final_path)
}

fn launch_installer(path: &std::path::Path) -> bool {
    let file = path.to_string_lossy().to_string();
    let op = win::wide("open");
    let f = win::wide(&file);
    unsafe {
        let r = win::ShellExecuteW(
            std::ptr::null_mut(),
            op.as_ptr(),
            f.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            1,
        );
        (r as usize) > 32
    }
}

// -------------------------------------------------------------------- prefs

fn prefs_path() -> PathBuf {
    config::config_dir().join("update.json")
}

fn load_prefs() -> Prefs {
    let mut p = Prefs { auto_check: true, skip_version: String::new(), later_version: String::new() };
    let Ok(text) = std::fs::read_to_string(prefs_path()) else {
        return p;
    };
    let Some(root) = config::parse_json(&text) else {
        // A corrupt prefs file must not re-enable a check the user turned off, so treat
        // it as "auto check off" rather than silently resetting to defaults.
        p.auto_check = false;
        return p;
    };
    if let Some(v) = root.get("auto_check").and_then(|v| match v {
        Json::Bool(b) => Some(*b),
        _ => None,
    }) {
        p.auto_check = v;
    }
    if let Some(v) = root.get("skip_version").and_then(|v| v.as_str()) {
        p.skip_version = v.to_string();
    }
    if let Some(v) = root.get("later_version").and_then(|v| v.as_str()) {
        p.later_version = v.to_string();
    }
    p
}

fn save_prefs(p: &Prefs) {
    let text = format!(
        "{{\n  \"auto_check\": {},\n  \"skip_version\": \"{}\",\n  \"later_version\": \"{}\"\n}}\n",
        p.auto_check,
        json_escape(&p.skip_version),
        json_escape(&p.later_version)
    );
    let path = prefs_path();
    let tmp = path.with_extension("json.tmp");
    if std::fs::write(&tmp, text.as_bytes()).is_ok() {
        if std::fs::rename(&tmp, &path).is_err() {
            std::fs::remove_file(&tmp).ok();
        }
    }
}

fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}
#[cfg(test)]
mod tests {
    use super::*;

    fn manifest(json: &str) -> Result<Manifest, String> {
        parse_manifest(&config::parse_json(json).expect("valid json"))
    }

    fn good_asset() -> String {
        format!(
            r#"{{"version":"9.9.9","notes":"fix","assets":[{{"platform":"windows","arch":"x64","name":"a.exe","size":10,"url":"https://example.com/a.exe","sha256":"{}"}}]}}"#,
            "0".repeat(64)
        )
    }

    #[test]
    fn accepts_a_complete_manifest() {
        match manifest(&good_asset()) {
            Ok(Manifest::Newer(r)) => {
                assert_eq!(r.version, "9.9.9");
                assert_eq!(r.size, 10);
            }
            other => panic!("expected newer, got {:?}", other),
        }
    }

    #[test]
    fn rejects_missing_sha256() {
        let json = good_asset().replace(&format!(r#","sha256":"{}""#, "0".repeat(64)), "");
        assert!(manifest(&json).is_err(), "entry without sha256 must be rejected");
    }

    #[test]
    fn rejects_short_sha256() {
        let json = good_asset().replace(&"0".repeat(64), "abc123");
        assert!(manifest(&json).is_err());
    }

    #[test]
    fn rejects_missing_size() {
        let json = good_asset().replace(r#""size":10,"#, "");
        assert!(manifest(&json).is_err(), "entry without size must be rejected");
    }

    #[test]
    fn rejects_non_https_payload() {
        let json = good_asset().replace("https://example.com", "http://example.com");
        assert!(manifest(&json).is_err());
    }

    #[test]
    fn rejects_platform_mismatch_without_fallback() {
        let json = good_asset().replace(r#""platform":"windows""#, r#""platform":"macos""#);
        match manifest(&json) {
            Ok(Manifest::UpToDate(_)) => {}
            other => panic!("expected UpToDate, got {:?}", other),
        }
    }

    #[test]
    fn rejects_path_traversal_name() {
        let json = good_asset().replace(r#""name":"a.exe""#, r#""name":"../a.exe""#);
        assert!(manifest(&json).is_err());
    }

    #[test]
    fn treats_older_and_equal_as_up_to_date() {
        for v in ["0.0.1", "0.0.0", "0.0.0.9"] {
            let json = good_asset().replace("9.9.9", v);
            match manifest(&json) {
                Ok(Manifest::UpToDate(_)) => {}
                other => panic!("{} should be up to date, got {:?}", v, other),
            }
        }
    }

    #[test]
    fn version_ordering() {
        assert!(is_newer("0.0.2", "0.0.1"));
        assert!(is_newer("0.1.0", "0.0.9"));
        assert!(is_newer("1.0", "0.9.9"));
        assert!(is_newer("v1.2.3", "1.2.2"));
        assert!(!is_newer("0.0.1", "0.0.1"));
        assert!(!is_newer("0.0.0", "0.0.1"));
    }

    #[test]
    fn only_https_urls_are_accepted() {
        assert!(net::split_https("https://github.com/a/b").is_some());
        assert!(net::split_https("http://github.com/a/b").is_none());
        assert!(net::split_https("ftp://x/y").is_none());
        assert!(net::split_https("https://").is_none());
    }

    #[test]
    fn sha256_matches_known_vector() {
        let d = sha256::sha256(b"abc").expect("digest");
        assert_eq!(
            sha256::to_hex(&d),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn hex_compare_is_strict() {
        let d = sha256::sha256(b"abc").unwrap();
        assert!(sha256::hex_eq(&d, "BA7816BF8F01CFEA414140DE5DAE2223B00361A396177A9CB410FF61F20015AD"));
        assert!(!sha256::hex_eq(&d, "ba7816bf"));
        assert!(!sha256::hex_eq(&d, &"0".repeat(64)));
    }
}
