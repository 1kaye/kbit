use std::fs::{self, File, OpenOptions};
use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};

const TOML_MAX_BYTES: usize = 1024 * 1024;
const MAX_PATH_BYTES: usize = 4096;

const LO_U64: u64 = 0x0101_0101_0101_0101;
const HI_U64: u64 = 0x8080_8080_8080_8080;

const WS_LUT: [u8; 256] = {
    let mut t = [0u8; 256];
    t[b' ' as usize] = 1;
    t[b'\t' as usize] = 1;
    t[b'\r' as usize] = 1;
    t[0x0b] = 1;
    t[0x0c] = 1;
    t
};

const HEX_LUT: [u8; 256] = {
    let mut t = [0xFFu8; 256];
    let mut i = 0usize;
    while i < 10 {
        t[b'0' as usize + i] = i as u8;
        i += 1;
    }
    let mut j = 0usize;
    while j < 6 {
        t[b'a' as usize + j] = (10 + j) as u8;
        t[b'A' as usize + j] = (10 + j) as u8;
        j += 1;
    }
    t
};

#[inline(always)]
fn is_ws(b: u8) -> bool {
    WS_LUT[b as usize] != 0
}

#[inline(always)]
fn skip_ws(bytes: &[u8], mut i: usize, end: usize) -> usize {
    while i < end && is_ws(bytes[i]) {
        i += 1;
    }
    i
}

#[inline(always)]
fn trim_ws(bytes: &[u8], start: usize, mut end: usize) -> usize {
    while end > start && is_ws(bytes[end - 1]) {
        end -= 1;
    }
    end
}

#[inline(always)]
fn has_zero_byte(x: u64) -> u64 {
    x.wrapping_sub(LO_U64) & !x & HI_U64
}

#[inline(always)]
fn first_match_offset(mask: u64) -> usize {
    #[cfg(target_endian = "little")]
    {
        (mask.trailing_zeros() >> 3) as usize
    }
    #[cfg(target_endian = "big")]
    {
        (mask.leading_zeros() >> 3) as usize
    }
}

#[inline(always)]
fn find_byte(bytes: &[u8], start: usize, needle: u8) -> Option<usize> {
    let slice = &bytes[start..];
    let pat = LO_U64 * (needle as u64);
    let mut off = 0;
    let (chunks, rem) = slice.as_chunks::<8>();
    for c in chunks {
        let word = u64::from_ne_bytes(*c);
        let m = has_zero_byte(word ^ pat);
        if m != 0 {
            return Some(start + off + first_match_offset(m));
        }
        off += 8;
    }
    for (j, &b) in rem.iter().enumerate() {
        if b == needle {
            return Some(start + off + j);
        }
    }
    None
}

#[inline(always)]
fn find_any2(bytes: &[u8], start: usize, a: u8, b: u8) -> Option<usize> {
    let slice = &bytes[start..];
    let pa = LO_U64 * (a as u64);
    let pb = LO_U64 * (b as u64);
    let mut off = 0;
    let (chunks, rem) = slice.as_chunks::<8>();
    for c in chunks {
        let word = u64::from_ne_bytes(*c);
        let m = has_zero_byte(word ^ pa) | has_zero_byte(word ^ pb);
        if m != 0 {
            return Some(start + off + first_match_offset(m));
        }
        off += 8;
    }
    for (j, &x) in rem.iter().enumerate() {
        if x == a || x == b {
            return Some(start + off + j);
        }
    }
    None
}

#[inline(always)]
fn find_any3(bytes: &[u8], start: usize, a: u8, b: u8, c: u8) -> Option<usize> {
    let slice = &bytes[start..];
    let pa = LO_U64 * (a as u64);
    let pb = LO_U64 * (b as u64);
    let pc = LO_U64 * (c as u64);
    let mut off = 0;
    let (chunks, rem) = slice.as_chunks::<8>();
    for ch in chunks {
        let word = u64::from_ne_bytes(*ch);
        let m = has_zero_byte(word ^ pa) | has_zero_byte(word ^ pb) | has_zero_byte(word ^ pc);
        if m != 0 {
            return Some(start + off + first_match_offset(m));
        }
        off += 8;
    }
    for (j, &x) in rem.iter().enumerate() {
        if x == a || x == b || x == c {
            return Some(start + off + j);
        }
    }
    None
}

