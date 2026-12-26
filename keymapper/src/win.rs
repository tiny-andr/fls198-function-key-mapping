//! Minimal Win32 / GDI / registry / file dialog wrappers. No third-party dependencies.
#![allow(non_snake_case, non_camel_case_types, dead_code)]

use std::ffi::c_void;
use std::io::Write;
use std::sync::Mutex;

pub type BOOL = i32;
pub type HANDLE = *mut c_void;
pub type HWND = *mut c_void;
pub type HDC = *mut c_void;
pub type HFONT = *mut c_void;
pub type HBRUSH = *mut c_void;
pub type HBITMAP = *mut c_void;
pub type HICON = *mut c_void;
pub type HMENU = *mut c_void;
pub type HINSTANCE = *mut c_void;
pub type HKEY = *mut c_void;
pub type COLORREF = u32;
pub type LRESULT = isize;
pub type WPARAM = usize;
pub type LPARAM = isize;

pub const fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
    (r as u32) | ((g as u32) << 8) | ((b as u32) << 16)
}

#[repr(C)]
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct RECT {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl RECT {
    pub fn w(&self) -> i32 {
        self.right - self.left
    }
    pub fn h(&self) -> i32 {
        self.bottom - self.top
    }
    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.left && x < self.right && y >= self.top && y < self.bottom
    }
    pub fn shrink(&self, dx: i32, dy: i32) -> RECT {
        RECT { left: self.left + dx, top: self.top + dy, right: self.right - dx, bottom: self.bottom - dy }
    }
    pub fn inset(&self, l: i32, t: i32, r: i32, b: i32) -> RECT {
        RECT { left: self.left + l, top: self.top + t, right: self.right - r, bottom: self.bottom - b }
    }
}

