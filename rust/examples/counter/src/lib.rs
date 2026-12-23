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
    let count_lbl = kfmt!("Count: {}", app.count);
    frame.label("count_lbl", count_lbl.as_str(), theme.text_pri);

    frame.row_begin("controls", 32, 8);
    if frame.button("btn_dec", "- Decrement", BtnStyle::Normal) {
        app.count -= 1;
    }
    if frame.button("btn_inc", "+ Increment", BtnStyle::Primary) {
        app.count += 1;
    }
    if frame.button("btn_reset", "Reset", BtnStyle::Danger) {
        app.count = 0;
        frame.toast("Counter reset to 0", 2000);
    }
    frame.row_end();

    frame.toggle("tog_active", "Highlight status badge", &mut app.dark_badge);
    frame.body_end();

    frame.statusbar_begin("status", 24);
    frame.label(
        "hint",
        "Tab: focus  Enter/Space: activate  Esc: quit",
        theme.text_sec,
    );
    frame.statusbar_end();
}