#[inline(always)]
fn skip_to_next_line(bytes: &[u8], pos: usize) -> usize {
    match find_byte(bytes, pos, b'\n') {
        Some(nl) => nl + 1,
        None => bytes.len(),
    }
}

#[inline(always)]
fn unquote_into<'a>(data: &'a str, start: usize, end: usize, scratch: &'a mut String) -> &'a str {
    let bytes = data.as_bytes();
    let len = end - start;
    if len < 2 {
        return &data[start..end];
    }
    let q = bytes[start];
    if (q != b'"' && q != b'\'') || bytes[end - 1] != q {
        return &data[start..end];
    }
    let inner_start = start + 1;
    let inner_end = end - 1;
    if q == b'\'' {
        return &data[inner_start..inner_end];
    }
    let Some(first_bs) = find_byte(&bytes[..inner_end], inner_start, b'\\') else {
        return &data[inner_start..inner_end];
    };
    scratch.clear();
    scratch.reserve(inner_end - inner_start);
    let mut chunk_start = inner_start;
    let mut bs = first_bs;
    loop {
        scratch.push_str(&data[chunk_start..bs]);
        if bs + 1 >= inner_end {
            scratch.push('\\');
            chunk_start = inner_end;
            break;
        }
        let next = bytes[bs + 1];
        match next {
            b'n' => {
                scratch.push('\n');
                chunk_start = bs + 2;
            }
            b'r' => {
                scratch.push('\r');
                chunk_start = bs + 2;
            }
            b't' => {
                scratch.push('\t');
                chunk_start = bs + 2;
            }
            _ => {
                chunk_start = bs + 1;
            }
        }
        let search_from = bs + 2;
        if search_from >= inner_end {
            break;
        }
        match find_byte(&bytes[..inner_end], search_from, b'\\') {
            Some(next_bs) => bs = next_bs,
            None => break,
        }
    }
    if chunk_start < inner_end {
        scratch.push_str(&data[chunk_start..inner_end]);
    }
    scratch.as_str()
}

enum SectionRef<'a> {
    Borrowed(&'a str),
    Owned,
}

