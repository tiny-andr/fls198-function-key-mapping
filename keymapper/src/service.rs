//! Bundled S198 keyboard service management.
//!
//! The keyboard's vendor-defined HID channel is driven by `wkbsvc.exe`, a user-mode
//! Windows service. We ship the four files it needs under `<exe dir>/wkb/` and register
//! `wkb-service` to point at our copy, so the official software installation is not needed.
//! Changing the service requires administrator rights, requested via ShellExecute "runas".

use crate::{config, win};
use std::ffi::c_void;
use std::path::PathBuf;
use std::time::{Duration, Instant};

const SERVICE_NAME: &str = "wkb-service";
const SERVICE_DISPLAY: &str = "S198 Keyboard Service";
const SERVICE_ARG: &str = "--service";
const BUNDLED_DIR: &str = "wkb";
const BUNDLED_FILES: [&str; 4] = ["wkbsvc.exe", "wkbsvc.config", "msvcr100.dll", "msvcp100.dll"];
const RESULT_FILE: &str = "service-install.result";
const INSTALL_FLAG: &str = "--install-service";

const SC_MANAGER_CONNECT: u32 = 0x0001;
const SC_MANAGER_CREATE_SERVICE: u32 = 0x0002;
const SERVICE_QUERY_CONFIG: u32 = 0x0001;
const SERVICE_QUERY_STATUS: u32 = 0x0004;
const SERVICE_ALL_ACCESS: u32 = 0x000F_01FF;
const SERVICE_WIN32_OWN_PROCESS: u32 = 0x0010;
const SERVICE_AUTO_START: u32 = 0x0002;
const SERVICE_ERROR_NORMAL: u32 = 0x0001;
const SERVICE_STOPPED: u32 = 0x0001;
const SERVICE_RUNNING: u32 = 0x0004;
const SERVICE_CONTROL_STOP: u32 = 0x0001;
const ERROR_SERVICE_ALREADY_RUNNING: u32 = 1056;

#[repr(C)]
struct ServiceStatus {
    dw_service_type: u32,
    dw_current_state: u32,
    dw_controls_accepted: u32,
    dw_win32_exit_code: u32,
    dw_service_specific_exit_code: u32,
    dw_check_point: u32,
    dw_wait_hint: u32,
}

#[repr(C)]
struct QueryServiceConfigW {
    dw_service_type: u32,
    dw_start_type: u32,
    dw_error_control: u32,
    lp_binary_path_name: *const u16,
    lp_load_order_group: *const u16,
    dw_tag_id: u32,
    lp_dependencies: *const u16,
    lp_service_start_name: *const u16,
    lp_display_name: *const u16,
}

#[link(name = "advapi32")]
extern "system" {
    fn OpenSCManagerW(machine: *const u16, database: *const u16, access: u32) -> win::HANDLE;
    fn OpenServiceW(mgr: win::HANDLE, name: *const u16, access: u32) -> win::HANDLE;
    fn CreateServiceW(
        mgr: win::HANDLE,
        name: *const u16,
        display: *const u16,
        access: u32,
        service_type: u32,
        start_type: u32,
        error_control: u32,
        binary_path: *const u16,
        load_order_group: *const u16,
        tag_id: *mut u32,
        dependencies: *const u16,
        start_name: *const u16,
        password: *const u16,
    ) -> win::HANDLE;
    fn ChangeServiceConfigW(
        svc: win::HANDLE,
        service_type: u32,
        start_type: u32,
        error_control: u32,
        binary_path: *const u16,
        load_order_group: *const u16,
        tag_id: *mut u32,
        dependencies: *const u16,
        start_name: *const u16,
        password: *const u16,
        display: *const u16,
    ) -> i32;
    fn QueryServiceConfigW(
        svc: win::HANDLE,
        buf: *mut u8,
        buf_size: u32,
        needed: *mut u32,
    ) -> i32;
    fn QueryServiceStatus(svc: win::HANDLE, status: *mut ServiceStatus) -> i32;
    fn ControlService(svc: win::HANDLE, control: u32, status: *mut ServiceStatus) -> i32;
    fn StartServiceW(svc: win::HANDLE, argc: u32, argv: *const *const u16) -> i32;
    fn CloseServiceHandle(handle: win::HANDLE) -> i32;
}

