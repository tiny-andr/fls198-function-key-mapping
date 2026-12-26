//! S198 keymapper: a tray-resident key mapping panel.
//!
//! The 5 dedicated keys (P1-P5 = key codes 488-492, A1-A5) are captured through the official wkb-service
//! filter mode plus event subscription, and run the configured combo, launch, or open action.

#![windows_subsystem = "windows"]

mod config;
mod contract;
mod engine;
mod net;
mod service;
mod sha256;
mod ui;
mod update;
mod updateui;
mod win;

use win::*;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == service::INSTALL_FLAG) {
        // The Inno installer runs this helper with --no-result and checks the exit code;
        // the tray app's UAC helper writes its detailed outcome to the user-data marker.
        let report = !args.iter().any(|a| a == service::NO_RESULT_FLAG);
        std::process::exit(service::elevated_install_entry(report));
    }
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);

        // Single instance: bring the existing window to the front.
        let mutex_name = wide(contract::APP_LIVENESS_MUTEX);
        let _mutex = CreateMutexW(std::ptr::null_mut(), 0, mutex_name.as_ptr());
        if GetLastError() == 183 {
            if ui::show_existing() {
                return;
            }
        }

        let inst = GetModuleHandleW(std::ptr::null());
        let scale = {
            let d = GetDpiForSystem();
            if d == 0 {
                1.0
            } else {
                d as f32 / 96.0
            }
        };
        let icon = make_icon(scale);
        log_init(&config::log_path());
        log(&format!("启动，缩放 {}", scale));
        // Portable builds used to keep config next to the exe. Installed builds now
        // keep all mutable state in the user profile, so import legacy files once.
        config::migrate_legacy_data();

        // --tray: start silently into the tray at logon (no panel).
        let args: Vec<String> = std::env::args().collect();
        let start_hidden = args.iter().any(|a| a == "--tray" || a == "--hidden");

        // Ensure the bundled wkb-service is installed and running before the engine connects.
        if service::needs_install() {
            if start_hidden {
                log("内置服务未就绪，可通过托盘菜单安装");
            } else {
                let text = wide("需要随程序附带的 S198 键盘服务才能读取 P1–P5 按键。\n\n是否立即安装？安装时会请求管理员授权。");
                let cap = wide("S198 按键映射");
                if MessageBoxW(std::ptr::null_mut(), text.as_ptr(), cap.as_ptr(), 0x0000_0004 | 0x0000_0020) == 6 {
                    match service::request_install() {
                        Ok(()) => log("内置服务安装完成"),
                        Err(e) => log(&format!("内置服务安装未完成：{}", e)),
                    }
                }
            }
        }

        if !ui::ensure_class(inst, icon) {
            log("注册窗口类失败");
            return;
        }

        let hwnd = ui::create_window(inst, icon, scale, start_hidden);
        if hwnd.is_null() {
            log("创建窗口失败");
            return;
        }
        if !start_hidden {
            // First-run guidance: tell the user the program keeps running after the window is closed.
        }
        ui::message_loop();
        log("退出");
    }
}