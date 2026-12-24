#![forbid(unsafe_code)]

use kbit::loop_ev::{EventLoop, LoopControl, handle_csd_control};
use kbit::test_harness;
use kbit::wl::{WlCallbacks, WlConfig, WlWindow};
use kbit::{Canvas, KEY_ESCAPE, MOD_CTRL, ToastStr, Ui, kfmt};
use std::cell::RefCell;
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
    ev_loop: &mut EventLoop,
    timer_id: &mut i32,
    active_interval: &mut Option<i64>,
    state: &Rc<RefCell<SysmonState>>,
    ctrl: &LoopControl,
) {
    let desired = {
        let app = state.borrow();
        if app.paused {
            None
        } else {
            Some(app.interval_ms())
        }
    };
    if desired == *active_interval {
        return;
    }
    if *timer_id > 0 {
        ev_loop.cancel_timer(*timer_id);
        *timer_id = -1;
    }
    if let Some(ms) = desired {
        let st = state.clone();
        let ct = ctrl.clone();
        *timer_id = ev_loop.add_timer(
            ms,
            ms,
            Box::new(move |_| {
                st.borrow_mut().tel.sample();
                ct.mark_dirty();
            }),
        );
    }
    *active_interval = desired;
}

fn main() -> ExitCode {
    let ui = Rc::new(RefCell::new(Ui::new()));
    let ctrl = LoopControl::new();
    let state = Rc::new(RefCell::new(SysmonState::new(Telemetry::new())));

    let cfg = WlConfig {
        app_id: "sysmon".to_string(),
        title: "sysmon".to_string(),
        init_w: 940,
        init_h: 680,
        min_w: 680,
        min_h: 480,
        enable_clipboard: true,
        ..WlConfig::default()
    };

    let cbs = WlCallbacks {
        on_key: Some({
            let ui = ui.clone();
            let ctrl = ctrl.clone();
            let state = state.clone();
            Box::new(move |sym, _utf32, mods, utf8| {
                if sym == KEY_ESCAPE {
                    let mut app = state.borrow_mut();
                    if app.detail.is_some() {
                        app.detail = None;
                        ctrl.mark_dirty();
                        return;
                    }
                    drop(app);
                    if ui.borrow().focused_id().is_empty() {
                        ctrl.quit();
                        return;
                    }
                }
                if (mods & MOD_CTRL) != 0 && (sym == b'q' as u32 || sym == b'Q' as u32) {
                    ctrl.quit();
                    return;
                }
                ui.borrow_mut().key(sym, mods, utf8);
                ctrl.mark_dirty();
            })
        }),
        on_pointer_move: Some({
            let ui = ui.clone();
            let ctrl = ctrl.clone();
            Box::new(move |x, y| {
                if ui.borrow_mut().mouse_move(x, y) {
                    ctrl.mark_dirty();
                }
            })
        }),
        on_pointer_button_time: Some({
            let ui = ui.clone();
            let ctrl = ctrl.clone();
            Box::new(move |x, y, btn, pressed, time_ms| {
                ui.borrow_mut().mouse_button_time(x, y, btn, pressed, time_ms);
                ctrl.mark_dirty();
            })
        }),
        on_pointer_leave: Some({
            let ui = ui.clone();
            let ctrl = ctrl.clone();
            Box::new(move || {
                ui.borrow_mut().mouse_leave();
                ctrl.mark_dirty();
            })
        }),
        on_scroll_xy: Some({
            let ui = ui.clone();
            let ctrl = ctrl.clone();
            Box::new(move |dx, dy, _px, _py| {
                ui.borrow_mut().scroll_xy(dx, dy);
                ctrl.mark_dirty();
            })
        }),
        on_text_preedit: Some({
            let ui = ui.clone();
            let ctrl = ctrl.clone();
            Box::new(move |utf8, c0, c1| {
                ui.borrow_mut().ime_preedit(utf8, c0, c1);
                ctrl.mark_dirty();
            })
        }),
        on_text_commit: Some({
            let ui = ui.clone();
            let ctrl = ctrl.clone();
            Box::new(move |utf8| {
                ui.borrow_mut().ime_commit(utf8);
                ctrl.mark_dirty();
            })
        }),
        on_resize: Some({
            let ctrl = ctrl.clone();
            Box::new(move |_pw, _ph, _s120, _sc| ctrl.mark_dirty())
        }),
        on_close: Some({
            let ctrl = ctrl.clone();
            Box::new(move || ctrl.quit())
        }),
        ..WlCallbacks::default()
    };

    let Some(wl) = WlWindow::create(&cfg, cbs) else {
        eprintln!("sysmon: failed to connect to Wayland display");
        return ExitCode::FAILURE;
    };
    let wl = Rc::new(RefCell::new(wl));

    let mut ev_loop = EventLoop::with_shared(Some(wl.clone()), ctrl.clone());
    ev_loop.set_ui_shared(
        ui.clone(),
        Box::new({
            let wl = wl.clone();
            let ctrl = ctrl.clone();
            let state = state.clone();
            move |frame| {
                handle_csd_control(frame, &mut wl.borrow_mut(), &ctrl, "sysmon");
                let mut app = state.borrow_mut();
                draw_app(frame, &mut app);
            }
        }),
    );

    let mut timer_id = -1;
    let mut active_interval = None;
    sync_timer(&mut ev_loop, &mut timer_id, &mut active_interval, &state, &ctrl);

    while ev_loop.running() {
        let rc = ev_loop.step(-1);
        if rc <= 0 {
            break;
        }
        sync_timer(&mut ev_loop, &mut timer_id, &mut active_interval, &state, &ctrl);
        let do_snap = {
            let mut app = state.borrow_mut();
            let v = app.pending_snap;
            app.pending_snap = false;
            v
        };
        if do_snap {
            let ok = capture_snapshot(
                &wl.borrow(),
                &mut ui.borrow_mut(),
                &mut state.borrow_mut(),
                Path::new(SNAP_PATH),
            );
            let mut msg_buf = ToastStr::new();
            let msg = if ok {
                kfmt!(&mut msg_buf, "Saved {SNAP_PATH}")
            } else {
                kfmt!(&mut msg_buf, "Failed to save {SNAP_PATH}")
            };
            let mut u = ui.borrow_mut();
            u.set_time(kbit::now_ms());
            u.toast(msg, 2200);
            drop(u);
            ctrl.mark_dirty();
        }
    }
    ExitCode::SUCCESS
}