fn wide_ptr(p: *const u16) -> Vec<u16> {
    let mut out = Vec::new();
    let mut i = 0;
    unsafe {
        while !p.add(i).is_null() && *p.add(i) != 0 {
            out.push(*p.add(i));
            i += 1;
        }
    }
    out
}

pub fn bundled_dir() -> PathBuf {
    config::app_dir().join(BUNDLED_DIR)
}

pub fn bundled_exe() -> PathBuf {
    bundled_dir().join("wkbsvc.exe")
}

pub fn files_ready() -> bool {
    BUNDLED_FILES.iter().all(|f| bundled_dir().join(f).is_file())
}

fn want_command() -> Option<String> {
    if !files_ready() {
        return None;
    }
    Some(format!("\"{}\" {}", bundled_exe().to_string_lossy(), SERVICE_ARG))
}

fn same_command(a: &str, b: &str) -> bool {
    let norm = |s: &str| s.trim().trim_matches('"').to_ascii_lowercase().replace('\\', "/");
    norm(a) == norm(b)
}

unsafe fn service_state(svc: win::HANDLE) -> u32 {
    let mut st: ServiceStatus = std::mem::zeroed();
    if QueryServiceStatus(svc, &mut st) == 0 {
        return 0;
    }
    st.dw_current_state
}

fn query_binary_path() -> Option<String> {
    unsafe {
        let mgr = OpenSCManagerW(std::ptr::null(), std::ptr::null(), SC_MANAGER_CONNECT);
        if mgr.is_null() {
            return None;
        }
        let svc = OpenServiceW(mgr, win::wide(SERVICE_NAME).as_ptr(), SERVICE_QUERY_CONFIG);
        if svc.is_null() {
            CloseServiceHandle(mgr);
            return None;
        }
        let mut needed: u32 = 0;
        let _ = QueryServiceConfigW(svc, std::ptr::null_mut(), 0, &mut needed);
        // u64 storage guarantees the alignment required by QueryServiceConfigW.
        let mut buf = vec![0u64; (needed.max(1024) as usize + 7) / 8];
        let mut res = None;
        if QueryServiceConfigW(svc, buf.as_mut_ptr() as *mut u8, (buf.len() * 8) as u32, &mut needed) != 0 {
            let cfg = &*(buf.as_ptr() as *const QueryServiceConfigW);
            if !cfg.lp_binary_path_name.is_null() {
                res = Some(String::from_utf16_lossy(&wide_ptr(cfg.lp_binary_path_name)));
            }
        }
        CloseServiceHandle(svc);
        CloseServiceHandle(mgr);
        res
    }
}

/// True when the bundled `wkb-service` is missing, misconfigured, or not running.
pub fn needs_install() -> bool {
    let Some(want) = want_command() else { return true };
    let Some(have) = query_binary_path() else { return true };
    if !same_command(&have, &want) {
        return true;
    }
    unsafe {
        let mgr = OpenSCManagerW(std::ptr::null(), std::ptr::null(), SC_MANAGER_CONNECT);
        if mgr.is_null() {
            return true;
        }
        let svc = OpenServiceW(mgr, win::wide(SERVICE_NAME).as_ptr(), SERVICE_QUERY_STATUS);
        let running = !svc.is_null() && service_state(svc) == SERVICE_RUNNING;
        if !svc.is_null() {
            CloseServiceHandle(svc);
        }
        CloseServiceHandle(mgr);
        !running
    }
}

fn result_path() -> PathBuf {
    config::config_dir().join(RESULT_FILE)
}

fn write_result(text: &str) {
    let _ = std::fs::write(result_path(), text);
}

/// Entry point for the elevated child process (`keymapper.exe --install-service`).
pub fn elevated_install_entry() {
    let outcome = install();
    match outcome {
        Ok(()) => write_result("ok"),
        Err(e) => {
            win::log(&format!("内置服务安装失败：{}", e));
            write_result(&format!("err:{}", e));
        }
    }
}

