//! Main panel: flip-cell interface on an ink body with paper-white editing sheets.
//!
//! Interaction: the 5 cells on the left are the 5 keys; clicking one swaps the right side to that key's sheet;
//! saving flips the cell so the new text rolls up; a physical key press flashes its cell.

use crate::config::{self, Action, KEY_CODES, KEY_NAMES};
use crate::engine::{self, Engine, Status};
use crate::win::*;
use std::ffi::c_void;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

// ------------------------------------------------------------------ palette

pub const INK: COLORREF = rgb(0x12, 0x14, 0x17);
const INK_CELL: COLORREF = rgb(0x1D, 0x22, 0x27);
const INK_LINE: COLORREF = rgb(0x33, 0x39, 0x41);
const INK_HOVER: COLORREF = rgb(0x1F, 0x24, 0x2A);
pub const PAPER: COLORREF = rgb(0xF4, 0xF3, 0xEE);
pub const PAPER_2: COLORREF = rgb(0xEA, 0xE7, 0xDE);
pub const PAPER_3: COLORREF = rgb(0xDD, 0xD8, 0xCB);
const HAIR: COLORREF = rgb(0xD4, 0xCF, 0xC2);
pub const DIM_INK: COLORREF = rgb(0x56, 0x53, 0x4B);
const DIM_PAPER: COLORREF = rgb(0xC3, 0xC0, 0xB8);
pub const DIM_DARK: COLORREF = rgb(0xA0, 0xA6, 0xAF);
pub const AMBER: COLORREF = rgb(0xE3, 0xA3, 0x2B);
const AMBER_DK: COLORREF = rgb(0x7A, 0x4E, 0x08);
const AMBER_PALE: COLORREF = rgb(0xF2, 0xDE, 0xB2);
pub const RED: COLORREF = rgb(0xF0, 0x80, 0x6A);
const TXT: COLORREF = rgb(0x1A, 0x1D, 0x21);

const WM_TRAY: u32 = crate::win::WM_APP + 2;
const WM_CAPTURED: u32 = crate::win::WM_APP + 3;
const WM_UPDATE: u32 = crate::win::WM_APP + 4;
const WM_SHOWPANEL: u32 = crate::win::WM_APP + 5;

const WM_TRIGGER: u32 = engine::WM_TRIGGER;

const TIMER_ANIM: usize = 1;
const TIMER_CAPTURE: usize = 3;
const TIMER_HEART: usize = 4;

const HIT_CELL: i32 = 100;
const HIT_SEG: i32 = 200;
const HIT_TEST: i32 = 300;
const HIT_SAVE: i32 = 301;
const HIT_RECORD: i32 = 302;
const HIT_CLEAR: i32 = 303;
const HIT_BROWSE: i32 = 304;
const HIT_AUTO: i32 = 305;

const EM_SETMARGINS: u32 = 0x00D3;
const EC_LEFTMARGIN: usize = 1;
const EC_RIGHTMARGIN: usize = 2;
const WM_SETFONT: u32 = 0x0030;
const EN_SETFOCUS: u32 = 0x0100;
const EN_KILLFOCUS: u32 = 0x0200;
const EN_CHANGE: u32 = 0x0300;
const WA_INACTIVE: u32 = 0;

const NIF_INFO: u32 = 0x10;
const NIIF_NONE: u32 = 0x0;

// --------------------------------------------------------------------- draft

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    None,
    Combo,
    Launch,
    Open,
}

impl Kind {
    fn index(self) -> usize {
        match self {
            Kind::None => 0,
            Kind::Combo => 1,
            Kind::Launch => 2,
            Kind::Open => 3,
        }
    }
    fn label(self) -> &'static str {
        match self {
            Kind::None => "无动作",
            Kind::Combo => "组合键",
            Kind::Launch => "启动程序",
            Kind::Open => "打开",
        }
    }
}

#[derive(Clone, Debug)]
struct Draft {
    kind: Kind,
    combo: Vec<u16>,
    program: String,
    args: String,
    target: String,
}

impl Draft {
    fn from_action(a: &Action) -> Draft {
        let mut d = Draft { kind: Kind::None, combo: Vec::new(), program: String::new(), args: String::new(), target: String::new() };
        match a {
            Action::None => {}
            Action::Combo(v) => {
                d.kind = Kind::Combo;
                d.combo = v.clone();
            }
            Action::Launch { program, args } => {
                d.kind = Kind::Launch;
                d.program = program.clone();
                d.args = args.clone();
            }
            Action::Open(t) => {
                d.kind = Kind::Open;
                d.target = t.clone();
            }
        }
        d
    }

    fn to_action(&self) -> Action {
        match self.kind {
            Kind::None => Action::None,
            Kind::Combo => {
                if self.combo.is_empty() {
                    Action::None
                } else {
                    Action::Combo(self.combo.clone())
                }
            }
            Kind::Launch => {
                if self.program.trim().is_empty() {
                    Action::None
                } else {
                    Action::Launch { program: self.program.clone(), args: self.args.clone() }
                }
            }
            Kind::Open => {
                if self.target.trim().is_empty() {
                    Action::None
                } else {
                    Action::Open(self.target.clone())
                }
            }
        }
    }
}

// ------------------------------------------------------------------- motion

struct Motion {
    cell: usize,
    start: u64,
    kind: MotionKind,
    old_text: String,
    old_kind: String,
}

#[derive(PartialEq, Clone, Copy)]
enum MotionKind {
    Land,
    Flash,
}

// ------------------------------------------------------------- capture hook

static CAP_WND: AtomicUsize = AtomicUsize::new(0);
// Every key pressed during the current capture (in order), plus the keys still held down.
static mut CAP_ALL: Vec<u16> = Vec::new();
static mut CAP_HELD: Vec<u16> = Vec::new();
static mut CAP_ACTIVE: bool = false;
static mut CAP_SEEN_UP: bool = false;

#[inline]
fn cap_active() -> bool {
    unsafe { *(&raw const CAP_ACTIVE) }
}
#[inline]
fn cap_set_active(v: bool) {
    unsafe {
        *(&raw mut CAP_ACTIVE) = v;
    }
}
#[inline]
fn cap_all() -> &'static mut Vec<u16> {
    unsafe { &mut *(&raw mut CAP_ALL) }
}
#[inline]
fn cap_held() -> &'static mut Vec<u16> {
    unsafe { &mut *(&raw mut CAP_HELD) }
}
#[inline]
fn cap_seen_up() -> bool {
    unsafe { *(&raw const CAP_SEEN_UP) }
}
#[inline]
fn cap_set_seen_up(v: bool) {
    unsafe {
        *(&raw mut CAP_SEEN_UP) = v;
    }
}

unsafe extern "system" fn hook_proc(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if code == HC_ACTION && cap_active() {
        let kb = &*(lp as *const KBDLLHOOKSTRUCT);
        let vk = kb.vkCode as u16;
        let down = wp == WM_KEYDOWN as usize || wp == WM_SYSKEYDOWN as usize;
        if down {
            if !cap_all().contains(&vk) {
                cap_all().push(vk);
            }
            if !cap_held().contains(&vk) {
                cap_held().push(vk);
            }
        } else {
            cap_held().retain(|k| *k != vk);
            cap_set_seen_up(true);
        }
        let wnd = CAP_WND.load(Ordering::SeqCst);
        if wnd != 0 {
            PostMessageW(wnd as HWND, WM_CAPTURED, 0, 0);
        }
    }
    CallNextHookEx(std::ptr::null_mut(), code, wp, lp)
}

// ----------------------------------------------------------------------- app

pub struct App {
    hwnd: HWND,
    res: Res,
    draft: [Draft; 5],
    saved: [Action; 5],
    selected: usize,
    engine: Engine,
    last_trigger: Option<(usize, String)>,
    count: u32,
    hover: i32,
    pressed: i32,
    focus_edit: i32,
    // Set while SetWindowTextW is writing drafts into the edit boxes, so the resulting
    // EN_CHANGE notifications do not read the boxes back and clobber the draft.
    loading: bool,
    motion: Option<Motion>,
    capturing: bool,
    hook: HANDLE,
    edits: [HWND; 3],
    autostart: bool,
    tray_added: bool,
    showed_tray_hint: bool,
    inst: HINSTANCE,
    icon_idle: HICON,
    icon_hot: HICON,
    hot_until: u64,
    icon_is_hot: bool,
    bubble_enabled: bool,
    updater: crate::update::Updater,
    scale: f32,
    exe: String,
    quitting: bool,
}

impl App {
    fn new(hwnd: HWND, cfg: config::Config) -> App {
        let scale = unsafe {
            let d = GetDpiForWindow(hwnd);
            if d == 0 {
                1.0
            } else {
                d as f32 / 96.0
            }
        };
        let exe = std::env::current_exe().map(|p| p.to_string_lossy().to_string()).unwrap_or_default();
        let saved = cfg.actions.clone();
        let draft = std::array::from_fn(|i| Draft::from_action(&saved[i]));
        let engine = Engine::start(hwnd as usize, cfg.actions);
        let autostart = autostart_get().is_some();

        let mut app = App {
            hwnd,
            res: Res::new(),
            draft,
            saved,
            selected: 0,
            engine,
            last_trigger: None,
            count: 0,
            hover: 0,
            pressed: 0,
            focus_edit: -1,
            loading: false,
            motion: None,
            capturing: false,
            hook: std::ptr::null_mut(),
            edits: [std::ptr::null_mut(); 3],
            autostart,
            tray_added: false,
            showed_tray_hint: false,
            inst: unsafe { GetModuleHandleW(std::ptr::null()) },
            icon_idle: make_icon_accent(scale, (0x8A, 0x5A, 0x0B)),
            icon_hot: make_icon_accent(scale, (0x45, 0xC8, 0xFF)),
            hot_until: 0,
            icon_is_hot: false,
            bubble_enabled: true,
            updater: crate::update::Updater::new(),
            scale,
            exe,
            quitting: false,
        };
        app.create_edits();
        app.add_tray();
        // Startup check runs on a worker thread and fails silently, so a slow or
        // unavailable network never delays the panel.
        if app.updater.prefs().auto_check {
            app.updater.check(hwnd as usize, false);
        }
        app
    }

