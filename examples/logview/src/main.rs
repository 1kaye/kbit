#![forbid(unsafe_code)]

use kbit::MOD_CTRL;
use kbit::app::{AppConfig, run_app_with};
use kbit::picker::{PickerOpts, decode_uri};
use logview::{AppState, draw_app};
use std::path::Path;
use std::process::ExitCode;

fn main() -> ExitCode {
    let mut initial_state = AppState::new();
    if let Some(arg_path) = std::env::args().nth(1)
        && let Err(err) = initial_state.load_file(Path::new(&arg_path))
    {
        eprintln!("logview: failed to open {arg_path}: {err}");
        initial_state.set_status("Failed to open CLI file");
    }

    let cfg = AppConfig {
        app_id: "logview".to_string(),
        title: "logview".to_string(),
        init_w: 940,
        init_h: 680,
        min_w: 680,
        min_h: 480,
        enable_dnd: true,
        ..AppConfig::default()
    };

    let mut picked_out = String::new();
    run_app_with(
        cfg,
        (initial_state, false),
        |frame, (app, quit)| {
            if frame.ui.shortcut(b'q' as u32, MOD_CTRL) {
                *quit = true;
            }
            if frame.ui.shortcut(b'o' as u32, MOD_CTRL) {
                app.pending_open = true;
            }
            draw_app(frame, app);
        },
        move |(app, quit), ctx, _| {
            if *quit {
                ctx.quit();
                return;
            }
            if app.pending_open {
                app.pending_open = false;
                let opts = PickerOpts {
                    title: Some("Open Log File"),
                    modal: true,
                    ..PickerOpts::default()
                };
                if !ctx.open_picker(&opts) {
                    app.set_status("File picker unavailable");
                    ctx.mark_dirty();
                }
            }
            if ctx.poll_picker(&mut picked_out) {
                for raw in picked_out.lines() {
                    let Some(path_str) = decode_uri(raw) else {
                        continue;
                    };
                    if let Err(err) = app.load_file(Path::new(&path_str)) {
                        eprintln!("logview: failed to open {path_str}: {err}");
                        app.set_status("Failed to open file");
                    }
                    ctx.mark_dirty();
                    break;
                }
            }
        },
    )
}
