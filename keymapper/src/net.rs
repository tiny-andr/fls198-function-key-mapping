//! Minimal HTTPS GET on top of WinHTTP. Only https:// URLs are accepted, and the
//! response body is capped so a malformed or hostile endpoint cannot exhaust memory.

use std::ffi::c_void;

#[link(name = "winhttp")]
extern "system" {
    fn WinHttpOpen(agent: *const u16, access: u32, proxy: *const u16, bypass: *const u16, flags: u32) -> *mut c_void;
    fn WinHttpConnect(session: *mut c_void, host: *const u16, port: u16, reserved: u32) -> *mut c_void;
    fn WinHttpOpenRequest(
        connect: *mut c_void,
        verb: *const u16,
        path: *const u16,
        version: *const u16,
        referrer: *const u16,
        types: *const *const u16,
        flags: u32,
    ) -> *mut c_void;
    fn WinHttpSendRequest(
        request: *mut c_void,
        headers: *const u16,
        hlen: u32,
        optional: *mut c_void,
        optlen: u32,
        total: u32,
        context: usize,
    ) -> i32;
    fn WinHttpReceiveResponse(request: *mut c_void, reserved: *mut c_void) -> i32;
    fn WinHttpQueryHeaders(
        request: *mut c_void,
        info: u32,
        name: *const u16,
        buf: *mut c_void,
        len: *mut u32,
        index: *mut u32,
    ) -> i32;
    fn WinHttpReadData(request: *mut c_void, buf: *mut c_void, len: u32, read: *mut u32) -> i32;
    fn WinHttpCloseHandle(handle: *mut c_void) -> i32;
    fn WinHttpSetTimeouts(session: *mut c_void, resolve: i32, connect: i32, send: i32, receive: i32) -> i32;
}

const WINHTTP_FLAG_SECURE: u32 = 0x0080_0000;
const WINHTTP_QUERY_STATUS_CODE: u32 = 19;
const WINHTTP_QUERY_FLAG_NUMBER: u32 = 0x2000_0000;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Splits an https URL into (host, path+query). Returns None for anything that is
/// not https, so a manifest can never arrive over plaintext or a non-HTTP scheme.
pub fn split_https(url: &str) -> Option<(String, String)> {
    let rest = url.strip_prefix("https://")?;
    if rest.is_empty() || rest.contains(' ') {
        return None;
    }
    let (host, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };
    if host.is_empty() || host.contains('@') {
        return None;
    }
    let host = match host.rsplit_once(':') {
        Some((h, port)) if !h.contains(':') => {
            if port.parse::<u16>().is_err() {
                return None;
            }
            h.to_string()
        }
        _ => host.to_string(),
    };
    if host.is_empty() {
        return None;
    }
    Some((host, path.to_string()))
}

fn port_of(url: &str) -> u16 {
    url.strip_prefix("https://")
        .and_then(|r| {
            let host = r.split('/').next()?;
            host.rsplit_once(':').and_then(|(_, p)| p.parse::<u16>().ok())
        })
        .unwrap_or(443)
}

pub struct GetError {
    pub status: u32,
    pub detail: String,
}

/// Performs a blocking HTTPS GET with a 10s budget and returns the body on 200.
/// The caller is responsible for running this off the UI thread.
pub fn get(url: &str, max_body: usize) -> Result<Vec<u8>, GetError> {
    let (_host, _path) = split_https(url).ok_or(GetError { status: 0, detail: "不是 https 地址".into() })?;
    unsafe {
        let agent = wide("S198Keymapper");
        let session = WinHttpOpen(agent.as_ptr(), 0, std::ptr::null(), std::ptr::null(), 0);
        if session.is_null() {
            return Err(GetError { status: 0, detail: "WinHTTP 初始化失败".into() });
        }
        let fail = |session: *mut c_void, detail: String| {
            WinHttpCloseHandle(session);
            GetError { status: 0, detail }
        };
        if WinHttpSetTimeouts(session, 5000, 5000, 8000, 10000) == 0 {
            return Err(fail(session, "设置超时失败".into()));
        }

        let (host, path) = split_https(url).unwrap();
        let hw = wide(&host);
        let connect = WinHttpConnect(session, hw.as_ptr(), port_of(url), 0);
        if connect.is_null() {
            return Err(fail(session, "连接失败".into()));
        }

        match fetch(session, connect, &path, max_body) {
            Ok(body) => {
                WinHttpCloseHandle(connect);
                WinHttpCloseHandle(session);
                Ok(body)
            }
            Err(e) => {
                WinHttpCloseHandle(connect);
                WinHttpCloseHandle(session);
                Err(e)
            }
        }
    }
}

unsafe fn fetch(session: *mut c_void, connect: *mut c_void, path: &str, max_body: usize) -> Result<Vec<u8>, GetError> {
    let verb = wide("GET");
    let pw = wide(path);
    let req = WinHttpOpenRequest(
        connect,
        verb.as_ptr(),
        pw.as_ptr(),
        std::ptr::null(),
        std::ptr::null(),
        std::ptr::null(),
        WINHTTP_FLAG_SECURE,
    );
    if req.is_null() {
        return Err(GetError { status: 0, detail: "创建请求失败".into() });
    }
    let result = (|| {
        if WinHttpSendRequest(req, std::ptr::null(), 0, std::ptr::null_mut(), 0, 0, 0) == 0 {
            return Err(GetError { status: 0, detail: "发送请求失败".into() });
        }
        if WinHttpReceiveResponse(req, std::ptr::null_mut()) == 0 {
            return Err(GetError { status: 0, detail: "接收响应失败".into() });
        }
        let mut code: u32 = 0;
        let mut len: u32 = 4;
        let mut idx: u32 = 0;
        let ok = WinHttpQueryHeaders(
            req,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            std::ptr::null(),
            &mut code as *mut u32 as *mut c_void,
            &mut len,
            &mut idx,
        );
        if ok == 0 {
            return Err(GetError { status: 0, detail: "读取状态码失败".into() });
        }
        if code != 200 {
            return Err(GetError { status: code, detail: format!("HTTP {}", code) });
        }
        let mut out: Vec<u8> = Vec::new();
        loop {
            let mut buf = vec![0u8; 16 * 1024];
            let mut read: u32 = 0;
            if WinHttpReadData(req, buf.as_mut_ptr() as *mut c_void, buf.len() as u32, &mut read) == 0 {
                return Err(GetError { status: code, detail: "下载中断".into() });
            }
            if read == 0 {
                break;
            }
            if out.len() + read as usize > max_body {
                return Err(GetError { status: code, detail: "响应超过大小上限".into() });
            }
            out.extend_from_slice(&buf[..read as usize]);
        }
        Ok(out)
    })();
    let _ = session;
    WinHttpCloseHandle(req);
    result
}