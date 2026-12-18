#include "kbit.h"

#include <stdio.h>
#include <string.h>

#define DEMO_LIST_ITEMS 200

typedef struct {
    kbit_wl_t           *wl;
    kbit_ui_t            ui;
    kbit_loop_t          loop;
    int                  active_tab;
    int                  quality_pill;
    int                  radio_mode;
    int                  sort_mode;
    bool                 enable_tor;
    bool                 strict_privacy;
    bool                 auto_route;
    bool                 show_modal;
    float                gain;
    int                  concurrency;
    char                 search[128];
    kbit_scroll_state_t  list;
    int                  clicks;
} demo_t;

static void on_key(void *ud, uint32_t sym, uint32_t utf32, uint32_t mods, const char *utf8) {
    (void)utf32;
    demo_t *d = ud;
    if (sym == KBIT_KEY_ESCAPE) {
        if (d->show_modal) {
            d->show_modal = false;
            kbit_loop_mark_dirty(&d->loop);
            return;
        }
        if (!kbit_ui_focused_id(&d->ui)[0]) {
            kbit_loop_quit(&d->loop);
            return;
        }
    }
    if ((mods & KBIT_MOD_CTRL) && (sym == 'q' || sym == 'Q')) {
        kbit_loop_quit(&d->loop);
        return;
    }
    kbit_ui_key(&d->ui, sym, mods, utf8);
    kbit_loop_mark_dirty(&d->loop);
}

static void on_move(void *ud, int x, int y) {
    demo_t *d = ud;
    kbit_ui_mouse_move(&d->ui, x, y);
    kbit_loop_mark_dirty(&d->loop);
}

static void on_button(void *ud, int x, int y, uint32_t btn, bool pressed) {
    demo_t *d = ud;
    kbit_ui_mouse_button(&d->ui, x, y, btn, pressed);
    kbit_loop_mark_dirty(&d->loop);
}

static void on_leave(void *ud) {
    demo_t *d = ud;
    kbit_ui_mouse_leave(&d->ui);
    kbit_loop_mark_dirty(&d->loop);
}

static void on_scroll(void *ud, double delta_y, double px, double py) {
    (void)px; (void)py;
    demo_t *d = ud;
    kbit_ui_scroll(&d->ui, delta_y);
    kbit_loop_mark_dirty(&d->loop);
}

static void on_resize(void *ud, int pw, int ph, int s120, int sc) {
    (void)pw; (void)ph; (void)s120; (void)sc;
    kbit_loop_mark_dirty(&((demo_t *)ud)->loop);
}

static void on_close(void *ud) {
    kbit_loop_quit(&((demo_t *)ud)->loop);
}