    fn s(&self, v: i32) -> i32 {
        (v as f32 * self.scale).round() as i32
    }

    fn layout(&self) -> Layout {
        Layout::compute(self.scale, self.window_client(), self.draft[self.selected].kind)
    }

    fn window_client(&self) -> (i32, i32) {
        let mut r = RECT::default();
        unsafe {
            GetClientRect(self.hwnd, &mut r);
        }
        (r.w().max(1), r.h().max(1))
    }

    fn create_edits(&mut self) {
        unsafe {
            let class = wide("EDIT");
            let blank = wide("");
            let k = self.scale;
            for i in 0..3 {
                let h = CreateWindowExW(
                    0,
                    class.as_ptr(),
                    blank.as_ptr(),
                    WS_CHILD | WS_TABSTOP | ES_LEFT | ES_AUTOHSCROLL | ES_NOHIDESEL,
                    0,
                    0,
                    10,
                    10,
                    self.hwnd,
                    std::ptr::null_mut(),
                    GetModuleHandleW(std::ptr::null()),
                    std::ptr::null_mut(),
                );
                self.edits[i] = h;
                let f = self.res.font(FAM_UI, pxf(15.0, k), 400);
                SendMessageW(h, WM_SETFONT, f as usize, 1);
                SendMessageW(h, EM_SETMARGINS, EC_LEFTMARGIN | EC_RIGHTMARGIN, ((self.s(10) as isize) << 16 | self.s(10) as isize) as isize);
                ShowWindow(h, SW_HIDE);
            }
        }
    }

    fn add_tray(&mut self) {
        unsafe {
            let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
            nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
            nid.hWnd = self.hwnd;
            nid.uID = 1;
            nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
            nid.uCallbackMessage = WM_TRAY;
            nid.hIcon = if self.icon_idle.is_null() { make_icon(self.scale) } else { self.icon_idle };
            let tip = wide("S198 按键映射 · 运行中");
            nid.szTip[..tip.len().min(127)].copy_from_slice(&tip[..tip.len().min(127)]);
            self.tray_added = Shell_NotifyIconW(NIM_ADD, &nid) != 0;
        }
    }

    fn remove_tray(&mut self) {
        if !self.tray_added {
            return;
        }
        unsafe {
            let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
            nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
            nid.hWnd = self.hwnd;
            nid.uID = 1;
            Shell_NotifyIconW(NIM_DELETE, &nid);
        }
        self.tray_added = false;
    }

    fn set_tray_icon(&mut self, hot: bool) {
        if self.icon_is_hot == hot {
            return;
        }
        let icon = if hot { self.icon_hot } else { self.icon_idle };
        if icon.is_null() {
            return;
        }
        self.icon_is_hot = hot;
        unsafe {
            let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
            nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
            nid.hWnd = self.hwnd;
            nid.uID = 1;
            nid.uFlags = NIF_ICON;
            nid.hIcon = icon;
            Shell_NotifyIconW(NIM_MODIFY, &nid);
        }
    }

    fn balloon(&mut self, title: &str, text: &str) {
        unsafe {
            let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
            nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
            nid.hWnd = self.hwnd;
            nid.uID = 1;
            nid.uFlags = NIF_INFO;
            nid.dwInfoFlags = NIIF_NONE;
            let t = wide(title);
            let m = wide(text);
            nid.szInfoTitle[..t.len().min(63)].copy_from_slice(&t[..t.len().min(63)]);
            nid.szInfo[..m.len().min(255)].copy_from_slice(&m[..m.len().min(255)]);
            Shell_NotifyIconW(NIM_MODIFY, &nid);
        }
    }

    fn edit_text(&self, i: usize) -> String {
        unsafe {
            let h = self.edits[i];
            if h.is_null() {
                return String::new();
            }
            let n = GetWindowTextLengthW(h);
            if n <= 0 {
                return String::new();
            }
            let mut buf = vec![0u16; n as usize + 2];
            let len = GetWindowTextW(h, buf.as_mut_ptr(), buf.len() as i32);
            String::from_utf16_lossy(&buf[..len.max(0) as usize])
        }
    }

    fn sync_from_edits(&mut self) {
        if self.loading {
            return;
        }
        // Only the boxes shown for the current action kind belong to this key. The hidden
        // ones still hold text from whichever key was edited before, so reading them all
        // would copy another key's path into this draft.
        let kind = self.draft[self.selected].kind;
        let program = if kind == Kind::Launch { self.edit_text(0) } else { String::new() };
        let args = if kind == Kind::Launch { self.edit_text(1) } else { String::new() };
        let target = if kind == Kind::Open { self.edit_text(2) } else { String::new() };
        let d = &mut self.draft[self.selected];
        if kind == Kind::Launch {
            d.program = program;
            d.args = args;
        } else if kind == Kind::Open {
            d.target = target;
        }
    }

    fn load_draft_to_edits(&mut self) {
        let d = self.draft[self.selected].clone();
        self.loading = true;
        unsafe {
            let p = wide(&d.program);
            let a = wide(&d.args);
            let t = wide(&d.target);
            SetWindowTextW(self.edits[0], p.as_ptr());
            SetWindowTextW(self.edits[1], a.as_ptr());
            SetWindowTextW(self.edits[2], t.as_ptr());
        }
        self.loading = false;
    }

    fn place_edits(&mut self) {
        let lay = self.layout();
        let kind = self.draft[self.selected].kind;
        let slots: [(usize, RECT, bool); 3] = match kind {
            Kind::Launch => [(0, lay.field1, true), (1, lay.field2, true), (2, lay.field2, false)],
            Kind::Open => [(0, lay.field1, false), (1, lay.field2, false), (2, lay.field1, true)],
            _ => [(0, lay.field1, false), (1, lay.field2, false), (2, lay.field1, false)],
        };
        unsafe {
            for (i, r, show) in slots {
                let h = self.edits[i];
                if h.is_null() {
                    continue;
                }
                if show {
                    let pad = self.s(7);
                    SetWindowPos(h, std::ptr::null_mut(), r.left + 1, r.top + pad, r.w() - 2, r.h() - pad * 2, SWP_NOZORDER);
                    ShowWindow(h, SW_SHOW);
                } else {
                    ShowWindow(h, SW_HIDE);
                }
            }
        }
        self.invalidate();
    }

    fn select_key(&mut self, idx: usize) {
        if idx == self.selected {
            return;
        }
        self.sync_from_edits();
        self.selected = idx;
        self.load_draft_to_edits();
        self.place_edits();
        self.invalidate();
    }

    fn set_kind(&mut self, k: Kind) {
        self.sync_from_edits();
        self.draft[self.selected].kind = k;
        // The boxes now carry text from the previous kind; reload so each one is
        // showing exactly what the draft holds for the new kind.
        self.load_draft_to_edits();
        self.place_edits();
        self.invalidate();
    }

    fn save(&mut self) {
        self.sync_from_edits();
        let new_action = self.draft[self.selected].to_action();
        let old = self.saved[self.selected].clone();
        if new_action == old {
            return;
        }
        self.saved[self.selected] = new_action;
        *self.engine.actions.lock().unwrap() = self.saved.clone();
        let cfg = config::Config { actions: self.saved.clone() };
        if let Err(e) = config::save(&cfg) {
            log(&format!("保存配置失败：{}", e));
        }
        let old_text = old.summary();
        let old_kind = old.kind_label().to_string();
        self.motion = Some(Motion { cell: self.selected, start: tick_ms(), kind: MotionKind::Land, old_text, old_kind });
        self.start_motion_timer();
        self.invalidate();
    }

    fn start_motion_timer(&mut self) {
        unsafe {
            SetTimer(self.hwnd, TIMER_ANIM, 15, std::ptr::null_mut());
        }
    }

    fn start_heartbeat(&mut self) {
        unsafe {
            SetTimer(self.hwnd, TIMER_HEART, 40, std::ptr::null_mut());
        }
    }

    fn flash(&mut self, idx: usize) {
        let old_text = self.saved[idx].summary();
        let old_kind = self.saved[idx].kind_label().to_string();
        self.motion = Some(Motion { cell: idx, start: tick_ms(), kind: MotionKind::Flash, old_text, old_kind });
        self.start_motion_timer();
        self.invalidate();
    }

    fn invalidate(&self) {
        unsafe {
            InvalidateRect(self.hwnd, std::ptr::null(), 0);
        }
    }

