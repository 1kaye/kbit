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