static void draw_demo(kbit_ui_t *ui, void *ud) {
    demo_t *d = ud;
    int sc = ui->canvas.scale;

    kbit_ui_handle_csd(ui, d->wl, &d->loop, "kbit UI demo");

    /* Topbar */
    kbit_topbar_begin(ui, "topbar", 34);
    kbit_label(ui, "brand", "kbit", ui->theme.accent);
    kbit_spacer(ui, 8);
    if (kbit_badge(ui, "badge_privacy",
                   d->enable_tor ? "TOR READY" : "DIRECT",
                   d->enable_tor ? ui->theme.green : ui->theme.amber,
                   d->enable_tor ? ui->theme.green_bg : ui->theme.amber_bg,
                   d->enable_tor ? ui->theme.green_bdr : ui->theme.amber_bdr, true)) {
        d->enable_tor = !d->enable_tor;
        kbit_toast_show(ui, d->enable_tor ? "Tor privacy enabled" : "Direct mode enabled",
                        2500, ui->now_ms);
    }
    kbit_spacer(ui, 12);
    static const char *const tab_labels[] = { "Controls", "List", "About" };
    kbit_tabs(ui, "main_tabs", tab_labels, 3, &d->active_tab);
    kbit_spacer_flex(ui, kbit_measure_button_w(ui, "Modal"));
    if (kbit_button(ui, "btn_open_modal", "Modal", KBIT_BTN_NORMAL)) {
        d->show_modal = true;
    }
    kbit_topbar_end(ui);

    /* Main content area reserving 26px bottom statusbar */
    kbit_body_begin(ui, "content", 26, 14, 10);

    if (d->active_tab == 0) {
        kbit_split_begin(ui, "main_split", false, 0.52f, 12);

        /* Left column: interactive controls */
        kbit_panel_begin(ui, "panel_left", 0, 0, 12, 10, ui->theme.panel_bg, ui->theme.hairline);
        kbit_label(ui, "sec_controls", "CONTROLS & INPUTS", ui->theme.text_sec);
        kbit_divider(ui);

        kbit_row_begin(ui, "btn_row", 28, 8);
        if (kbit_button(ui, "btn_primary", "Trigger Toast", KBIT_BTN_PRIMARY)) {
            d->clicks++;
            char tmsg[64];
            snprintf(tmsg, sizeof(tmsg), "Primary action #%d triggered", d->clicks);
            kbit_toast_show(ui, tmsg, 2500, ui->now_ms);
        }
        if (kbit_button(ui, "btn_secondary", "Reset", KBIT_BTN_NORMAL)) {
            d->gain = 0.65f;
            d->concurrency = 3;
            d->quality_pill = 0;
            d->sort_mode = 0;
            d->search[0] = '\0';
        }
        kbit_button(ui, "btn_disabled", "Disabled", KBIT_BTN_DISABLED);
        kbit_row_end(ui);

        kbit_toggle(ui, "tog_tor", "Route traffic through Tor", &d->enable_tor);
        kbit_checkbox(ui, "chk_strict", "Fail-closed strict privacy", &d->strict_privacy);
        kbit_checkbox(ui, "chk_route", "Auto-route by extension", &d->auto_route);

        kbit_row_begin(ui, "radio_row", 22, 14);
        kbit_radio(ui, "rad_auto", "Auto", &d->radio_mode, 0);
        kbit_radio(ui, "rad_media", "Media", &d->radio_mode, 1);
        kbit_radio(ui, "rad_file", "File", &d->radio_mode, 2);
        kbit_row_end(ui);

        static const char *const quals[] = { "Best", "1080p", "720p", "Audio" };
        kbit_pills(ui, "qual_pills", quals, 4, &d->quality_pill);

        static const char *const sorts[] = { "Newest", "Name", "Size" };
        kbit_select(ui, "sel_sort", "Sort Order", sorts, 3, &d->sort_mode);

        bool submitted = false;
        kbit_text_input(ui, "txt_search", d->search, sizeof(d->search),
                        "Type filter or URL (Ctrl+U/W/A/C/V)...", 0, &submitted);
        if (submitted) {
            kbit_toast_show(ui, d->search[0] ? d->search : "Empty input submitted",
                            2500, ui->now_ms);
        }
        kbit_panel_end(ui);

        kbit_split_next(ui);

        /* Right column: sliders, progress bars, mini virtualized list */
        kbit_panel_begin(ui, "panel_right", 0, 0, 12, 10, ui->theme.panel_bg, ui->theme.hairline);
        kbit_label(ui, "sec_meters", "SLIDERS & METERS", ui->theme.text_sec);
        kbit_divider(ui);

        kbit_slider_f(ui, "sld_gain", "Gain / Progress", &d->gain, 0.0f, 1.0f, 240);
        kbit_slider_i(ui, "sld_jobs", "Max Concurrent Jobs", &d->concurrency, 1, 8, 240);

        char plbl[64];
        snprintf(plbl, sizeof(plbl), "Transfer Progress (%.0f%%)", (double)(d->gain * 100.0f));
        kbit_progress(ui, "prog_main", d->gain, 6, ui->theme.prog_run, plbl);
        kbit_progress(ui, "prog_done", 1.0f, 6, ui->theme.prog_done, "Completed (100%)");

        kbit_divider(ui);
        kbit_label(ui, "sec_mini_list", "VIRTUALIZED LIST (200 ROWS)", ui->theme.text_sec);

        kbit_scroll_list_begin(ui, "mini_list", &d->list, DEMO_LIST_ITEMS, 26, 0);
        for (int i = d->list.visible_first; i < d->list.visible_last; i++) {
            char id[32], lbl[64];
            snprintf(id, sizeof(id), "item_%d", i);
            snprintf(lbl, sizeof(lbl), "Entry #%03d  %s", i + 1,
                     (i % 3 == 0) ? "[Ready]" : (i % 3 == 1 ? "[Queued]" : "[Done]"));
            kbit_rect_t rr;
            bool clicked = false, hovered = false;
            if (kbit_scroll_list_item(ui, &d->list, i, id, lbl, &rr, &clicked, &hovered)) {
                int ty = rr.y + (rr.h - KBIT_FONT_H * sc) / 2;
                kbit_draw_text_clipped(&ui->canvas, rr.x + 10 * sc, ty, rr.w - 20 * sc,
                                       lbl, (d->list.selected_idx == i) ? ui->theme.accent : ui->theme.text_pri);
                if (clicked) {
                    kbit_toast_show(ui, lbl, 2000, ui->now_ms);
                }
            }
        }
        kbit_scroll_list_end(ui, &d->list);

        kbit_panel_end(ui);
        kbit_split_end(ui);
    } else if (d->active_tab == 1) {
        kbit_label(ui, "list_hdr", "Full-Height Virtualized Scroll List (200 items, O(visible) draw)",
                   ui->theme.text_sec);
        kbit_scroll_list_begin(ui, "full_list", &d->list, DEMO_LIST_ITEMS, 30, 0);
        for (int i = d->list.visible_first; i < d->list.visible_last; i++) {
            char id[32], lbl[80];
            snprintf(id, sizeof(id), "full_item_%d", i);
            snprintf(lbl, sizeof(lbl), "Row #%03d  -  Zero-malloc virtualized item", i + 1);
            kbit_rect_t rr;
            bool clicked = false, hovered = false;
            if (kbit_scroll_list_item(ui, &d->list, i, id, lbl, &rr, &clicked, &hovered)) {
                int ty = rr.y + (rr.h - KBIT_FONT_H * sc) / 2;
                kbit_draw_text_clipped(&ui->canvas, rr.x + 12 * sc, ty, rr.w - 24 * sc,
                                       lbl, ui->theme.text_pri);
            }
        }
        kbit_scroll_list_end(ui, &d->list);
    } else {
        kbit_panel_begin(ui, "about_panel", 0, 0, 14, 8, ui->theme.panel_bg, ui->theme.hairline);
        kbit_label(ui, "about_title", "kbit - Ultra-Low-RAM Native Wayland UI Micro-Framework",
                   ui->theme.accent);
        kbit_divider(ui);
        kbit_kv_row(ui, "kv_lang", "Language", "Pure C11, Threads=1, zero -pthread", ui->theme.text_pri, false);
        kbit_kv_row(ui, "kv_mem", "Memory", "Zero malloc/frame, ~6 MB RSS, 0 idle CPU", ui->theme.green, false);
        kbit_kv_row(ui, "kv_test", "Testing", "Headless kbit_test, layout lint, PNG snap", ui->theme.text_pri, false);
        kbit_panel_end(ui);
    }

    kbit_body_end(ui);

    kbit_statusbar_begin(ui, "statusbar", 26);
    char status[128];
    snprintf(status, sizeof(status),
             "Tab: focus  Arrows: adjust  Wheel: scroll  Selected: #%d  Ctrl+Q: quit",
             d->list.selected_idx + 1);
    kbit_label(ui, "status_text", status, ui->theme.text_sec);
    kbit_statusbar_end(ui);

    if (d->show_modal) {
        kbit_modal_begin(ui, "demo_modal", "Modal Dialog", 360, 170);
        kbit_label(ui, "modal_msg", "Background input is isolated while open.", ui->theme.text_pri);
        kbit_label(ui, "modal_hint", "Press Escape or click Close to dismiss.", ui->theme.text_sec);
        kbit_spacer_flex(ui, 30 * sc);
        kbit_row_begin(ui, "modal_btns", 28, 8);
        kbit_spacer_flex(ui, kbit_measure_button_w(ui, "Close"));
        if (kbit_button(ui, "btn_modal_close", "Close", KBIT_BTN_PRIMARY)) {
            d->show_modal = false;
        }
        kbit_row_end(ui);
        kbit_modal_end(ui);
    }
}