    fn start_capture(&mut self) {
        if self.capturing {
            return;
        }
        unsafe {
            cap_all().clear();
            cap_held().clear();
            cap_set_seen_up(false);
            cap_set_active(true);
            CAP_WND.store(self.hwnd as usize, Ordering::SeqCst);
            let h = SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook_proc), GetModuleHandleW(std::ptr::null()), 0);
            if h.is_null() {
                cap_set_active(false);
                log("键盘钩子安装失败");
                return;
            }
            self.hook = h;
            SetFocus(self.hwnd);
            SetTimer(self.hwnd, TIMER_CAPTURE, 40, std::ptr::null_mut());
        }
        self.capturing = true;
        self.invalidate();
    }

    fn stop_capture(&mut self, commit: bool) {
        if !self.capturing {
            return;
        }
        unsafe {
            cap_set_active(false);
            CAP_WND.store(0, Ordering::SeqCst);
            if !self.hook.is_null() {
                UnhookWindowsHookEx(self.hook);
                self.hook = std::ptr::null_mut();
            }
            KillTimer(self.hwnd, TIMER_CAPTURE);
        }
        self.capturing = false;
        if commit {
            let mut vks = cap_all().clone();
            // Esc cancels the capture.
            if vks.contains(&0x1B) {
                vks.clear();
            }
            if !vks.is_empty() {
                let ordered = order_combo(&vks);
                crate::win::log(&format!("录键完成：{:?}", ordered));
                self.draft[self.selected].kind = Kind::Combo;
                self.draft[self.selected].combo = ordered;
                self.sync_from_edits();
            } else {
                crate::win::log("录键没有捕获到按键");
            }
        }
        cap_all().clear();
        cap_held().clear();
        self.place_edits();
        self.invalidate();
    }

    fn test_action(&mut self) {
        self.sync_from_edits();
        let a = self.draft[self.selected].to_action();
        engine::run_action_public(KEY_NAMES[self.selected], &a);
        self.flash(self.selected);
    }

    fn browse(&mut self) {
        let kind = self.draft[self.selected].kind;
        let mut path = String::new();
        let (title, filter) = match kind {
            Kind::Launch => (
                "选择要启动的程序或脚本",
                "程序 (*.exe;*.bat;*.cmd;*.ps1;*.lnk)\0*.exe;*.bat;*.cmd;*.ps1;*.lnk\0所有文件 (*.*)\0*.*\0",
            ),
            _ => (
                "选择要打开的文件或文件夹",
                "所有文件 (*.*)\0*.*\0",
            ),
        };
        if !pick_file(self.hwnd, title, filter, &mut path) {
            return;
        }
        // Write through the draft, then let load_draft_to_edits place the text in the box
        // that belongs to the current kind.
        match kind {
            Kind::Launch => self.draft[self.selected].program = path,
            Kind::Open => self.draft[self.selected].target = path,
            _ => return,
        }
        self.load_draft_to_edits();
        self.invalidate();
    }

    fn toggle_autostart(&mut self) {
        let next = !self.autostart;
        if autostart_set(next, &self.exe) {
            self.autostart = next;
            self.invalidate();
        } else {
            log("写入开机启动项失败");
        }
    }

    fn show_panel(&mut self) {
        unsafe {
            ShowWindow(self.hwnd, SW_SHOW);
            ShowWindow(self.hwnd, SW_RESTORE);
            SetForegroundWindow(self.hwnd);
        }
        self.place_edits();
        self.invalidate();
    }

    fn hide_panel(&mut self) {
        unsafe {
            ShowWindow(self.hwnd, SW_HIDE);
        }
        if !self.showed_tray_hint {
            self.showed_tray_hint = true;
            self.balloon("仍在运行", "窗口已收起，5 个键的映射继续生效。左键点托盘图标可以再打开。");
        }
    }

    fn check_updates(&mut self, manual: bool) {
        let state = self.updater.state();
        match state {
            crate::update::State::Available(rel) => {
                crate::updateui::show(self.inst, self.scale, &self.updater as *const _, &rel);
            }
            crate::update::State::Idle => {
                self.updater.check(self.hwnd as usize, manual);
                if manual {
                    log("正在检查更新");
                }
            }
            crate::update::State::UpToDate(msg) if manual => {
                let text = wide(&format!("检查更新\n\n{}", msg));
                let cap = wide("S198 按键映射");
                unsafe {
                    MessageBoxW(self.hwnd, text.as_ptr(), cap.as_ptr(), 0x0000_0040);
                }
            }
            crate::update::State::Failed(err) if manual => {
                let text = wide(&format!("检查更新失败\n\n{}", err));
                let cap = wide("S198 按键映射");
                unsafe {
                    MessageBoxW(self.hwnd, text.as_ptr(), cap.as_ptr(), 0x0000_0030);
                }
            }
            _ => {}
        }
    }

    /// Called when a worker reports update progress; shows the prompt once a newer
    /// version is known.
    fn on_update_state(&mut self) {
        if let crate::update::State::Available(rel) = self.updater.state() {
            let prefs = self.updater.prefs();
            // "Later" suppresses the prompt for this version in this session only.
            if prefs.later_version == rel.version {
                return;
            }
            crate::updateui::show(self.inst, self.scale, &self.updater as *const _, &rel);
        }
    }

    fn tray_menu(&mut self) {
        unsafe {
            let menu = CreatePopupMenu();
            let open = wide("打开面板");
            let auto = wide(if self.autostart { "开机启动  ✓" } else { "开机启动" });
            let upd = wide(&format!("检查更新（v{}）", crate::update::APP_VERSION));
            let uauto = wide(if self.updater.prefs().auto_check { "启动时自动检查更新  ✓" } else { "启动时自动检查更新" });
            let quit = wide("退出");
            AppendMenuW(menu, MF_STRING, 1, open.as_ptr());
            AppendMenuW(menu, MF_STRING, 2, auto.as_ptr());
            AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
            AppendMenuW(menu, MF_STRING, 4, upd.as_ptr());
            AppendMenuW(menu, MF_STRING, 5, uauto.as_ptr());
            AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
            AppendMenuW(menu, MF_STRING, 3, quit.as_ptr());
            let p = cursor_pos();
            let cmd = TrackPopupMenu(
                menu,
                TPM_RETURNCMD | TPM_RIGHTBUTTON,
                p.x,
                p.y,
                0,
                self.hwnd,
                std::ptr::null(),
            );
            DestroyMenu(menu);
            match cmd {
                1 => self.show_panel(),
                2 => self.toggle_autostart(),
                4 => self.check_updates(true),
                5 => {
                    let next = !self.updater.prefs().auto_check;
                    self.updater.set_auto_check(next);
                }
                3 => {
                    self.quitting = true;
                    PostMessageW(self.hwnd, WM_CLOSE, 0, 0);
                }
                _ => {}
            }
        }
    }

    fn hit(&self, x: i32, y: i32) -> i32 {
        let lay = self.layout();
        for i in 0..5 {
            if lay.cells[i].contains(x, y) {
                return HIT_CELL + i as i32;
            }
        }
        for i in 0..4 {
            if lay.segs[i].contains(x, y) {
                return HIT_SEG + i as i32;
            }
        }
        if lay.btn_test.contains(x, y) {
            return HIT_TEST;
        }
        if lay.btn_save.contains(x, y) {
            return HIT_SAVE;
        }
        if self.draft[self.selected].kind == Kind::Combo && lay.btn_record.contains(x, y) {
            return HIT_RECORD;
        }
        if self.draft[self.selected].kind == Kind::Combo && lay.btn_clear.contains(x, y) {
            return HIT_CLEAR;
        }
        if (self.draft[self.selected].kind == Kind::Launch || self.draft[self.selected].kind == Kind::Open)
            && lay.browse1.contains(x, y)
        {
            return HIT_BROWSE;
        }
        if lay.auto_box.contains(x, y) || lay.auto_label.contains(x, y) {
            return HIT_AUTO;
        }
        if lay.field1.contains(x, y) && self.draft[self.selected].kind != Kind::Combo && self.draft[self.selected].kind != Kind::None {
            return HIT_CELL + 50;
        }
        if lay.field2.contains(x, y) && self.draft[self.selected].kind == Kind::Launch {
            return HIT_CELL + 51;
        }
        0
    }

    fn click(&mut self, hit: i32) {
        if hit >= HIT_CELL && hit < HIT_CELL + 5 {
            if self.capturing {
                return;
            }
            self.select_key((hit - HIT_CELL) as usize);
        } else if hit >= HIT_SEG && hit < HIT_SEG + 4 {
            let k = match hit - HIT_SEG {
                0 => Kind::None,
                1 => Kind::Combo,
                2 => Kind::Launch,
                _ => Kind::Open,
            };
            self.set_kind(k);
        } else if hit == HIT_TEST {
            self.test_action();
        } else if hit == HIT_SAVE {
            self.save();
        } else if hit == HIT_RECORD {
            self.start_capture();
        } else if hit == HIT_CLEAR {
            self.draft[self.selected].combo.clear();
            self.invalidate();
        } else if hit == HIT_BROWSE {
            self.browse();
        } else if hit == HIT_AUTO {
            self.toggle_autostart();
        } else if hit == HIT_CELL + 50 {
            unsafe {
                SetFocus(self.edits[if self.draft[self.selected].kind == Kind::Open { 2 } else { 0 }]);
            }
        } else if hit == HIT_CELL + 51 {
            unsafe {
                SetFocus(self.edits[1]);
            }
        }
    }

    // ------------------------------------------------------------------ paint

    fn paint(&mut self) {
        let mut ps: PAINTSTRUCT = unsafe { std::mem::zeroed() };
        let hdc = unsafe { BeginPaint(self.hwnd, &mut ps) };
        let (w, h) = self.window_client();
        self.res.ensure_back(self.hwnd, w, h);

        // Compute the data to draw first (avoids a mutable borrow conflict with res).
        let summaries: Vec<(String, String, bool)> = (0..5)
            .map(|i| {
                let a = &self.saved[i];
                (a.summary(), a.kind_label().to_string(), matches!(a, Action::None))
            })
            .collect();
        let dirty: Vec<bool> = (0..5).map(|i| self.draft[i].to_action() != self.saved[i]).collect();
        let combo_text = if self.draft[self.selected].combo.is_empty() {
            String::new()
        } else {
            config::display_combo(&self.draft[self.selected].combo)
        };
        let cur = self.saved[self.selected].clone();
        let cur_summary = cur.summary();
        let kind = self.draft[self.selected].kind;
        let status = self.engine.status.lock().unwrap().clone();
        let (svc_text, svc_col) = match &status {
            Status::Connecting => ("正在连接官方驱动服务…".to_string(), DIM_DARK),
            Status::Ready { port, .. } => (format!("驱动在线 · 127.0.0.1:{}", port), DIM_PAPER),
            Status::Failed(e) => (format!("{}", e), RED),
        };
        let trig_text = match &self.last_trigger {
            Some((i, t)) => format!("最近触发  {}  {}   ·   本次 {} 次", KEY_NAMES[*i], t, self.count),
            None => format!("等待按键   ·   本次 {} 次", self.count),
        };
        let autostart = self.autostart;
        let scale = self.scale;
        let selected = self.selected;
        let hover = self.hover;
        let capturing = self.capturing;
        let motion = self.motion.as_ref().map(|m| (m.cell, m.start, m.kind, m.old_text.clone(), m.old_kind.clone()));
        let lay = Layout::compute(scale, (w, h), kind);

        let mut pen = Pen { hdc: self.res.back(), res: &mut self.res };

        // ---- Paper background
        pen.fill(&lay.panel, PAPER);
        pen.fill(&lay.rail, INK);
        pen.fill(&lay.bar, INK);

        // ---- Left body
        pen.text_left("S198 按键映射", lay.rail_name.left, lay.rail_name.top, lay.rail_name.w(), lay.rail_name.h(), FAM_UI, pxf(19.0, scale), 700, PAPER);
        pen.text_left(&format!("WKB-NUC-F198 · v{}", crate::update::APP_VERSION), lay.rail_sub.left, lay.rail_sub.top, lay.rail_sub.w(), lay.rail_sub.h(), FAM_MONO, pxf(12.0, scale), 400, DIM_DARK);

        for i in 0..5 {
            let cell = lay.cells[i];
            let sel = i == selected;
            let bg = if sel {
                PAPER
            } else if hover == HIT_CELL + i as i32 {
                INK_HOVER
            } else {
                INK_CELL
            };
            pen.fill(&cell, bg);
            if !sel {
                pen.frame(&cell, INK_LINE, 1);
            }
            let legend_col = if sel { INK } else { PAPER };
            let sub_col = if sel { DIM_INK } else { DIM_DARK };
            let rule_col = if sel { HAIR } else { INK_LINE };
            let kind_col = if sel { DIM_INK } else { DIM_DARK };
            let text_col = if summaries[i].2 {
                if sel {
                    DIM_INK
                } else {
                    DIM_DARK
                }
            } else if sel {
                TXT
            } else {
                DIM_PAPER
            };

            pen.text_left(&KEY_NAMES[i], cell.left + lay.s14, cell.top + lay.s12, lay.s44, lay.s28, FAM_MONO, pxf(21.0, scale), 700, legend_col);
            pen.text_left(&format!("{}", KEY_CODES[i]), cell.left + lay.s14, cell.top + lay.s46, lay.s44, lay.s18, FAM_MONO, pxf(12.0, scale), 400, sub_col);
            pen.vline(cell.left + lay.s74, cell.top + lay.s14, cell.h() - lay.s28, rule_col, 1);
            pen.text_left(&summaries[i].1, cell.left + lay.s88, cell.top + lay.s16, cell.w() - lay.s104, lay.s18, FAM_UI, pxf(12.5, scale), 700, kind_col);
            let summary = pen.fit(&summaries[i].0, FAM_UI, pxf(15.0, scale), 400, cell.w() - lay.s104);
            pen.text_left(&summary, cell.left + lay.s88, cell.top + lay.s40, cell.w() - lay.s104, lay.s24, FAM_UI, pxf(15.0, scale), 400, text_col);

            if dirty[i] {
                let d = rect(cell.right - lay.s14, cell.top + lay.s12, lay.s5, lay.s5);
                pen.fill(&d, if sel { AMBER_DK } else { AMBER });
            }
            if let Some((mcell, _, _, _, _)) = &motion {
                if *mcell == i {
                    pen.frame(&cell, AMBER, lay.s2);
                }
            }
        }

        pen.text_left("A1 — A5 · 键码 488–492", lay.rail_legend.left, lay.rail_legend.top, lay.rail_legend.w(), lay.rail_legend.h(), FAM_MONO, pxf(12.0, scale), 400, DIM_DARK);

        // ---- Right editing sheet
        pen.text_left(&KEY_NAMES[selected], lay.key_big.left, lay.key_big.top, lay.key_big.w(), lay.key_big.h(), FAM_MONO, pxf(34.0, scale), 700, INK);
        pen.text_left(&format!("键码 {}   ·   官方名 A{}", KEY_CODES[selected], selected + 1), lay.key_meta.left, lay.key_meta.top, lay.key_meta.w(), lay.key_meta.h(), FAM_MONO, pxf(12.5, scale), 400, DIM_INK);
        pen.text_right("当前生效", lay.cur_label.left, lay.cur_label.top, lay.cur_label.w(), lay.cur_label.h(), FAM_UI, pxf(12.5, scale), 400, DIM_INK);
        let cur_text = pen.fit(&cur_summary, FAM_UI, pxf(15.0, scale), 400, lay.cur_value.w());
        pen.text_right(&cur_text, lay.cur_value.left, lay.cur_value.top, lay.cur_value.w(), lay.cur_value.h(), FAM_UI, pxf(15.0, scale), 400, INK);
        pen.hline(lay.head_rule.left, lay.head_rule.top, lay.head_rule.w(), HAIR, 1);

        pen.text_left("动作", lay.seg_label.left, lay.seg_label.top, lay.seg_label.w(), lay.seg_label.h(), FAM_UI, pxf(13.0, scale), 700, DIM_INK);
        for i in 0..4 {
            let seg = lay.segs[i];
            let on = kind.index() == i;
            if on {
                pen.fill(&seg, INK);
            } else if hover == HIT_SEG + i as i32 {
                pen.fill(&seg, PAPER_2);
            } else {
                pen.fill(&seg, PAPER);
            }
            if i > 0 {
                pen.vline(seg.left, seg.top + lay.s8, seg.h() - lay.s16, HAIR, 1);
            }
            let lbl = Kind::from_index(i).label();
            pen.text_mid(lbl, seg.left, seg.top, seg.w(), seg.h(), FAM_UI, pxf(14.0, scale), if on { 700 } else { 400 }, if on { PAPER } else { TXT });
        }
        pen.frame(&lay.seg_box, HAIR, 1);

        match kind {
            Kind::Combo => {
                pen.text_left("按键组合", lay.field1_label.left, lay.field1_label.top, lay.field1_label.w(), lay.field1_label.h(), FAM_UI, pxf(13.0, scale), 700, DIM_INK);
                pen.fill(&lay.field1, PAPER_2);
                pen.frame(&lay.field1, if capturing { AMBER } else { HAIR }, 1);
                if capturing {
                    pen.text_mid("请按住组合键…", lay.field1.left, lay.field1.top, lay.field1.w(), lay.field1.h(), FAM_UI, pxf(15.0, scale), 700, AMBER_DK);
                } else if combo_text.is_empty() {
                    pen.text_left("尚未录制", lay.field1.left + lay.s16, lay.field1.top, lay.field1.w() - lay.s32, lay.field1.h(), FAM_UI, pxf(15.0, scale), 400, DIM_INK);
                } else {
                    let t = pen.fit(&combo_text, FAM_UI, pxf(20.0, scale), 700, lay.field1.w() - lay.s32);
                    pen.text_left(&t, lay.field1.left + lay.s16, lay.field1.top, lay.field1.w() - lay.s32, lay.field1.h(), FAM_UI, pxf(20.0, scale), 700, INK);
                }
                // Record / clear
                let rec_on = hover == HIT_RECORD || capturing;
                if capturing {
                    pen.fill(&lay.btn_record, AMBER);
                    pen.text_mid("录制中…", lay.btn_record.left, lay.btn_record.top, lay.btn_record.w(), lay.btn_record.h(), FAM_UI, pxf(14.0, scale), 700, INK);
                } else {
                    pen.fill(&lay.btn_record, if rec_on { PAPER_3 } else { PAPER });
                    pen.frame(&lay.btn_record, INK, 1);
                    pen.text_mid("录键", lay.btn_record.left, lay.btn_record.top, lay.btn_record.w(), lay.btn_record.h(), FAM_UI, pxf(14.0, scale), 700, INK);
                }
                if hover == HIT_CLEAR {
                    pen.fill(&lay.btn_clear, PAPER_2);
                }
                pen.text_mid("清除", lay.btn_clear.left, lay.btn_clear.top, lay.btn_clear.w(), lay.btn_clear.h(), FAM_UI, pxf(14.0, scale), 400, DIM_INK);
                hint(&mut pen, &lay.said, "点「录键」，然后按住要用的组合键再松开；Esc 取消。录制期间系统快捷键会被暂时拦截。", scale);
            }
            Kind::Launch => {
                pen.text_left("程序或脚本", lay.field1_label.left, lay.field1_label.top, lay.field1_label.w(), lay.field1_label.h(), FAM_UI, pxf(13.0, scale), 700, DIM_INK);
                field_frame(&mut pen, &lay, 0, hover == HIT_BROWSE);
                pen.text_left("参数（可选）", lay.field2_label.left, lay.field2_label.top, lay.field2_label.w(), lay.field2_label.h(), FAM_UI, pxf(13.0, scale), 700, DIM_INK);
                field_frame(&mut pen, &lay, 1, false);
                pen.fill(&lay.browse1, if hover == HIT_BROWSE { PAPER_3 } else { PAPER });
                pen.frame(&lay.browse1, HAIR, 1);
                pen.text_mid("浏览…", lay.browse1.left, lay.browse1.top, lay.browse1.w(), lay.browse1.h(), FAM_UI, pxf(14.0, scale), 700, INK);
                let hint_text = "支持 .exe / .bat / .cmd / .ps1 / .lnk；脚本交给系统解释器执行，参数会原样传入。";
                hint(&mut pen, &lay.said, hint_text, scale);
            }
            Kind::Open => {
                pen.text_left("目标", lay.field1_label.left, lay.field1_label.top, lay.field1_label.w(), lay.field1_label.h(), FAM_UI, pxf(13.0, scale), 700, DIM_INK);
                field_frame(&mut pen, &lay, 2, hover == HIT_BROWSE);
                pen.fill(&lay.browse1, if hover == HIT_BROWSE { PAPER_3 } else { PAPER });
                pen.frame(&lay.browse1, HAIR, 1);
                pen.text_mid("浏览…", lay.browse1.left, lay.browse1.top, lay.browse1.w(), lay.browse1.h(), FAM_UI, pxf(14.0, scale), 700, INK);
                hint(&mut pen, &lay.said, "可以填网址、文件或文件夹路径，用系统默认方式打开。", scale);
            }
            Kind::None => {
                pen.text_left("这个键现在什么都不做。", lay.none_text.left, lay.none_text.top, lay.none_text.w(), lay.none_text.h(), FAM_UI, pxf(15.0, scale), 400, TXT);
                pen.text_left("在上面选一种动作，再点「保存并生效」。", lay.none_sub.left, lay.none_sub.top, lay.none_sub.w(), lay.none_sub.h(), FAM_UI, pxf(13.5, scale), 400, DIM_INK);
            }
        }

        if kind != Kind::None {
            pen.hline(lay.said_rule.left, lay.said_rule.top, lay.said_rule.w(), HAIR, 1);
        }

        // Keycap: what this key looks like right now (printed legend + the job assigned to it).
        pen.hline(lay.cap_rule.left, lay.cap_rule.top, lay.cap_rule.w(), HAIR, 1);
        pen.text_left("这个键", lay.cap_label.left, lay.cap_label.top, lay.cap_label.w(), lay.cap_label.h(), FAM_UI, pxf(13.0, scale), 700, DIM_INK);
        draw_keycap(&mut pen, &lay, &KEY_NAMES[selected], &cur_summary, matches!(cur, Action::None), scale);
        let note_x = lay.cap_note.left;
        let note_top = lay.cap_note.top;
        let expr = match &cur {
            Action::None => "不产生任何输出".to_string(),
            Action::Combo(v) => {
                let t = config::display_combo(v);
                format!("按下后立即发送 {}", t)
            }
            Action::Launch { program, .. } => {
                let base = program.rsplit(['\\', '/']).next().unwrap_or(program);
                format!("按下后启动 {}", base)
            }
            Action::Open(t) => format!("按下后打开 {}", t),
        };
        let e = pen.fit(&expr, FAM_UI, pxf(14.0, scale), 400, lay.cap_note.w());
        pen.text_left(&e, note_x, note_top, lay.cap_note.w(), lay.s24, FAM_UI, pxf(14.0, scale), 400, TXT);
        let nav = "点左边的格子换键 · Ctrl+1…5 · Ctrl+S 保存 · Ctrl+T 试一下";
        let n = pen.fit(nav, FAM_UI, pxf(12.0, scale), 400, lay.cap_note.w());
        pen.text_left(&n, note_x, note_top + lay.s26, lay.cap_note.w(), lay.s18, FAM_UI, pxf(12.0, scale), 400, DIM_INK);

        pen.hline(lay.foot_rule.left, lay.foot_rule.top, lay.foot_rule.w(), HAIR, 1);
        // Try it
        let test_hot = hover == HIT_TEST;
        pen.fill(&lay.btn_test, if test_hot { PAPER_2 } else { PAPER });
        pen.frame(&lay.btn_test, if test_hot { INK } else { HAIR }, 1);
        pen.text_mid("试一下", lay.btn_test.left, lay.btn_test.top, lay.btn_test.w(), lay.btn_test.h(), FAM_UI, pxf(14.0, scale), 700, INK);
        // Save and apply
        let save_hot = hover == HIT_SAVE;
        pen.fill(&lay.btn_save, if save_hot { rgb(0x26, 0x2B, 0x31) } else { INK });
        pen.text_mid("保存并生效", lay.btn_save.left, lay.btn_save.top, lay.btn_save.w(), lay.btn_save.h(), FAM_UI, pxf(15.0, scale), 700, PAPER);
        if dirty[selected] {
            pen.text_right("有未保存的改动", lay.dirty.left, lay.dirty.top, lay.dirty.w(), lay.dirty.h(), FAM_UI, pxf(13.0, scale), 700, AMBER_DK);
        } else {
            pen.text_right("与当前生效一致", lay.dirty.left, lay.dirty.top, lay.dirty.w(), lay.dirty.h(), FAM_UI, pxf(13.0, scale), 400, DIM_INK);
        }

        // ---- Bottom status bar
        pen.hline(lay.bar.left, lay.bar.top, lay.bar.w(), INK_LINE, 1);
        let dot_col = match &status {
            Status::Ready { .. } => AMBER,
            Status::Connecting => DIM_DARK,
            Status::Failed(_) => RED,
        };
        pen.fill(&lay.dot, dot_col);
        let svc_fit = pen.fit(&svc_text, FAM_UI, pxf(13.0, scale), 400, lay.svc_text.w());
        pen.text_left(&svc_fit, lay.svc_text.left, lay.svc_text.top, lay.svc_text.w(), lay.svc_text.h(), FAM_UI, pxf(13.0, scale), 400, svc_col);

        pen.vline(cw_sep_x(lay.auto_box), lay.bar.top + lay.s16, lay.bar.h() - lay.s32, INK_LINE, 1);
        let abox = lay.auto_box;
        if autostart {
            pen.fill(&abox, AMBER);
            let c1 = rect(abox.left + lay.s4, abox.top + lay.s11, lay.s2, lay.s2);
            let c2 = rect(abox.left + lay.s6, abox.top + lay.s11, lay.s2, lay.s2);
            let c3 = rect(abox.left + lay.s8, abox.top + lay.s11, lay.s2, lay.s2);
            pen.fill(&c1, INK);
            pen.fill(&c2, INK);
            pen.fill(&c3, INK);
            let c4 = rect(abox.left + lay.s9 + lay.s3, abox.top + lay.s9, lay.s2, lay.s2);
            let c5 = rect(abox.left + lay.s11, abox.top + lay.s4, lay.s2, lay.s8);
            pen.fill(&c4, INK);
            pen.fill(&c5, INK);
        } else {
            pen.frame(&abox, DIM_DARK, 1);
        }
        pen.text_left("开机启动", lay.auto_label.left, lay.auto_label.top, lay.auto_label.w(), lay.auto_label.h(), FAM_UI, pxf(13.0, scale), 400, if autostart { PAPER } else { DIM_DARK });
        let trig_fit = pen.fit(&trig_text, FAM_UI, pxf(13.5, scale), 400, lay.trig_text.w());
        pen.text_right(&trig_fit, lay.trig_text.left, lay.trig_text.top, lay.trig_text.w(), lay.trig_text.h(), FAM_UI, pxf(13.5, scale), 400, DIM_DARK);

        // ---- Motion overlay (cell landing / key flash)
        if let Some((cell_idx, start, mkind, old_text, old_kind)) = motion {
            let el = tick_ms().saturating_sub(start);
            let cell = lay.cells[cell_idx];
            if mkind == MotionKind::Land {
                let dur = 260.0;
                let t = (el as f32 / dur).clamp(0.0, 1.0);
                let e = ease_out(t);
                let sel = cell_idx == selected;
                let bg = if sel { PAPER } else { INK_CELL };
                let row1 = rect(cell.left + lay.s88, cell.top + lay.s16, cell.w() - lay.s104, lay.s18);
                let row2 = rect(cell.left + lay.s88, cell.top + lay.s40, cell.w() - lay.s104, lay.s24);
                let travel = (lay.s34 as f32) * (1.0 - e);
                // Old text rolls up and out
                unsafe {
                    let sv = SaveDC(pen.hdc);
                    IntersectClipRect(pen.hdc, cell.left, cell.top, cell.right, cell.bottom);
                    pen.text_left(&old_kind, row1.left, row1.top - travel as i32, row1.w(), row1.h(), FAM_UI, pxf(12.5, scale), 700, DIM_DARK);
                    let ofit = pen.fit(&old_text, FAM_UI, pxf(15.0, scale), 400, row2.w());
                    pen.text_left(&ofit, row2.left, row2.top - travel as i32, row2.w(), row2.h(), FAM_UI, pxf(15.0, scale), 400, DIM_PAPER);
                    RestoreDC(pen.hdc, sv);
                }
                // New text rolls up from below
                let new_travel = (lay.s34 as f32) * e;
                let new_kind = self.saved[cell_idx].kind_label().to_string();
                let new_text = self.saved[cell_idx].summary();
                unsafe {
                    SaveDC(pen.hdc);
                    IntersectClipRect(pen.hdc, cell.left, cell.top, cell.right, cell.bottom);
                }
                pen.text_left(&new_kind, row1.left, row1.top + (lay.s34 - new_travel as i32), row1.w(), row1.h(), FAM_UI, pxf(12.5, scale), 700, DIM_INK);
                let nfit = pen.fit(&new_text, FAM_UI, pxf(15.0, scale), 400, row2.w());
                let col = if matches!(self.saved[cell_idx], Action::None) { DIM_INK } else { TXT };
                pen.text_left(&nfit, row2.left, row2.top + (lay.s34 - new_travel as i32), row2.w(), row2.h(), FAM_UI, pxf(15.0, scale), 400, col);
                unsafe {
                    RestoreDC(pen.hdc, -1);
                }
                // Amber scan line
                let band_y = cell.top + (e * cell.h() as f32) as i32;
                let band = rect(cell.left, band_y.min(cell.bottom - lay.s3), cell.w(), lay.s3);
                pen.fill(&band, if sel { AMBER_PALE } else { AMBER_DK });
                let _ = bg;
            } else {
                let dur = 420.0;
                let t = (el as f32 / dur).clamp(0.0, 1.0);
                let fade = 1.0 - ease_out(t);
                let c = blend(INK, AMBER, fade);
                pen.frame(&cell, c, lay.s2);
            }
            if el >= 280 {
                unsafe {
                    KillTimer(self.hwnd, TIMER_ANIM);
                }
            }
        }

        if let Some(m) = &self.motion {
            let el = tick_ms().saturating_sub(m.start);
            let dur = if m.kind == MotionKind::Land { 280 } else { 440 };
            if el >= dur {
                self.motion = None;
            }
        }

        let back = self.res.back();
        unsafe {
            BitBlt(hdc, 0, 0, w, h, back, 0, 0, SRCCOPY);
            EndPaint(self.hwnd, &ps);
        }
    }
}

