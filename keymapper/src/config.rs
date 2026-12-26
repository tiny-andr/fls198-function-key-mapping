//! Configuration model: per-key actions, dependency-free JSON load/save.
//!
//! File format (compatible with the prototype):
//! ```json
//! { "P1": { "action": "combo",  "keys": ["LCONTROL","LWIN","LMENU"] },
//!   "P2": { "action": "launch", "program": "C:\\x.bat", "args": "" },
//!   "P3": { "action": "open",   "target": "https://example.com" },
//!   "P4": { "action": "none" } }
//! ```

pub const KEY_NAMES: [&str; 5] = ["P1", "P2", "P3", "P4", "P5"];
pub const KEY_CODES: [u32; 5] = [488, 489, 490, 491, 492];

#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    None,
    Combo(Vec<u16>),
    Launch { program: String, args: String },
    Open(String),
}

impl Action {
    /// One-line summary shown in the list (the large text on a flip cell).
    pub fn summary(&self) -> String {
        match self {
            Action::None => "未绑定".into(),
            Action::Combo(vks) => {
                if vks.is_empty() {
                    "未绑定".into()
                } else {
                    combo_label(vks)
                }
            }
            Action::Launch { program, .. } => {
                let base = program.rsplit(['\\', '/']).next().unwrap_or(program);
                if base.is_empty() {
                    "启动程序".into()
                } else {
                    base.to_string()
                }
            }
            Action::Open(t) => {
                if t.is_empty() {
                    "打开".into()
                } else {
                    t.clone()
                }
            }
        }
    }

    /// Short category label rendered above the summary.
    pub fn kind_label(&self) -> &'static str {
        match self {
            Action::None => "无动作",
            Action::Combo(_) => "组合键",
            Action::Launch { .. } => "启动程序",
            Action::Open(_) => "打开",
        }
    }

}

pub fn combo_label(vks: &[u16]) -> String {
    display_combo(vks)
}

pub fn display_combo(vks: &[u16]) -> String {
    vks.iter()
        .map(|vk| match *vk {
            0xA2 | 0xA3 => "Ctrl".to_string(),
            0xA4 | 0xA5 => "Alt".to_string(),
            0xA0 | 0xA1 => "Shift".to_string(),
            0x5B | 0x5C => "Win".to_string(),
            v => short_name(v),
        })
        .collect::<Vec<_>>()
        .join(" + ")
}

pub fn combo_text(vks: &[u16]) -> String {
    vks.iter()
        .map(|vk| short_name(*vk))
        .collect::<Vec<_>>()
        .join("+")
}

pub fn short_name(vk: u16) -> String {
    match vk {
        0xA2 => "LCTRL".into(),
        0xA3 => "RCTRL".into(),
        0xA4 => "LALT".into(),
        0xA5 => "RALT".into(),
        0xA0 => "LSHIFT".into(),
        0xA1 => "RSHIFT".into(),
        0x5B => "LWIN".into(),
        0x5C => "RWIN".into(),
        0x0D => "ENTER".into(),
        0x1B => "ESC".into(),
        0x09 => "TAB".into(),
        0x20 => "SPACE".into(),
        0x08 => "BKSP".into(),
        0x2E => "DEL".into(),
        0x2D => "INS".into(),
        0x24 => "HOME".into(),
        0x23 => "END".into(),
        0x21 => "PGUP".into(),
        0x22 => "PGDN".into(),
        0x26 => "UP".into(),
        0x28 => "DOWN".into(),
        0x25 => "LEFT".into(),
        0x27 => "RIGHT".into(),
        0x2C => "PRTSC".into(),
        0x13 => "PAUSE".into(),
        0x14 => "CAPS".into(),
        0x90 => "NUMLK".into(),
        0x91 => "SCRLK".into(),
        0x5D => "APPS".into(),
        0x2A => "PRTSC".into(),
        0x70..=0x87 => format!("F{}", vk - 0x6F),
        v if (b'0' as u16..=b'9' as u16).contains(&v) => ((v as u8) as char).to_string(),
        v if (b'A' as u16..=b'Z' as u16).contains(&v) => ((v as u8) as char).to_string(),
        v => format!("0x{:02X}", v),
    }
}

