//! Minimal HTTPS GET on top of WinHTTP. Only https:// URLs are accepted.
//! Responses are capped and streamed to the caller in chunks, so neither manifest
//! parsing nor installer downloads need to hold the whole payload in memory.
//! Redirects are explicitly limited and may never downgrade HTTPS to HTTP.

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
    fn WinHttpSetOption(handle: *mut c_void, option: u32, buffer: *mut c_void, len: u32) -> i32;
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
// winhttp.h: WINHTTP_OPTION_REDIRECT_POLICY=88, WINHTTP_OPTION_MAX_HTTP_AUTOMATIC_REDIRECTS=89.
const WINHTTP_OPTION_REDIRECT_POLICY: u32 = 88;
const WINHTTP_OPTION_MAX_HTTP_AUTOMATIC_REDIRECTS: u32 = 89;
const WINHTTP_OPTION_REDIRECT_POLICY_DISALLOW_HTTPS_TO_HTTP: u32 = 1;
const MAX_REDIRECTS: u32 = 5;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Splits an https URL into (host, path+query). Returns None for anything that is
/// not https, contains whitespace/control characters or credentials, or is otherwise
/// not a plain absolute URL, so a manifest can never arrive over plaintext.
pub fn split_https(url: &str) -> Option<(String, String)> {
    if url.is_empty() || url.len() > 2048 {
        return None;
    }
    if url.chars().any(|c| c.is_whitespace() || c.is_control() || !c.is_ascii()) {
        return None;
    }
    if url.contains('\\') && !url.starts_with("https://") {
        return None;
    }
    let rest = url.strip_prefix("https://")?;
    if rest.is_empty() || rest.contains('\\') {
        return None;
    }
    let (authority, suffix) = match rest.find(|c| c == '/' || c == '?' || c == '#') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, ""),
    };
    if authority.is_empty() || authority.contains('@') {
        return None;
    }
    let (host, port) = match authority.rsplit_once(':') {
        Some((h, port)) if !h.contains(':') => {
            if port.is_empty() || port.parse::<u16>().ok().filter(|p| *p > 0).is_none() {
                return None;
            }
            (h, Some(port))
        }
        _ => (authority, None),
    };
    if host.is_empty() || host.starts_with('.') || host.ends_with('.') || host.contains("..") {
        return None;
    }
    if !host
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_') || matches!(b, b'[' | b']' | b':'))
    {
        return None;
    }
    let _ = port;
    let path = if suffix.is_empty() {
        "/".to_string()
    } else if suffix.starts_with('/') {
        suffix.to_string()
    } else {
        format!("/{}", suffix)
    };
    Some((host.to_string(), path))
}

fn port_of(url: &str) -> u16 {
    url.strip_prefix("https://")
        .and_then(|r| {
            let authority = r.split('/').next()?;
            authority.rsplit_once(':').and_then(|(h, p)| if h.contains(':') { None } else { p.parse::<u16>().ok() })
        })
        .filter(|p| *p > 0)
        .unwrap_or(443)
}

pub struct GetError {
    pub detail: String,
}

/// Performs a blocking HTTPS GET with a 10s budget and returns the body on 200.
/// The caller is responsible for running this off the UI thread.
pub fn get(url: &str, max_body: usize) -> Result<Vec<u8>, GetError> {
    let mut out = Vec::new();
    get_stream(
        url,
        max_body as u64,
        |chunk| {
            out.extend_from_slice(chunk);
            Ok(())
        },
        || false,
        |_| {},
    )?;
    Ok(out)
}

