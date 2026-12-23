//! 按键引擎：连官方 wkb-service，过滤模式 + 事件订阅，按配置执行动作。
//! 独立线程运行，通过 PostMessage 通知界面；配置变更由界面线程写共享数组。

use crate::config::{Action, KEY_CODES, KEY_NAMES};
use crate::win;
use std::ffi::c_void;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub const WM_TRIGGER: u32 = win::WM_APP + 1;

const MAGIC: u16 = 0xB57E;
const CMD_ENABLE_FILTER: u32 = 1;
const CMD_DISABLE_FILTER: u32 = 2;
const CMD_CONFIG_FILTER: u32 = 3;
const CMD_EVENT_NOTIFY: u32 = 4;
const CMD_OPEN_DEVICE: u32 = 7;
const CMD_CLOSE_DEVICE: u32 = 8;
const CMD_GET_DEV_INFO: u32 = 16;

const SERVICE_STATE: &str = "C:\\ProgramData\\S198\\wkb-app\\service-state";

const OPEN_BODY: &str = r#"{"args": [{"usage": 0, "pid": 40961, "vid": 1332, "usage_page": 1}, {"usage": 0, "pid": 41208, "vid": 1046, "usage_page": 1}]}"#;

// 5 个键（488–492）绑定 func=7，param="P1".."P5" 作为唯一标识；由官方 encodeKeyDefs 生成。
const FILTER_HEX: &str = "000000000400000000000000e8010007000000000400000050310000\
e9010007000000000400000050320000ea010007000000000400000050330000\
eb010007000000000400000050340000ec010007000000000400000050350000\
00000000000000000400000000000000";

fn hex_bytes(s: &str) -> Vec<u8> {
    let b = s.as_bytes();
    (0..b.len() / 2)
        .map(|i| {
            let hi = (b[i * 2] as char).to_digit(16).unwrap_or(0);
            let lo = (b[i * 2 + 1] as char).to_digit(16).unwrap_or(0);
            (hi * 16 + lo) as u8
        })
        .collect()
}

#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    Connecting,
    Ready { port: u16, product: String, firmware: String },
    Failed(String),
}

pub struct Engine {
    pub status: Arc<Mutex<Status>>,
    pub actions: Arc<Mutex<[Action; 5]>>,
    stop: Arc<AtomicBool>,
    handle: Option<std::thread::JoinHandle<()>>,
}

impl Engine {
    pub fn start(hwnd: usize, actions: [Action; 5]) -> Engine {
        let status = Arc::new(Mutex::new(Status::Connecting));
        let shared_actions = Arc::new(Mutex::new(actions));
        let stop = Arc::new(AtomicBool::new(false));

        let st = Arc::clone(&status);
        let acts = Arc::clone(&shared_actions);
        let sp = Arc::clone(&stop);
        let handle = std::thread::Builder::new()
            .name("key-engine".into())
            .spawn(move || run(hwnd, st, acts, sp))
            .ok();

        Engine { status, actions: shared_actions, stop, handle }
    }

    pub fn shutdown(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        self.shutdown();
    }
}

// ---------------------------------------------------------------- protocol

fn send_request(stream: &mut TcpStream, cmd: u32, body: &[u8]) -> std::io::Result<(i32, Vec<u8>)> {
    let mut hdr = [0u8; 16];
    hdr[0..2].copy_from_slice(&MAGIC.to_le_bytes());
    hdr[4..8].copy_from_slice(&cmd.to_le_bytes());
    hdr[8..12].copy_from_slice(&(body.len() as u32).to_le_bytes());
    stream.write_all(&hdr)?;
    if !body.is_empty() {
        stream.write_all(body)?;
    }
    stream.flush()?;

    let mut rh = [0u8; 16];
    stream.read_exact(&mut rh)?;
    if u16::from_le_bytes([rh[0], rh[1]]) != MAGIC {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "bad magic"));
    }
    let len = u32::from_le_bytes([rh[8], rh[9], rh[10], rh[11]]) as usize;
    let status = i32::from_le_bytes([rh[12], rh[13], rh[14], rh[15]]);
    let mut buf = vec![0u8; len.min(1 << 20)];
    if len > 0 {
        stream.read_exact(&mut buf)?;
    }
    Ok((status, buf))
}