fn install() -> Result<(), String> {
    let want = want_command().ok_or_else(|| "随程序附带的 wkb/ 服务文件不完整".to_string())?;
    let name = win::wide(SERVICE_NAME);
    let display = win::wide(SERVICE_DISPLAY);
    let path = win::wide(&want);
    let deps: Vec<u16> = "Tcpip\0EventSystem\0".encode_utf16().chain(std::iter::once(0)).collect();

    unsafe {
        let mgr = OpenSCManagerW(std::ptr::null(), std::ptr::null(), SC_MANAGER_CONNECT | SC_MANAGER_CREATE_SERVICE);
        if mgr.is_null() {
            return Err(format!("无法打开服务管理器（权限不足，错误 {}）", win::GetLastError()));
        }
        let svc = OpenServiceW(mgr, name.as_ptr(), SERVICE_ALL_ACCESS);
        let handle = if svc.is_null() {
            CreateServiceW(
                mgr,
                name.as_ptr(),
                display.as_ptr(),
                SERVICE_ALL_ACCESS,
                SERVICE_WIN32_OWN_PROCESS,
                SERVICE_AUTO_START,
                SERVICE_ERROR_NORMAL,
                path.as_ptr(),
                std::ptr::null(),
                std::ptr::null_mut(),
                deps.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
            )
        } else {
            // Stop the existing service before repointing it (e.g. the official install).
            if service_state(svc) == SERVICE_RUNNING {
                let mut st: ServiceStatus = std::mem::zeroed();
                let _ = ControlService(svc, SERVICE_CONTROL_STOP, &mut st);
                let deadline = Instant::now() + Duration::from_secs(6);
                while service_state(svc) != SERVICE_STOPPED && Instant::now() < deadline {
                    std::thread::sleep(Duration::from_millis(100));
                }
            }
            if ChangeServiceConfigW(
                svc,
                SERVICE_WIN32_OWN_PROCESS,
                SERVICE_AUTO_START,
                SERVICE_ERROR_NORMAL,
                path.as_ptr(),
                std::ptr::null(),
                std::ptr::null_mut(),
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                display.as_ptr(),
            ) == 0
            {
                let err = win::GetLastError();
                CloseServiceHandle(svc);
                CloseServiceHandle(mgr);
                return Err(format!("修改服务配置失败（错误 {}）", err));
            }
            svc
        };
        if handle.is_null() {
            let err = win::GetLastError();
            CloseServiceHandle(mgr);
            return Err(format!("创建服务失败（错误 {}）", err));
        }

        let start = StartServiceW(handle, 0, std::ptr::null());
        if start == 0 {
            let err = win::GetLastError();
            if err != ERROR_SERVICE_ALREADY_RUNNING {
                CloseServiceHandle(handle);
                CloseServiceHandle(mgr);
                return Err(format!("启动服务失败（错误 {}）", err));
            }
        }
        let deadline = Instant::now() + Duration::from_secs(10);
        while service_state(handle) != SERVICE_RUNNING && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(100));
        }
        let ok = service_state(handle) == SERVICE_RUNNING;
        CloseServiceHandle(handle);
        CloseServiceHandle(mgr);
        if !ok {
            return Err("服务已安装但未进入运行状态".into());
        }
        win::log("内置 S198 服务已安装并启动");
        Ok(())
    }
}

/// Triggers a UAC prompt and waits for the elevated child to finish installing the service.
pub fn request_install() -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| format!("无法确定程序路径：{}", e))?;
    let marker = result_path();
    let _ = std::fs::remove_file(&marker);

    let ret = unsafe {
        win::ShellExecuteW(
            std::ptr::null_mut(),
            win::wide("runas").as_ptr(),
            win::wide(&exe.to_string_lossy()).as_ptr(),
            win::wide(INSTALL_FLAG).as_ptr(),
            std::ptr::null(),
            0,
        )
    };
    if (ret as usize) <= 32 {
        return Err(format!("无法发起管理员授权（错误 {}，1223 表示用户取消）", ret as usize));
    }

    let deadline = Instant::now() + Duration::from_secs(90);
    while Instant::now() < deadline {
        if let Ok(text) = std::fs::read_to_string(&marker) {
            let _ = std::fs::remove_file(&marker);
            return if text == "ok" {
                Ok(())
            } else {
                Err(text.strip_prefix("err:").unwrap_or(&text).to_string())
            };
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    Err("管理员授权被取消或安装超时".into())
}

#[allow(dead_code)]
fn _unused(_: *mut c_void, _: u32) {}