pub fn key_name_to_vk(name: &str) -> Option<u16> {
    let n = name.trim().to_uppercase();
    let vk = match n.as_str() {
        "CTRL" | "CONTROL" | "LCTRL" | "LCONTROL" | "LEFTCTRL" => 0xA2,
        "RCTRL" | "RCONTROL" | "RIGHTCTRL" => 0xA3,
        "ALT" | "MENU" | "LALT" | "LMENU" | "LEFTALT" => 0xA4,
        "RALT" | "RMENU" | "RIGHTALT" => 0xA5,
        "SHIFT" | "LSHIFT" | "LEFTSHIFT" => 0xA0,
        "RSHIFT" | "RIGHTSHIFT" => 0xA1,
        "WIN" | "LWIN" | "WINDOWS" | "LEFTWIN" => 0x5B,
        "RWIN" | "RIGHTWIN" => 0x5C,
        "ENTER" | "RETURN" => 0x0D,
        "ESC" | "ESCAPE" => 0x1B,
        "TAB" => 0x09,
        "SPACE" => 0x20,
        "BACKSPACE" | "BKSP" | "BACK" => 0x08,
        "DELETE" | "DEL" => 0x2E,
        "INSERT" | "INS" => 0x2D,
        "HOME" => 0x24,
        "END" => 0x23,
        "PAGEUP" | "PGUP" => 0x21,
        "PAGEDOWN" | "PGDN" => 0x22,
        "UP" => 0x26,
        "DOWN" => 0x28,
        "LEFT" => 0x25,
        "RIGHT" => 0x27,
        "PRINTSCREEN" | "PRTSC" => 0x2C,
        "PAUSE" => 0x13,
        "CAPSLOCK" | "CAPS" => 0x14,
        "NUMLOCK" | "NUMLK" => 0x90,
        "SCROLLLOCK" | "SCRLK" => 0x91,
        "APPS" | "MENUKEY" | "CONTEXTMENU" => 0x5D,
        _ => {
            if n.len() == 1 {
                let c = n.as_bytes()[0].to_ascii_uppercase();
                if c.is_ascii_uppercase() || c.is_ascii_digit() {
                    c as u16
                } else {
                    return None;
                }
            } else if let Some(rest) = n.strip_prefix('F') {
                let num: u16 = rest.parse().ok()?;
                if (1..=24).contains(&num) {
                    0x70 + num - 1
                } else {
                    return None;
                }
            } else if let Some(hex) = n.strip_prefix("0X") {
                u16::from_str_radix(hex, 16).ok()?
            } else {
                return None;
            }
        }
    };
    Some(vk)
}

pub fn parse_combo(text: &str) -> Option<Vec<u16>> {
    let mut out: Vec<u16> = Vec::new();
    for part in text.split('+') {
        if part.trim().is_empty() {
            continue;
        }
        let vk = key_name_to_vk(part)?;
        if !out.contains(&vk) {
            out.push(vk);
        }
    }
    if out.is_empty() {
        None
    } else {
        Some(out)
    }
}

#[derive(Clone, Debug)]
pub struct Config {
    pub actions: [Action; 5],
}

impl Config {
    pub fn default_config() -> Self {
        Config {
            actions: [
                Action::Combo(vec![0xA2, 0x5B, 0xA4]),
                Action::None,
                Action::None,
                Action::None,
                Action::None,
            ],
        }
    }
}

// --------------------------------------------------------------------- JSON

#[derive(Debug, Clone)]
pub enum Json {
    Null,
    Bool(#[allow(dead_code)] bool),
    Num(f64),
    Str(String),
    Arr(Vec<Json>),
    Obj(Vec<(String, Json)>),
}

impl Json {
    pub fn get(&self, key: &str) -> Option<&Json> {
        match self {
            Json::Obj(m) => m.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Json::Str(s) => Some(s),
            _ => None,
        }
    }
    pub fn as_num(&self) -> Option<f64> {
        match self {
            Json::Num(n) => Some(*n),
            _ => None,
        }
    }
    pub fn as_arr(&self) -> Option<&[Json]> {
        match self {
            Json::Arr(a) => Some(a),
            _ => None,
        }
    }
}

pub fn parse_json(text: &str) -> Option<Json> {
    let mut p = Parser::new(text);
    let v = p.value()?;
    p.ws();
    if p.i != p.b.len() {
        return None;
    }
    Some(v)
}

struct Parser<'a> {
    b: &'a [u8],
    i: usize,
}

