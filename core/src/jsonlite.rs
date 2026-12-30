//! Minimal JSON helpers (port of mojo `jsonlite.mojo`).

pub fn escape(s: &str) -> String {
    let mut out = String::new();
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out
}

fn field_start(body: &str, name: &str) -> Option<usize> {
    let key = format!("\"{name}\"");
    let at = body.find(&key)?;
    let bytes = body.as_bytes();
    let mut i = at + key.len();
    while i < bytes.len() && (bytes[i] == b' ' || bytes[i] == b'\n') {
        i += 1;
    }
    if i >= bytes.len() || bytes[i] != b':' {
        return None;
    }
    i += 1;
    while i < bytes.len() && (bytes[i] == b' ' || bytes[i] == b'\n') {
        i += 1;
    }
    Some(i)
}

pub fn string_field(body: &str, name: &str) -> String {
    let Some(mut i) = field_start(body, name) else {
        return String::new();
    };
    let bytes = body.as_bytes();
    if i >= bytes.len() || bytes[i] != b'"' {
        return String::new();
    }
    i += 1;
    let mut out = Vec::new();
    while i < bytes.len() {
        let c = bytes[i];
        if c == b'\\' && i + 1 < bytes.len() {
            let d = bytes[i + 1];
            match d {
                b'n' => out.push(b'\n'),
                b't' => out.push(b'\t'),
                b'r' => out.push(b'\r'),
                b'u' if i + 5 < bytes.len() => {
                    let hex = std::str::from_utf8(&bytes[i + 2..i + 6]).unwrap_or("");
                    if let Ok(code) = u32::from_str_radix(hex, 16) {
                        if let Some(ch) = char::from_u32(code) {
                            out.extend(ch.encode_utf8(&mut [0; 4]).bytes());
                        }
                    }
                    i += 6;
                    continue;
                }
                _ => out.push(d),
            }
            i += 2;
            continue;
        }
        if c == b'"' {
            break;
        }
        out.push(c);
        i += 1;
    }
    String::from_utf8(out).unwrap_or_default()
}

pub fn bool_field(body: &str, name: &str, default: bool) -> bool {
    let Some(i) = field_start(body, name) else {
        return default;
    };
    if body[i..].starts_with("true") {
        return true;
    }
    if body[i..].starts_with("false") {
        return false;
    }
    default
}