#![forbid(unsafe_code)]

use counter::{AppState, draw_app};
use kbit::app::{AppConfig, run_app};
use std::process::ExitCode;

fn main() -> ExitCode {
    let cfg = AppConfig {
        app_id: "counter".to_string(),
        title: "kbit counter".to_string(),
        init_w: 460,
        init_h: 220,
        min_w: 320,
        min_h: 180,
        enable_clipboard: false,
        ..AppConfig::default()
    };
    run_app(cfg, AppState::new(), draw_app)
}