fn json_field(json: &str, key: &str) -> Option<String> {
    let needle = format!("\"{}\":\"", key);
    let idx = json.find(&needle)?;
    let rest = &json[idx + needle.len()..];
    let end = rest.find('"')?;
    Some(rest[..end].to_string())
}

fn service_port() -> Option<u16> {
    let bytes = win::read_shared_file(SERVICE_STATE)?;
    let text = String::from_utf8_lossy(&bytes);
    let idx = text.find("\"service_port\"")?;
    let rest = &text[idx + "\"service_port\"".len()..];
    let colon = rest.find(':')?;
    let num: String = rest[colon + 1..]
        .trim_start()
        .chars()
        .take_while(|c| c.is_ascii_digit())
        .collect();
    num.parse().ok()
}

fn connect(port: u16) -> std::io::Result<TcpStream> {
    let s = TcpStream::connect(("127.0.0.1", port))?;
    let _ = s.set_nodelay(true);
    let _ = s.set_read_timeout(Some(Duration::from_secs(3)));
    let _ = s.set_write_timeout(Some(Duration::from_secs(3)));
    Ok(s)
}

/// 一套完整的按键通道：控制连接 + 事件连接。Drop 时恢复键盘。
struct Link {
    ctl: TcpStream,
    lst: TcpStream,
}

impl Drop for Link {
    fn drop(&mut self) {
        let _ = send_request(&mut self.ctl, CMD_DISABLE_FILTER, b"{}");
        let _ = send_request(&mut self.ctl, CMD_CLOSE_DEVICE, b"{}");
    }
}

fn open_link(port: u16) -> Result<(Link, String, String), String> {
    // 上一次异常退出可能把键盘留在过滤态，先归零再开设备：
    // 否则设备虽然「打开成功」，过滤事件却不会再推给新连接。
    if let Ok(mut c) = connect(port) {
        let _ = send_request(&mut c, CMD_DISABLE_FILTER, b"{}");
        let _ = send_request(&mut c, CMD_CLOSE_DEVICE, b"{}");
    }
    std::thread::sleep(Duration::from_millis(180));

    let mut ctl = connect(port).map_err(|e| format!("连接服务失败：{}", e))?;
    match send_request(&mut ctl, CMD_OPEN_DEVICE, OPEN_BODY.as_bytes()) {
        Ok((0, _)) => {}
        Ok((st, _)) => return Err(format!("打开设备失败（status {}）", st)),
        Err(e) => return Err(format!("与服务通信失败：{}", e)),
    }
    win::log("设备已打开（已先清理上一次的过滤状态）");
    let mut product = String::new();
    let mut firmware = String::new();
    if let Ok((0, info)) = send_request(&mut ctl, CMD_GET_DEV_INFO, b"") {
        let text = String::from_utf8_lossy(&info);
        product = json_field(&text, "product_id").unwrap_or_default();
        firmware = json_field(&text, "fw_version").unwrap_or_default();
    }

    let filter = hex_bytes(FILTER_HEX);
    match send_request(&mut ctl, CMD_CONFIG_FILTER, &filter) {
        Ok((0, _)) => {}
        Ok((st, _)) => return Err(format!("过滤配置失败（status {}）", st)),
        Err(e) => return Err(format!("过滤配置通信失败：{}", e)),
    }
    match send_request(&mut ctl, CMD_ENABLE_FILTER, b"{\"mouse_swap_button\": 0}") {
        Ok((0, _)) => {}
        Ok((st, _)) => return Err(format!("启用过滤模式失败（status {}）", st)),
        Err(e) => return Err(format!("启用过滤通信失败：{}", e)),
    }

    let mut lst = connect(port).map_err(|e| format!("事件连接失败：{}", e))?;
    let (st, _) = send_request(&mut lst, CMD_OPEN_DEVICE, OPEN_BODY.as_bytes()).map_err(|e| format!("事件连接失败：{}", e))?;
    if st != 0 {
        return Err(format!("事件连接打开设备失败（status {}）", st));
    }
    let (st, _) = send_request(&mut lst, CMD_EVENT_NOTIFY, b"{}").map_err(|e| format!("事件订阅失败：{}", e))?;
    if st != 0 {
        return Err(format!("事件订阅失败（status {}）", st));
    }
    let _ = lst.set_read_timeout(Some(Duration::from_millis(200)));
    Ok((Link { ctl, lst }, product, firmware))
}