pub fn parse_str<F>(data: &str, mut cb: F) -> bool
where
    F: FnMut(&str, &str, &str),
{
    let bytes = data.as_bytes();
    let len = bytes.len();
    let mut section = SectionRef::Borrowed("");
    let mut section_buf = String::new();
    let mut key_buf = String::new();
    let mut val_buf = String::new();

    let mut pos = 0usize;
    while pos < len {
        let p = skip_ws(bytes, pos, len);
        if p >= len {
            break;
        }
        let first = bytes[p];
        if first == b'\n' {
            pos = p + 1;
            continue;
        }
        if first == b'#' {
            pos = skip_to_next_line(bytes, p + 1);
            continue;
        }

        if first != b'[' && first != b'"' && first != b'\'' {
            let Some(hit) = find_any3(bytes, p, b'=', b'#', b'\n') else {
                break;
            };
            let hit_byte = bytes[hit];
            if hit_byte == b'\n' {
                pos = hit + 1;
                continue;
            }
            if hit_byte == b'#' {
                pos = skip_to_next_line(bytes, hit + 1);
                continue;
            }

            let k_end = trim_ws(bytes, p, hit);
            if k_end == p {
                pos = skip_to_next_line(bytes, hit + 1);
                continue;
            }
            let key = &data[p..k_end];
            let v0 = skip_ws(bytes, hit + 1, len);
            let sec = match section {
                SectionRef::Borrowed(s) => s,
                SectionRef::Owned => section_buf.as_str(),
            };

            if v0 >= len {
                cb(sec, key, "");
                break;
            }

            let vb = bytes[v0];
            if vb == b'\n' {
                cb(sec, key, "");
                pos = v0 + 1;
                continue;
            }
            if vb == b'"' {
                let mut fast_done = false;
                let mut scan = v0 + 1;
                if let Some(m0) = find_any3(bytes, scan, b'"', b'\\', b'\n') {
                    let mb0 = bytes[m0];
                    if mb0 == b'"' {
                        let after = skip_ws(bytes, m0 + 1, len);
                        if after >= len {
                            cb(sec, key, &data[v0 + 1..m0]);
                            pos = len;
                            fast_done = true;
                        } else if bytes[after] == b'\n' {
                            cb(sec, key, &data[v0 + 1..m0]);
                            pos = after + 1;
                            fast_done = true;
                        } else if bytes[after] == b'#' {
                            cb(sec, key, &data[v0 + 1..m0]);
                            pos = skip_to_next_line(bytes, after + 1);
                            fast_done = true;
                        }
                    } else if mb0 == b'\\' {
                        val_buf.clear();
                        if val_buf.capacity() < 128 {
                            val_buf.reserve(128);
                        }
                        let mut chunk_start = v0 + 1;
                        let mut bs = m0;
                        loop {
                            val_buf.push_str(&data[chunk_start..bs]);
                            if bs + 1 >= len {
                                break;
                            }
                            let nb = bytes[bs + 1];
                            if nb == b'\n'
                                || (nb == b'\r' && (bs + 2 >= len || bytes[bs + 2] == b'\n'))
                            {
                                break;
                            }
                            match nb {
                                b'n' => {
                                    val_buf.push('\n');
                                    chunk_start = bs + 2;
                                }
                                b'r' => {
                                    val_buf.push('\r');
                                    chunk_start = bs + 2;
                                }
                                b't' => {
                                    val_buf.push('\t');
                                    chunk_start = bs + 2;
                                }
                                _ => {
                                    chunk_start = bs + 1;
                                }
                            }
                            scan = bs + 2;
                            match find_any3(bytes, scan, b'"', b'\\', b'\n') {
                                Some(m) => {
                                    let mb = bytes[m];
                                    if mb == b'"' {
                                        let after = skip_ws(bytes, m + 1, len);
                                        let valid_tail = after >= len
                                            || bytes[after] == b'\n'
                                            || bytes[after] == b'#';
                                        if valid_tail {
                                            if chunk_start < m {
                                                val_buf.push_str(&data[chunk_start..m]);
                                            }
                                            cb(sec, key, val_buf.as_str());
                                            pos = if after >= len {
                                                len
                                            } else if bytes[after] == b'\n' {
                                                after + 1
                                            } else {
                                                skip_to_next_line(bytes, after + 1)
                                            };
                                            fast_done = true;
                                        }
                                        break;
                                    } else if mb == b'\\' {
                                        bs = m;
                                    } else {
                                        break;
                                    }
                                }
                                None => break,
                            }
                        }
                    }
                }
                if fast_done {
                    continue;
                }
            } else if vb == b'\'' {
                if let Some(m) = find_any2(bytes, v0 + 1, b'\'', b'\n')
                    && bytes[m] == b'\''
                {
                    let after = skip_ws(bytes, m + 1, len);
                    if after >= len {
                        cb(sec, key, &data[v0 + 1..m]);
                        break;
                    } else if bytes[after] == b'\n' {
                        cb(sec, key, &data[v0 + 1..m]);
                        pos = after + 1;
                        continue;
                    } else if bytes[after] == b'#' {
                        cb(sec, key, &data[v0 + 1..m]);
                        pos = skip_to_next_line(bytes, after + 1);
                        continue;
                    }
                }
            } else if vb == b'[' {
                let (le, next) = match find_byte(bytes, v0, b'\n') {
                    Some(nl) => {
                        let le = if nl > v0 && bytes[nl - 1] == b'\r' {
                            nl - 1
                        } else {
                            nl
                        };
                        (le, nl + 1)
                    }
                    None => (len, len),
                };
                let mut in_dq = false;
                let mut in_sq = false;
                let mut ce = le;
                let mut q = v0;
                while q < le {
                    let c = bytes[q];
                    if in_dq {
                        if c == b'\\' && q + 1 < le {
                            q += 1;
                        } else if c == b'"' {
                            in_dq = false;
                        }
                    } else if in_sq {
                        if c == b'\'' {
                            in_sq = false;
                        }
                    } else if c == b'"' {
                        in_dq = true;
                    } else if c == b'\'' {
                        in_sq = true;
                    } else if c == b'#' {
                        ce = q;
                        break;
                    }
                    q += 1;
                }
                let v1 = trim_ws(bytes, v0, ce);
                cb(sec, key, &data[v0..v1]);
                pos = next;
                continue;
            } else {
                match find_any2(bytes, v0, b'#', b'\n') {
                    Some(m) => {
                        let mb = bytes[m];
                        let v1 = trim_ws(bytes, v0, m);
                        cb(sec, key, &data[v0..v1]);
                        pos = if mb == b'\n' {
                            m + 1
                        } else {
                            skip_to_next_line(bytes, m + 1)
                        };
                        continue;
                    }
                    None => {
                        let v1 = trim_ws(bytes, v0, len);
                        cb(sec, key, &data[v0..v1]);
                        break;
                    }
                }
            }
        }

        let (le, next) = match find_byte(bytes, p, b'\n') {
            Some(nl) => {
                let le = if nl > p && bytes[nl - 1] == b'\r' {
                    nl - 1
                } else {
                    nl
                };
                (le, nl + 1)
            }
            None => (len, len),
        };

        let mut eq: Option<usize> = None;
        let mut ce = le;
        let mut in_dq = false;
        let mut in_sq = false;
        let mut q = p;
        while q < le {
            let c = bytes[q];
            if in_dq {
                if c == b'\\' && q + 1 < le {
                    q += 1;
                } else if c == b'"' {
                    in_dq = false;
                }
            } else if in_sq {
                if c == b'\'' {
                    in_sq = false;
                }
            } else if c == b'"' {
                in_dq = true;
            } else if c == b'\'' {
                in_sq = true;
            } else if c == b'#' {
                ce = q;
                break;
            } else if c == b'=' && eq.is_none() {
                eq = Some(q);
            }
            q += 1;
        }
        ce = trim_ws(bytes, p, ce);

        if bytes[p] == b'[' {
            let mut rb = ce;
            while rb > p + 1 && bytes[rb - 1] != b']' {
                rb -= 1;
            }
            if rb > p + 2 && bytes[rb - 1] == b']' {
                let s0 = skip_ws(bytes, p + 1, rb - 1);
                let s1 = trim_ws(bytes, s0, rb - 1);
                let inner_len = s1 - s0;
                if inner_len >= 2
                    && bytes[s0] == b'"'
                    && bytes[s1 - 1] == b'"'
                    && find_byte(&bytes[..s1 - 1], s0 + 1, b'\\').is_some()
                {
                    let _ = unquote_into(data, s0, s1, &mut section_buf);
                    section = SectionRef::Owned;
                } else if inner_len >= 2
                    && (bytes[s0] == b'"' || bytes[s0] == b'\'')
                    && bytes[s1 - 1] == bytes[s0]
                {
                    section = SectionRef::Borrowed(&data[s0 + 1..s1 - 1]);
                } else {
                    section = SectionRef::Borrowed(&data[s0..s1]);
                }
            }
        } else if let Some(eq_pos) = eq {
            let k1 = trim_ws(bytes, p, eq_pos);
            let v0 = skip_ws(bytes, eq_pos + 1, ce);
            if k1 > p {
                let key = unquote_into(data, p, k1, &mut key_buf);
                let val = unquote_into(data, v0, ce, &mut val_buf);
                if !key.is_empty() {
                    let sec = match section {
                        SectionRef::Borrowed(s) => s,
                        SectionRef::Owned => section_buf.as_str(),
                    };
                    cb(sec, key, val);
                }
            }
        }

        pos = next;
    }

    true
}

