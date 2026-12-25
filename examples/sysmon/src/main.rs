#![forbid(unsafe_code)]

use kbit::app::{AppConfig, AppCtx, run_app_with};
use kbit::test_harness;
use kbit::wl::WlWindow;
use kbit::{Canvas, MOD_CTRL, ToastStr, Ui, kfmt};
use std::cell::Cell;
use std::path::Path;
use std::process::ExitCode;
use std::rc::Rc;
use sysmon::{SNAP_PATH, SysmonState, Telemetry, draw_app};

fn capture_snapshot(wl: &WlWindow, ui: &mut Ui, app: &mut SysmonState, path: &Path) -> bool {
    let (pw, ph, _, sc) = wl.get_size();
    if pw <= 0 || ph <= 0 || pw > 16384 || ph > 16384 {
        return false;
    }
    let mut fb = vec![0u32; (pw as usize) * (ph as usize)];
    ui.frame(Canvas::new(&mut fb, pw, ph, pw, sc.max(1)), kbit::now_ms(), |f| {
        draw_app(f, app);
    });
    test_harness::png_write(path, &fb, pw, ph, pw)
}

fn sync_timer(
    ctx: &mut AppCtx<'_>,
    app: &SysmonState,
    timer_id: &mut i32,
    active_interval: &mut Option<i64>,
    sample_due: &Rc<Cell<bool>>,
) {
    let desired = if app.paused {
        None
    } else {
        Some(app.interval_ms())
    };
    if desired == *active_interval {
        return;
    }
    if *timer_id > 0 {
        ctx.cancel_timer(*timer_id);
        *timer_id = -1;
    }
    if let Some(ms) = desired {
        let due = sample_due.clone();
        let ctrl = ctx.ctrl().clone();
        *timer_id = ctx.add_timer(
            ms,
            ms,
            Box::new(move |_| {
                due.set(true);
                ctrl.mark_dirty();
            }),
        );
    }
    *active_interval = desired;
}

fn main() -> ExitCode {
    let cfg = AppConfig {
        app_id: "sysmon".to_string(),
        title: "sysmon".to_string(),
        init_w: 940,
        init_h: 680,
        min_w: 680,
        min_h: 480,
        ..AppConfig::default()
    };

    let sample_due = Rc::new(Cell::new(false));
    let mut timer_id = -1;
    let mut active_interval = None;

    run_app_with(
        cfg,
        (SysmonState::new(Telemetry::new()), false),
        |frame, (app, quit)| {
            if frame.ui.shortcut(b'q' as u32, MOD_CTRL) {
                *quit = true;
            }
            draw_app(frame, app);
        },
        move |(app, quit), ctx, _| {
            if *quit {
                ctx.quit();
                return;
            }
            if sample_due.replace(false) && !app.paused {
                app.tel.sample();
                ctx.mark_dirty();
            }
            sync_timer(ctx, app, &mut timer_id, &mut active_interval, &sample_due);
            if app.pending_snap {
                app.pending_snap = false;
                let ok = capture_snapshot(
                    &ctx.wl().borrow(),
                    &mut ctx.ui().borrow_mut(),
                    app,
                    Path::new(SNAP_PATH),
                );
                let mut msg_buf = ToastStr::new();
                let msg = if ok {
                    kfmt!(&mut msg_buf, "Saved {SNAP_PATH}")
                } else {
                    kfmt!(&mut msg_buf, "Failed to save {SNAP_PATH}")
                };
                ctx.toast(msg, 2200);
            }
        },
    )
}
