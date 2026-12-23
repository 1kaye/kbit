use kbit::loop_ev::{EventLoop, LoopControl, handle_csd_control};
use kbit::wl::{WlCallbacks, WlConfig, WlWindow};
use kbit::{BtnStyle, KEY_ESCAPE, Ui};
use std::cell::RefCell;
use std::process::ExitCode;
use std::rc::Rc;

struct AppState {
    count: i32,
    dark_badge: bool,
}

fn main() -> ExitCode {
    let ui = Rc::new(RefCell::new(Ui::new()));
    let ctrl = LoopControl::new();
    let state = Rc::new(RefCell::new(AppState {
        count: 0,
        dark_badge: false,
    }));

    let cfg = WlConfig {
        app_id: "kbit-counter".to_string(),
        title: "kbit counter".to_string(),
        init_w: 460,
        init_h: 220,
        min_w: 320,
        min_h: 180,
        ..WlConfig::default()
    };

    let cbs = WlCallbacks {
        on_key: Some({
            let ui = ui.clone();
            let ctrl = ctrl.clone();
            Box::new(move |sym, _utf32, mods, utf8| {
                let mut u = ui.borrow_mut();
                if sym == KEY_ESCAPE || (sym == b'q' as u32 && u.focused_id().is_empty()) {
                    ctrl.quit();
                    return;
                }
                u.key(sym, mods, utf8);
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
                ui.borrow_mut()
                    .mouse_button_time(x, y, btn, pressed, time_ms);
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
        on_resize: Some({
            let ctrl = ctrl.clone();
            Box::new(move |_pw, _ph, _s120, _sc| {
                ctrl.mark_dirty();
            })
        }),
        on_close: Some({
            let ctrl = ctrl.clone();
            Box::new(move || {
                ctrl.quit();
            })
        }),
        ..WlCallbacks::default()
    };

    let Some(wl) = WlWindow::create(&cfg, cbs) else {
        eprintln!("kbit-counter: failed to connect to Wayland display");
        return ExitCode::FAILURE;
    };
    let wl = Rc::new(RefCell::new(wl));

    let mut ev_loop = EventLoop::with_shared(Some(wl.clone()), ctrl.clone());
    ev_loop.set_ui_shared(
        ui,
        Box::new(move |frame| {
            handle_csd_control(frame, &mut wl.borrow_mut(), &ctrl, "kbit counter");
            let mut app = state.borrow_mut();
            let theme = frame.theme;

            frame.topbar_begin("topbar", 34);
            frame.label("brand", "kbit counter", theme.accent);
            let badge_txt = if app.dark_badge { "ACTIVE" } else { "READY" };
            let badge_w = frame.measure_badge_w(badge_txt);
            frame.spacer_flex(badge_w);
            frame.badge(
                "mode_badge",
                badge_txt,
                if app.dark_badge {
                    theme.green
                } else {
                    theme.text_sec
                },
                if app.dark_badge {
                    theme.green_bg
                } else {
                    theme.pill_bg
                },
                if app.dark_badge {
                    theme.green_bdr
                } else {
                    theme.pill_bdr
                },
                false,
            );
            frame.topbar_end();

            frame.body_begin("body", 24, 16, 12);
            let msg = format!("Count: {}", app.count);
            frame.label("count_lbl", &msg, theme.text_pri);

            frame.row_begin("controls", 32, 8);
            if frame.button("btn_dec", "- Decrement", BtnStyle::Normal) {
                app.count -= 1;
            }
            if frame.button("btn_inc", "+ Increment", BtnStyle::Primary) {
                app.count += 1;
            }
            if frame.button("btn_reset", "Reset", BtnStyle::Danger) {
                app.count = 0;
                let now = frame.now_ms;
                frame.toast_show("Counter reset to 0", 2000, now);
            }
            frame.row_end();

            frame.toggle("tog_active", "Highlight status badge", &mut app.dark_badge);
            frame.body_end();

            frame.statusbar_begin("status", 24);
            frame.label(
                "hint",
                "Tab: focus  Enter/Space: activate  Esc/q: quit",
                theme.text_sec,
            );
            frame.statusbar_end();
        }),
    );

    ev_loop.run();
    ExitCode::SUCCESS
}
