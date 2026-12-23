use crate::loop_ev::{EventLoop, LoopControl, handle_csd_control};
use crate::wl::{WlCallbacks, WlConfig, WlWindow};
use kbit_core::{KEY_ESCAPE, Theme, Ui, UiFrame};
use std::cell::RefCell;
use std::process::ExitCode;
use std::rc::Rc;

#[derive(Clone, Debug)]
pub struct AppConfig {
    pub app_id: String,
    pub title: String,
    pub init_w: i32,
    pub init_h: i32,
    pub min_w: i32,
    pub min_h: i32,
    pub fullscreen: bool,
    pub enable_dnd: bool,
    pub enable_clipboard: bool,
    pub csd: bool,
    pub esc_quits: bool,
    pub theme: Option<Theme>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            app_id: String::new(),
            title: String::new(),
            init_w: 800,
            init_h: 520,
            min_w: 320,
            min_h: 200,
            fullscreen: false,
            enable_dnd: false,
            enable_clipboard: true,
            csd: true,
            esc_quits: true,
            theme: None,
        }
    }
}

impl AppConfig {
    pub fn to_wl_config(&self) -> WlConfig {
        WlConfig {
            app_id: self.app_id.clone(),
            title: self.title.clone(),
            init_w: self.init_w,
            init_h: self.init_h,
            min_w: self.min_w,
            min_h: self.min_h,
            fullscreen: self.fullscreen,
            enable_dnd: self.enable_dnd,
            enable_clipboard: self.enable_clipboard,
            subsurface_mode: false,
        }
    }
}

fn build_callbacks(ui: Rc<RefCell<Ui>>, ctrl: LoopControl, esc_quits: bool) -> WlCallbacks {
    WlCallbacks {
        on_key: Some({
            let ui = ui.clone();
            let ctrl = ctrl.clone();
            Box::new(move |sym, _utf32, mods, utf8| {
                let mut u = ui.borrow_mut();
                if esc_quits
                    && sym == KEY_ESCAPE
                    && u.focused_id().is_empty()
                    && !u.prev_modal_active
                    && !u.prev_overlay_active
                {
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
    }
}

pub fn run_app<S, F>(cfg: AppConfig, state: S, mut draw: F) -> ExitCode
where
    S: 'static,
    F: FnMut(&mut UiFrame<'_, '_>, &mut S) + 'static,
{
    let mut initial_ui = Ui::new();
    if let Some(theme) = cfg.theme {
        initial_ui.set_theme(theme);
    }
    let ui = Rc::new(RefCell::new(initial_ui));
    let ctrl = LoopControl::new();
    let state = Rc::new(RefCell::new(state));

    let wl_cfg = cfg.to_wl_config();
    let cbs = build_callbacks(ui.clone(), ctrl.clone(), cfg.esc_quits);
    let Some(wl) = WlWindow::create(&wl_cfg, cbs) else {
        eprintln!("{}: failed to connect to Wayland display", cfg.app_id);
        return ExitCode::FAILURE;
    };
    let wl = Rc::new(RefCell::new(wl));
    let use_csd = cfg.csd;
    let title = cfg.title;

    let mut ev_loop = EventLoop::with_shared(Some(wl.clone()), ctrl.clone());
    ev_loop.set_ui_shared(
        ui,
        Box::new(move |frame| {
            if use_csd {
                handle_csd_control(frame, &mut wl.borrow_mut(), &ctrl, &title);
            }
            let mut app = state.borrow_mut();
            draw(frame, &mut app);
        }),
    );

    ev_loop.run();
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;
    use kbit_core::BTN_LEFT;

    #[test]
    fn app_config_defaults_and_wl_mapping() {
        let cfg = AppConfig {
            app_id: "test-app".to_string(),
            title: "Test App".to_string(),
            init_w: 640,
            init_h: 480,
            enable_dnd: true,
            ..AppConfig::default()
        };
        assert!(cfg.csd);
        assert!(cfg.esc_quits);
        assert!(cfg.enable_clipboard);
        let wl = cfg.to_wl_config();
        assert_eq!(wl.app_id, "test-app");
        assert_eq!(wl.title, "Test App");
        assert_eq!(wl.init_w, 640);
        assert_eq!(wl.init_h, 480);
        assert_eq!(wl.min_w, 320);
        assert_eq!(wl.min_h, 200);
        assert!(wl.enable_dnd);
        assert!(wl.enable_clipboard);
        assert!(!wl.subsurface_mode);
    }

    #[test]
    fn callbacks_wire_input_and_respect_esc_quits() {
        let ui = Rc::new(RefCell::new(Ui::new()));
        let ctrl = LoopControl::new();
        let mut cbs = build_callbacks(ui.clone(), ctrl.clone(), true);

        cbs.on_pointer_move.as_mut().unwrap()(20, 30);
        assert_eq!(ui.borrow().mouse_x, 20);
        assert_eq!(ui.borrow().mouse_y, 30);

        cbs.on_pointer_button_time.as_mut().unwrap()(20, 30, BTN_LEFT, true, 123);
        assert!(ui.borrow().mouse_down(BTN_LEFT));

        cbs.on_scroll_xy.as_mut().unwrap()(1.5, -2.5, 0.0, 0.0);
        assert_eq!(ui.borrow().scroll_delta_x, 1.5);
        assert_eq!(ui.borrow().scroll_delta, -2.5);

        cbs.on_text_preedit.as_mut().unwrap()("pre", 0, 3);
        assert_eq!(ui.borrow().ime_preedit.as_str(), "pre");
        cbs.on_text_commit.as_mut().unwrap()("ok");
        assert_eq!(ui.borrow().key_utf8.as_str(), "ok");

        cbs.on_drop.as_mut().unwrap()(b"/tmp/a.txt");
        assert!(ui.borrow().has_drop_files);
        assert_eq!(ui.borrow().drop_files.as_str(), "/tmp/a.txt");

        cbs.on_pointer_leave.as_mut().unwrap()();
        assert!(!ui.borrow().mouse_in);

        ui.borrow_mut().set_focus("field");
        cbs.on_key.as_mut().unwrap()(KEY_ESCAPE, 0, 0, "");
        assert!(ctrl.running());

        ui.borrow_mut().clear_focus();
        ui.borrow_mut().prev_modal_active = true;
        cbs.on_key.as_mut().unwrap()(KEY_ESCAPE, 0, 0, "");
        assert!(ctrl.running());

        ui.borrow_mut().prev_modal_active = false;
        cbs.on_key.as_mut().unwrap()(KEY_ESCAPE, 0, 0, "");
        assert!(!ctrl.running());

        let ui2 = Rc::new(RefCell::new(Ui::new()));
        let ctrl2 = LoopControl::new();
        let mut cbs2 = build_callbacks(ui2, ctrl2.clone(), false);
        cbs2.on_key.as_mut().unwrap()(KEY_ESCAPE, 0, 0, "");
        assert!(ctrl2.running());
        cbs2.on_close.as_mut().unwrap()();
        assert!(!ctrl2.running());
    }
}
