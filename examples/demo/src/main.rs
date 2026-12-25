#![forbid(unsafe_code)]

use demo::{DemoState, draw_demo};
use kbit::app::{AppConfig, run_app_with};
use kbit::{BTN_RIGHT, MOD_CTRL};
use std::process::ExitCode;

fn main() -> ExitCode {
    let cfg = AppConfig {
        app_id: "demo".to_string(),
        title: "kbit UI showcase".to_string(),
        init_w: 1020,
        init_h: 640,
        min_w: 680,
        min_h: 440,
        enable_dnd: true,
        ..AppConfig::default()
    };
    run_app_with(
        cfg,
        (DemoState::new(), false),
        |frame, (d, quit)| {
            if frame.ui.shortcut(b'q' as u32, MOD_CTRL) {
                *quit = true;
            }
            if frame.ui.mouse_pressed(BTN_RIGHT) && !d.show_modal {
                d.menu.open_at(frame.ui.mouse_x, frame.ui.mouse_y);
            }
            draw_demo(frame, d);
        },
        |(_, quit), ctx, _| {
            if *quit {
                ctx.quit();
            }
        },
    )
}
