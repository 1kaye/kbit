use std::path::{Path, PathBuf};

pub fn parse_str<F>(data: &str, cb: F) -> bool
where
    F: FnMut(&str, &str, &str),
{
    let _ = (data, cb);
    false
}

pub fn parse_file<F>(path: &Path, cb: F) -> bool
where
    F: FnMut(&str, &str, &str),
{
    let _ = (path, cb);
    false
}

pub fn bootstrap(
    user_path: &Path,
    system_path: Option<&Path>,
    fallback_content: Option<&str>,
) -> bool {
    let _ = (user_path, system_path, fallback_content);
    false
}

pub fn escape(input: &str, out: &mut String) {
    let _ = (input, out);
}

pub fn escape_into_buf(input: &str, out: &mut [u8]) -> Option<usize> {
    let _ = (input, out);
    None
}

pub fn config_path(app_name: &str, filename: &str) -> Option<PathBuf> {
    let _ = (app_name, filename);
    None
}

pub fn expand_tilde(input: &str) -> String {
    input.to_string()
}

pub fn mkdir_p(dir: &Path) -> bool {
    let _ = dir;
    false
}

pub fn parse_bool(s: &str) -> Option<bool> {
    let _ = s;
    None
}

pub fn parse_int(s: &str, min_v: i32, max_v: i32) -> Option<i32> {
    let _ = (s, min_v, max_v);
    None
}

pub fn parse_double(s: &str, min_v: f64, max_v: f64) -> Option<f64> {
    let _ = (s, min_v, max_v);
    None
}

pub fn parse_hex_rgb(s: &str) -> Option<u32> {
    let _ = s;
    None
}

pub fn parse_hex_byte(s: &str) -> Option<u8> {
    let _ = s;
    None
}
