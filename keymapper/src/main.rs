//! S198 按键映射器：托盘常驻的按键映射面板。
//!
//! 5 个独立按键（P1–P5 = 键码 488–492，A1–A5）通过官方 wkb-service 的
//! 过滤模式 + 事件订阅捕获，按用户配置发送组合键、启动程序或打开目标。

#![windows_subsystem = "windows"]

mod config;
mod engine;
mod ui;
mod win;

use win::*;

fn main() {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);

        // 单实例：已有窗口就把它调出来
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

        // --tray：开机启动时静默进入托盘（不弹面板）
        let args: Vec<String> = std::env::args().collect();
        let start_hidden = args.iter().any(|a| a == "--tray" || a == "--hidden");

        let hwnd = ui::create_window(inst, icon, scale, start_hidden);
        if hwnd.is_null() {
            log("创建窗口失败");
            return;
        }
        if !start_hidden {
            // 首次启动给一次引导：告诉用户窗口收起后仍在运行
        }
        ui::message_loop();
        log("退出");
    }
}