fn cw_sep_x(auto_box: RECT) -> i32 {
    auto_box.left - 22
}

/// Draws a life-size keycap: ink body, paper-white legend, front wall, like a key sitting on a desk.
fn draw_keycap(pen: &mut Pen, lay: &Layout, legend: &str, action: &str, unbound: bool, scale: f32) {
    let r = lay.cap_shape;
    let wall = lay.s10.max(6);
    let shadow = rect(r.left + lay.s3, r.top + lay.s7, r.w(), r.h() - lay.s7);
    pen.fill(&shadow, PAPER_3);
    let face = rect(r.left, r.top, r.w(), r.h() - wall);
    let base = rect(r.left, r.top + lay.s5, r.w(), r.h() - lay.s5);
    pen.fill(&base, rgb(0x0A, 0x0C, 0x0E));
    pen.fill(&face, INK);
    // Light-facing edges on the left of the top face and along the top rim
    pen.vline(face.left, face.top + lay.s2, face.h() - lay.s6, rgb(0x33, 0x39, 0x41), 1);
    pen.hline(face.left, face.top, face.w(), rgb(0x2E, 0x34, 0x3B), 1);
    pen.text_left(legend, face.left + lay.s14, face.top + lay.s6, face.w() - lay.s24, lay.s30, FAM_MONO, pxf(20.0, scale), 700, PAPER);
    let fit = pen.fit(action, FAM_UI, pxf(13.0, scale), 400, face.w() - lay.s24);
    pen.text_left(&fit, face.left + lay.s14, face.top + lay.s38, face.w() - lay.s24, lay.s20, FAM_UI, pxf(13.0, scale), 400, if unbound { DIM_DARK } else { AMBER });
    // Arrow: key -> action
    let a = lay.cap_arrow;
    let mid = a.top + a.h() / 2;
    let t = lay.s2.max(1);
    pen.hline(a.left, mid - t / 2, a.w() - lay.s11, DIM_INK, t);
    pen.hline(a.left, mid - lay.s4, lay.s4, DIM_INK, t);
    pen.hline(a.left + lay.s2, mid + lay.s3, lay.s4, DIM_INK, t);
    let tip = rect(a.right - lay.s11, mid - lay.s5, lay.s3.max(1), lay.s11);
    pen.fill(&tip, DIM_INK);
}