pub fn parse_file<F>(path: &Path, cb: F) -> bool
where
    F: FnMut(&str, &str, &str),
{
    if path.as_os_str().is_empty() {
        return false;
    }
    let Ok(file) = File::open(path) else {
        return false;
    };
    let mut buf = Vec::with_capacity(4096);
    if file.take(TOML_MAX_BYTES as u64).read_to_end(&mut buf).is_err() {
        return false;
    }
    match String::from_utf8(buf) {
        Ok(s) => parse_str(&s, cb),
        Err(e) => {
            let s = String::from_utf8_lossy(e.as_bytes());
            parse_str(&s, cb)
        }
    }
}

pub fn bootstrap(
    user_path: &Path,
    system_path: Option<&Path>,
    fallback_content: Option<&str>,
) -> bool {
    let raw_len = user_path.as_os_str().len();
    if raw_len == 0 || raw_len >= MAX_PATH_BYTES {
        return false;
    }
    if let Some(parent) = user_path.parent()
        && !parent.as_os_str().is_empty()
    {
        let _ = mkdir_p(parent);
    }
    let mut dst = match OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(user_path)
    {
        Ok(f) => f,
        Err(e) if e.kind() == ErrorKind::AlreadyExists => return true,
        Err(_) => return false,
    };

    let mut ok = true;
    let mut copied = false;
    if let Some(sys) = system_path
        && !sys.as_os_str().is_empty()
        && let Ok(mut src) = File::open(sys)
    {
        if std::io::copy(&mut src, &mut dst).is_err() {
            ok = false;
        }
        copied = true;
    }
    if ok
        && !copied
        && let Some(fb) = fallback_content
        && !fb.is_empty()
        && dst.write_all(fb.as_bytes()).is_err()
    {
        ok = false;
    }
    if ok && dst.flush().is_err() {
        ok = false;
    }
    drop(dst);
    if !ok {
        let _ = fs::remove_file(user_path);
    }
    ok
}

