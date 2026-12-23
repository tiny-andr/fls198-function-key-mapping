//! S198 keymapper: a tray-resident key mapping panel.
//!
//! The 5 dedicated keys (P1-P5 = key codes 488-492, A1-A5) are captured through the official wkb-service
//! filter mode plus event subscription, and run the configured combo, launch, or open action.

#![windows_subsystem = "windows"]

mod config;
mod engine;
mod net;
mod sha256;
mod ui;
mod update;
mod updateui;
mod win;

use win::*;

fn main() {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);

        // Single instance: bring the existing window to the front.
        let mutex_name = wide("Local\\S198Keymapper.Single");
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
        if !ui::ensure_class(inst, icon) {
            log("注册窗口类失败");
            return;
        }

        // --tray: start silently into the tray at logon (no panel).
        let args: Vec<String> = std::env::args().collect();
        let start_hidden = args.iter().any(|a| a == "--tray" || a == "--hidden");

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