pub fn pxf(px: f32, scale: f32) -> i32 {
    (px * scale).round().max(8.0) as i32
}

fn ease_out(t: f32) -> f32 {
    1.0 - (1.0 - t).powi(3)
}

fn blend(a: COLORREF, b: COLORREF, t: f32) -> COLORREF {
    let t = t.clamp(0.0, 1.0);
    let ch = |s: u32| -> u32 {
        let ca = (a >> s) & 0xFF;
        let cb = (b >> s) & 0xFF;
        ((ca as f32 * (1.0 - t) + cb as f32 * t) as u32) & 0xFF
    };
    ch(0) | (ch(8) << 8) | (ch(16) << 16)
}

fn hint(pen: &mut Pen, r: &RECT, text: &str, scale: f32) {
    pen.text_in(text, r, FAM_UI, pxf(13.0, scale), 400, DIM_INK, DT_LEFT | DT_WORDBREAK);
}

fn field_frame(pen: &mut Pen, lay: &Layout, which: usize, hot: bool) {
    let r = if which == 1 { lay.field2 } else { lay.field1 };
    pen.fill(&r, PAPER);
    pen.frame(&r, if hot { INK } else { HAIR }, 1);
}

fn order_combo(vks: &[u16]) -> Vec<u16> {
    let rank = |vk: u16| -> u8 {
        match vk {
            0xA2 | 0xA3 => 0,
            0xA4 | 0xA5 => 1,
            0xA0 | 0xA1 => 2,
            0x5B | 0x5C => 3,
            _ => 4,
        }
    };
    let mut v = vks.to_vec();
    v.dedup();
    v.sort_by_key(|k| rank(*k));
    v.truncate(4);
    v
}

