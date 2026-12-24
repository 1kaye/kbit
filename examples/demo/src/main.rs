#![forbid(unsafe_code)]

use demo::{DemoState, draw_demo};
use kbit::loop_ev::{EventLoop, LoopControl, handle_csd_control};
use kbit::wl::{WlCallbacks, WlConfig, WlWindow};
use kbit::{BTN_RIGHT, KEY_ESCAPE, MOD_CTRL, Ui};
use std::cell::RefCell;
use std::process::ExitCode;
use std::rc::Rc;

fn main() -> ExitCode {
    let ui = Rc::new(RefCell::new(Ui::new()));
    let ctrl = LoopControl::new();
    let state = Rc::new(RefCell::new(DemoState::new()));

    let cfg = WlConfig {
        app_id: "demo".to_string(),
        title: "kbit UI showcase".to_string(),
        init_w: 1020,
        init_h: 640,
        min_w: 680,
        min_h: 440,
        enable_dnd: true,
        enable_clipboard: true,
        ..WlConfig::default()
    };

    let cbs = WlCallbacks {
        on_key: Some({
            let ui = ui.clone();
            let ctrl = ctrl.clone();
            let state = state.clone();
            Box::new(move |sym, _utf32, mods, utf8| {
                let mut d = state.borrow_mut();
                if sym == KEY_ESCAPE && d.show_modal {
                    d.show_modal = false;
                    ctrl.mark_dirty();
                    return;
                }
                let mut u = ui.borrow_mut();
                if sym == KEY_ESCAPE
                    && !d.pop_open
                    && !d.menu_open
                    && !d.dd_open
                    && u.focused_id().is_empty()
                {
                    ctrl.quit();
                    return;
                }
                if (mods & MOD_CTRL) != 0 && (sym == b'q' as u32 || sym == b'Q' as u32) {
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
            let state = state.clone();
            Box::new(move |x, y, btn, pressed, time_ms| {
                ui.borrow_mut().mouse_button_time(x, y, btn, pressed, time_ms);
                if pressed && btn == BTN_RIGHT {
                    let mut d = state.borrow_mut();
                    d.menu_open = true;
                    d.menu_ax = x;
                    d.menu_ay = y;
                }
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
        on_drop: Some({
            let ui = ui.clone();
            let ctrl = ctrl.clone();
            Box::new(move |bytes| {
                if let Ok(s) = std::str::from_utf8(bytes) {
                    let mut u = ui.borrow_mut();
                    let (x, y) = (u.mouse_x, u.mouse_y);
                    u.drop_files(x, y, s);
                    ctrl.mark_dirty();
                }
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
        eprintln!("demo: failed to connect to Wayland display");
        return ExitCode::FAILURE;
    };
    let wl = Rc::new(RefCell::new(wl));

    let mut ev_loop = EventLoop::with_shared(Some(wl.clone()), ctrl.clone());
    ev_loop.set_ui_shared(
        ui,
        Box::new(move |frame| {
            handle_csd_control(frame, &mut wl.borrow_mut(), &ctrl, "kbit UI showcase");
            let mut d = state.borrow_mut();
            draw_demo(frame, &mut d);
        }),
    );
    ev_loop.run();
    ExitCode::SUCCESS
}