impl<'a> Parser<'a> {
    fn new(s: &'a str) -> Self {
        Parser { b: s.as_bytes(), i: 0 }
    }
    fn ws(&mut self) {
        while self.i < self.b.len() && matches!(self.b[self.i], b' ' | b'\t' | b'\r' | b'\n') {
            self.i += 1;
        }
    }
    fn value(&mut self) -> Option<Json> {
        self.ws();
        match *self.b.get(self.i)? {
            b'{' => self.object(),
            b'[' => self.array(),
            b'"' => self.string().map(Json::Str),
            b't' => {
                self.expect(b"true")?;
                Some(Json::Bool(true))
            }
            b'f' => {
                self.expect(b"false")?;
                Some(Json::Bool(false))
            }
            b'n' => {
                self.expect(b"null")?;
                Some(Json::Null)
            }
            _ => self.number(),
        }
    }
    fn expect(&mut self, lit: &[u8]) -> Option<()> {
        if self.b.len() >= self.i + lit.len() && &self.b[self.i..self.i + lit.len()] == lit {
            self.i += lit.len();
            Some(())
        } else {
            None
        }
    }
    fn number(&mut self) -> Option<Json> {
        let start = self.i;
        while self.i < self.b.len() && matches!(self.b[self.i], b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9') {
            self.i += 1;
        }
        std::str::from_utf8(&self.b[start..self.i]).ok()?.parse::<f64>().ok().map(Json::Num)
    }
    fn string(&mut self) -> Option<String> {
        if *self.b.get(self.i)? != b'"' {
            return None;
        }
        self.i += 1;
        let mut out = String::new();
        while self.i < self.b.len() {
            let c = self.b[self.i];
            self.i += 1;
            match c {
                b'"' => return Some(out),
                b'\\' => {
                    let e = *self.b.get(self.i)?;
                    self.i += 1;
                    match e {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'b' => out.push('\u{8}'),
                        b'f' => out.push('\u{c}'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => {
                            let hex = std::str::from_utf8(self.b.get(self.i..self.i + 4)?).ok()?;
                            let cp = u32::from_str_radix(hex, 16).ok()?;
                            self.i += 4;
                            if (0xD800..0xDC00).contains(&cp)
                                && self.b.get(self.i) == Some(&b'\\')
                                && self.b.get(self.i + 1) == Some(&b'u')
                            {
                                let hex2 = std::str::from_utf8(self.b.get(self.i + 2..self.i + 6)?).ok()?;
                                let lo = u32::from_str_radix(hex2, 16).ok()?;
                                self.i += 6;
                                let c = 0x10000 + ((cp - 0xD800) << 10) + (lo - 0xDC00);
                                out.push(char::from_u32(c)?);
                            } else {
                                out.push(char::from_u32(cp)?);
                            }
                        }
                        _ => return None,
                    }
                }
                _ => {
                    let start = self.i - 1;
                    let len = if c < 0x80 {
                        1
                    } else if c >> 5 == 0b110 {
                        2
                    } else if c >> 4 == 0b1110 {
                        3
                    } else {
                        4
                    };
                    let end = start + len;
                    let s = std::str::from_utf8(self.b.get(start..end)?).ok()?;
                    out.push_str(s);
                    self.i = end;
                }
            }
        }
        None
    }
    fn array(&mut self) -> Option<Json> {
        self.i += 1;
        let mut arr = Vec::new();
        loop {
            self.ws();
            if *self.b.get(self.i)? == b']' {
                self.i += 1;
                return Some(Json::Arr(arr));
            }
            arr.push(self.value()?);
            self.ws();
            match *self.b.get(self.i)? {
                b',' => self.i += 1,
                b']' => {
                    self.i += 1;
                    return Some(Json::Arr(arr));
                }
                _ => return None,
            }
        }
    }
    fn object(&mut self) -> Option<Json> {
        self.i += 1;
        let mut map: Vec<(String, Json)> = Vec::new();
        loop {
            self.ws();
            if *self.b.get(self.i)? == b'}' {
                self.i += 1;
                return Some(Json::Obj(map));
            }
            let key = self.string()?;
            self.ws();
            if *self.b.get(self.i)? != b':' {
                return None;
            }
            self.i += 1;
            let val = self.value()?;
            map.push((key, val));
            self.ws();
            match *self.b.get(self.i)? {
                b',' => self.i += 1,
                b'}' => {
                    self.i += 1;
                    return Some(Json::Obj(map));
                }
                _ => return None,
            }
        }
    }
}

fn action_from_json(v: &Json) -> Action {
    let kind = v.get("action").and_then(|x| x.as_str()).unwrap_or("none").to_lowercase();
    match kind.as_str() {
        "combo" | "keys" => {
            let keys = match v.get("keys") {
                Some(Json::Arr(a)) => a
                    .iter()
                    .filter_map(|x| x.as_str().and_then(key_name_to_vk))
                    .collect::<Vec<u16>>(),
                Some(Json::Str(s)) => parse_combo(s).unwrap_or_default(),
                _ => Vec::new(),
            };
            if keys.is_empty() {
                Action::None
            } else {
                Action::Combo(keys)
            }
        }
        "launch" | "program" => {
            let program = v
                .get("program")
                .and_then(|x| x.as_str())
                .or_else(|| v.get("path").and_then(|x| x.as_str()))
                .unwrap_or("")
                .to_string();
            if program.is_empty() {
                return Action::None;
            }
            let args = v.get("args").and_then(|x| x.as_str()).unwrap_or("").to_string();
            Action::Launch { program, args }
        }
        "open" | "url" => {
            let target = v
                .get("target")
                .and_then(|x| x.as_str())
                .or_else(|| v.get("path").and_then(|x| x.as_str()))
                .unwrap_or("")
                .to_string();
            if target.is_empty() {
                Action::None
            } else {
                Action::Open(target)
            }
        }
        _ => Action::None,
    }
}

fn json_escape(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

impl Config {
    pub fn parse(text: &str) -> Option<Self> {
        let mut p = Parser::new(text);
        let root = p.value()?;
        if !matches!(root, Json::Obj(_)) {
            return None;
        }
        let mut cfg = Config { actions: std::array::from_fn(|_| Action::None) };
        for (i, name) in KEY_NAMES.iter().enumerate() {
            if let Some(v) = root.get(name) {
                cfg.actions[i] = action_from_json(v);
            }
        }
        Some(cfg)
    }

    pub fn to_json(&self) -> String {
        let mut out = String::from("{\n");
        for (i, name) in KEY_NAMES.iter().enumerate() {
            out.push_str(&format!("  \"{}\": {}", name, action_json(&self.actions[i])));
            out.push_str(if i < KEY_NAMES.len() - 1 { ",\n" } else { "\n" });
        }
        out.push_str("}\n");
        out
    }
}

fn action_json(a: &Action) -> String {
    match a {
        Action::None => "{ \"action\": \"none\" }".into(),
        Action::Combo(vks) => {
            let keys: Vec<String> = vks.iter().map(|vk| format!("\"{}\"", short_name(*vk))).collect();
            format!("{{ \"action\": \"combo\", \"keys\": [{}] }}", keys.join(", "))
        }
        Action::Launch { program, args } => format!(
            "{{ \"action\": \"launch\", \"program\": \"{}\", \"args\": \"{}\" }}",
            json_escape(program),
            json_escape(args)
        ),
        Action::Open(t) => format!("{{ \"action\": \"open\", \"target\": \"{}\" }}", json_escape(t)),
    }
}

// ------------------------------------------------------------------ storage

static APP_DIR: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();
static CONFIG_DIR: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();

/// Program directory: the folder holding the exe. Only shipped files live here;
/// mutable state is never written next to the exe, even when that folder is writable
/// or the process is elevated (for example installer's `--install-service` step).
pub fn app_dir() -> std::path::PathBuf {
    APP_DIR
        .get_or_init(|| {
            std::env::current_exe()
                .ok()
                .and_then(|p| p.parent().map(|d| d.to_path_buf()))
                .unwrap_or_else(|| std::path::PathBuf::from("."))
        })
        .clone()
}

fn user_data_dir(env_name: &str, fallback_name: &str) -> std::path::PathBuf {
    let base = std::env::var_os(env_name)
        .filter(|v| !v.is_empty())
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join(fallback_name));
    let d = base.join("S198Keymapper");
    let _ = std::fs::create_dir_all(&d);
    d
}

/// Config, preferences, update staging and service result files all live in
/// `%APPDATA%\S198Keymapper`, independent of where the exe is or whether it is elevated.
pub fn config_dir() -> std::path::PathBuf {
    CONFIG_DIR
        .get_or_init(|| user_data_dir("APPDATA", "s198-keymapper-roaming"))
        .clone()
}

pub fn config_path() -> std::path::PathBuf {
    config_dir().join("config.json")
}

/// Logs always live in `%LOCALAPPDATA%\S198Keymapper`, never in the installation folder.
pub fn log_path() -> std::path::PathBuf {
    user_data_dir("LOCALAPPDATA", "s198-keymapper-local").join("keymapper.log")
}

/// Imports data written by old portable versions next to the exe. The copy is only
/// removed after it was written and read back byte-for-byte. Old disposable artifacts
/// (`service-install.result`, log, update staging) are also cleaned from the program
/// folder when permissions allow; nothing here runs in the elevated service helper.
pub fn migrate_legacy_data() {
    let app = app_dir();
    let target = config_dir();
    for name in ["config.json", "update.json"] {
        let src = app.join(name);
        let dst = target.join(name);
        if src == dst || !src.is_file() {
            continue;
        }
        let Ok(bytes) = std::fs::read(&src) else { continue };
        if !dst.exists() {
            let tmp = dst.with_extension("legacy.tmp");
            if std::fs::write(&tmp, &bytes).is_err() {
                let _ = std::fs::remove_file(&tmp);
                continue;
            }
            if std::fs::rename(&tmp, &dst).is_err() {
                let _ = std::fs::remove_file(&tmp);
                continue;
            }
            crate::win::log(&format!("已把旧版 {} 迁移到用户目录", name));
        }
        if std::fs::read(&dst).ok().as_deref() == Some(bytes.as_slice()) {
            let _ = std::fs::remove_file(&src);
        }
    }
    let active_log = log_path();
    for name in ["service-install.result", ".write-test"] {
        let legacy = app.join(name);
        // If the exe itself lives in the new user-data folder, that file is current-state,
        // not a legacy artifact: never delete it here.
        if legacy != target.join(name) && legacy.is_file() {
            let _ = std::fs::remove_file(legacy);
        }
    }
    let legacy_log = app.join("keymapper.log");
    if legacy_log != active_log && legacy_log.is_file() {
        let _ = std::fs::remove_file(legacy_log);
    }
    let legacy_updates = app.join("updates");
    if legacy_updates != target.join("updates") && legacy_updates.is_dir() {
        let _ = std::fs::remove_dir_all(legacy_updates);
    }
}

pub fn load() -> Config {
    let path = config_path();
    match std::fs::read_to_string(&path) {
        Ok(text) => Config::parse(&text).unwrap_or_else(|| {
            crate::win::log("配置文件无法解析，已改用默认配置");
            Config::default_config()
        }),
        Err(_) => {
            let cfg = Config::default_config();
            let _ = save(&cfg);
            cfg
        }
    }
}

pub fn save(cfg: &Config) -> std::io::Result<()> {
    let path = config_path();
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, cfg.to_json().as_bytes())?;
    std::fs::rename(&tmp, &path).or_else(|_| {
        std::fs::write(&path, cfg.to_json().as_bytes())?;
        std::fs::remove_file(&tmp).ok();
        Ok(())
    })
}
