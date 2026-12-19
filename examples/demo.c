#include "kbit.h"

#include <stdio.h>
#include <string.h>

#define DEMO_LIST_ITEMS  200
#define DEMO_TABLE_ROWS  40
#define DEMO_MAX_STAMPS  24

typedef struct {
    const char *name;
    int         size_kb;
    const char *status;
} table_row_t;

typedef struct {
    kbit_wl_t           *wl;
    kbit_ui_t            ui;
    kbit_loop_t          loop;
    int                  active_tab;
    int                  quality_pill;
    int                  radio_mode;
    int                  sort_mode;
    bool                 dd_open;
    bool                 pop_open;
    bool                 pop_dd_open;
    int                  pop_dd_idx;
    bool                 menu_open;
    int                  menu_ax, menu_ay;
    bool                 acc_open;
    bool                 enable_tor;
    bool                 strict_privacy;
    bool                 auto_route;
    bool                 show_modal;
    float                split_ratio;
    float                data_split_ratio;
    float                gain;
    kbit_anim_t          gain_anim;
    int                  concurrency;
    char                 filename[96];
    char                 notes[512];
    int                  notes_scroll;
    bool                 chip_sel[3];
    bool                 chip_vis[3];
    kbit_scroll_state_t  list;
    kbit_scroll_area_t   lab_scroll;
    kbit_table_col_t     cols[4];
    kbit_table_sort_t    sort;
    int                  table_scroll;
    int                  table_scroll_x;
    int                  selected_row;
    int                  dnd_count;
    int                  dnd_payload;
    int                  view_scroll;
    int                  dot_x, dot_y;
    int                  pan_x, pan_y;
    int                  stamp_x[DEMO_MAX_STAMPS];
    int                  stamp_y[DEMO_MAX_STAMPS];
    int                  stamp_count;
    int                  clicks;
} demo_t;

static void build_test_pattern(uint32_t *buf, int w, int h) {
    for (int y = 0; y < h; y++) {
        for (int x = 0; x < w; x++) {
            uint32_t r = (uint32_t)((x * 255) / (w > 1 ? w - 1 : 1));
            uint32_t g = (uint32_t)((y * 255) / (h > 1 ? h - 1 : 1));
            uint32_t b = (((x / 2) + (y / 2)) & 1) ? 210u : 40u;
            buf[y * w + x] = 0xFF000000u | (r << 16) | (g << 8) | b;
        }
    }
}