// ---------------------------------------------------------------- actions

#[repr(C)]
#[derive(Clone, Copy)]
struct KeybdInput {
    w_vk: u16,
    w_scan: u16,
    dw_flags: u32,
    time: u32,
    dw_extra_info: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct MouseInput {
    dx: i32,
    dy: i32,
    mouse_data: u32,
    dw_flags: u32,
    time: u32,
    dw_extra_info: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
union InputUnion {
    mi: MouseInput,
    ki: KeybdInput,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Input {
    typ: u32,
    u: InputUnion,
}

const INPUT_KEYBOARD: u32 = 1;
const KEYEVENTF_EXTENDEDKEY: u32 = 0x0001;
const KEYEVENTF_KEYUP: u32 = 0x0002;

#[link(name = "user32")]
extern "system" {
    fn SendInput(count: u32, inputs: *const Input, size: i32) -> u32;
}

fn vk_is_extended(vk: u16) -> bool {
    matches!(
        vk,
        0x21 | 0x22 | 0x23 | 0x24 | 0x25 | 0x26 | 0x27 | 0x28 | 0x2C | 0x2D | 0x2E | 0x5B | 0x5C | 0x5D | 0x90
            | 0xA3 | 0xA5
    )
}

fn send_combo(vks: &[u16]) -> bool {
    if vks.is_empty() {
        return false;
    }
    let build = |up: bool| -> Vec<Input> {
        let list: Vec<u16> = if up { vks.iter().rev().copied().collect() } else { vks.to_vec() };
        list.into_iter()
            .map(|vk| {
                let mut flags = if up { KEYEVENTF_KEYUP } else { 0 };
                if vk_is_extended(vk) {
                    flags |= KEYEVENTF_EXTENDEDKEY;
                }
                Input {
                    typ: INPUT_KEYBOARD,
                    u: InputUnion {
                        ki: KeybdInput { w_vk: vk, w_scan: 0, dw_flags: flags, time: 0, dw_extra_info: 0 },
                    },
                }
            })
            .collect()
    };
    let down = build(false);
    let up = build(true);
    let a = unsafe { SendInput(down.len() as u32, down.as_ptr(), std::mem::size_of::<Input>() as i32) };
    std::thread::sleep(Duration::from_millis(60));
    let b = unsafe { SendInput(up.len() as u32, up.as_ptr(), std::mem::size_of::<Input>() as i32) };
    a as usize == down.len() && b as usize == up.len()
}

fn shell_open(file: &str, params: &str) -> bool {
    unsafe {
        let op = win::wide("open");
        let f = win::wide(file);
        let p = if params.is_empty() { None } else { Some(win::wide(params)) };
        let r = win::ShellExecuteW(
            std::ptr::null_mut(),
            op.as_ptr(),
            f.as_ptr(),
            p.as_ref().map_or(std::ptr::null(), |v| v.as_ptr()),
            std::ptr::null(),
            1,
        );
        (r as usize) > 32
    }
}

pub fn run_action_public(name: &str, action: &Action) {
    run_action(name, action)
}

fn run_action(name: &str, action: &Action) {
    match action {
        Action::None => {}
        Action::Combo(vks) => {
            let text = crate::config::combo_text(vks);
            win::log(&format!("{} → 发送 {}", name, text));
            if !send_combo(vks) {
                win::log("组合键注入被系统拒绝");
            }
        }
        Action::Launch { program, args } => {
            win::log(&format!("{} → 启动 {}", name, program));
            let lower = program.to_lowercase();
            let ok = if lower.ends_with(".bat") || lower.ends_with(".cmd") {
                let params = if args.is_empty() {
                    format!("/C \"{}\"", program)
                } else {
                    format!("/C \"{}\" {}", program, args)
                };
                shell_open("cmd.exe", &params)
            } else if lower.ends_with(".ps1") {
                let params = if args.is_empty() {
                    format!("-NoProfile -ExecutionPolicy Bypass -File \"{}\"", program)
                } else {
                    format!("-NoProfile -ExecutionPolicy Bypass -File \"{}\" {}", program, args)
                };
                shell_open("powershell.exe", &params)
            } else {
                shell_open(program, args)
            };
            if !ok {
                win::log(&format!("启动失败：{}", program));
            }
        }
        Action::Open(target) => {
            win::log(&format!("{} → 打开 {}", name, target));
            if !shell_open(target, "") {
                win::log(&format!("打开失败：{}", target));
            }
        }
    }
}

// ------------------------------------------------------------------ thread

fn run(hwnd: usize, status: Arc<Mutex<Status>>, actions: Arc<Mutex<[Action; 5]>>, stop: Arc<AtomicBool>) {
    let mut notified_fail: Option<String> = None;
    loop {
        if stop.load(Ordering::SeqCst) {
            break;
        }
        let port = match service_port() {
            Some(p) => p,
            None => {
                let msg = "未找到官方驱动服务".to_string();
                if notified_fail.as_deref() != Some(msg.as_str()) {
                    win::log(&msg);
                    notified_fail = Some(msg.clone());
                }
                *status.lock().unwrap() = Status::Failed(msg);
                sleep_interruptible(&stop, 1500);
                continue;
            }
        };

        let (mut link, product, firmware) = match open_link(port) {
            Ok(t) => t,
            Err(e) => {
                if notified_fail.as_deref() != Some(e.as_str()) {
                    win::log(&format!("通道未建立：{}", e));
                    notified_fail = Some(e.clone());
                }
                *status.lock().unwrap() = Status::Failed(e);
                sleep_interruptible(&stop, 1500);
                continue;
            }
        };
        win::log(&format!("通道已建立，端口 {}", port));

        notified_fail = None;
        *status.lock().unwrap() = Status::Ready { port, product, firmware };

        let mut hdr = [0u8; 16];
        loop {
            if stop.load(Ordering::SeqCst) {
                break;
            }
            match link.lst.read_exact(&mut hdr) {
                Ok(()) => {}
                Err(e) if matches!(e.kind(), std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock) => continue,
                Err(e) => {
                    win::log(&format!("事件连接中断：{}", e));
                    *status.lock().unwrap() = Status::Failed(format!("事件连接中断：{}", e));
                    break;
                }
            }
            if u16::from_le_bytes([hdr[0], hdr[1]]) != MAGIC {
                win::log("事件流格式错误，重建通道");
                break;
            }
            let cmd = u32::from_le_bytes([hdr[4], hdr[5], hdr[6], hdr[7]]);
            let len = u32::from_le_bytes([hdr[8], hdr[9], hdr[10], hdr[11]]) as usize;
            let stat = i32::from_le_bytes([hdr[12], hdr[13], hdr[14], hdr[15]]);
            let mut body = vec![0u8; len.min(1 << 20)];
            if len > 0 {
                if let Err(e) = link.lst.read_exact(&mut body) {
                    win::log(&format!("事件读取失败：{}", e));
                    break;
                }
            }
            if cmd != CMD_EVENT_NOTIFY || stat != 0 {
                continue;
            }
            let text = String::from_utf8_lossy(&body);
            let Some(param) = json_field(&text, "param") else { continue };
            if let Some(idx) = KEY_NAMES.iter().position(|n| *n == param) {
                let action = actions.lock().unwrap()[idx].clone();
                win::log(&format!("{} 按下（键码 {}）", KEY_NAMES[idx], KEY_CODES[idx]));
                run_action(KEY_NAMES[idx], &action);
                unsafe {
                    win::PostMessageW(hwnd as win::HWND, WM_TRIGGER, idx, 0);
                }
            } else if param.starts_with("::KMHID:") {
                win::log(&format!("设备事件：{}", param));
            }
        }
        drop(link);
        if stop.load(Ordering::SeqCst) {
            break;
        }
        sleep_interruptible(&stop, 800);
    }
    *status.lock().unwrap() = Status::Failed("已停止".into());
    win::log("引擎退出");
}

fn sleep_interruptible(stop: &AtomicBool, total_ms: u64) {
    let mut left = total_ms;
    while left > 0 {
        if stop.load(Ordering::SeqCst) {
            return;
        }
        let step = left.min(100);
        std::thread::sleep(Duration::from_millis(step));
        left -= step;
    }
}

#[allow(dead_code)]
fn _unused(_: *mut c_void) {}