/// Streams an HTTPS GET body of at most `max_body` bytes into `sink` in small chunks.
/// `cancel` is polled between chunks; any error or cancellation is returned to the
/// caller, which owns cleanup of its partial output.
pub fn get_stream<F, C, P>(url: &str, max_body: u64, mut sink: F, cancel: C, mut progress: P) -> Result<u64, GetError>
where
    F: FnMut(&[u8]) -> Result<(), String>,
    C: Fn() -> bool,
    P: FnMut(u64),
{
    let _ = split_https(url).ok_or_else(|| GetError { detail: "不是 https 地址".into() })?;
    unsafe {
        let agent = wide("S198Keymapper");
        let session = WinHttpOpen(agent.as_ptr(), 0, std::ptr::null(), std::ptr::null(), 0);
        if session.is_null() {
            return Err(GetError { detail: "WinHTTP 初始化失败".into() });
        }
        if WinHttpSetTimeouts(session, 5000, 5000, 8000, 10000) == 0 {
            WinHttpCloseHandle(session);
            return Err(GetError { detail: "设置超时失败".into() });
        }

        let (host, path) = split_https(url).unwrap();
        let hw = wide(&host);
        let connect = WinHttpConnect(session, hw.as_ptr(), port_of(url), 0);
        if connect.is_null() {
            WinHttpCloseHandle(session);
            return Err(GetError { detail: "连接失败".into() });
        }
        let result = fetch_stream(session, connect, &path, max_body, &mut sink, &cancel, &mut progress);
        WinHttpCloseHandle(connect);
        WinHttpCloseHandle(session);
        result
    }
}

unsafe fn fetch_stream<F, C, P>(
    _session: *mut c_void,
    connect: *mut c_void,
    path: &str,
    max_body: u64,
    sink: &mut F,
    cancel: &C,
    progress: &mut P,
) -> Result<u64, GetError>
where
    F: FnMut(&[u8]) -> Result<(), String>,
    C: Fn() -> bool,
    P: FnMut(u64),
{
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
        return Err(GetError { detail: "创建请求失败".into() });
    }
    let result = (|| {
        let policy: u32 = WINHTTP_OPTION_REDIRECT_POLICY_DISALLOW_HTTPS_TO_HTTP;
        if WinHttpSetOption(
            req,
            WINHTTP_OPTION_REDIRECT_POLICY,
            &policy as *const u32 as *mut c_void,
            std::mem::size_of::<u32>() as u32,
        ) == 0
        {
            return Err(GetError { detail: "无法设置 HTTPS 重定向策略".into() });
        }
        let max_redirects: u32 = MAX_REDIRECTS;
        if WinHttpSetOption(
            req,
            WINHTTP_OPTION_MAX_HTTP_AUTOMATIC_REDIRECTS,
            &max_redirects as *const u32 as *mut c_void,
            std::mem::size_of::<u32>() as u32,
        ) == 0
        {
            return Err(GetError { detail: "无法设置重定向次数上限".into() });
        }
        if cancel() {
            return Err(GetError { detail: "已取消".into() });
        }
        if WinHttpSendRequest(req, std::ptr::null(), 0, std::ptr::null_mut(), 0, 0, 0) == 0 {
            return Err(GetError { detail: "发送请求失败".into() });
        }
        if WinHttpReceiveResponse(req, std::ptr::null_mut()) == 0 {
            return Err(GetError { detail: "接收响应失败".into() });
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
            return Err(GetError { detail: "读取状态码失败".into() });
        }
        if code != 200 {
            return Err(GetError { detail: format!("HTTP {}", code) });
        }
        let mut buf = vec![0u8; 16 * 1024];
        let mut total: u64 = 0;
        loop {
            if cancel() {
                return Err(GetError { detail: "已取消".into() });
            }
            let mut read: u32 = 0;
            if WinHttpReadData(req, buf.as_mut_ptr() as *mut c_void, buf.len() as u32, &mut read) == 0 {
                return Err(GetError { detail: "下载中断".into() });
            }
            if read == 0 {
                break;
            }
            let n = read as usize;
            total = total.saturating_add(n as u64);
            if total > max_body {
                return Err(GetError { detail: "响应超过大小上限".into() });
            }
            sink(&buf[..n]).map_err(|detail| GetError { detail })?;
            progress(total);
        }
        if cancel() {
            return Err(GetError { detail: "已取消".into() });
        }
        Ok(total)
    })();
    WinHttpCloseHandle(req);
    result
}