int main(void) {
    demo_t demo;
    memset(&demo, 0, sizeof(demo));
    demo.enable_tor = true;
    demo.strict_privacy = true;
    demo.auto_route = true;
    demo.gain = 0.65f;
    demo.concurrency = 3;
    kbit_ui_init(&demo.ui);

    kbit_wl_config_t cfg = {
        .app_id = "kbit-demo",
        .title = "kbit UI demo",
        .init_w = 820,
        .init_h = 520,
        .min_w = 600,
        .min_h = 380,
    };
    kbit_wl_callbacks_t cbs = {
        .on_key = on_key,
        .on_pointer_move = on_move,
        .on_pointer_button = on_button,
        .on_pointer_leave = on_leave,
        .on_scroll = on_scroll,
        .on_resize = on_resize,
        .on_close = on_close,
    };

    demo.wl = kbit_wl_create(&cfg, &cbs, &demo);
    if (!demo.wl) {
        fprintf(stderr, "kbit-demo: failed to connect to Wayland display\n");
        return 1;
    }

    kbit_loop_init(&demo.loop, demo.wl);
    kbit_loop_set_ui(&demo.loop, &demo.ui, draw_demo, &demo);
    kbit_loop_run(&demo.loop);
    kbit_loop_free(&demo.loop);
    kbit_wl_destroy(demo.wl);
    return 0;
}