pub fn escape(input: &str, out: &mut String) {
    let bytes = input.as_bytes();
    out.reserve(bytes.len());
    let mut chunk_start = 0usize;
    for (i, &b) in bytes.iter().enumerate() {
        let esc = match b {
            b'\\' => Some("\\\\"),
            b'"' => Some("\\\""),
            b'\n' => Some("\\n"),
            b'\r' => Some("\\r"),
            b'\t' => Some("\\t"),
            0x00..=0x1F => Some(""),
            _ => None,
        };
        if let Some(rep) = esc {
            if i > chunk_start {
                out.push_str(&input[chunk_start..i]);
            }
            if !rep.is_empty() {
                out.push_str(rep);
            }
            chunk_start = i + 1;
        }
    }
    if chunk_start < bytes.len() {
        out.push_str(&input[chunk_start..]);
    }
}

pub fn escape_into_buf(input: &str, out: &mut [u8]) -> Option<usize> {
    let mut o = 0usize;
    for &b in input.as_bytes() {
        let esc = match b {
            b'\\' => b'\\',
            b'"' => b'"',
            b'\n' => b'n',
            b'\r' => b'r',
            b'\t' => b't',
            _ => 0,
        };
        if esc != 0 {
            if o + 2 > out.len() {
                return None;
            }
            out[o] = b'\\';
            out[o + 1] = esc;
            o += 2;
        } else if b >= 0x20 {
            if o + 1 > out.len() {
                return None;
            }
            out[o] = b;
            o += 1;
        }
    }
    Some(o)
}

pub fn config_path(app_name: &str, filename: &str) -> Option<PathBuf> {
    if app_name.is_empty() || filename.is_empty() {
        return None;
    }
    if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME")
        && !xdg.is_empty()
    {
        let mut p = PathBuf::from(xdg);
        p.push(app_name);
        p.push(filename);
        return Some(p);
    }
    if let Some(home) = std::env::var_os("HOME")
        && !home.is_empty()
    {
        let mut p = PathBuf::from(home);
        p.push(".config");
        p.push(app_name);
        p.push(filename);
        return Some(p);
    }
    None
}

pub fn expand_tilde(input: &str) -> String {
    if (input == "~" || input.starts_with("~/"))
        && let Ok(home) = std::env::var("HOME")
        && !home.is_empty()
    {
        let mut out = String::with_capacity(home.len() + input.len() - 1);
        out.push_str(&home);
        out.push_str(&input[1..]);
        return out;
    }
    input.to_string()
}

pub fn mkdir_p(dir: &Path) -> bool {
    let raw_len = dir.as_os_str().len();
    if raw_len == 0 || raw_len >= MAX_PATH_BYTES {
        return false;
    }
    if fs::create_dir_all(dir).is_err() {
        return false;
    }
    fs::metadata(dir).map(|m| m.is_dir()).unwrap_or(false)
}

pub fn parse_bool(s: &str) -> Option<bool> {
    if s.eq_ignore_ascii_case("true") || s == "1" || s.eq_ignore_ascii_case("yes") {
        Some(true)
    } else if s.eq_ignore_ascii_case("false") || s == "0" || s.eq_ignore_ascii_case("no") {
        Some(false)
    } else {
        None
    }
}

pub fn parse_int(s: &str, min_v: i32, max_v: i32) -> Option<i32> {
    let trimmed = s.trim_start_matches(|c: char| {
        matches!(c, ' ' | '\t' | '\n' | '\r' | '\x0b' | '\x0c')
    });
    if trimmed.is_empty() {
        return None;
    }
    let v = trimmed.parse::<i64>().ok()?;
    let clamped = if v < min_v as i64 {
        min_v
    } else if v > max_v as i64 {
        max_v
    } else {
        v as i32
    };
    Some(clamped)
}