static void on_key(void *ud, uint32_t sym, uint32_t utf32, uint32_t mods, const char *utf8) {
    (void)utf32;
    demo_t *d = ud;
    if (sym == KBIT_KEY_ESCAPE && d->show_modal) {
        d->show_modal = false;
        kbit_loop_mark_dirty(&d->loop);
        return;
    }
    if (sym == KBIT_KEY_ESCAPE && !d->pop_open && !d->menu_open && !d->dd_open &&
        !kbit_ui_focused_id(&d->ui)[0]) {
        kbit_loop_quit(&d->loop);
        return;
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
    if (kbit_ui_mouse_move(&d->ui, x, y)) {
        kbit_loop_mark_dirty(&d->loop);
    }
}

static void on_button_time(void *ud, int x, int y, uint32_t btn, bool pressed, uint32_t time_ms) {
    demo_t *d = ud;
    kbit_ui_mouse_button_time(&d->ui, x, y, btn, pressed, time_ms);
    if (pressed && btn == KBIT_BTN_RIGHT && d->active_tab == 0) {
        d->menu_open = true;
        d->menu_ax = x;
        d->menu_ay = y;
    }
    kbit_loop_mark_dirty(&d->loop);
}

static void on_leave(void *ud) {
    demo_t *d = ud;
    kbit_ui_mouse_leave(&d->ui);
    kbit_loop_mark_dirty(&d->loop);
}

static void on_scroll_xy(void *ud, double dx, double dy, double px, double py) {
    (void)px; (void)py;
    demo_t *d = ud;
    kbit_ui_scroll_xy(&d->ui, dx, dy);
    kbit_loop_mark_dirty(&d->loop);
}

static void on_resize(void *ud, int pw, int ph, int s120, int sc) {
    (void)pw; (void)ph; (void)s120; (void)sc;
    kbit_loop_mark_dirty(&((demo_t *)ud)->loop);
}

static void on_close(void *ud) {
    kbit_loop_quit(&((demo_t *)ud)->loop);
}

static void reset_controls(demo_t *d) {
    d->gain = 0.65f;
    d->concurrency = 3;
    d->quality_pill = 0;
    d->sort_mode = 0;
    d->split_ratio = 0.52f;
    d->filename[0] = '\0';
    for (int i = 0; i < 3; i++) {
        d->chip_sel[i] = (i == 0);
        d->chip_vis[i] = true;
    }
}

static int compare_table_rows(const table_row_t *a, const table_row_t *b,
                              const kbit_table_sort_t *s) {
    int cmp = 0;
    if (s->sort_col == 0) cmp = strcmp(a->name, b->name);
    else if (s->sort_col == 1) cmp = (a->size_kb < b->size_kb) ? -1 : (a->size_kb > b->size_kb);
    else cmp = strcmp(a->status, b->status);
    return s->sort_desc ? -cmp : cmp;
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
    static const char *const tab_labels[] = { "Controls", "Data", "Canvas", "v0.4" };
    kbit_tabs(ui, "main_tabs", tab_labels, 4, &d->active_tab);
    kbit_spacer_flex(ui, kbit_measure_button_w(ui, "Modal"));
    if (kbit_button(ui, "btn_open_modal", "Modal", KBIT_BTN_NORMAL)) {
        d->show_modal = true;
    }
    kbit_topbar_end(ui);

    /* Main content area reserving 26px bottom statusbar */
    kbit_body_begin(ui, "content", 26, 12, 10);

    kbit_rect_t toast_tip_rect = { 0, 0, 0, 0 };
    kbit_rect_t info_anchor = { 0, 0, 0, 0 };

    if (d->active_tab == 0) {
        kbit_split_begin_drag(ui, "main_split", false, &d->split_ratio, 0.30f, 0.72f, 12);

        /* Left column: interactive controls, dropdown, locked-suffix input, selectable label */
        kbit_panel_begin(ui, "panel_left", 0, 0, 12, 8, ui->theme.panel_bg, ui->theme.hairline);
        kbit_label(ui, "sec_controls", "CONTROLS & INPUTS (R-CLICK MENU)", ui->theme.text_sec);
        kbit_divider(ui);

        kbit_row_begin(ui, "btn_row", 28, 8);
        if (kbit_button(ui, "btn_primary", "Toast", KBIT_BTN_PRIMARY)) {
            d->clicks++;
            char tmsg[64];
            snprintf(tmsg, sizeof(tmsg), "Primary action #%d triggered", d->clicks);
            kbit_toast_show(ui, tmsg, 2500, ui->now_ms);
        }
        const kbit_node_t *bt = kbit_ui_find_node(ui, "btn_primary");
        if (bt) toast_tip_rect = bt->rect;

        if (kbit_button(ui, "btn_info", "Info", KBIT_BTN_NORMAL)) {
            d->pop_open = !d->pop_open;
        }
        const kbit_node_t *bi = kbit_ui_find_node(ui, "btn_info");
        if (bi) info_anchor = bi->rect;

        if (kbit_button(ui, "btn_secondary", "Reset", KBIT_BTN_NORMAL)) {
            reset_controls(d);
        }
        kbit_row_end(ui);

        kbit_toggle(ui, "tog_tor", "Route traffic through Tor", &d->enable_tor);
        kbit_checkbox(ui, "chk_strict", "Fail-closed strict privacy", &d->strict_privacy);

        kbit_row_begin(ui, "radio_row", 22, 14);
        kbit_radio(ui, "rad_auto", "Auto", &d->radio_mode, 0);
        kbit_radio(ui, "rad_media", "Media", &d->radio_mode, 1);
        kbit_radio(ui, "rad_file", "File", &d->radio_mode, 2);
        kbit_row_end(ui);

        static const char *const quals[] = { "Best", "1080p", "720p", "Audio" };
        kbit_pills(ui, "qual_pills", quals, 4, &d->quality_pill);

        static const char *const sorts[] = { "Newest", "Name", "Size" };
        kbit_dropdown(ui, "dd_sort", "Sort Order", sorts, 3, &d->sort_mode, &d->dd_open);

        bool submitted = false;
        kbit_text_input_opts_t iopts = {
            .placeholder = "output-name",
            .locked_suffix = ".png",
            .out_submitted = &submitted,
        };
        kbit_text_input_ex(ui, "txt_file", d->filename, sizeof(d->filename), 0, &iopts);
        if (submitted) {
            char msg[128];
            snprintf(msg, sizeof(msg), "Saved: %s.png",
                     d->filename[0] ? d->filename : "untitled");
            kbit_toast_show(ui, msg, 2500, ui->now_ms);
        }

        kbit_label_selectable(ui, "lbl_sel", "Selectable: drag, dbl/triple-click, Ctrl+C",
                              ui->theme.text_sec);
        kbit_panel_end(ui);

        kbit_split_next(ui);

        /* Right column: slider, stepper, chips, accordion, sectioned virtualized list */
        kbit_panel_begin(ui, "panel_right", 0, 0, 12, 8, ui->theme.panel_bg, ui->theme.hairline);
        kbit_label(ui, "sec_meters", "WIDGETS & LIST", ui->theme.text_sec);
        kbit_divider(ui);

        kbit_slider_f(ui, "sld_gain", "Gain / Progress", &d->gain, 0.0f, 1.0f, 220);
        kbit_stepper_i(ui, "stp_jobs", "Workers", &d->concurrency, 1, 8, 1);

        static const char *const chip_names[3] = { "wayland", "c11", "no-gl" };
        kbit_row_begin(ui, "chip_row", 24, 6);
        for (int i = 0; i < 3; i++) {
            if (!d->chip_vis[i]) continue;
            char cid[24];
            snprintf(cid, sizeof(cid), "chip_%d", i);
            bool rem = false;
            if (kbit_chip(ui, cid, chip_names[i], d->chip_sel[i], true, &rem)) {
                d->chip_sel[i] = !d->chip_sel[i];
            }
            if (rem) d->chip_vis[i] = false;
        }
        kbit_row_end(ui);

        if (kbit_accordion_begin(ui, "acc_prog", "Transfer Meters", &d->acc_open)) {
            float anim_gain = kbit_anim_step(ui, &d->gain_anim, d->gain, 220, KBIT_EASE_OUT_CUBIC);
            char plbl[64];
            snprintf(plbl, sizeof(plbl), "Transfer (%.0f%%)", (double)(anim_gain * 100.0f));
            kbit_progress(ui, "prog_main", anim_gain, 6, ui->theme.prog_run, plbl);
            kbit_progress(ui, "prog_done", 1.0f, 6, ui->theme.prog_done, "Completed (100%)");
            kbit_accordion_end(ui);
        }

        kbit_scroll_section(ui, "RECENT ENTRIES");
        kbit_scroll_list_begin(ui, "mini_list", &d->list, DEMO_LIST_ITEMS, 24, 0);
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
                                       lbl, (d->list.selected_idx == i) ? ui->theme.accent
                                                                        : ui->theme.text_pri);
                if (clicked) kbit_toast_show(ui, lbl, 2000, ui->now_ms);
            }
        }
        kbit_scroll_list_end(ui, &d->list);

        kbit_panel_end(ui);
        kbit_split_end(ui);
    } else if (d->active_tab == 1) {
        static const table_row_t base_rows[DEMO_TABLE_ROWS] = {
            { "kbit_wl.c", 48, "core" },      { "kbit_loop.c", 22, "core" },
            { "kbit_font.c", 31, "draw" },    { "kbit_draw.c", 14, "draw" },
            { "kbit_ui_core.c", 18, "ui" },   { "kbit_ui_layout.c", 16, "ui" },
            { "kbit_ui_widgets.c", 36, "ui" },{ "kbit_ui_text.c", 38, "ui" },
            { "kbit_ui_scroll.c", 21, "ui" }, { "kbit_ui_overlay.c", 24, "ui" },
            { "kbit_proc.c", 9, "sys" },      { "kbit_picker.c", 12, "sys" },
            { "kbit_ipc.c", 8, "sys" },       { "kbit_toml.c", 11, "sys" },
            { "kbit_test.c", 15, "test" },    { "test_kbit.c", 29, "test" },
            { "test_props.c", 13, "test" },   { "demo.c", 14, "app" },
            { "counter.c", 4, "app" },        { "kbit.h", 26, "hdr" },
            { "kbit_wl.h", 6, "hdr" },        { "kbit_ui_internal.h", 5, "hdr" },
            { "Makefile", 5, "build" },       { "kbit.pc.in", 1, "build" },
            { "README.md", 12, "doc" },       { "alpha.bin", 104, "asset" },
            { "beta.bin", 64, "asset" },      { "gamma.bin", 256, "asset" },
            { "delta.bin", 16, "asset" },     { "epsilon.bin", 88, "asset" },
            { "zeta.bin", 42, "asset" },      { "eta.bin", 19, "asset" },
            { "theta.bin", 73, "asset" },     { "iota.bin", 5, "asset" },
            { "kappa.bin", 91, "asset" },     { "lambda.bin", 33, "asset" },
            { "mu.bin", 27, "asset" },        { "nu.bin", 61, "asset" },
            { "xi.bin", 12, "asset" },        { "omega.bin", 140, "asset" }
        };
        int order[DEMO_TABLE_ROWS];
        for (int i = 0; i < DEMO_TABLE_ROWS; i++) order[i] = i;
        for (int i = 1; i < DEMO_TABLE_ROWS; i++) {
            int key = order[i];
            int j = i - 1;
            while (j >= 0 && compare_table_rows(&base_rows[order[j]], &base_rows[key], &d->sort) > 0) {
                order[j + 1] = order[j];
                j--;
            }
            order[j + 1] = key;
        }

        kbit_split_begin_drag(ui, "data_split", true, &d->data_split_ratio, 0.30f, 0.80f, 10);

        kbit_table_t tbl;
        int row_h_log = 24;
        kbit_table_set_scroll_x(&tbl, &d->table_scroll_x);
        if (kbit_table_begin(ui, "demo_table", &tbl, d->cols, 4, &d->table_scroll,
                             DEMO_TABLE_ROWS * row_h_log * sc, &d->sort, 0)) {
            for (int i = 0; i < DEMO_TABLE_ROWS; i++) {
                const table_row_t *tr = &base_rows[order[i]];
                bool clk = false;
                if (kbit_table_row_begin(ui, &tbl, i, row_h_log, i == d->selected_row, &clk)) {
                    kbit_rect_t c0 = kbit_table_cell(ui, &tbl, 0);
                    kbit_rect_t c1 = kbit_table_cell(ui, &tbl, 1);
                    kbit_rect_t c2 = kbit_table_cell(ui, &tbl, 2);
                    kbit_rect_t c3 = kbit_table_cell(ui, &tbl, 3);
                    int ty = c0.y + (c0.h - KBIT_FONT_H * sc) / 2;
                    char sz[24];
                    snprintf(sz, sizeof(sz), "%d KB", tr->size_kb);
                    char path_buf[64];
                    snprintf(path_buf, sizeof(path_buf), "src/%s", tr->name);
                    kbit_draw_text_clipped(&ui->canvas, c0.x, ty, c0.w, tr->name, ui->theme.text_pri);
                    kbit_draw_text_clipped(&ui->canvas, c1.x, ty, c1.w, sz, ui->theme.text_sec);
                    kbit_draw_text_clipped(&ui->canvas, c2.x, ty, c2.w, tr->status, ui->theme.accent);
                    kbit_draw_text_clipped(&ui->canvas, c3.x, ty, c3.w, path_buf, ui->theme.text_dim);
                    if (clk) d->selected_row = i;
                    kbit_table_row_end(ui, &tbl);
                }
            }
            bool activated = false;
            kbit_table_nav(ui, &tbl, DEMO_TABLE_ROWS, row_h_log * sc, &d->selected_row, &activated);
            if (activated && d->selected_row >= 0 && d->selected_row < DEMO_TABLE_ROWS) {
                char msg[96];
                snprintf(msg, sizeof(msg), "Opened %s", base_rows[order[d->selected_row]].name);
                kbit_toast_show(ui, msg, 2000, ui->now_ms);
            }
            kbit_table_end(ui, &tbl);
        }

        kbit_split_next(ui);

        kbit_text_area_opts_t ta_opts = {
            .placeholder = "Multiline notes (Ctrl+Z undo, Ctrl+Shift+Z / Ctrl+Y redo)",
            .word_wrap = true,
        };
        kbit_text_area(ui, "demo_text_area", d->notes, sizeof(d->notes), 0,
                       &d->notes_scroll, &ta_opts);

        kbit_split_end(ui);
    } else if (d->active_tab == 2) {
        kbit_label(ui, "cv_hdr",
                   "Interactive Canvas: drag marker  dbl-click stamp  r-click reset  h/v scroll pan",
                   ui->theme.text_sec);
        kbit_canvas_state_t cs;
        if (kbit_canvas_begin(ui, "demo_canvas", 0, 0, &cs)) {
            if (cs.scroll_x != 0.0 || cs.scroll_y != 0.0) {
                d->pan_x -= (int)(cs.scroll_x * 20.0 * sc);
                d->pan_y -= (int)(cs.scroll_y * 20.0 * sc);
            }
            if (cs.dragging) {
                d->dot_x = cs.local_mx - d->pan_x;
                d->dot_y = cs.local_my - d->pan_y;
            }
            if (cs.double_clicked && d->stamp_count < DEMO_MAX_STAMPS) {
                d->stamp_x[d->stamp_count] = cs.local_mx - d->pan_x;
                d->stamp_y[d->stamp_count] = cs.local_my - d->pan_y;
                d->stamp_count++;
            }
            if (cs.right_clicked) {
                d->stamp_count = 0;
                d->pan_x = 0;
                d->pan_y = 0;
                d->dot_x = cs.rect.w / 2;
                d->dot_y = cs.rect.h / 2;
            }

            kbit_draw_rect(&ui->canvas, cs.rect, ui->theme.panel_bg);
            int step = 32 * sc;
            int ox = d->pan_x % step;
            int oy = d->pan_y % step;
            if (ox < 0) ox += step;
            if (oy < 0) oy += step;
            for (int x = cs.rect.x + ox; x < cs.rect.x + cs.rect.w; x += step) {
                kbit_draw_vline(&ui->canvas, x, cs.rect.y, cs.rect.h, ui->theme.row_sep, sc);
            }
            for (int y = cs.rect.y + oy; y < cs.rect.y + cs.rect.h; y += step) {
                kbit_draw_hline(&ui->canvas, cs.rect.x, y, cs.rect.w, ui->theme.row_sep, sc);
            }
            for (int i = 0; i < d->stamp_count; i++) {
                kbit_draw_circle(&ui->canvas,
                                 cs.rect.x + d->stamp_x[i] + d->pan_x,
                                 cs.rect.y + d->stamp_y[i] + d->pan_y,
                                 7 * sc, ui->theme.green);
            }
            kbit_draw_circle(&ui->canvas,
                             cs.rect.x + d->dot_x + d->pan_x,
                             cs.rect.y + d->dot_y + d->pan_y,
                             10 * sc, ui->theme.accent);
            kbit_draw_rect_outline(&ui->canvas, cs.rect, ui->theme.hairline, sc);

            char hud[128];
            snprintf(hud, sizeof(hud), "local=(%d,%d) drag=(%d,%d) pan=(%d,%d) stamps=%d",
                     cs.local_mx, cs.local_my, cs.drag_dx, cs.drag_dy,
                     d->pan_x, d->pan_y, d->stamp_count);
            kbit_draw_text_clipped(&ui->canvas, cs.rect.x + 10 * sc, cs.rect.y + 8 * sc,
                                   cs.rect.w - 20 * sc, hud, ui->theme.text_pri);

            /* Procedural test-pattern scaled nearest vs bilinear */
            static uint32_t pat_px[16 * 16];
            static bool pat_ready = false;
            if (!pat_ready) {
                build_test_pattern(pat_px, 16, 16);
                pat_ready = true;
            }
            kbit_image_t pat = { pat_px, 16, 16, 16, KBIT_IMG_XRGB8888 };
            int sz = 64 * sc;
            if (cs.rect.w > sz * 2 + 32 * sc && cs.rect.h > sz + 48 * sc) {
                int ix = cs.rect.x + cs.rect.w - sz * 2 - 20 * sc;
                int iy = cs.rect.y + cs.rect.h - sz - 12 * sc;
                kbit_draw_text(&ui->canvas, ix, iy - 18 * sc, "nearest", ui->theme.text_dim);
                kbit_draw_image_scaled(&ui->canvas, (kbit_rect_t){ ix, iy, sz, sz },
                                       &pat, false, 255);
                kbit_draw_rect_outline(&ui->canvas, (kbit_rect_t){ ix, iy, sz, sz },
                                       ui->theme.hairline, sc);
                kbit_draw_text(&ui->canvas, ix + sz + 8 * sc, iy - 18 * sc,
                               "bilinear", ui->theme.text_dim);
                kbit_draw_image_scaled(&ui->canvas,
                                       (kbit_rect_t){ ix + sz + 8 * sc, iy, sz, sz },
                                       &pat, true, 255);
                kbit_draw_rect_outline(&ui->canvas,
                                       (kbit_rect_t){ ix + sz + 8 * sc, iy, sz, sz },
                                       ui->theme.hairline, sc);
            }
            kbit_canvas_end(ui);
        }
    } else {
        kbit_split_begin_drag(ui, "lab_split", false, &d->split_ratio, 0.35f, 0.70f, 12);

        kbit_panel_begin(ui, "about_panel", 0, 0, 12, 8, ui->theme.panel_bg, ui->theme.hairline);
        kbit_label(ui, "about_title", "kbit v0.4 - Native Wayland UI", ui->theme.accent);
        kbit_divider(ui);
        kbit_kv_row(ui, "kv_lang", "Core", "Pure C11, Threads=1",
                    ui->theme.text_pri, false);
        kbit_kv_row(ui, "kv_wl", "Wayland", "text-input-v3, popup",
                    ui->theme.green, false);
        kbit_kv_row(ui, "kv_ui", "v0.4 UI", "scroll/text, anim, DnD",
                    ui->theme.text_pri, false);
        kbit_divider(ui);
        kbit_label(ui, "style_hdr", "STYLED TEXT & UTF-8 GLYPHS", ui->theme.text_sec);
        kbit_rect_t sr = kbit_alloc_rect(ui, 0, 20 * sc);
        if (sr.w > 0 && sr.h > 0) {
            int cx = kbit_draw_text_styled(&ui->canvas, sr.x, sr.y, "Bold ",
                                           ui->theme.text_pri, KBIT_TEXT_BOLD);
            cx = kbit_draw_text_styled(&ui->canvas, cx, sr.y, "Italic ",
                                       ui->theme.accent, KBIT_TEXT_ITALIC);
            cx = kbit_draw_text_styled(&ui->canvas, cx, sr.y, "Under ",
                                       ui->theme.green, KBIT_TEXT_UNDERLINE);
            kbit_draw_text_styled(&ui->canvas, cx, sr.y, "Strike",
                                  ui->theme.amber, KBIT_TEXT_STRIKE);
        }
        kbit_label(ui, "glyph_row",
                   "Glyphs: \xE2\x86\x90\xE2\x86\x91\xE2\x86\x92\xE2\x86\x93 "
                   "\xE2\x89\xA0 \xE2\x89\xA4 \xE2\x89\xA5 \xE2\x88\x9E "
                   "\xE2\x98\x85\xE2\x98\x86 \xE2\x9C\x93\xE2\x9C\x95 caf\xC3\xA9",
                   ui->theme.text_sec);
        kbit_divider(ui);
        kbit_label(ui, "dnd_hdr", "INTERNAL DRAG & DROP", ui->theme.text_sec);
        kbit_row_begin(ui, "dnd_row", 32, 10);
        kbit_rect_t src_r = kbit_alloc_rect(ui, 110 * sc, 30 * sc);
        kbit_draw_rect(&ui->canvas, src_r, ui->theme.pill_act_bg);
        kbit_draw_rect_outline(&ui->canvas, src_r, ui->theme.accent, sc);
        kbit_draw_text_clipped(&ui->canvas, src_r.x + 8 * sc, src_r.y + 7 * sc,
                               src_r.w - 16 * sc, "Drag Me", ui->theme.pill_act_fg);
        kbit_dnd_source(ui, "demo_dnd_src", src_r, "demo_item",
                        &d->dnd_payload, sizeof(d->dnd_payload), "Payload");

        kbit_rect_t dst_r = kbit_alloc_rect(ui, 0, 30 * sc);
        const void *dropped_data = NULL;
        size_t dropped_sz = 0;
        bool dst_hov = false;
        kbit_draw_rect(&ui->canvas, dst_r, ui->theme.sub_bg);
        kbit_draw_rect_outline(&ui->canvas, dst_r, ui->theme.hairline, sc);
        if (kbit_dnd_target(ui, "demo_dnd_dst", dst_r, "demo_item",
                            &dropped_data, &dropped_sz, &dst_hov)) {
            d->dnd_count++;
            kbit_toast_show(ui, "Dropped onto target!", 1800, ui->now_ms);
        }
        char dlbl[48];
        snprintf(dlbl, sizeof(dlbl), dst_hov ? "Release to drop" : "Drop target (%d)",
                 d->dnd_count);
        kbit_draw_text_clipped(&ui->canvas, dst_r.x + 8 * sc, dst_r.y + 7 * sc,
                               dst_r.w - 16 * sc, dlbl,
                               dst_hov ? ui->theme.accent : ui->theme.text_sec);
        kbit_row_end(ui);
        kbit_panel_end(ui);

        kbit_split_next(ui);

        kbit_panel_begin(ui, "sa_panel", 0, 0, 12, 8, ui->theme.panel_bg, ui->theme.hairline);
        kbit_label(ui, "sa_hdr", "2D SCROLL AREA (AUTO-H + V/H BARS)", ui->theme.text_sec);
        kbit_divider(ui);
        if (kbit_scroll_area_begin(ui, "lab_sa", &d->lab_scroll, 0, 0, 520 * sc, 0)) {
            for (int i = 0; i < 16; i++) {
                char sid[24], slbl[80];
                snprintf(sid, sizeof(sid), "sa_row_%d", i);
                snprintf(slbl, sizeof(slbl),
                         "Scrollable row #%02d — wide horizontal content for H-scrollbar test",
                         i + 1);
                kbit_label(ui, sid, slbl, (i & 1) ? ui->theme.text_sec : ui->theme.text_pri);
            }
            kbit_scroll_area_end(ui, &d->lab_scroll);
        }
        kbit_panel_end(ui);
        kbit_split_end(ui);
    }

    kbit_body_end(ui);

    kbit_statusbar_begin(ui, "statusbar", 26);
    char status[128];
    snprintf(status, sizeof(status),
             "Tab: focus  Drag split/scrollbar/text  R-click: menu  Ctrl+Q: quit  Selected: #%d",
             d->list.selected_idx + 1);
    kbit_label(ui, "status_text", status, ui->theme.text_sec);
    kbit_statusbar_end(ui);

    /* Non-modal overlays & tooltip (rendered last, above page content) */
    if (d->active_tab == 0) {
        if (kbit_popover_begin(ui, "info_pop", info_anchor, 250, 128, &d->pop_open)) {
            kbit_label(ui, "pop_t", "Deferred Popover", ui->theme.accent);
            kbit_label(ui, "pop_b", "Supports nested dropdowns.", ui->theme.text_sec);
            static const char *const pop_opts[] = { "Fast", "Balanced", "Quality" };
            kbit_dropdown(ui, "pop_dd", "Preset", pop_opts, 3, &d->pop_dd_idx, &d->pop_dd_open);
            if (kbit_button(ui, "btn_pop_close", "Dismiss", KBIT_BTN_PRIMARY)) {
                d->pop_open = false;
            }
            kbit_popover_end(ui);
        }

        if (kbit_context_menu_begin(ui, "ctx_menu", &d->menu_open,
                                    &d->menu_ax, &d->menu_ay, 190)) {
            if (kbit_context_menu_item(ui, "Trigger Toast", "T", false)) {
                d->clicks++;
                kbit_toast_show(ui, "Context menu action", 2000, ui->now_ms);
            }
            if (kbit_context_menu_item(ui, "Toggle Tor", "", false)) {
                d->enable_tor = !d->enable_tor;
            }
            kbit_context_menu_sep(ui);
            if (kbit_context_menu_item(ui, "Reset Controls", "R", false)) {
                reset_controls(d);
            }
            kbit_context_menu_end(ui);
        }

        if (toast_tip_rect.w > 0 && !d->pop_open && !d->menu_open && !d->dd_open) {
            kbit_tooltip(ui, toast_tip_rect, "Show a toast notification (400ms hover)");
        }
    }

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
    demo.acc_open = true;
    demo.split_ratio = 0.52f;
    demo.data_split_ratio = 0.58f;
    demo.gain = 0.65f;
    kbit_anim_set(&demo.gain_anim, demo.gain);
    demo.concurrency = 3;
    demo.selected_row = 0;
    demo.dnd_payload = 1;
    snprintf(demo.notes, sizeof(demo.notes),
             "kbit_text_area supports multiline word-wrap, Up/Down/Enter,\n"
             "drag selection, Ctrl+C/X/V, and coalesced Undo/Redo:\n"
             "  Ctrl+Z undo   |   Ctrl+Shift+Z or Ctrl+Y redo\n"
             "Above: table horizontal scroll + arrow/Page/Home/End nav.");
    demo.dot_x = 180;
    demo.dot_y = 140;
    demo.chip_sel[0] = true;
    demo.chip_vis[0] = demo.chip_vis[1] = demo.chip_vis[2] = true;
    demo.cols[0] = (kbit_table_col_t){ "File", 260.0f, 100.0f, true, true };
    demo.cols[1] = (kbit_table_col_t){ "Size", 140.0f, 64.0f, true, true };
    demo.cols[2] = (kbit_table_col_t){ "Group", 140.0f, 60.0f, true, true };
    demo.cols[3] = (kbit_table_col_t){ "Path", 360.0f, 120.0f, true, false };
    kbit_ui_init(&demo.ui);

    kbit_wl_config_t cfg = {
        .app_id = "kbit-demo",
        .title = "kbit UI demo",
        .init_w = 860,
        .init_h = 560,
        .min_w = 640,
        .min_h = 420,
    };
    kbit_wl_callbacks_t cbs = {
        .on_key = on_key,
        .on_pointer_move = on_move,
        .on_pointer_button_time = on_button_time,
        .on_pointer_leave = on_leave,
        .on_scroll_xy = on_scroll_xy,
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
