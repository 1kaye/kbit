#![forbid(unsafe_code)]

use kbit_core::kfmt;
use kbit_core::types::BtnStyle;
use kbit_core::ui::UiFrame;

#[derive(Default)]
pub struct AppState {
    pub count: i32,
    pub dark_badge: bool,
}

impl AppState {
    pub fn new() -> Self {
        Self::default()
    }
}

pub fn draw_app(frame: &mut UiFrame<'_, '_>, app: &mut AppState) {
    let theme = frame.theme;

    frame.topbar("topbar", 34, |f| {
        f.label("brand", "kbit counter", theme.accent);
        let (txt, fg, bg, bdr) = if app.dark_badge {
            ("ACTIVE", theme.green, theme.green_bg, theme.green_bdr)
        } else {
            ("READY", theme.text_sec, theme.pill_bg, theme.pill_bdr)
        };
        f.right_badge("mode_badge", txt, fg, bg, bdr, false);
    });

    frame.body("body", 24, 16, 12, |f| {
        let count_lbl = kfmt!("Count: {}", app.count);
        f.label("count_lbl", count_lbl.as_str(), theme.text_pri);

        f.row("controls", 32, 8, |f| {
            if f.button("btn_dec", "- Decrement", BtnStyle::Normal) {
                app.count -= 1;
            }
            if f.button("btn_inc", "+ Increment", BtnStyle::Primary) {
                app.count += 1;
            }
            if f.button("btn_reset", "Reset", BtnStyle::Danger) {
                app.count = 0;
                f.toast("Counter reset to 0", 2000);
            }
        });

        f.toggle("tog_active", "Highlight status badge", &mut app.dark_badge);
    });

    frame.statusbar("status", 24, |f| {
        f.label(
            "hint",
            "Tab: focus  Enter/Space: activate  Esc: quit",
            theme.text_sec,
        );
    });
}