pub fn parse_double(s: &str, min_v: f64, max_v: f64) -> Option<f64> {
    let trimmed = s.trim_start_matches(|c: char| {
        matches!(c, ' ' | '\t' | '\n' | '\r' | '\x0b' | '\x0c')
    });
    if trimmed.is_empty() {
        return None;
    }
    let v = trimmed.parse::<f64>().ok()?;
    if !v.is_finite() {
        return None;
    }
    let clamped = if v < min_v {
        min_v
    } else if v > max_v {
        max_v
    } else {
        v
    };
    Some(clamped)
}

#[inline(always)]
fn parse_hex_n(bytes: &[u8], n: usize) -> Option<u32> {
    if bytes.len() != n {
        return None;
    }
    let mut v = 0u32;
    for &b in bytes {
        let d = HEX_LUT[b as usize];
        if d == 0xFF {
            return None;
        }
        v = (v << 4) | (d as u32);
    }
    Some(v)
}

pub fn parse_hex_rgb(s: &str) -> Option<u32> {
    let bytes = s.as_bytes();
    let hex = if bytes.first() == Some(&b'#') {
        &bytes[1..]
    } else {
        bytes
    };
    parse_hex_n(hex, 6)
}

pub fn parse_hex_byte(s: &str) -> Option<u8> {
    parse_hex_n(s.as_bytes(), 2).map(|v| v as u8)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn unique_tmp(name: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        PathBuf::from(format!("/tmp/kbit_rs_toml_{}_{}_{}", std::process::id(), nanos, name))
    }

    #[test]
    fn parse_sections_keys_quotes_escapes_comments_arrays() {
        let doc = concat!(
            "# comment\n",
            "width = 1280 # inline\r\n",
            "arr = [1, 2, 3] # array comment\n",
            "colors = [\"#FF0000\", \"#00FF00\"] # palette\n",
            "[binds]\n",
            "\"<Ctrl+o>\" = \"open_dialog\"\n",
            "j = \"pan 0 -50\"\n",
            "esc = \"line1\\nline2\\t\\\"q\\\"\\\\end\"\n",
            "lit = 'raw\\nstring'\n",
            "[]\n",
            "still_binds = true\n",
            "[privacy]\n",
            "mode = \"tor\"\n",
            "empty_val = # comment\n",
            "invalid line without equals\n",
            "# commented = ignored\n",
            "bad # = ignored\n",
        );
        let mut rows = Vec::new();
        assert!(parse_str(doc, |sec, k, v| {
            rows.push((sec.to_string(), k.to_string(), v.to_string()));
        }));
        assert_eq!(
            rows,
            vec![
                ("".into(), "width".into(), "1280".into()),
                ("".into(), "arr".into(), "[1, 2, 3]".into()),
                ("".into(), "colors".into(), "[\"#FF0000\", \"#00FF00\"]".into()),
                ("binds".into(), "<Ctrl+o>".into(), "open_dialog".into()),
                ("binds".into(), "j".into(), "pan 0 -50".into()),
                ("binds".into(), "esc".into(), "line1\nline2\t\"q\"\\end".into()),
                ("binds".into(), "lit".into(), "raw\\nstring".into()),
                ("binds".into(), "still_binds".into(), "true".into()),
                ("privacy".into(), "mode".into(), "tor".into()),
                ("privacy".into(), "empty_val".into(), "".into()),
            ]
        );
    }

    #[test]
    fn parse_quoted_section_and_unicode_escapes() {
        let doc = "[\"sec\\\"1\"]\n\"k\\\"1\" = \"caf\\é\"\n'k=2' = 'v#2' # tail\n";
        let mut rows = Vec::new();
        assert!(parse_str(doc, |s, k, v| {
            rows.push((s.to_string(), k.to_string(), v.to_string()));
        }));
        assert_eq!(
            rows,
            vec![
                ("sec\"1".into(), "k\"1".into(), "café".into()),
                ("sec\"1".into(), "k=2".into(), "v#2".into()),
            ]
        );
    }

    #[test]
    fn scalar_and_hex_parsers() {
        assert_eq!(parse_bool("true"), Some(true));
        assert_eq!(parse_bool("TRUE"), Some(true));
        assert_eq!(parse_bool("1"), Some(true));
        assert_eq!(parse_bool("Yes"), Some(true));
        assert_eq!(parse_bool("false"), Some(false));
        assert_eq!(parse_bool("0"), Some(false));
        assert_eq!(parse_bool("NO"), Some(false));
        assert_eq!(parse_bool("maybe"), None);

        assert_eq!(parse_int("999", 1, 100), Some(100));
        assert_eq!(parse_int("-50", 1, 100), Some(1));
        assert_eq!(parse_int(" 42", 0, 100), Some(42));
        assert_eq!(parse_int("3000000000", 0, 100), Some(100));
        assert_eq!(parse_int("12abc", 0, 100), None);
        assert_eq!(parse_int("", 0, 100), None);

        assert!((parse_double("0.5", 0.0, 1.0).unwrap() - 0.5).abs() < 1e-12);
        assert_eq!(parse_double("5.0", 0.0, 1.0), Some(1.0));
        assert_eq!(parse_double("nan", 0.0, 1.0), None);
        assert_eq!(parse_double("inf", 0.0, 1.0), None);
        assert_eq!(parse_double("-inf", 0.0, 1.0), None);
        assert_eq!(parse_double("1.2x", 0.0, 1.0), None);

        assert_eq!(parse_hex_rgb("#6EC87A"), Some(0x6EC87A));
        assert_eq!(parse_hex_rgb("6ec87a"), Some(0x6EC87A));
        assert_eq!(parse_hex_rgb("#ZZZZZZ"), None);
        assert_eq!(parse_hex_rgb("#12345"), None);
        assert_eq!(parse_hex_rgb("#1234567"), None);
        assert_eq!(parse_hex_byte("C3"), Some(0xC3));
        assert_eq!(parse_hex_byte("0f"), Some(0x0F));
        assert_eq!(parse_hex_byte("C"), None);
        assert_eq!(parse_hex_byte("C30"), None);
    }

    #[test]
    fn escape_and_buf_bounds() {
        let mut s = String::new();
        escape("a\"b\\c\nd\re\tf\x01g", &mut s);
        assert_eq!(s, "a\\\"b\\\\c\\nd\\re\\tfg");

        let mut buf = [0u8; 16];
        let n = escape_into_buf("a\"b\\c\nd", &mut buf).unwrap();
        assert_eq!(&buf[..n], b"a\\\"b\\\\c\\nd");

        for cap in 0..n {
            let mut small = vec![0x5Au8; cap];
            assert_eq!(escape_into_buf("a\"b\\c\nd", &mut small), None);
        }
    }

    #[test]
    fn bootstrap_parse_file_and_paths() {
        let dir = unique_tmp("boot");
        let cfg = dir.join("cfg.toml");
        assert!(bootstrap(&cfg, None, Some("k = \"v\"\n")));
        assert!(bootstrap(&cfg, None, Some("k = \"other\"\n")));

        let mut last = (String::new(), String::new());
        let mut count = 0usize;
        assert!(parse_file(&cfg, |_, k, v| {
            count += 1;
            last = (k.to_string(), v.to_string());
        }));
        assert_eq!(count, 1);
        assert_eq!(last, ("k".into(), "v".into()));

        let _ = fs::remove_file(&cfg);
        let _ = fs::remove_dir(&dir);

        let huge = format!("/{}", "a".repeat(4200));
        assert!(!bootstrap(Path::new(&huge), None, Some("k = 1\n")));

        assert!(config_path("", "config.toml").is_none());
        assert!(config_path("app", "").is_none());
        if let Some(p) = config_path("mykbitapp", "config.toml") {
            assert!(p.to_string_lossy().ends_with("/mykbitapp/config.toml"));
        }
        assert_eq!(expand_tilde("/abs/path"), "/abs/path");
        assert_eq!(expand_tilde("~user/file"), "~user/file");
    }

    #[test]
    fn fuzz_arbitrary_toml_never_panics() {
        let mut seed = 0x1234_5678u32;
        let alph = b"abc012=[]#\"'\\\n\r\t -=<>~:/._";
        for _ in 0..1500 {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            let len = (seed % 256) as usize;
            let mut s = String::with_capacity(len);
            for _ in 0..len {
                seed ^= seed << 13;
                seed ^= seed >> 17;
                seed ^= seed << 5;
                if seed.is_multiple_of(5) {
                    let ch = char::from_u32(1 + (seed % 126)).unwrap_or('a');
                    s.push(ch);
                } else {
                    s.push(alph[(seed as usize) % alph.len()] as char);
                }
            }
            let mut calls = 0usize;
            assert!(parse_str(&s, |_, _, _| {
                calls += 1;
            }));
            let _ = calls;
        }
    }
}
