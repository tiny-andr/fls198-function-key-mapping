//! Update prompt: a small modal-ish popup listing the new version, its notes, and
//! three choices. It never downloads anything until the user presses "update".

use crate::ui::{pxf, AMBER, INK, PAPER, PAPER_2};
use crate::update::{Release, Updater};
use crate::win::*;
use std::ffi::c_void;

pub const CLASS_UPDATE: &str = "S198KeymapperUpdate";

const PAD: i32 = 22;
const BTN_H: i32 = 38;
const BTN_GAP: i32 = 10;

#[derive(Clone, Copy, PartialEq)]
enum Hit {
    None,
    Update,
    Later,
    Skip,
}

struct PromptState {
    updater: *const Updater,
    release: Release,
    hit: Hit,
    scale: f32,
}

fn ds(hwnd: HWND) -> *mut PromptState {
    unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut PromptState }
}

fn s(scale: f32, v: i32) -> i32 {
    (v as f32 * scale).round() as i32
}

fn client(hwnd: HWND) -> (i32, i32) {
    let mut r = RECT::default();
    unsafe {
        GetClientRect(hwnd, &mut r);
    }
    (r.w().max(1), r.h().max(1))
}

/// Button rectangles, laid out right-aligned in the footer.
fn buttons(w: i32, h: i32, scale: f32) -> [(Hit, RECT); 3] {
    let bh = s(scale, BTN_H);
    let gap = s(scale, BTN_GAP);
    let skip_w = s(scale, 96);
    let later_w = s(scale, 76);
    let upd_w = s(scale, 116);
    let y = h - PAD * 0 - bh - s(scale, 18);
    let right = w - s(scale, PAD);
    let upd = rect(right - upd_w, y, upd_w, bh);
    let later = rect(upd.left - gap - later_w, y, later_w, bh);
    let skip = rect(later.left - gap - skip_w, y, skip_w, bh);
    [(Hit::Update, upd), (Hit::Later, later), (Hit::Skip, skip)]
}

fn hit_test(w: i32, h: i32, scale: f32, x: i32, y: i32) -> Hit {
    for (hit, r) in buttons(w, h, scale) {
        if r.contains(x, y) {
            return hit;
        }
    }
    Hit::None
}

