//! Update check against a static update manifest.
//!
//! Flow: read a fixed HTTPS manifest -> pick the entry for this platform/arch ->
//! compare versions -> on user confirmation stream the payload into a versioned
//! staging directory -> verify exact size and SHA-256 from disk -> hand the verified
//! file to the elevated Inno installer with `/WAITPID` + `/RELAUNCH=1` -> exit
//! gracefully so Setup can replace the old process.
//!
//! The manifest is the trust root: an entry without a usable size or sha256 is
//! rejected outright, and nothing is ever installed before both checks pass.

use crate::config::{self, Json};
use crate::contract;
use crate::net;
use crate::sha256;
use crate::win;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const MANIFEST_URL: &str = "https://github.com/tiny-andr/fls198-function-key-mapping/releases/latest/download/latest.json";

/// Product identifier used in release asset names. `-Setup` is part of the
/// product name, not a suffix that may be dropped or added.
pub const ASSET_PRODUCT: &str = "keymapper-Setup";
/// Explicit platform/architecture label of the only installer this build ships.
pub const ASSET_PLATFORM: &str = "win-x64";
/// Base URL for versioned GitHub Release assets, matching `$updateBaseUrl` in build.ps1.
pub const RELEASE_DOWNLOAD_BASE: &str = "https://github.com/tiny-andr/fls198-function-key-mapping/releases/download";

/// Canonical release asset name: `<product>-v<version>-<platform-arch>.exe`.
/// The file name always carries a literal `v`; `version` itself (manifest
/// `version`, Release tag segment, staging directory) stays unprefixed.
pub fn asset_file_name(version: &str) -> String {
    format!("{ASSET_PRODUCT}-v{version}-{ASSET_PLATFORM}.exe")
}

/// Canonical download URL for this product's installer at `version`.
pub fn asset_download_url(version: &str) -> String {
    format!("{RELEASE_DOWNLOAD_BASE}/v{version}/{}", asset_file_name(version))
}

const MAX_MANIFEST: usize = 512 * 1024;
const MAX_PAYLOAD: u64 = 200 * 1024 * 1024;
const MAX_NOTES: usize = 8 * 1024;
const MAX_VERSION_LEN: usize = 64;
const MAX_ASSET_NAME: usize = 128;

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
    /// Downloaded and verified; the installer has been started and the app is exiting.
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
    /// Set when the app is shutting down; the download worker polls this between chunks.
    stop: Arc<AtomicBool>,
    download: Mutex<Option<JoinHandle<()>>>,
}

