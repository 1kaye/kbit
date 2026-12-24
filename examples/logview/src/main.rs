#![forbid(unsafe_code)]

use kbit::loop_ev::{EventLoop, LoopControl, handle_csd_control};
use kbit::picker::{Picker, PickerOpts, decode_uri};
use kbit::wl::{WlCallbacks, WlConfig, WlWindow};
use kbit::{KEY_ESCAPE, MOD_CTRL, Ui};
use logview::{AppState, draw_app};
use std::cell::{Cell, RefCell};
use std::os::fd::RawFd;
use std::path::Path;
use std::process::ExitCode;
use std::rc::Rc;

const POLLIN: i16 = 0x0001;

fn main() -> ExitCode {
    let mut initial_state = AppState::new();
    if let Some(arg_path) = std::env::args().nth(1)
        && let Err(err) = initial_state.load_file(Path::new(&arg_path))
    {
        eprintln!("logview: failed to open {arg_path}: {err}");
        initial_state.set_status("Failed to open CLI file");
    }

    let ui = Rc::new(RefCell::new(Ui::new()));
    let ctrl = LoopControl::new();
    let state = Rc::new(RefCell::new(initial_state));

    let cfg = WlConfig {
        app_id: "logview".to_string(),
        title: "logview".to_string(),
        init_w: 940,
        init_h: 680,
        min_w: 680,
        min_h: 480,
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
                if (mods & MOD_CTRL) != 0 && (sym == b'q' as u32 || sym == b'Q' as u32) {
                    ctrl.quit();
                    return;
                }
                if (mods & MOD_CTRL) != 0 && (sym == b'o' as u32 || sym == b'O' as u32) {
                    state.borrow_mut().pending_open = true;
                    ctrl.mark_dirty();
                    return;
                }
                if sym == KEY_ESCAPE {
                    let mut app = state.borrow_mut();
                    if app.show_detail {
                        app.show_detail = false;
                        app.detail_scroll = 0;
                        ctrl.mark_dirty();
                        return;
                    }
                    drop(app);
                    let u = ui.borrow();
                    if u.focused_id().is_empty() && !u.prev_modal_active && !u.prev_overlay_active {
                        ctrl.quit();
                        return;
                    }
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
        eprintln!("logview: failed to connect to Wayland display");
        return ExitCode::FAILURE;
    };
    let wl = Rc::new(RefCell::new(wl));

    let mut ev_loop = EventLoop::with_shared(Some(wl.clone()), ctrl.clone());
    ev_loop.set_ui_shared(
        ui,
        Box::new({
            let wl = wl.clone();
            let ctrl = ctrl.clone();
            let state = state.clone();
            move |frame| {
                handle_csd_control(frame, &mut wl.borrow_mut(), &ctrl, "logview");
                let mut app = state.borrow_mut();
                draw_app(frame, &mut app);
            }
        }),
    );

    let mut picker = Picker::new();
    let mut watched_picker_fd: Option<RawFd> = None;
    let picker_ready = Rc::new(Cell::new(false));
    let mut picked_out = String::new();

    while ev_loop.running() {
        let want_open = {
            let mut app = state.borrow_mut();
            let flag = app.pending_open;
            app.pending_open = false;
            flag
        };
        if want_open {
            if let Some(old_fd) = watched_picker_fd.take() {
                ev_loop.unwatch_fd(old_fd);
            }
            let parent = wl.borrow_mut().export_toplevel();
            let opts = PickerOpts {
                title: Some("Open Log File"),
                initial_dir: None,
                parent_win: parent.as_deref(),
                directory: false,
                multiple: false,
                modal: true,
                image_filter: false,
            };
            if picker.open(&opts) && picker.pipe_fd >= 0 {
                let fd = picker.pipe_fd;
                watched_picker_fd = Some(fd);
                picker_ready.set(false);
                let flag = picker_ready.clone();
                let ctrl_cb = ctrl.clone();
                ev_loop.watch_fd(
                    fd,
                    POLLIN,
                    Box::new(move |_fd, _rev| {
                        flag.set(true);
                        ctrl_cb.mark_dirty();
                    }),
                );
            } else {
                state.borrow_mut().set_status("File picker unavailable");
                ctrl.mark_dirty();
            }
        }

        let step_rc = ev_loop.step(-1);
        if step_rc <= 0 {
            break;
        }

        if picker_ready.replace(false) && picker.poll(&mut picked_out) {
            if let Some(old_fd) = watched_picker_fd.take() {
                ev_loop.unwatch_fd(old_fd);
            }
            wl.borrow_mut().unexport_toplevel();
            for raw in picked_out.lines() {
                let Some(path_str) = decode_uri(raw) else {
                    continue;
                };
                let mut app = state.borrow_mut();
                if let Err(err) = app.load_file(Path::new(&path_str)) {
                    eprintln!("logview: failed to open {path_str}: {err}");
                    app.set_status("Failed to open file");
                }
                ctrl.mark_dirty();
                break;
            }
        }
    }

    if let Some(old_fd) = watched_picker_fd.take() {
        ev_loop.unwatch_fd(old_fd);
    }
    picker.cancel();
    ExitCode::SUCCESS
}