unsafe extern "system" fn prompt_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            let ptr = ds(hwnd);
            if !ptr.is_null() {
                let st = &*ptr;
                let (w, h) = client(hwnd);
                let screen = GetDC(hwnd);
                let mem = CreateCompatibleDC(screen);
                let bmp = CreateCompatibleBitmap(screen, w, h);
                ReleaseDC(hwnd, screen);
                SelectObject(mem, bmp);
                SetBkMode(mem, TRANSPARENT);

                let mut res = Res::new();
                let mut pen = Pen { hdc: mem, res: &mut res };
                let shell = rect(0, 0, w, h);
                pen.fill(&shell, PAPER);
                pen.fill(&rect(0, 0, s(st.scale, 4), h), AMBER);

                let px = s(st.scale, PAD) + s(st.scale, 6);
                let cw = w - px - s(st.scale, PAD);
                let title = format!("发现新版本 {}", st.release.version);
                pen.text_left(&title, px, s(st.scale, 18), cw, s(st.scale, 30), FAM_UI, pxf(20.0, st.scale), 700, INK);
                let cur = format!("当前版本 {}", crate::update::APP_VERSION);
                pen.text_left(&cur, px, s(st.scale, 46), cw, s(st.scale, 20), FAM_MONO, pxf(12.0, st.scale), 400, rgb(0x6B, 0x72, 0x7B));

                let rule_y = s(st.scale, 72);
                pen.hline(px, rule_y, cw, rgb(0xD8, 0xD5, 0xCC), 1);

                // Notes: plain text, wrapped, never interpreted as markup.
                let note_top = s(st.scale, 82);
                let note_h = h - note_top - s(st.scale, BTN_H) - s(st.scale, 46);
                let note_r = rect(px, note_top, cw, note_h.max(s(st.scale, 40)));
                let body = sanitize_notes(&st.release.notes);
                pen.text_in(&body, &note_r, FAM_UI, pxf(13.5, st.scale), 400, rgb(0x3A, 0x3F, 0x45), DT_LEFT | DT_TOP | DT_WORDBREAK | DT_EDITCONTROL);

                let meta = format!("{} · {} KB", st.release.name, st.release.size / 1024);
                let fit = pen.fit(&meta, FAM_MONO, pxf(11.5, st.scale), 400, cw);
                pen.text_left(&fit, px, note_r.bottom + s(st.scale, 4), cw, s(st.scale, 18), FAM_MONO, pxf(11.5, st.scale), 400, rgb(0x8C, 0x92, 0x9A));

                for (hit, r) in buttons(w, h, st.scale) {
                    let (label, fg, bg, border) = match hit {
                        Hit::Update => ("立即更新", PAPER, INK, INK),
                        Hit::Later => ("稍后", INK, PAPER, rgb(0xC9, 0xC6, 0xBD)),
                        _ => ("跳过此版本", rgb(0x7A, 0x80, 0x88), PAPER, rgb(0xD8, 0xD5, 0xCC)),
                    };
                    let active = st.hit == hit;
                    pen.fill(&r, if active { PAPER_2 } else { bg });
                    pen.frame(&r, border, 1);
                    pen.text_mid(label, r.left, r.top, r.w(), r.h(), FAM_UI, pxf(13.5, st.scale), 700, fg);
                }

                let hint = "仅在你确认后才下载。安装包先流式写入暂存并校验大小与 sha256，通过后才启动安装。";
                let fith = pen.fit(hint, FAM_UI, pxf(11.0, st.scale), 400, w - s(st.scale, PAD) * 2);
                pen.text_left(&fith, s(st.scale, PAD), h - s(st.scale, 18), w - s(st.scale, PAD) * 2, s(st.scale, 16), FAM_UI, pxf(11.0, st.scale), 400, rgb(0x9A, 0xA0, 0xA8));

                BitBlt(hdc, 0, 0, w, h, mem, 0, 0, SRCCOPY);
                DeleteObject(bmp);
                DeleteDC(mem);
            }
            EndPaint(hwnd, &ps);
            0
        }
        WM_ERASEBKGND => 1,
        WM_MOUSEMOVE => {
            let ptr = ds(hwnd);
            if !ptr.is_null() {
                let (w, h) = client(hwnd);
                let x = (lp & 0xFFFF) as i16 as i32;
                let y = ((lp >> 16) & 0xFFFF) as i16 as i32;
                let hit = hit_test(w, h, (*ptr).scale, x, y);
                if hit != (*ptr).hit {
                    (*ptr).hit = hit;
                    InvalidateRect(hwnd, std::ptr::null(), 0);
                }
            }
            0
        }
        WM_LBUTTONUP => {
            let ptr = ds(hwnd);
            if !ptr.is_null() {
                let (w, h) = client(hwnd);
                let x = (lp & 0xFFFF) as i16 as i32;
                let y = ((lp >> 16) & 0xFFFF) as i16 as i32;
                let hit = hit_test(w, h, (*ptr).scale, x, y);
                let st = &*ptr;
                if hit != Hit::None && !st.updater.is_null() {
                    let u = &*st.updater;
                    match hit {
                        Hit::Update => {
                            let owner = FindWindowW(wide(crate::ui::CLASS_NAME).as_ptr(), std::ptr::null());
                            u.begin_download(owner as usize);
                            DestroyWindow(hwnd);
                        }
                        Hit::Later => {
                            u.later(&st.release.version);
                            DestroyWindow(hwnd);
                        }
                        Hit::Skip => {
                            u.skip(&st.release.version);
                            DestroyWindow(hwnd);
                        }
                        Hit::None => {}
                    }
                }
            }
            0
        }
        WM_CLOSE => {
            DestroyWindow(hwnd);
            0
        }
        WM_DESTROY => {
            let ptr = ds(hwnd);
            if !ptr.is_null() {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                drop(Box::from_raw(ptr));
            }
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

/// Notes are shown as plain text: strip anything that could look like markup and
/// keep the length bounded.
fn sanitize_notes(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for c in raw.chars().take(4000) {
        match c {
            '\r' => {}
            '\t' => out.push(' '),
            '<' => out.push('‹'),
            '>' => out.push('›'),
            c if (c as u32) < 0x20 && c != '\n' => {}
            c => out.push(c),
        }
    }
    if out.trim().is_empty() {
        out.push_str("（本次更新没有附更新日志）");
    }
    out
}

pub fn show(inst: HINSTANCE, scale: f32, updater: *const Updater, release: &Release) {
    unsafe {
        let cls = wide(CLASS_UPDATE);
        let existing = FindWindowW(cls.as_ptr(), std::ptr::null());
        let w = s(scale, 460);
        let h = s(scale, 330);

        if !existing.is_null() {
            DestroyWindow(existing);
        }

        let mut wc2: WNDCLASSW = std::mem::zeroed();
        wc2.lpfnWndProc = Some(prompt_proc);
        wc2.hInstance = inst;
        wc2.hCursor = LoadCursorW(std::ptr::null_mut(), IDC_ARROW as usize as *const u16);
        wc2.lpszClassName = cls.as_ptr();
        RegisterClassW(&wc2);
        let err = GetLastError();
        if err != 1410 && err != 0 {
            log(&format!("更新提示窗口类注册失败，GetLastError={}", err));
        }

        let mut work = RECT { left: 0, top: 0, right: 1920, bottom: 1080 };
        let mon = MonitorFromPoint(POINT { x: 8, y: 8 }, MONITOR_DEFAULTTOPRIMARY);
        if !mon.is_null() {
            let mut info = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
            if GetMonitorInfoW(mon, &mut info) != 0 {
                work = info.rcWork;
            }
        }
        let x = work.left + (work.w() - w) / 2;
        let y = work.top + (work.h() - h) / 3;

        let style = WS_POPUP | WS_CAPTION | WS_SYSMENU;
        let mut r = rect(0, 0, w, h);
        AdjustWindowRectEx(&mut r, style, 0, 0);
        let state = Box::new(PromptState {
            updater,
            release: release.clone(),
            hit: Hit::None,
            scale,
        });
        let ptr = Box::into_raw(state);
        let title = wide(&format!("S198 按键映射 · 更新 {}", release.version));
        let hwnd = CreateWindowExW(
            0,
            cls.as_ptr(),
            title.as_ptr(),
            style,
            x,
            y,
            r.w(),
            r.h(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            inst,
            std::ptr::null_mut(),
        );
        if hwnd.is_null() {
            drop(Box::from_raw(ptr));
            log(&format!("更新提示窗口创建失败，GetLastError={}", GetLastError()));
            return;
        }
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, ptr as isize);
        let dark: i32 = 1;
        DwmSetWindowAttribute(hwnd, 20, &dark as *const i32 as *const c_void, 4);
        ShowWindow(hwnd, SW_SHOW);
        SetForegroundWindow(hwnd);
        InvalidateRect(hwnd, std::ptr::null(), 0);
    }
}