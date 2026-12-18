#include "kbit.h"

#include <stdio.h>
#include <string.h>

typedef struct {
    kbit_wl_t   *wl;
    kbit_ui_t    ui;
    kbit_loop_t  loop;
    int          count;
    bool         dark_badge;
} app_t;

static void on_key(void *ud, uint32_t sym, uint32_t utf32, uint32_t mods, const char *utf8) {
    (void)utf32;
    app_t *a = ud;
    if (sym == KBIT_KEY_ESCAPE || (sym == 'q' && !kbit_ui_focused_id(&a->ui)[0])) {
        kbit_loop_quit(&a->loop);
        return;
    }
    kbit_ui_key(&a->ui, sym, mods, utf8);
    kbit_loop_mark_dirty(&a->loop);
}

static void on_move(void *ud, int x, int y) {
    app_t *a = ud;
    kbit_ui_mouse_move(&a->ui, x, y);
    kbit_loop_mark_dirty(&a->loop);
}

static void on_button(void *ud, int x, int y, uint32_t btn, bool pressed) {
    app_t *a = ud;
    kbit_ui_mouse_button(&a->ui, x, y, btn, pressed);
    kbit_loop_mark_dirty(&a->loop);
}

static void on_leave(void *ud) {
    app_t *a = ud;
    kbit_ui_mouse_leave(&a->ui);
    kbit_loop_mark_dirty(&a->loop);
}

static void on_resize(void *ud, int pw, int ph, int s120, int sc) {
    (void)pw; (void)ph; (void)s120; (void)sc;
    kbit_loop_mark_dirty(&((app_t *)ud)->loop);
}

static void on_close(void *ud) {
    kbit_loop_quit(&((app_t *)ud)->loop);
}

static void draw_ui(kbit_ui_t *ui, void *ud) {
    app_t *a = ud;
    if (kbit_wl_uses_csd(a->wl)) {
        kbit_csd_action_t act = kbit_csd_titlebar(ui, "kbit counter", kbit_wl_is_maximized(a->wl));
        if (act == KBIT_CSD_CLOSE) kbit_loop_quit(&a->loop);
        else if (act == KBIT_CSD_MAXIMIZE) kbit_wl_toggle_maximize(a->wl);
        else if (act == KBIT_CSD_MINIMIZE) kbit_wl_minimize(a->wl);
        else if (act == KBIT_CSD_MOVE) kbit_wl_start_move(a->wl);
    }

    kbit_topbar_begin(ui, "topbar", 34);
    kbit_label(ui, "brand", "kbit counter", ui->theme.accent);
    kbit_spacer(ui, 12);
    kbit_badge(ui, "mode_badge", a->dark_badge ? "ACTIVE" : "READY",
               a->dark_badge ? ui->theme.green : ui->theme.text_sec,
               a->dark_badge ? ui->theme.green_bg : ui->theme.pill_bg,
               a->dark_badge ? ui->theme.green_bdr : ui->theme.pill_bdr, false);
    kbit_topbar_end(ui);

    kbit_vbox_begin(ui, "body", 0, 0, 16, 12);
    char msg[64];
    snprintf(msg, sizeof(msg), "Count: %d", a->count);
    kbit_label(ui, "count_lbl", msg, ui->theme.text_pri);

    kbit_hbox_begin(ui, "controls", 0, 32 * ui->canvas.scale, 0, 8);
    if (kbit_button(ui, "btn_dec", "- Decrement", KBIT_BTN_NORMAL)) a->count--;
    if (kbit_button(ui, "btn_inc", "+ Increment", KBIT_BTN_PRIMARY)) a->count++;
    if (kbit_button(ui, "btn_reset", "Reset", KBIT_BTN_DANGER)) {
        a->count = 0;
        kbit_toast_show(ui, "Counter reset to 0", 2000, ui->now_ms);
    }
    kbit_hbox_end(ui);

    kbit_toggle(ui, "tog_active", "Highlight status badge", &a->dark_badge);
    kbit_vbox_end(ui);

    kbit_statusbar_begin(ui, "status", 24);
    kbit_label(ui, "hint", "Tab: focus  Enter/Space: activate  Esc/q: quit", ui->theme.text_sec);
    kbit_statusbar_end(ui);
}

int main(void) {
    app_t app;
    memset(&app, 0, sizeof(app));
    kbit_ui_init(&app.ui);

    kbit_wl_config_t cfg = {
        .app_id = "kbit-counter",
        .title = "kbit counter",
        .init_w = 460,
        .init_h = 220,
        .min_w = 320,
        .min_h = 180,
    };
    kbit_wl_callbacks_t cbs = {
        .on_key = on_key,
        .on_pointer_move = on_move,
        .on_pointer_button = on_button,
        .on_pointer_leave = on_leave,
        .on_resize = on_resize,
        .on_close = on_close,
    };

    app.wl = kbit_wl_create(&cfg, &cbs, &app);
    if (!app.wl) {
        fprintf(stderr, "kbit-counter: failed to connect to Wayland display\n");
        return 1;
    }

    kbit_loop_init(&app.loop, app.wl);
    kbit_loop_set_ui(&app.loop, &app.ui, draw_ui, &app);
    kbit_loop_run(&app.loop);
    kbit_loop_free(&app.loop);
    kbit_wl_destroy(app.wl);
    return 0;
}