impl Updater {
    pub fn new() -> Updater {
        cleanup_stale_staging();
        Updater {
            state: Arc::new(Mutex::new(State::Idle)),
            prefs: Arc::new(Mutex::new(load_prefs())),
            stop: Arc::new(AtomicBool::new(false)),
            download: Mutex::new(None),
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

    /// Called on graceful exit before the process ends: stops a running download,
    /// waits for its worker to delete the partial `.part`/staging directory.
    pub fn shutdown(&self) {
        self.stop.store(true, Ordering::SeqCst);
        let handle = self.download.lock().unwrap().take();
        if let Some(h) = handle {
            let _ = h.join();
        }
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
                if stop.load(Ordering::SeqCst) {
                    return;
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
        // A previous worker has already published its final state; reap it first.
        if let Some(h) = self.download.lock().unwrap().take() {
            let _ = h.join();
        }
        self.stop.store(false, Ordering::SeqCst);
        self.set_state(State::Downloading(0));
        let st = Arc::clone(&self.state);
        let stop = Arc::clone(&self.stop);
        let spawned = std::thread::Builder::new()
            .name("update-download".into())
            .spawn(move || {
                let outcome = download_and_verify(&rel, &st, &stop);
                if stop.load(Ordering::SeqCst) {
                    // App is exiting on purpose; partial files are already removed.
                    return;
                }
                let mut launched = false;
                let next = match outcome {
                    Ok(path) => {
                        if launch_installer_upgrade(&path) {
                            launched = true;
                            let mut r = rel.clone();
                            r.name = path.to_string_lossy().to_string();
                            State::Launching(r)
                        } else {
                            // Keep the already verified installer staged; the app stays
                            // running and the user can retry by checking for updates again.
                            State::Failed(
                                "无法启动安装程序（可能取消了管理员授权）。程序仍在运行，可稍后重新检查更新重试。".into(),
                            )
                        }
                    }
                    Err(e) => State::Failed(e),
                };
                *st.lock().unwrap() = next;
                unsafe {
                    win::PostMessageW(hwnd as win::HWND, win::WM_APP + 4, 0, 0);
                    if launched {
                        // Setup is waiting for this PID: run the same graceful-exit path
                        // as the tray menu so the engine restores the keyboard first.
                        win::PostMessageW(hwnd as win::HWND, contract::WM_APP_GRACEFUL_EXIT, 0, 0);
                    }
                }
            });
        match spawned {
            Ok(h) => {
                *self.download.lock().unwrap() = Some(h);
                true
            }
            Err(e) => {
                self.set_state(State::Failed(format!("无法启动更新线程：{}", e)));
                false
            }
        }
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
        .to_string();
    if version.is_empty() || version.len() > MAX_VERSION_LEN || parse_version(&version).is_none() {
        return Err("清单 version 必须是数字点分版本（例如 1.2.3）".into());
    }
    if !is_newer(&version, APP_VERSION) {
        return Ok(Manifest::UpToDate(format!("已是最新版本 {}（清单 {}", APP_VERSION, version)));
    }

    let notes = match root.get("notes") {
        Some(v) => v.as_str().ok_or_else(|| "清单 notes 必须是字符串".to_string())?.to_string(),
        None => String::new(),
    };
    if notes.len() > MAX_NOTES {
        return Err("清单 notes 过长".into());
    }

    let assets = root
        .get("assets")
        .and_then(|v| v.as_arr())
        .ok_or_else(|| "清单缺少 assets".to_string())?;

    let mut selected: Option<Release> = None;
    for a in assets {
        if !matches!(a, Json::Obj(_)) {
            return Err("清单 assets 条目必须是对象".into());
        }
        let plat = a
            .get("platform")
            .and_then(|v| v.as_str())
            .ok_or_else(|| "条目缺少 platform".to_string())?;
        let arch = a.get("arch").and_then(|v| v.as_str()).unwrap_or("");
        if !matches_platform(plat, arch) {
            continue;
        }
        if selected.is_some() {
            return Err("清单包含多个适用于本机的安装包条目".into());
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

        let expected_name = asset_file_name(&version);
        if !is_expected_asset_name(&name, &version) {
            return Err(format!("条目 name 必须是符合命名规范的纯文件名：{expected_name}"));
        }
        if net::split_https(&url).is_none() {
            return Err("安装包地址必须是无凭据、无空白的 https 地址".into());
        }
        if url != asset_download_url(&version) {
            return Err(format!("条目 url 必须是该版本的发布资产地址：{}", asset_download_url(&version)));
        }
        if !(size.is_finite() && size.fract() == 0.0 && size > 0.0 && size <= MAX_PAYLOAD as f64) {
            return Err("条目 size 必须是正数且在允许范围内".into());
        }
        if hash.len() != 64 || !hash.bytes().all(|c| c.is_ascii_hexdigit()) {
            return Err("条目 sha256 格式无效".into());
        }

        selected = Some(Release {
            version: version.clone(),
            notes: notes.clone(),
            name,
            size: size as u64,
            url,
            sha256: hash,
        });
    }

    if let Some(rel) = selected {
        Ok(Manifest::Newer(rel))
    } else {
        // No entry for this platform/arch is "nothing to do", never a cross-platform fallback.
        Ok(Manifest::UpToDate(format!("{} 没有适用于本机的安装包", version)))
    }
}

/// Lexical safety only: a release asset is a single plain file name ending in `.exe`:
/// ASCII letters, digits and a small safe punctuation set; no separators, drive colon,
/// dots-dot or whitespace. The naming convention is enforced by `is_expected_asset_name`.
fn is_safe_asset_name(name: &str) -> bool {
    if name.is_empty() || name.len() > MAX_ASSET_NAME || name.starts_with('.') || name.contains("..") {
        return false;
    }
    let lower = name.to_ascii_lowercase();
    if !lower.ends_with(".exe") || lower.len() <= 4 {
        return false;
    }
    name.bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_' | b'+'))
}

/// Release assets must be exactly `<product>-v<version>-win-x64.exe` for the manifest
/// version: `v` prefix present, explicit lowercase platform/arch and `.exe` extension.
/// Names without `v`, with another version, or with platform aliases do not match.
fn is_expected_asset_name(name: &str, version: &str) -> bool {
    is_safe_asset_name(name) && name == asset_file_name(version)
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

/// Strict dotted numeric version: 2-4 non-empty decimal components without signs,
/// prefixes, pre-release tags or leading zeros. Returns None for anything else.
fn parse_version(v: &str) -> Option<Vec<u64>> {
    if v.is_empty() || v.len() > MAX_VERSION_LEN {
        return None;
    }
    let parts: Vec<&str> = v.split('.').collect();
    if parts.len() < 2 || parts.len() > 4 {
        return None;
    }
    let mut out = Vec::with_capacity(parts.len());
    for seg in parts {
        if seg.is_empty() || seg.len() > 18 || !seg.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        if seg.len() > 1 && seg.starts_with('0') {
            return None;
        }
        out.push(seg.parse::<u64>().ok()?);
    }
    Some(out)
}

/// Compares dotted numeric versions. Invalid versions are never considered newer.
pub fn is_newer(candidate: &str, current: &str) -> bool {
    let (Some(a), Some(b)) = (parse_version(candidate), parse_version(current)) else {
        return false;
    };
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

// ------------------------------------------------------------------ download

fn updates_root() -> PathBuf {
    config::config_dir().join("updates")
}

fn staged_dir(rel: &Release) -> PathBuf {
    updates_root().join(format!("v{}", rel.version))
}

/// Startup cleanup: staging only contains installers from earlier attempts. Anything
/// still mapped by an exiting installer is left for the next launch.
fn cleanup_stale_staging() {
    let root = updates_root();
    if root.exists() {
        if let Err(e) = std::fs::remove_dir_all(&root) {
            win::log(&format!("未能清理旧的更新暂存文件（稍后重试）：{}", e));
        }
    }
}

fn download_and_verify(rel: &Release, state: &Arc<Mutex<State>>, stop: &AtomicBool) -> Result<PathBuf, String> {
    if parse_version(&rel.version).is_none()
        || !is_expected_asset_name(&rel.name, &rel.version)
        || rel.url != asset_download_url(&rel.version)
    {
        return Err("更新清单条目无效".into());
    }
    let dir = staged_dir(rel);
    // The version directory is app-owned staging; begin each attempt from a clean state.
    if dir.exists() {
        let _ = std::fs::remove_dir_all(&dir);
    }
    std::fs::create_dir_all(&dir).map_err(|e| format!("无法创建临时目录：{}", e))?;
    let tmp = dir.join(format!("{}.part", rel.name));
    let final_path = dir.join(&rel.name);

    let result = (|| -> Result<(), String> {
        let mut file = std::fs::File::create(&tmp).map_err(|e| format!("无法写入临时文件：{}", e))?;
        let written = net::get_stream(
            &rel.url,
            MAX_PAYLOAD,
            |chunk| file.write_all(chunk).map_err(|e| format!("写入失败：{}", e)),
            || stop.load(Ordering::SeqCst),
            |written| {
                let pct = ((written.min(rel.size) as u128 * 70) / rel.size.max(1) as u128) as u8;
                *state.lock().unwrap() = State::Downloading(10u8.saturating_add(pct));
            },
        )
        .map_err(|e| e.detail)?;
        if stop.load(Ordering::SeqCst) {
            return Err("已取消".into());
        }

        // Size first: cheaply catches truncated/oversized streams before hashing.
        if written != rel.size {
            return Err(format!("大小不符：清单 {} 字节，实际 {} 字节", rel.size, written));
        }
        file.sync_all().map_err(|e| format!("刷新临时文件失败：{}", e))?;
        let actual_len = file.metadata().map_err(|e| format!("读取临时文件信息失败：{}", e))?.len();
        if actual_len != rel.size {
            return Err(format!("大小不符：清单 {} 字节，磁盘 {} 字节", rel.size, actual_len));
        }
        drop(file);
        *state.lock().unwrap() = State::Downloading(86);

        // Hash the on-disk bytes incrementally, never the whole file in memory.
        let digest = sha256_file(&tmp)?;
        if stop.load(Ordering::SeqCst) {
            return Err("已取消".into());
        }
        if !sha256::hex_eq(&digest, &rel.sha256) {
            return Err("sha256 校验失败，已删除下载文件".into());
        }
        *state.lock().unwrap() = State::Downloading(96);

        // Only bytes that passed both checks are renamed to the final executable name.
        std::fs::rename(&tmp, &final_path).map_err(|e| format!("重命名失败：{}", e))?;
        Ok(())
    })();

    match result {
        Ok(()) => Ok(final_path),
        Err(e) => {
            // Remove the entire per-version staging dir: no partial or bad `.exe` remains.
            let _ = std::fs::remove_dir_all(&dir);
            Err(e)
        }
    }
}

fn sha256_file(path: &Path) -> Result<[u8; sha256::DIGEST_LEN], String> {
    let mut f = std::fs::File::open(path).map_err(|e| format!("无法读取临时文件：{}", e))?;
    let mut hasher = sha256::Sha256::new().ok_or_else(|| "无法初始化 sha256".to_string())?;
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = f.read(&mut buf).map_err(|e| format!("读取临时文件失败：{}", e))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    hasher.finish().ok_or_else(|| "计算 sha256 失败".to_string())
}

/// Starts the verified Inno installer elevated (UAC is triggered by its manifest) with
/// the private handoff parameters. Returns true only if ShellExecuteW accepted the
/// launch; a cancelled UAC prompt returns SE_ERR_ACCESSDENIED (5), which is false here.
fn launch_installer_upgrade(path: &Path) -> bool {
    let file = path.to_string_lossy().to_string();
    let op = win::wide("open");
    let f = win::wide(&file);
    let params = win::wide(&contract::upgrade_installer_args(std::process::id()));
    unsafe {
        let r = win::ShellExecuteW(
            std::ptr::null_mut(),
            op.as_ptr(),
            f.as_ptr(),
            params.as_ptr(),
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

    const NEW_VERSION: &str = "9.9.9";

    fn manifest_with_asset(asset: &str) -> Result<Manifest, String> {
        manifest(&format!(
            r#"{{"version":"{v}","notes":"fix","assets":[{}]}}"#,
            asset,
            v = NEW_VERSION
        ))
    }

    /// A structurally valid manifest for NEW_VERSION using the canonical asset name/URL.
    fn good_asset() -> String {
        format!(
            r#"{{"version":"{v}","notes":"fix","assets":[{}]}}"#,
            asset_with(&asset_file_name(NEW_VERSION)),
            v = NEW_VERSION
        )
    }

    fn asset_with(name: &str) -> String {
        asset_with_url(name, &asset_download_url(NEW_VERSION))
    }

    fn asset_with_url(name: &str, url: &str) -> String {
        format!(
            r#"{{"platform":"windows","arch":"x64","name":"{}","size":10,"url":"{}","sha256":"{}"}}"#,
            json_escape(name),
            json_escape(url),
            "0".repeat(64)
        )
    }

    #[test]
    fn accepts_a_complete_manifest() {
        match manifest(&good_asset()) {
            Ok(Manifest::Newer(r)) => {
                assert_eq!(r.version, NEW_VERSION);
                assert_eq!(r.name, asset_file_name(NEW_VERSION));
                assert_eq!(r.name, "keymapper-Setup-v9.9.9-win-x64.exe");
                assert_eq!(r.url, asset_download_url(NEW_VERSION));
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
    fn rejects_zero_negative_fractional_and_oversized_size() {
        for bad in ["0", "-1", "1.5", "209715201", "1e30"] {
            let json = good_asset().replace(r#""size":10,"#, &format!(r#""size":{},"#, bad));
            assert!(manifest(&json).is_err(), "size {} must be rejected", bad);
        }
    }

    #[test]
    fn rejects_non_https_payload() {
        let json = good_asset().replace("https://github.com/", "http://github.com/");
        assert_ne!(json, good_asset());
        assert!(manifest(&json).is_err());
    }

    #[test]
    fn rejects_credentials_and_whitespace_in_payload_url() {
        let name = asset_file_name(NEW_VERSION);
        for bad in [
            "https://user:pass@github.com/tiny-andr/fls198-function-key-mapping/releases/download/v9.9.9/keymapper-Setup-v9.9.9-win-x64.exe",
            "https://github.com/tiny-andr/fls198-function-key-mapping/releases/download/v9.9.9/keymapper-Setup-v9.9.9-win-x64.exe?a b",
            "https://github.com/tiny-andr/fls198-function-key-mapping/releases/download/v9.9.9/keymapper-Setup-v9.9.9-win-x64.exe\t",
            "https://github.com/tiny-andr/fls198-function-key-mapping/releases/download/v9.9.9/keymapper-Setup-v9.9.9-win-x64.exe\n",
            "file:///C:/keymapper-Setup-v9.9.9-win-x64.exe",
        ] {
            let json = manifest_with_asset(&asset_with_url(&name, bad));
            assert!(json.is_err(), "url {} must be rejected", bad.escape_default());
        }
    }

    #[test]
    fn rejects_url_that_does_not_match_versioned_release_asset() {
        let name = asset_file_name(NEW_VERSION);
        let canonical = asset_download_url(NEW_VERSION);
        assert!(manifest_with_asset(&asset_with_url(&name, &canonical)).is_ok());
        let legacy_name_without_v = format!("keymapper-Setup-{NEW_VERSION}-win-x64.exe");
        let bad_urls = [
            format!("{RELEASE_DOWNLOAD_BASE}/v{NEW_VERSION}/{legacy_name_without_v}"),
            // The release tag carries the `v`; manifest `version` and its path segment never drop it.
            format!("{RELEASE_DOWNLOAD_BASE}/{NEW_VERSION}/{name}"),
            format!("{RELEASE_DOWNLOAD_BASE}/v{NEW_VERSION}.1/{name}"),
            format!("{RELEASE_DOWNLOAD_BASE}/v0.0.1/{name}"),
            format!("{RELEASE_DOWNLOAD_BASE}/v{NEW_VERSION}/keymapper-Setup-v{NEW_VERSION}-win-x86.exe"),
            format!("{RELEASE_DOWNLOAD_BASE}/v{NEW_VERSION}/keymapper-Setup-v{NEW_VERSION}-win-arm64.exe"),
            format!("{RELEASE_DOWNLOAD_BASE}/{name}"),
            name.clone(),
            format!("https://example.com/v{NEW_VERSION}/{name}"),
            format!("https://github.com/tiny-andr/other-repo/releases/download/v{NEW_VERSION}/{name}"),
            format!("{canonical}?download=1"),
            format!("{canonical}#fragment"),
            format!("{canonical}/"),
            format!("{canonical}.bak"),
            canonical.replacen("https://", "http://", 1),
            format!("{RELEASE_DOWNLOAD_BASE}/v{NEW_VERSION}/../{name}"),
        ];
        for bad in bad_urls {
            assert_ne!(bad, canonical);
            assert!(manifest_with_asset(&asset_with_url(&name, &bad)).is_err(), "url {bad:?} must be rejected");
        }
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
    fn rejects_duplicate_ambiguous_platform_entries() {
        let one = asset_with(&asset_file_name(NEW_VERSION));
        let json = format!(r#"{{"version":"{v}","assets":[{one},{one}]}}"#, v = NEW_VERSION);
        match manifest(&json) {
            Err(e) => assert!(e.contains("多个适用于本机"), "unexpected error: {e}"),
            other => panic!("duplicate target-platform assets must be rejected, got {:?}", other),
        }
    }

    #[test]
    fn rejects_path_traversal_name() {
        let canonical = asset_file_name(NEW_VERSION);
        let json = good_asset().replace(
            &format!(r#""name":"{canonical}""#),
            r#""name":"../keymapper-Setup-v9.9.9-win-x64.exe""#,
        );
        assert_ne!(json, good_asset());
        assert!(manifest(&json).is_err());
    }

    #[test]
    fn rejects_unsafe_asset_names() {
        for bad in [
            "a/b.exe",
            "a\\b.exe",
            "C:a.exe",
            "C:\\a.exe",
            "../a.exe",
            "a..b.exe",
            "a b.exe",
            "a\tb.exe",
            ".exe",
            "a.exe.",
            "a.bin",
            "a.exe ",
            "a\u{00a0}.exe",
        ] {
            assert!(!is_safe_asset_name(bad), "name {:?} must be rejected", bad);
            assert!(
                manifest_with_asset(&asset_with_url(bad, &asset_download_url(NEW_VERSION))).is_err(),
                "manifest name {:?} must be rejected",
                bad
            );
        }
        assert!(is_safe_asset_name(&asset_file_name(APP_VERSION)));
        assert!(is_safe_asset_name("a.exe"));
    }

    #[test]
    fn rejects_names_outside_the_release_naming_convention() {
        let canonical = asset_file_name(NEW_VERSION);
        let url = asset_download_url(NEW_VERSION);
        let legacy_without_v = format!("keymapper-Setup-{NEW_VERSION}-win-x64.exe");
        let bad_names = [
            // The historical name omitted the `v` before the version.
            legacy_without_v,
            // File name version must equal the manifest version (bare, single `v`).
            "keymapper-Setup-v9.9.8-win-x64.exe".to_string(),
            format!("keymapper-Setup-v{}-win-x64.exe", APP_VERSION),
            "keymapper-Setup-vv9.9.9-win-x64.exe".to_string(),
            "keymapper-Setup-v9.9.9.0-win-x64.exe".to_string(),
            // Platform/arch labels must be the exact lowercase table entries, never aliases.
            "keymapper-Setup-v9.9.9-win-x86.exe".to_string(),
            "keymapper-Setup-v9.9.9-win-arm64.exe".to_string(),
            "keymapper-Setup-v9.9.9-win64.exe".to_string(),
            "keymapper-Setup-v9.9.9-windows-x64.exe".to_string(),
            "keymapper-Setup-v9.9.9-win-x86_64.exe".to_string(),
            "keymapper-Setup-v9.9.9-win-amd64.exe".to_string(),
            "keymapper-Setup-v9.9.9-win-X64.exe".to_string(),
            "keymapper-Setup-v9.9.9-win-x64.EXE".to_string(),
            // Product name is kept whole, and the extension must be exactly `.exe`.
            "keymapper-v9.9.9-win-x64.exe".to_string(),
            "S198-Keymapper-v9.9.9-win-x64.exe".to_string(),
            format!("{canonical}.exe"),
            "keymapper-Setup-v9.9.9-win-x64.msi".to_string(),
            "keymapper-Setup-v9.9.9-win-x64.zip".to_string(),
            format!("{canonical}.part"),
            format!("prefix-{canonical}"),
            format!("{canonical} "),
            format!(" {canonical}"),
        ];
        for bad in bad_names {
            assert_ne!(bad, canonical);
            assert!(!is_expected_asset_name(&bad, NEW_VERSION), "name {bad:?} must not match");
            assert!(
                manifest_with_asset(&asset_with_url(&bad, &url)).is_err(),
                "manifest name {bad:?} must be rejected"
            );
        }
        // The generated name carries v<version> while release tags keep their own `v`.
        assert!(matches!(manifest(&good_asset()), Ok(Manifest::Newer(_))));
        assert!(is_expected_asset_name(&canonical, NEW_VERSION));
    }

    #[test]
    fn rejects_non_numeric_versions() {
        for bad in ["v9.9.9", "9.9.9-beta", "9", "9..9", "9.09.9", "9.9.9.9.9", "9.9.9 ", "latest", "+9.9.9", "9.9.9\n"] {
            let json = good_asset().replace("9.9.9", bad);
            assert!(manifest(&json).is_err(), "version {:?} must be rejected", bad);
        }
    }

    #[test]
    fn treats_older_and_equal_as_up_to_date() {
        for v in ["0.0.1", "0.0.0", "0.0.0.9", "0.0.3"] {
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
        assert!(is_newer("1.2.3", "1.2.2"));
        assert!(is_newer("1.2.3.1", "1.2.3"));
        assert!(!is_newer("0.0.1", "0.0.1"));
        assert!(!is_newer("0.0.0", "0.0.1"));
        assert!(!is_newer("v1.2.3", "1.2.2"));
        assert!(!is_newer("1.2.3-beta", "1.2.2"));
    }

    #[test]
    fn only_https_urls_are_accepted() {
        assert!(net::split_https("https://github.com/a/b").is_some());
        assert!(net::split_https("http://github.com/a/b").is_none());
        assert!(net::split_https("ftp://x/y").is_none());
        assert!(net::split_https("https://").is_none());
        assert!(net::split_https("https://user:pw@github.com/a").is_none());
        assert!(net::split_https("https://github.com/a b").is_none());
        assert!(net::split_https("https://github.com/a\tb").is_none());
        assert!(net::split_https("https://github.com\\a").is_none());
        assert!(net::split_https("https://github.com:0/a").is_none());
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

    #[test]
    fn staging_paths_are_version_scoped() {
        let rel = Release {
            version: "1.2.3".into(),
            notes: String::new(),
            name: asset_file_name("1.2.3"),
            size: 1,
            url: asset_download_url("1.2.3"),
            sha256: "0".repeat(64),
        };
        assert_eq!(rel.name, "keymapper-Setup-v1.2.3-win-x64.exe");
        let dir = staged_dir(&rel);
        assert!(dir.ends_with("v1.2.3"));
        assert!(dir.parent().unwrap().ends_with("updates"));
    }
}