impl Kind {
    fn from_index(i: usize) -> Kind {
        match i {
            0 => Kind::None,
            1 => Kind::Combo,
            2 => Kind::Launch,
            _ => Kind::Open,
        }
    }
}

// -------------------------------------------------------------------- layout

struct Layout {
    rail: RECT,
    rail_name: RECT,
    rail_sub: RECT,
    cells: [RECT; 5],
    rail_legend: RECT,
    panel: RECT,
    key_big: RECT,
    key_meta: RECT,
    cur_label: RECT,
    cur_value: RECT,
    head_rule: RECT,
    seg_label: RECT,
    seg_box: RECT,
    segs: [RECT; 4],
    field1_label: RECT,
    field1: RECT,
    field2_label: RECT,
    field2: RECT,
    browse1: RECT,
    btn_record: RECT,
    btn_clear: RECT,
    said: RECT,
    said_rule: RECT,
    cap_rule: RECT,
    cap_label: RECT,
    cap_shape: RECT,
    cap_arrow: RECT,
    cap_note: RECT,
    none_text: RECT,
    none_sub: RECT,
    foot_rule: RECT,
    btn_test: RECT,
    btn_save: RECT,
    dirty: RECT,
    bar: RECT,
    dot: RECT,
    svc_text: RECT,
    auto_box: RECT,
    auto_label: RECT,
    trig_text: RECT,
    // Common spacing (already scaled)
    s2: i32,
    s3: i32,
    s4: i32,
    s5: i32,
    s6: i32,
    s7: i32,
    s8: i32,
    s9: i32,
    s10: i32,
    s11: i32,
    s12: i32,
    s14: i32,
    s16: i32,
    s18: i32,
    s20: i32,
    s24: i32,
    s26: i32,
    s28: i32,
    s30: i32,
    s32: i32,
    s34: i32,
    s38: i32,
    s40: i32,
    s44: i32,
    s46: i32,
    s74: i32,
    s88: i32,
    s104: i32,
}

impl Layout {
    fn compute(scale: f32, client: (i32, i32), kind: Kind) -> Layout {
        let s = |v: i32| (v as f32 * scale).round() as i32;
        let (cw, ch) = client;
        let bar_h = s(62);
        let rail_w = s(316);
        let panel_x = rail_w;
        let content_x = rail_w + s(34);
        let content_w = (cw - content_x - s(34)).max(s(200));

        let rail_name = rect(s(24), s(26), rail_w - s(48), s(28));
        let rail_sub = rect(s(24), s(56), rail_w - s(48), s(18));
        let mut cells = [rect(0, 0, 0, 0); 5];
        for (i, c) in cells.iter_mut().enumerate() {
            *c = rect(s(24), s(104) + i as i32 * s(92), rail_w - s(48), s(82));
        }
        let rail_legend = rect(s(24), s(104) + 5 * s(92) + s(8), rail_w - s(48), s(18));

        let field_h = s(40);
        let fw = content_w - s(216);
        let cap_w = s(150);
        let cap_h = s(68);

        // Field sequence: combo/open take one row, launch takes two
        let (field1, field2, next_y) = match kind {
            Kind::None => (rect(0, 0, 0, 0), rect(0, 0, 0, 0), s(292)),
            Kind::Launch => (
                rect(content_x, s(230), fw, field_h),
                rect(content_x, s(300), fw, field_h),
                s(362),
            ),
            _ => (rect(content_x, s(230), fw, field_h), rect(0, 0, 0, 0), s(292)),
        };
        let field1_label = rect(content_x, s(206), s(240), s(20));
        let field2_label = rect(content_x, s(276), s(240), s(20));

        // Explanation block (what this key does), right after the fields
        let said = rect(content_x, next_y, content_w, s(46));
        let said_rule = rect(content_x, next_y - s(10), content_w, 1);
        // Keycap area
        let cap_rule = rect(content_x, said.bottom + s(14), content_w, 1);
        let cap_label = rect(content_x, said.bottom + s(24), s(200), s(20));
        let cap_shape = rect(content_x, said.bottom + s(46), cap_w, cap_h);
        let cap_arrow = rect(content_x + cap_w + s(16), said.bottom + s(54), s(30), s(40));
        let cap_note = rect(content_x + cap_w + s(54), said.bottom + s(44), content_w - cap_w - s(62), s(60));

        Layout {
            rail: rect(0, 0, rail_w, ch - bar_h),
            rail_name,
            rail_sub,
            cells,
            rail_legend,
            panel: rect(panel_x, 0, cw - panel_x, ch - bar_h),
            key_big: rect(content_x, s(20), s(170), s(50)),
            key_meta: rect(content_x + s(4), s(76), content_w - s(260), s(20)),
            cur_label: rect(content_x + content_w - s(340), s(24), s(340), s(20)),
            cur_value: rect(content_x + content_w - s(340), s(44), s(340), s(26)),
            head_rule: rect(content_x, s(116), content_w, 1),
            seg_label: rect(content_x, s(132), s(80), s(20)),
            seg_box: rect(content_x, s(152), content_w, s(40)),
            segs: std::array::from_fn(|i| {
                let w = content_w / 4;
                rect(content_x + i as i32 * w, s(152), if i == 3 { content_w - w * 3 } else { w }, s(40))
            }),
            field1_label,
            field1,
            field2_label,
            field2,
            browse1: rect(content_x + fw + s(12), field1.top, s(96), field_h),
            btn_record: rect(content_x + fw + s(12), field1.top, s(96), field_h),
            btn_clear: rect(content_x + fw + s(12) + s(108), field1.top, s(72), field_h),
            said,
            said_rule,
            cap_rule,
            cap_label,
            cap_shape,
            cap_arrow,
            cap_note,
            none_text: rect(content_x, s(240), content_w, s(26)),
            none_sub: rect(content_x, s(272), content_w, s(22)),
            foot_rule: rect(content_x, ch - bar_h - s(86), content_w, 1),
            btn_test: rect(content_x, ch - bar_h - s(72), s(100), s(40)),
            btn_save: rect(content_x + s(112), ch - bar_h - s(72), s(160), s(40)),
            dirty: rect(content_x + content_w - s(240), ch - bar_h - s(72), s(240), s(40)),
            bar: rect(0, ch - bar_h, cw, bar_h),
            dot: rect(s(24), ch - bar_h + s(28), s(7), s(7)),
            svc_text: rect(s(42), ch - bar_h + s(18), cw - s(480), s(26)),
            auto_box: rect(cw - s(432), ch - bar_h + s(22), s(16), s(16)),
            auto_label: rect(cw - s(410), ch - bar_h + s(18), s(76), s(26)),
            trig_text: rect(cw - s(320), ch - bar_h + s(18), s(296), s(26)),
            s2: s(2),
            s3: s(3),
            s4: s(4),
            s5: s(5),
            s6: s(6),
            s7: s(7),
            s8: s(8),
            s9: s(9),
            s10: s(10),
            s11: s(11),
            s12: s(12),
            s14: s(14),
            s16: s(16),
            s18: s(18),
            s20: s(20),
            s24: s(24),
            s26: s(26),
            s28: s(28),
            s30: s(30),
            s32: s(32),
            s34: s(34),
            s38: s(38),
            s40: s(40),
            s44: s(44),
            s46: s(46),
            s74: s(74),
            s88: s(88),
            s104: s(104),
        }
    }
}

