#![forbid(unsafe_code)]

pub mod color;
pub mod draw;
pub mod font;
pub mod print;
pub mod test_harness;
pub mod toml;
pub mod types;
pub mod ui;

pub use color::*;
pub use types::*;
pub use ui::{Ui, UiFrame};

use std::sync::OnceLock;
use std::time::Instant;

pub const VERSION_MAJOR: u32 = 0;
pub const VERSION_MINOR: u32 = 5;
pub const VERSION_PATCH: u32 = 0;
pub const VERSION_STR: &str = "0.5.0";

pub fn version_string() -> &'static str {
    VERSION_STR
}

pub fn now_ms() -> i64 {
    static EPOCH: OnceLock<Instant> = OnceLock::new();
    let start = EPOCH.get_or_init(Instant::now);
    let ms = start.elapsed().as_millis();
    if ms > i64::MAX as u128 {
        i64::MAX
    } else {
        ms as i64
    }
}

#[inline(always)]
fn hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

pub fn decode_uri(raw: &str) -> Option<String> {
    let bytes = raw.as_bytes();
    let mut start = 0usize;
    let mut end = bytes.len();
    while start < end && bytes[start].is_ascii_whitespace() {
        start += 1;
    }
    while end > start && bytes[end - 1].is_ascii_whitespace() {
        end -= 1;
    }
    let trimmed = &bytes[start..end];
    if trimmed.is_empty() || trimmed == b"-" {
        return None;
    }

    let is_uri = trimmed.starts_with(b"file://");
    let mut p = if is_uri {
        let rest = &trimmed[7..];
        let rest = if rest.starts_with(b"localhost/") {
            &rest[9..]
        } else {
            rest
        };
        if !rest.starts_with(b"/") {
            return None;
        }
        rest
    } else {
        trimmed
    };

    let mut out = Vec::with_capacity(p.len());
    while !p.is_empty() {
        if is_uri && p[0] == b'%' {
            if p.len() < 3 {
                return None;
            }
            let hi = hex_nibble(p[1])?;
            let lo = hex_nibble(p[2])?;
            let ch = (hi << 4) | lo;
            if ch == 0 {
                return None;
            }
            out.push(ch);
            p = &p[3..];
        } else {
            if p[0] == 0 {
                return None;
            }
            out.push(p[0]);
            p = &p[1..];
        }
    }

    while out.len() > 1 && *out.last().unwrap_or(&0) == b'/' {
        out.pop();
    }
    if out.is_empty() {
        return None;
    }
    String::from_utf8(out).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decode_uri_strict_inv_6_3() {
        assert_eq!(decode_uri("file:///tmp/hello%20world.txt").as_deref(), Some("/tmp/hello world.txt"));
        assert_eq!(decode_uri("  file://localhost/tmp/a%2Fb/  ").as_deref(), Some("/tmp/a/b"));
        assert_eq!(decode_uri("file:///").as_deref(), Some("/"));
        assert_eq!(decode_uri("/plain/path/file.pdf").as_deref(), Some("/plain/path/file.pdf"));
        assert_eq!(decode_uri(""), None);
        assert_eq!(decode_uri("   "), None);
        assert_eq!(decode_uri("-"), None);
        assert_eq!(decode_uri("file://remote/path"), None);
        assert_eq!(decode_uri("file:///tmp/a%00b"), None);
        assert_eq!(decode_uri("/tmp/a\0b"), None);
        assert_eq!(decode_uri("file:///tmp/bad%2"), None);
        assert_eq!(decode_uri("file:///tmp/bad%"), None);
        assert_eq!(decode_uri("file:///tmp/bad%ZZ"), None);
        assert_eq!(decode_uri("file:///tmp/bad%FF"), None);
    }
}