pub fn rect(x: i32, y: i32, w: i32, h: i32) -> RECT {
    RECT { left: x, top: y, right: x + w, bottom: y + h }
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct POINT {
    pub x: i32,
    pub y: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct SIZE {
    pub cx: i32,
    pub cy: i32,
}

#[repr(C)]
pub struct Msg {
    pub hwnd: HWND,
    pub message: u32,
    pub w_param: WPARAM,
    pub l_param: LPARAM,
    pub time: u32,
    pub pt: POINT,
    pub private: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct PAINTSTRUCT {
    pub hdc: HDC,
    pub f_erase: BOOL,
    pub rc_paint: RECT,
    pub f_restore: BOOL,
    pub f_inc_update: BOOL,
    pub rgb_reserved: [u8; 32],
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct SYSTEMTIME {
    pub year: u16,
    pub month: u16,
    pub day_of_week: u16,
    pub day: u16,
    pub hour: u16,
    pub minute: u16,
    pub second: u16,
    pub milliseconds: u16,
}

pub type WNDPROC = Option<unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT>;

#[repr(C)]
pub struct WNDCLASSW {
    pub style: u32,
    pub lpfnWndProc: WNDPROC,
    pub cbClsExtra: i32,
    pub cbWndExtra: i32,
    pub hInstance: HINSTANCE,
    pub hIcon: HICON,
    pub hCursor: HANDLE,
    pub hbrBackground: HBRUSH,
    pub lpszMenuName: *const u16,
    pub lpszClassName: *const u16,
}

#[repr(C)]
pub struct CREATESTRUCTW {
    pub lpCreateParams: *mut c_void,
    pub hInstance: HINSTANCE,
    pub hMenu: HMENU,
    pub hwndParent: HWND,
    pub cy: i32,
    pub cx: i32,
    pub y: i32,
    pub x: i32,
    pub style: i32,
    pub lpszName: *const u16,
    pub lpszClass: *const u16,
    pub dwExStyle: u32,
}

#[repr(C)]
pub struct NOTIFYICONDATAW {
    pub cbSize: u32,
    pub hWnd: HWND,
    pub uID: u32,
    pub uFlags: u32,
    pub uCallbackMessage: u32,
    pub hIcon: HICON,
    pub szTip: [u16; 128],
    pub dwState: u32,
    pub dwStateMask: u32,
    pub szInfo: [u16; 256],
    pub uVersion: u32,
    pub szInfoTitle: [u16; 64],
    pub dwInfoFlags: u32,
    pub guidItem: [u8; 16],
    pub hBalloonIcon: HICON,
}

#[repr(C)]
pub struct OPENFILENAMEW {
    pub lStructSize: u32,
    pub hwndOwner: HWND,
    pub hInstance: HINSTANCE,
    pub lpstrFilter: *const u16,
    pub lpstrCustomFilter: *mut u16,
    pub nMaxCustFilter: u32,
    pub nFilterIndex: u32,
    pub lpstrFile: *mut u16,
    pub nMaxFile: u32,
    pub lpstrFileTitle: *mut u16,
    pub nMaxFileTitle: u32,
    pub lpstrInitialDir: *const u16,
    pub lpstrTitle: *const u16,
    pub Flags: u32,
    pub nFileOffset: u16,
    pub nFileExtension: u16,
    pub lpstrDefExt: *const u16,
    pub lCustData: LPARAM,
    pub lpfnHook: *mut c_void,
    pub lpTemplateName: *const u16,
    pub pvReserved: *mut c_void,
    pub dwReserved: u32,
    pub FlagsEx: u32,
}

#[repr(C)]
pub struct KBDLLHOOKSTRUCT {
    pub vkCode: u32,
    pub scanCode: u32,
    pub flags: u32,
    pub time: u32,
    pub dwExtraInfo: usize,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct MONITORINFO {
    pub cbSize: u32,
    pub rcMonitor: RECT,
    pub rcWork: RECT,
    pub dwFlags: u32,
}

#[repr(C)]
pub struct BITMAPINFOHEADER {
    pub biSize: u32,
    pub biWidth: i32,
    pub biHeight: i32,
    pub biPlanes: u16,
    pub biBitCount: u16,
    pub biCompression: u32,
    pub biSizeImage: u32,
    pub biXPelsPerMeter: i32,
    pub biYPelsPerMeter: i32,
    pub biClrUsed: u32,
    pub biClrImportant: u32,
}

// --- window / message ---
pub const WM_APP: u32 = 0x8000;
pub const WM_CREATE: u32 = 0x0001;
pub const WM_DESTROY: u32 = 0x0002;
pub const WM_MOVE: u32 = 0x0003;
pub const WM_SIZE: u32 = 0x0005;
pub const WM_SETFOCUS: u32 = 0x0007;
pub const WM_KILLFOCUS: u32 = 0x0008;
pub const WM_PAINT: u32 = 0x000F;
pub const WM_CLOSE: u32 = 0x0010;
pub const WM_QUIT: u32 = 0x0012;
pub const WM_ERASEBKGND: u32 = 0x0014;
pub const WM_SHOWWINDOW: u32 = 0x0018;
pub const WM_SETCURSOR: u32 = 0x0020;
pub const WM_ACTIVATE: u32 = 0x0006;
pub const WM_CAPTURECHANGED: u32 = 0x0215;
pub const WM_GETMINMAXINFO: u32 = 0x0024;
pub const WM_MOUSEMOVE: u32 = 0x0200;
pub const WM_LBUTTONDOWN: u32 = 0x0201;
pub const WM_LBUTTONUP: u32 = 0x0202;
pub const WM_RBUTTONUP: u32 = 0x0205;
pub const WM_LBUTTONDBLCLK: u32 = 0x0203;
pub const WM_KEYDOWN: u32 = 0x0100;
pub const WM_KEYUP: u32 = 0x0101;
pub const WM_SYSKEYDOWN: u32 = 0x0104;
pub const WM_SYSKEYUP: u32 = 0x0105;
pub const WM_TIMER: u32 = 0x0113;
pub const WM_COMMAND: u32 = 0x0111;
pub const WM_CTLCOLOREDIT: u32 = 0x0133;
pub const WM_ENDSESSION: u32 = 0x0016;
pub const WM_DPICHANGED: u32 = 0x02E0;
pub const WM_CONTEXTMENU: u32 = 0x007B;

pub const GWLP_USERDATA: i32 = -21;
pub const GWLP_WNDPROC: i32 = -4;

pub const WS_OVERLAPPEDWINDOW: u32 = 0x00CF_0000;
pub const WS_OVERLAPPED: u32 = 0x0000_0000;
pub const WS_CAPTION: u32 = 0x00C0_0000;
pub const WS_SYSMENU: u32 = 0x0008_0000;
pub const WS_MINIMIZEBOX: u32 = 0x0002_0000;
pub const WS_CLIPCHILDREN: u32 = 0x0200_0000;
pub const WS_VISIBLE: u32 = 0x1000_0000;
pub const WS_POPUP: u32 = 0x8000_0000;
pub const WS_EX_TOOLWINDOW: u32 = 0x0000_0080;
pub const WS_EX_NOACTIVATE: u32 = 0x0800_0000;
pub const WS_EX_TOPMOST: u32 = 0x0000_0008;
pub const WS_CHILD: u32 = 0x4000_0000;
pub const WS_TABSTOP: u32 = 0x0001_0000;
pub const WS_BORDER: u32 = 0x0080_0000;
pub const WS_EX_APPWINDOW: u32 = 0x0004_0000;
pub const ES_LEFT: u32 = 0x0000;
pub const ES_AUTOHSCROLL: u32 = 0x0080;
pub const ES_NOHIDESEL: u32 = 0x0100;

pub const SW_HIDE: i32 = 0;
pub const SW_SHOW: i32 = 5;
pub const SW_RESTORE: i32 = 9;
pub const SWP_NOSIZE: u32 = 0x0001;
pub const SWP_NOMOVE: u32 = 0x0002;
pub const SWP_NOZORDER: u32 = 0x0004;
pub const SWP_NOACTIVATE: u32 = 0x0010;
pub const SWP_SHOWWINDOW: u32 = 0x0040;
pub const LWA_ALPHA: u32 = 0x2;
pub const MONITOR_DEFAULTTOPRIMARY: u32 = 1;

pub const IDC_ARROW: u32 = 32512;
pub const IDC_HAND: u32 = 32649;
pub const IDC_IBEAM: u32 = 32513;

pub const MF_STRING: u32 = 0x0000;
pub const MF_CHECKED: u32 = 0x0008;
pub const MF_SEPARATOR: u32 = 0x0800;
pub const MF_GRAYED: u32 = 0x0001;
pub const TPM_RETURNCMD: u32 = 0x0100;
pub const TPM_RIGHTBUTTON: u32 = 0x0002;
pub const TPM_LEFTALIGN: u32 = 0x0000;
pub const TPM_BOTTOMALIGN: u32 = 0x0020;

pub const NIM_ADD: u32 = 0;
pub const NIM_MODIFY: u32 = 1;
pub const NIM_DELETE: u32 = 2;
pub const NIF_MESSAGE: u32 = 0x1;
pub const NIF_ICON: u32 = 0x2;
pub const NIF_TIP: u32 = 0x4;

pub const WH_KEYBOARD_LL: i32 = 13;
pub const HC_ACTION: i32 = 0;

pub const DT_LEFT: u32 = 0x0000;
pub const DT_TOP: u32 = 0x0000;
pub const DT_EDITCONTROL: u32 = 0x2000;
pub const DT_CENTER: u32 = 0x0001;
pub const DT_RIGHT: u32 = 0x0002;
pub const DT_VCENTER: u32 = 0x0004;
pub const DT_WORDBREAK: u32 = 0x0010;
pub const DT_SINGLELINE: u32 = 0x0020;
pub const DT_NOPREFIX: u32 = 0x0800;
pub const DT_END_ELLIPSIS: u32 = 0x8000;
pub const DT_PATH_ELLIPSIS: u32 = 0x4000;
pub const DT_CALCRECT: u32 = 0x0400;
pub const DT_NOCLIP: u32 = 0x0100;

pub const TRANSPARENT: i32 = 1;
pub const SRCCOPY: u32 = 0x00CC0020;

pub const CLEARTYPE_QUALITY: u32 = 5;
pub const DEFAULT_CHARSET: u32 = 1;

pub const FR_PRIVATE: i32 = 0x10;

pub const HKEY_CURRENT_USER: HKEY = 0x8000_0001u64 as usize as HKEY;
pub const KEY_SET_VALUE: u32 = 0x0002;
pub const KEY_QUERY_VALUE: u32 = 0x0001;
pub const REG_SZ: u32 = 1;
pub const REG_OPTION_NON_VOLATILE: u32 = 0;
pub const RRF_RT_REG_SZ: u32 = 0x0002;

pub const OFN_EXPLORER: u32 = 0x0008_0000;
pub const OFN_FILEMUSTEXIST: u32 = 0x0000_1000;
pub const OFN_PATHMUSTEXIST: u32 = 0x0000_0800;
pub const OFN_NOCHANGEDIR: u32 = 0x0000_0008;
pub const OFN_HIDEREADONLY: u32 = 0x0000_0004;

pub const DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2: isize = -4;

pub const INVALID_HANDLE_VALUE: HANDLE = -1isize as HANDLE;
pub const GENERIC_READ: u32 = 0x8000_0000;
pub const FILE_SHARE_ALL: u32 = 0x7;
pub const OPEN_EXISTING: u32 = 3;

pub type HOOKPROC = Option<unsafe extern "system" fn(i32, WPARAM, LPARAM) -> LRESULT>;

#[link(name = "kernel32")]
extern "system" {
    pub fn GetModuleHandleW(name: *const u16) -> HINSTANCE;
    pub fn CreateFileW(
        name: *const u16,
        access: u32,
        share: u32,
        sec: *mut c_void,
        disposition: u32,
        flags: u32,
        template: HANDLE,
    ) -> HANDLE;
    pub fn ReadFile(h: HANDLE, buf: *mut u8, n: u32, read: *mut u32, ov: *mut c_void) -> i32;
    pub fn CloseHandle(h: HANDLE) -> i32;
    pub fn GetLocalTime(st: *mut SYSTEMTIME);
    pub fn GetTickCount64() -> u64;
    pub fn CreateMutexW(sec: *mut c_void, owner: i32, name: *const u16) -> HANDLE;
    pub fn GetLastError() -> u32;
    pub fn Sleep(ms: u32);
}

#[link(name = "user32")]
extern "system" {
    pub fn RegisterClassW(wc: *const WNDCLASSW) -> u16;
    pub fn CreateWindowExW(
        ex_style: u32,
        class: *const u16,
        name: *const u16,
        style: u32,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        parent: HWND,
        menu: HMENU,
        inst: HINSTANCE,
        param: *mut c_void,
    ) -> HWND;
    pub fn DefWindowProcW(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT;
    pub fn GetMessageW(msg: *mut Msg, hwnd: HWND, min: u32, max: u32) -> BOOL;
    pub fn TranslateMessage(msg: *const Msg) -> BOOL;
    pub fn DispatchMessageW(msg: *const Msg) -> LRESULT;
    pub fn PostQuitMessage(code: i32);
    pub fn PostMessageW(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> BOOL;
    pub fn SendMessageW(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT;
    pub fn SetWindowLongPtrW(hwnd: HWND, idx: i32, val: isize) -> isize;
    pub fn GetWindowLongPtrW(hwnd: HWND, idx: i32) -> isize;
    pub fn SetFocus(hwnd: HWND) -> HWND;
    pub fn GetFocus() -> HWND;
    pub fn ShowWindow(hwnd: HWND, cmd: i32) -> BOOL;
    pub fn IsWindowVisible(hwnd: HWND) -> BOOL;
    pub fn SetForegroundWindow(hwnd: HWND) -> BOOL;
    pub fn InvalidateRect(hwnd: HWND, r: *const RECT, erase: BOOL) -> BOOL;
    pub fn GetClientRect(hwnd: HWND, r: *mut RECT) -> BOOL;
    pub fn GetWindowRect(hwnd: HWND, r: *mut RECT) -> BOOL;
    pub fn BeginPaint(hwnd: HWND, ps: *mut PAINTSTRUCT) -> HDC;
    pub fn EndPaint(hwnd: HWND, ps: *const PAINTSTRUCT) -> BOOL;
    pub fn LoadCursorW(inst: HINSTANCE, name: *const u16) -> HANDLE;
    pub fn SetCursor(cur: HANDLE) -> HANDLE;
    pub fn SetTimer(hwnd: HWND, id: usize, ms: u32, proc: *mut c_void) -> usize;
    pub fn KillTimer(hwnd: HWND, id: usize) -> BOOL;
    pub fn GetAsyncKeyState(vk: i32) -> i16;
    pub fn GetKeyState(vk: i32) -> i16;
    pub fn GetCursorPos(p: *mut POINT) -> BOOL;
    pub fn ScreenToClient(hwnd: HWND, p: *mut POINT) -> BOOL;
    pub fn CreatePopupMenu() -> HMENU;
    pub fn AppendMenuW(menu: HMENU, flags: u32, id: usize, text: *const u16) -> BOOL;
    pub fn DestroyMenu(menu: HMENU) -> BOOL;
    pub fn TrackPopupMenu(menu: HMENU, flags: u32, x: i32, y: i32, res: i32, hwnd: HWND, r: *const RECT) -> i32;
    pub fn SetWindowsHookExW(id: i32, proc: HOOKPROC, inst: HINSTANCE, thread: u32) -> HANDLE;
    pub fn UnhookWindowsHookEx(h: HANDLE) -> BOOL;
    pub fn CallNextHookEx(h: HANDLE, code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT;
    pub fn RegisterWindowMessageW(name: *const u16) -> u32;
    pub fn MessageBoxW(hwnd: HWND, text: *const u16, cap: *const u16, flags: u32) -> i32;
    pub fn AdjustWindowRectEx(r: *mut RECT, style: u32, menu: BOOL, ex_style: u32) -> BOOL;
    pub fn AdjustWindowRectExForDpi(r: *mut RECT, style: u32, menu: BOOL, ex_style: u32, dpi: u32) -> BOOL;
    pub fn SetProcessDpiAwarenessContext(ctx: isize) -> BOOL;
    pub fn GetDpiForWindow(hwnd: HWND) -> u32;
    pub fn GetDpiForSystem() -> u32;
    pub fn SetWindowPos(hwnd: HWND, after: HWND, x: i32, y: i32, cx: i32, cy: i32, flags: u32) -> BOOL;
    pub fn FindWindowW(class: *const u16, name: *const u16) -> HWND;
    pub fn DrawTextW(hdc: HDC, text: *const u16, len: i32, r: *mut RECT, flags: u32) -> i32;
    pub fn SetWindowTextW(hwnd: HWND, text: *const u16) -> BOOL;
    pub fn GetWindowTextW(hwnd: HWND, buf: *mut u16, max: i32) -> i32;
    pub fn GetWindowTextLengthW(hwnd: HWND) -> i32;
    pub fn IsWindow(hwnd: HWND) -> BOOL;
    pub fn EnableWindow(hwnd: HWND, on: BOOL) -> BOOL;
    pub fn DestroyWindow(hwnd: HWND) -> BOOL;
    pub fn GetCursor() -> HANDLE;
    pub fn ClientToScreen(hwnd: HWND, p: *mut POINT) -> BOOL;
    pub fn SetLayeredWindowAttributes(hwnd: HWND, color: COLORREF, alpha: u8, flags: u32) -> BOOL;
    pub fn MonitorFromPoint(p: POINT, flags: u32) -> HANDLE;
    pub fn GetMonitorInfoW(mon: HANDLE, info: *mut MONITORINFO) -> BOOL;
}

#[link(name = "gdi32")]
extern "system" {
    pub fn CreateCompatibleDC(hdc: HDC) -> HDC;
    pub fn CreateCompatibleBitmap(hdc: HDC, w: i32, h: i32) -> HBITMAP;
    pub fn SelectObject(hdc: HDC, obj: HANDLE) -> HANDLE;
    pub fn DeleteObject(obj: HANDLE) -> BOOL;
    pub fn DeleteDC(hdc: HDC) -> BOOL;
    pub fn GetDC(hwnd: HWND) -> HDC;
    pub fn ReleaseDC(hwnd: HWND, hdc: HDC) -> i32;
    pub fn BitBlt(dst: HDC, x: i32, y: i32, w: i32, h: i32, src: HDC, sx: i32, sy: i32, rop: u32) -> BOOL;
    pub fn SetBkMode(hdc: HDC, mode: i32) -> i32;
    pub fn SetBkColor(hdc: HDC, color: COLORREF) -> COLORREF;
    pub fn SetTextColor(hdc: HDC, color: COLORREF) -> COLORREF;
    pub fn CreateSolidBrush(color: COLORREF) -> HBRUSH;
    pub fn CreatePen(style: i32, width: i32, color: COLORREF) -> HANDLE;
    pub fn CreateFontW(
        height: i32,
        width: i32,
        escapement: i32,
        orientation: i32,
        weight: i32,
        italic: u32,
        underline: u32,
        strike: u32,
        charset: u32,
        out_prec: u32,
        clip_prec: u32,
        quality: u32,
        pitch: u32,
        face: *const u16,
    ) -> HFONT;
    pub fn GetTextExtentPoint32W(hdc: HDC, s: *const u16, len: i32, size: *mut SIZE) -> BOOL;
    pub fn SaveDC(hdc: HDC) -> i32;
    pub fn RestoreDC(hdc: HDC, saved: i32) -> BOOL;
    pub fn IntersectClipRect(hdc: HDC, l: i32, t: i32, r: i32, b: i32) -> i32;
    pub fn ExcludeClipRect(hdc: HDC, l: i32, t: i32, r: i32, b: i32) -> i32;
    pub fn FillRect(hdc: HDC, r: *const RECT, brush: HBRUSH) -> i32;
    pub fn CreateDIBSection(
        hdc: HDC,
        bmi: *const BITMAPINFOHEADER,
        usage: u32,
        bits: *mut *mut c_void,
        section: HANDLE,
        offset: u32,
    ) -> HBITMAP;
}

#[link(name = "shell32")]
extern "system" {
    pub fn Shell_NotifyIconW(msg: u32, data: *const NOTIFYICONDATAW) -> BOOL;
    pub fn ShellExecuteW(
        hwnd: HWND,
        op: *const u16,
        file: *const u16,
        params: *const u16,
        dir: *const u16,
        show: i32,
    ) -> HANDLE;
}

#[link(name = "advapi32")]
extern "system" {
    pub fn RegCreateKeyExW(
        key: HKEY,
        sub: *const u16,
        reserved: u32,
        class: *const u16,
        options: u32,
        sam: u32,
        sec: *mut c_void,
        out: *mut HKEY,
        disp: *mut u32,
    ) -> i32;
    pub fn RegSetValueExW(key: HKEY, name: *const u16, reserved: u32, typ: u32, data: *const u8, len: u32) -> i32;
    pub fn RegDeleteValueW(key: HKEY, name: *const u16) -> i32;
    pub fn RegCloseKey(key: HKEY) -> i32;
    pub fn RegGetValueW(
        key: HKEY,
        sub: *const u16,
        value: *const u16,
        flags: u32,
        typ: *mut u32,
        data: *mut c_void,
        len: *mut u32,
    ) -> i32;
}

#[link(name = "comdlg32")]
extern "system" {
    pub fn GetOpenFileNameW(ofn: *mut OPENFILENAMEW) -> BOOL;
}

#[link(name = "dwmapi")]
extern "system" {
    pub fn DwmSetWindowAttribute(hwnd: HWND, attr: u32, data: *const c_void, size: u32) -> i32;
}

// ------------------------------------------------------------------ helpers

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn tick_ms() -> u64 {
    unsafe { GetTickCount64() }
}

pub fn clock_str() -> String {
    unsafe {
        let mut st = std::mem::zeroed::<SYSTEMTIME>();
        GetLocalTime(&mut st);
        format!("{:02}:{:02}:{:02}", st.hour, st.minute, st.second)
    }
}

pub fn read_shared_file(path: &str) -> Option<Vec<u8>> {
    unsafe {
        let w = wide(path);
        let h = CreateFileW(w.as_ptr(), GENERIC_READ, FILE_SHARE_ALL, std::ptr::null_mut(), OPEN_EXISTING, 0, std::ptr::null_mut());
        if h == INVALID_HANDLE_VALUE {
            return None;
        }
        let mut out = Vec::new();
        let mut buf = [0u8; 512];
        loop {
            let mut n: u32 = 0;
            if ReadFile(h, buf.as_mut_ptr(), buf.len() as u32, &mut n, std::ptr::null_mut()) == 0 {
                break;
            }
            if n == 0 {
                break;
            }
            out.extend_from_slice(&buf[..n as usize]);
            if out.len() > 8192 {
                break;
            }
        }
        CloseHandle(h);
        Some(out)
    }
}

pub fn cursor_pos() -> POINT {
    unsafe {
        let mut p = POINT::default();
        GetCursorPos(&mut p);
        p
    }
}

pub fn set_cursor(kind: u32) {
    unsafe {
        let c = LoadCursorW(std::ptr::null_mut(), kind as usize as *const u16);
        SetCursor(c);
    }
}

// ------------------------------------------------------------------- logging

static LOG_FILE: Mutex<Option<std::fs::File>> = Mutex::new(None);

pub fn log_init(path: &std::path::Path) {
    let f = std::fs::File::create(path).ok();
    *LOG_FILE.lock().unwrap() = f;
    log("---- start ----");
}

pub fn log(msg: &str) {
    let line = format!("[{}] {}\n", clock_str(), msg);
    if let Some(f) = LOG_FILE.lock().unwrap().as_mut() {
        let _ = f.write_all(line.as_bytes());
    }
}

// ------------------------------------------------------------------ resources

pub const FAM_UI: u32 = 0;
pub const FAM_MONO: u32 = 1;

pub struct Res {
    brushes: Vec<(u32, HBRUSH)>,
    fonts: Vec<(u64, HFONT)>,
    back_hdc: HDC,
    back_bmp: HBITMAP,
    back_w: i32,
    back_h: i32,
}

impl Res {
    pub fn new() -> Self {
        Res {
            brushes: Vec::new(),
            fonts: Vec::new(),
            back_hdc: std::ptr::null_mut(),
            back_bmp: std::ptr::null_mut(),
            back_w: 0,
            back_h: 0,
        }
    }

    pub fn brush(&mut self, color: COLORREF) -> HBRUSH {
        if let Some((_, b)) = self.brushes.iter().find(|(c, _)| *c == color) {
            return *b;
        }
        let b = unsafe { CreateSolidBrush(color) };
        self.brushes.push((color, b));
        b
    }

    pub fn font(&mut self, fam: u32, px: i32, weight: u32) -> HFONT {
        let key = (fam as u64) << 48 | (px as u64) << 16 | (weight as u64 & 0xffff);
        if let Some((_, f)) = self.fonts.iter().find(|(k, _)| *k == key) {
            return *f;
        }
        // px is the em size; a negative height makes GDI size by font size rather than by line box.
        let face = if fam == FAM_MONO { "Cascadia Mono" } else { "Microsoft YaHei UI" };
        let weight = if fam == FAM_MONO { weight } else if weight >= 600 { 700 } else { 400 };
        let f = unsafe {
            CreateFontW(
                -px,
                0,
                0,
                0,
                weight as i32,
                0,
                0,
                0,
                DEFAULT_CHARSET,
                0,
                0,
                CLEARTYPE_QUALITY,
                0,
                wide(face).as_ptr(),
            )
        };
        self.fonts.push((key, f));
        f
    }

    pub fn ensure_back(&mut self, wnd: HWND, w: i32, h: i32) {
        if self.back_w == w && self.back_h == h && !self.back_hdc.is_null() {
            return;
        }
        unsafe {
            if !self.back_bmp.is_null() {
                DeleteObject(self.back_bmp);
                self.back_bmp = std::ptr::null_mut();
            }
            if !self.back_hdc.is_null() {
                DeleteDC(self.back_hdc);
                self.back_hdc = std::ptr::null_mut();
            }
            let screen = GetDC(wnd);
            self.back_hdc = CreateCompatibleDC(screen);
            self.back_bmp = CreateCompatibleBitmap(screen, w.max(1), h.max(1));
            ReleaseDC(wnd, screen);
            SelectObject(self.back_hdc, self.back_bmp);
            SetBkMode(self.back_hdc, TRANSPARENT);
            self.back_w = w;
            self.back_h = h;
        }
    }

    pub fn back(&self) -> HDC {
        self.back_hdc
    }
}

// --------------------------------------------------------------- draw helpers

pub struct Pen<'a> {
    pub hdc: HDC,
    pub res: &'a mut Res,
}

impl<'a> Pen<'a> {
    pub fn fill(&mut self, r: &RECT, color: COLORREF) {
        let b = self.res.brush(color);
        unsafe {
            FillRect(self.hdc, r, b);
        }
    }

    pub fn frame(&mut self, r: &RECT, color: COLORREF, t: i32) {
        let b = self.res.brush(color);
        unsafe {
            if t <= 0 {
                return;
            }
            FillRect(self.hdc, &rect(r.left, r.top, r.w(), t), b);
            FillRect(self.hdc, &rect(r.left, r.bottom - t, r.w(), t), b);
            FillRect(self.hdc, &rect(r.left, r.top, t, r.h()), b);
            FillRect(self.hdc, &rect(r.right - t, r.top, t, r.h()), b);
        }
    }

    pub fn hline(&mut self, x: i32, y: i32, w: i32, color: COLORREF, t: i32) {
        let b = self.res.brush(color);
        unsafe {
            FillRect(self.hdc, &rect(x, y, w, t), b);
        }
    }

    pub fn vline(&mut self, x: i32, y: i32, h: i32, color: COLORREF, t: i32) {
        let b = self.res.brush(color);
        unsafe {
            FillRect(self.hdc, &rect(x, y, t, h), b);
        }
    }

    pub fn text_in(&mut self, s: &str, r: &RECT, fam: u32, px: i32, weight: u32, color: COLORREF, flags: u32) {
        if s.is_empty() || r.w() <= 0 || r.h() <= 0 {
            return;
        }
        let f = self.res.font(fam, px, weight);
        let w = wide(s);
        unsafe {
            let old = SelectObject(self.hdc, f);
            SetBkMode(self.hdc, TRANSPARENT);
            SetTextColor(self.hdc, color);
            let mut rr = *r;
            DrawTextW(self.hdc, w.as_ptr(), (w.len() - 1) as i32, &mut rr, flags | DT_NOPREFIX);
            SelectObject(self.hdc, old);
        }
    }

    pub fn text_left(&mut self, s: &str, x: i32, y: i32, w: i32, h: i32, fam: u32, px: i32, weight: u32, color: COLORREF) {
        let r = rect(x, y, w, h);
        self.text_in(s, &r, fam, px, weight, color, DT_LEFT | DT_VCENTER | DT_SINGLELINE);
    }

    pub fn text_right(&mut self, s: &str, x: i32, y: i32, w: i32, h: i32, fam: u32, px: i32, weight: u32, color: COLORREF) {
        let r = rect(x, y, w, h);
        self.text_in(s, &r, fam, px, weight, color, DT_RIGHT | DT_VCENTER | DT_SINGLELINE);
    }

    pub fn text_mid(&mut self, s: &str, x: i32, y: i32, w: i32, h: i32, fam: u32, px: i32, weight: u32, color: COLORREF) {
        let r = rect(x, y, w, h);
        self.text_in(s, &r, fam, px, weight, color, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
    }

    pub fn width_of(&mut self, s: &str, fam: u32, px: i32, weight: u32) -> i32 {
        let f = self.res.font(fam, px, weight);
        let w = wide(s);
        unsafe {
            let old = SelectObject(self.hdc, f);
            let mut sz = SIZE::default();
            GetTextExtentPoint32W(self.hdc, w.as_ptr(), (w.len() - 1) as i32, &mut sz);
            SelectObject(self.hdc, old);
            sz.cx
        }
    }

    /// Returns the text clipped to fit (truncated with an ellipsis when too wide).
    pub fn fit(&mut self, s: &str, fam: u32, px: i32, weight: u32, max_w: i32) -> String {
        if self.width_of(s, fam, px, weight) <= max_w {
            return s.to_string();
        }
        let chars: Vec<char> = s.chars().collect();
        let mut out = String::new();
        for i in 0..chars.len() {
            let mut cand: String = chars[..=i].iter().collect();
            cand.push('…');
            if self.width_of(&cand, fam, px, weight) > max_w {
                break;
            }
            out = cand;
        }
        if out.is_empty() {
            out.push('…');
        }
        out
    }
}

// ------------------------------------------------------------------- registry

const RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
pub const RUN_VALUE: &str = crate::contract::RUN_VALUE_NAME;

pub fn autostart_get() -> Option<String> {
    unsafe {
        let sub = wide(RUN_KEY);
        let name = wide(RUN_VALUE);
        let mut buf = [0u16; 512];
        let mut size: u32 = (buf.len() * 2) as u32;
        let rc = RegGetValueW(
            HKEY_CURRENT_USER,
            sub.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            buf.as_mut_ptr() as *mut c_void,
            &mut size,
        );
        if rc != 0 {
            return None;
        }
        let n = (size / 2).saturating_sub(1) as usize;
        Some(String::from_utf16_lossy(&buf[..n]))
    }
}

pub fn autostart_set(enabled: bool, exe: &str) -> bool {
    unsafe {
        let sub = wide(RUN_KEY);
        let mut key: HKEY = std::ptr::null_mut();
        let mut disp: u32 = 0;
        let rc = RegCreateKeyExW(
            HKEY_CURRENT_USER,
            sub.as_ptr(),
            0,
            std::ptr::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE | KEY_QUERY_VALUE,
            std::ptr::null_mut(),
            &mut key,
            &mut disp,
        );
        if rc != 0 {
            return false;
        }
        let name = wide(RUN_VALUE);
        let ok = if enabled {
            let cmd = format!("\"{}\" {}", exe, crate::contract::AUTOSTART_ARG);
            let data = wide(&cmd);
            RegSetValueExW(key, name.as_ptr(), 0, REG_SZ, data.as_ptr() as *const u8, (data.len() * 2) as u32) == 0
        } else {
            let _ = RegDeleteValueW(key, name.as_ptr());
            true
        };
        RegCloseKey(key);
        ok
    }
}

// ------------------------------------------------------------------ file open

pub fn pick_file(owner: HWND, title: &str, filter: &str, out: &mut String) -> bool {
    unsafe {
        let mut buf = [0u16; 1024];
        let f = wide(filter);
        let t = wide(title);
        let mut ofn: OPENFILENAMEW = std::mem::zeroed();
        ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
        ofn.hwndOwner = owner;
        ofn.lpstrFilter = f.as_ptr();
        ofn.lpstrFile = buf.as_mut_ptr();
        ofn.nMaxFile = buf.len() as u32;
        ofn.lpstrTitle = t.as_ptr();
        ofn.Flags = OFN_EXPLORER | OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR | OFN_HIDEREADONLY;
        if GetOpenFileNameW(&mut ofn) == 0 {
            return false;
        }
        let len = buf.iter().position(|c| *c == 0).unwrap_or(0);
        *out = String::from_utf16_lossy(&buf[..len]);
        true
    }
}

// ---------------------------------------------------------------------- icon

/// Draws a 32x32 icon at runtime: ink base + three amber flip bars.
pub fn make_icon(scale: f32) -> HICON {
    make_icon_accent(scale, (0x2b, 0xa3, 0xe3))
}

pub fn make_icon_accent(scale: f32, accent: (u8, u8, u8)) -> HICON {
    unsafe {
        let w = (32.0 * scale).round().max(16.0) as i32;
        let h = w;
        let mut bmi: BITMAPINFOHEADER = std::mem::zeroed();
        bmi.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        bmi.biWidth = w;
        bmi.biHeight = -h;
        bmi.biPlanes = 1;
        bmi.biBitCount = 32;
        bmi.biCompression = 0;

        let screen = GetDC(std::ptr::null_mut());
        let mut bits: *mut c_void = std::ptr::null_mut();
        let dib = CreateDIBSection(screen, &bmi, 0, &mut bits, std::ptr::null_mut(), 0);
        if dib.is_null() || bits.is_null() {
            ReleaseDC(std::ptr::null_mut(), screen);
            return std::ptr::null_mut();
        }
        let px = std::slice::from_raw_parts_mut(bits as *mut u8, (w * h * 4) as usize);
        for p in px.chunks_mut(4) {
            p[0] = 0;
            p[1] = 0;
            p[2] = 0;
            p[3] = 0;
        }
        let s = w as f32 / 32.0;
        let ink = (0x17u8, 0x14u8, 0x12u8);
        let amber = accent;
        let put = |arr: &mut [u8], x: i32, y: i32, c: (u8, u8, u8), a: u8| {
            if x < 0 || y < 0 || x >= w || y >= h {
                return;
            }
            let i = ((y * w + x) * 4) as usize;
            arr[i] = c.0;
            arr[i + 1] = c.1;
            arr[i + 2] = c.2;
            arr[i + 3] = a;
        };
        for y in 0..h {
            for x in 0..w {
                let fx = x as f32 / s;
                let fy = y as f32 / s;
                let inside = fx >= 2.0 && fx < 30.0 && fy >= 2.0 && fy < 30.0;
                if inside {
                    put(px, x, y, ink, 255);
                }
            }
        }
        for row in 0..3 {
            let y0 = (9.0 + row as f32 * 5.0) * s;
            let y1 = y0 + 2.4 * s;
            let mut y = y0.round() as i32;
            while (y as f32) < y1 {
                let mut x = (9.0 * s).round() as i32;
                while (x as f32) < 23.0 * s {
                    put(px, x, y, amber, 255);
                    x += 1;
                }
                y += 1;
            }
        }
        let mask = CreateCompatibleBitmap(screen, w, h);
        ReleaseDC(std::ptr::null_mut(), screen);

        #[repr(C)]
        struct ICONINFO {
            f_icon: i32,
            x_hot: u32,
            y_hot: u32,
            hbm_mask: HBITMAP,
            hbm_color: HBITMAP,
        }
        #[link(name = "user32")]
        extern "system" {
            fn CreateIconIndirect(ii: *const ICONINFO) -> HICON;
        }
        let ii = ICONINFO { f_icon: 1, x_hot: 0, y_hot: 0, hbm_mask: mask, hbm_color: dib };
        let icon = CreateIconIndirect(&ii);
        DeleteObject(dib);
        DeleteObject(mask);
        icon
    }
}