// -------------------------------------------------------------- window proc

pub const CLASS_NAME: &str = "S198KeymapperWnd";

fn app_ptr(hwnd: HWND) -> *mut App {
    unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut App }
}

pub unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_CREATE => {
            let cfg = config::load();
            let app = Box::new(App::new(hwnd, cfg));
            let ptr = Box::into_raw(app);
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, ptr as isize);
            let app = &mut *ptr;
            app.load_draft_to_edits();
            app.place_edits();
            0
        }
        WM_PAINT => {
            let p = app_ptr(hwnd);
            if p.is_null() {
                return DefWindowProcW(hwnd, msg, wp, lp);
            }
            (*p).paint();
            0
        }
        WM_ERASEBKGND => 1,
        WM_CTLCOLOREDIT => {
            unsafe {
                let hdc = wp as HDC;
                SetBkColor(hdc, PAPER);
                SetTextColor(hdc, TXT);
                let p = app_ptr(hwnd);
                if p.is_null() {
                    return 0;
                }
                (*p).res.brush(PAPER) as LRESULT
            }
        }
        WM_MOUSEMOVE => {
            let p = app_ptr(hwnd);
            if !p.is_null() {
                let app = &mut *p;
                let x = (lp & 0xFFFF) as i16 as i32;
                let y = ((lp >> 16) & 0xFFFF) as i16 as i32;
                let h = app.hit(x, y);
                if h != app.hover {
                    app.hover = h;
                    app.invalidate();
                }
                if h >= HIT_CELL && h < HIT_CELL + 5 {
                    set_cursor(IDC_HAND);
                } else if h >= HIT_SEG || (h >= HIT_TEST && h <= HIT_AUTO + 1) {
                    set_cursor(IDC_HAND);
                } else if h == 0 {
                    set_cursor(IDC_ARROW);
                }
            }
            0
        }
        WM_SETCURSOR => {
            DefWindowProcW(hwnd, msg, wp, lp);
            1
        }
        WM_LBUTTONDOWN => {
            let p = app_ptr(hwnd);
            if !p.is_null() {
                let app = &mut *p;
                let x = (lp & 0xFFFF) as i16 as i32;
                let y = ((lp >> 16) & 0xFFFF) as i16 as i32;
                let h = app.hit(x, y);
                app.pressed = h;
                if h > 0 {
                    app.click(h);
                }
                app.invalidate();
            }
            0
        }
        WM_LBUTTONUP => {
            let p = app_ptr(hwnd);
            if !p.is_null() {
                (*p).pressed = 0;
            }
            0
        }
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            let p = app_ptr(hwnd);
            if !p.is_null() {
                let app = &mut *p;
                if app.capturing {
                    return 0;
                }
                let vk = wp as u16;
                match vk {
                    0x1B => {
                        app.stop_capture(false);
                    }
                    0x25 | 0x26 => {
                        if app.selected > 0 {
                            app.select_key(app.selected - 1);
                        }
                    }
                    0x27 | 0x28 => {
                        if app.selected < 4 {
                            app.select_key(app.selected + 1);
                        }
                    }
                    0x53 => {
                        if unsafe { GetKeyState(0x11) } < 0 {
                            app.save();
                        }
                    }
                    0x54 => {
                        if unsafe { GetKeyState(0x11) } < 0 {
                            app.test_action();
                        }
                    }
                    v if (0x31..=0x35).contains(&v) => {
                        if unsafe { GetKeyState(0x11) } < 0 {
                            app.select_key((v - 0x31) as usize);
                        }
                    }
                    _ => {}
                }
            }
            0
        }
        WM_CAPTURED => {
            let p = app_ptr(hwnd);
            if !p.is_null() {
                let app = &mut *p;
                if app.capturing {
                    if cap_seen_up() && cap_held().is_empty() && !cap_all().is_empty() {
                        // Wait while keys that never reported a key-up are still down; finish only when all are released.
                        let mut still_down = false;
                        for k in cap_all().iter() {
                            if unsafe { GetAsyncKeyState(*k as i32) } < 0 {
                                still_down = true;
                                break;
                            }
                        }
                        if !still_down {
                            cap_set_seen_up(false);
                            app.stop_capture(true);
                            return 0;
                        }
                    }
                    app.invalidate();
                }
            }
            0
        }
        WM_TIMER => {
            let p = app_ptr(hwnd);
            if !p.is_null() {
                let app = &mut *p;
                if wp == TIMER_ANIM {
                    if app.icon_is_hot && tick_ms() > app.hot_until {
                        app.set_tray_icon(false);
                    }
                    let done = match &app.motion {
                        Some(m) => {
                            let el = tick_ms().saturating_sub(m.start);
                            let dur = if m.kind == MotionKind::Land { 280 } else { 440 };
                            el >= dur
                        }
                        None => true,
                    };
                    if done {
                        app.motion = None;
                        if !app.icon_is_hot || tick_ms() > app.hot_until {
                            app.set_tray_icon(false);
                            unsafe {
                                KillTimer(hwnd, TIMER_ANIM);
                            }
                        }
                        app.invalidate();
                    } else {
                        app.invalidate();
                    }
                } else if wp == TIMER_HEART {
                    if app.icon_is_hot && tick_ms() > app.hot_until {
                        app.set_tray_icon(false);
                    }
                    let age = toast_age_ms();
                    if age > 1800 {
                        Toast::hide_all();
                    }
                    if !app.icon_is_hot && age > 1800 {
                        unsafe {
                            KillTimer(hwnd, TIMER_HEART);
                        }
                    }
                } else if wp == TIMER_CAPTURE {
                    // Fallback: a key was pressed during capture but no key-up event arrived.
                    if app.capturing {
                        let mut still_down = false;
                        for k in cap_all().iter() {
                            if unsafe { GetAsyncKeyState(*k as i32) } < 0 {
                                still_down = true;
                                break;
                            }
                        }
                        if !still_down && !cap_all().is_empty() {
                            app.stop_capture(true);
                        }
                    }
                }
            }
            0
        }
        WM_UPDATE => {
            let p = app_ptr(hwnd);
            if !p.is_null() {
                (*p).on_update_state();
            }
            0
        }
        WM_TRIGGER => {
            let p = app_ptr(hwnd);
            if !p.is_null() {
                let app = &mut *p;
                let idx = wp;
                if idx < 5 {
                    let action = app.saved[idx].clone();
                    app.count += 1;
                    app.last_trigger = Some((idx, clock_str()));
                    app.flash(idx);
                    app.hot_until = tick_ms() + 1400;
                    app.set_tray_icon(true);
                    app.start_heartbeat();
                    let what = action.summary();
                    Toast::show(app.inst, app.scale, KEY_NAMES[idx], &what);
                    if app.showed_tray_hint && app.bubble_enabled {
                        // Only stack the balloon after the user knows the tray exists, so the two hints do not clash.
                        app.balloon(&format!("{} 已触发", KEY_NAMES[idx]), &what);
                    }
                }
            }
            0
        }
        WM_TRAY => {
            let p = app_ptr(hwnd);
            if p.is_null() {
                return 0;
            }
            let app = &mut *p;
            match lp as u32 {
                WM_LBUTTONUP | WM_LBUTTONDBLCLK => app.show_panel(),
                WM_RBUTTONUP | 0x007B => app.tray_menu(),
                _ => {}
            }
            0
        }
        WM_SHOWPANEL => {
            let p = app_ptr(hwnd);
            if !p.is_null() {
                (*p).show_panel();
            }
            0
        }
        WM_CLOSE => {
            let p = app_ptr(hwnd);
            if p.is_null() {
                return DefWindowProcW(hwnd, msg, wp, lp);
            }
            let app = &mut *p;
            if app.quitting {
                DestroyWindow(hwnd);
            } else {
                app.hide_panel();
            }
            0
        }
        WM_DESTROY => {
            let p = app_ptr(hwnd);
            if !p.is_null() {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                let mut app = Box::from_raw(p);
                app.stop_capture(false);
                app.remove_tray();
                app.engine.shutdown();
                drop(app);
            }
            PostQuitMessage(0);
            0
        }
        WM_COMMAND => {
            let p = app_ptr(hwnd);
            if p.is_null() {
                return 0;
            }
            let app = &mut *p;
            let code = ((wp >> 16) & 0xFFFF) as u32;
            let id = (wp & 0xFFFF) as isize;
            let handle = lp as HWND;
            match code {
                EN_SETFOCUS | EN_KILLFOCUS => {
                    app.focus_edit = if code == EN_SETFOCUS {
                        app.edits.iter().position(|h| *h == handle).map(|i| i as i32).unwrap_or(-1)
                    } else {
                        -1
                    };
                    app.invalidate();
                }
                EN_CHANGE => {
                    app.sync_from_edits();
                    app.invalidate();
                }
                _ => {}
            }
            let _ = id;
            0
        }
        WM_ACTIVATE => {
            let p = app_ptr(hwnd);
            if !p.is_null() {
                let app = &mut *p;
                if (wp & 0xFFFF) as u32 == WA_INACTIVE && app.capturing {
                    app.stop_capture(false);
                }
            }
            0
        }
        WM_GETMINMAXINFO => {
            DefWindowProcW(hwnd, msg, wp, lp)
        }
        WM_DPICHANGED => 0,
        WM_ENDSESSION => {
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

pub fn desired_client_size(scale: f32) -> (i32, i32) {
    ((980.0 * scale).round() as i32, (700.0 * scale).round() as i32)
}

pub fn ensure_class(inst: HINSTANCE, icon: HICON) -> bool {
    let _ = icon;
    unsafe {
        let mut wc: WNDCLASSW = std::mem::zeroed();
        wc.style = 0;
        wc.lpfnWndProc = Some(wnd_proc);
        wc.hInstance = inst;
        wc.hIcon = icon;
        wc.hCursor = LoadCursorW(std::ptr::null_mut(), IDC_ARROW as usize as *const u16);
        wc.hbrBackground = std::ptr::null_mut();
        let cls = wide(CLASS_NAME);
        wc.lpszClassName = cls.as_ptr();
        RegisterClassW(&wc) != 0
    }
}

pub fn create_window(inst: HINSTANCE, icon: HICON, scale: f32, start_hidden: bool) -> HWND {
    let _ = icon;
    unsafe {
        let (cw, ch) = desired_client_size(scale);
        let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_CLIPCHILDREN;
        let mut r = rect(0, 0, cw, ch);
        AdjustWindowRectExForDpi(&mut r, style, 0, 0, (scale * 96.0) as u32);

        let sw = {
            let mut m = RECT::default();
            let _ = GetWindowRect(desktop_fallback(), &mut m);
            m.w()
        };
        let w = r.w();
        let h = r.h();
        let x = ((sw - w) / 2).max(0);
        let y = ((sw / 9) * 2).max(0);

        let cls = wide(CLASS_NAME);
        let title = wide(&format!("S198 按键映射 · v{}", crate::update::APP_VERSION));
        let hwnd = CreateWindowExW(
            0,
            cls.as_ptr(),
            title.as_ptr(),
            style,
            x,
            y,
            w,
            h,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            inst,
            std::ptr::null_mut(),
        );
        if !hwnd.is_null() {
            let dark: i32 = 1;
            DwmSetWindowAttribute(hwnd, 20, &dark as *const i32 as *const c_void, 4);
            DwmSetWindowAttribute(hwnd, 19, &dark as *const i32 as *const c_void, 4);
            if !start_hidden {
                ShowWindow(hwnd, SW_SHOW);
                SetForegroundWindow(hwnd);
            }
        }
        hwnd
    }
}

fn desktop_fallback() -> HWND {
    unsafe {
        let cls = wide("Shell_TrayWnd");
        FindWindowW(cls.as_ptr(), std::ptr::null())
    }
}

pub fn message_loop() {
    unsafe {
        let mut msg: Msg = std::mem::zeroed();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

pub fn show_existing() -> bool {
    unsafe {
        let cls = wide(CLASS_NAME);
        let h = FindWindowW(cls.as_ptr(), std::ptr::null());
        if h.is_null() {
            return false;
        }
        PostMessageW(h, WM_SHOWPANEL, 0, 0);
        true
    }
}

#[allow(dead_code)]
fn _quiet(_: Duration) {}
// ------------------------------------------------------------ toast overlay
//
// On a key press, show a non-activating ink badge above the taskbar that fades out after 1.6s.
// It is the most direct answer to "did it react": no panel to open, no tray to check.

pub struct Toast {
    hwnd: HWND,
    text_key: String,
    text_action: String,
    shown_at: u64,
    scale: f32,
}

pub const CLASS_TOAST: &str = "S198KeymapperToast";
const TOAST_W: i32 = 330;
const TOAST_H: i32 = 88;

unsafe extern "system" fn toast_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Toast;
            if !ptr.is_null() {
                let t = &*ptr;
                let (w, h) = {
                    let mut r = RECT::default();
                    GetClientRect(hwnd, &mut r);
                    (r.w(), r.h())
                };
                let screen = GetDC(hwnd);
                let mem = CreateCompatibleDC(screen);
                let bmp = CreateCompatibleBitmap(screen, w, h);
                ReleaseDC(hwnd, screen);
                SelectObject(mem, bmp);
                SetBkMode(mem, TRANSPARENT);

                let mut res = Res::new();
                let mut pen = Pen { hdc: mem, res: &mut res };
                // Fill the whole overlay with ink first, then draw, to avoid leftovers.
                let box_r = rect(0, 0, w, h);
                pen.fill(&box_r, INK);
                let bar = (3.0 * t.scale).round().max(3.0) as i32;
                pen.fill(&rect(0, 0, bar, h), AMBER);
                pen.frame(&box_r, rgb(0x3A, 0x41, 0x4A), 1);
                let s = |v: i32| (v as f32 * t.scale).round() as i32;
                let pad = s(16) + bar;
                pen.text_left(&t.text_key, pad, s(8), w - pad - s(12), s(32), FAM_MONO, pxf(20.0, t.scale), 700, rgb(0xFF, 0xFF, 0xFF));
                let fit = pen.fit(&t.text_action, FAM_UI, pxf(13.5, t.scale), 400, w - pad - s(14));
                pen.text_left(&fit, pad, s(44), w - pad - s(14), s(26), FAM_UI, pxf(13.5, t.scale), 400, rgb(0xCF, 0xD4, 0xDC));

                BitBlt(hdc, 0, 0, w, h, mem, 0, 0, SRCCOPY);
                DeleteObject(bmp);
                DeleteDC(mem);
            }
            EndPaint(hwnd, &ps);
            0
        }
        WM_ERASEBKGND => 1,
        WM_DESTROY => {
            let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Toast;
            if !ptr.is_null() {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                drop(Box::from_raw(ptr));
            }
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

impl Toast {
    pub fn show(inst: HINSTANCE, scale: f32, key: &str, action: &str) {
        unsafe {
            let cls = wide(CLASS_TOAST);
            let hwnd = FindWindowW(cls.as_ptr(), std::ptr::null());
            let w = (TOAST_W as f32 * scale).round() as i32;
            let h = (TOAST_H as f32 * scale).round() as i32;
            // Place at the bottom-right of the primary monitor work area, above the taskbar.
            let mut work = RECT { left: 0, top: 0, right: 1920, bottom: 1080 };
            let mon = MonitorFromPoint(POINT { x: 8, y: 8 }, MONITOR_DEFAULTTOPRIMARY);
            if !mon.is_null() {
                let mut info = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
                if GetMonitorInfoW(mon, &mut info) != 0 {
                    work = info.rcWork;
                }
            }
            let margin = (20.0 * scale).round() as i32;
            let x = work.right - w - margin;
            let y = work.bottom - h - margin;

            if hwnd.is_null() {
                let mut wc: WNDCLASSW = std::mem::zeroed();
                wc.lpfnWndProc = Some(toast_proc);
                wc.hInstance = inst;
                wc.hCursor = LoadCursorW(std::ptr::null_mut(), IDC_ARROW as usize as *const u16);
                let cls2 = wide(CLASS_TOAST);
                wc.lpszClassName = cls2.as_ptr();
                RegisterClassW(&wc);
                let toast = Box::new(Toast {
                    hwnd: std::ptr::null_mut(),
                    text_key: key.to_string(),
                    text_action: action.to_string(),
                    shown_at: tick_ms(),
                    scale,
                });
                let ptr = Box::into_raw(toast);
                let h = CreateWindowExW(
                    WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST,
                    cls.as_ptr(),
                    wide("S198").as_ptr(),
                    WS_POPUP,
                    x,
                    y,
                    w,
                    h,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    inst,
                    std::ptr::null_mut(),
                );
                if h.is_null() {
                    drop(Box::from_raw(ptr));
                    return;
                }
                SetWindowLongPtrW(h, GWLP_USERDATA, ptr as isize);
                (*ptr).hwnd = h;
                SetLayeredWindowAttributes(h, 0, 242, LWA_ALPHA);
                ShowWindow(h, SW_SHOW);
                InvalidateRect(h, std::ptr::null(), 0);
            } else {
                // Reuse: update the text, reset position and timer.
                let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Toast;
                if !ptr.is_null() {
                    (*ptr).text_key = key.to_string();
                    (*ptr).text_action = action.to_string();
                    (*ptr).shown_at = tick_ms();
                }
                SetWindowPos(hwnd, (-1isize) as HWND, x, y, w, h, SWP_NOACTIVATE | SWP_SHOWWINDOW);
                InvalidateRect(hwnd, std::ptr::null(), 0);
            }
        }
    }

    pub fn hide_all() {
        unsafe {
            let cls = wide(CLASS_TOAST);
            let h = FindWindowW(cls.as_ptr(), std::ptr::null());
            if !h.is_null() {
                ShowWindow(h, SW_HIDE);
            }
        }
    }
}

pub fn toast_age_ms() -> u64 {
    unsafe {
        let cls = wide(CLASS_TOAST);
        let h = FindWindowW(cls.as_ptr(), std::ptr::null());
        if h.is_null() {
            return u64::MAX;
        }
        let ptr = GetWindowLongPtrW(h, GWLP_USERDATA) as *mut Toast;
        if ptr.is_null() {
            return u64::MAX;
        }
        tick_ms().saturating_sub((*ptr).shown_at)
    }
}
