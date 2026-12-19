#include "kbit_ui_internal.h"

#include <math.h>
#include <string.h>

/* Layout containers, split panes, measurement, and custom widget registration. */

kbit_rect_t kbit_alloc_rect(kbit_ui_t *ui, int w, int h) {
    kbit_layout_t *lay = kbit_ui_cur_layout(ui);
    if (!lay) return (kbit_rect_t){ 0, 0, 0, 0 };

    int avail_w = (lay->bounds.x + lay->bounds.w - lay->pad) - lay->cur_x;
    int avail_h = (lay->bounds.y + lay->bounds.h - lay->pad) - lay->cur_y;
    if (avail_w < 0) avail_w = 0;
    if (avail_h < 0) avail_h = 0;

    int rw = (w <= 0) ? avail_w : w;
    int rh = (h <= 0) ? avail_h : h;

    kbit_rect_t r = { lay->cur_x, lay->cur_y, rw, rh };
    if (lay->dir == 0) {
        lay->cur_y += rh + lay->gap;
    } else {
        /* Vertically center items inside hbox when shorter than container inner height */
        int inner_h = lay->bounds.h - lay->pad * 2;
        if (inner_h > rh) {
            r.y = lay->bounds.y + lay->pad + (inner_h - rh) / 2;
        }
        lay->cur_x += rw + lay->gap;
    }
    return r;
}

void kbit_ui_push_box(kbit_ui_t *ui, const char *id, int w, int h,
                     int pad_log, int gap_log, int dir, bool draw_bg,
                     uint32_t bg, bool draw_bdr, uint32_t bdr) {
    if (ui->stack_depth >= KBIT_UI_MAX_STACK) return;
    int pad = kbit_ui_sc_px(ui, pad_log);
    int gap = kbit_ui_sc_px(ui, gap_log);
    kbit_rect_t r = kbit_alloc_rect(ui, w, h);

    if (draw_bg) kbit_draw_rect(&ui->canvas, r, bg);
    if (draw_bdr) kbit_draw_rect_outline(&ui->canvas, r, bdr, ui->canvas.scale);

    int nidx = kbit_ui_add_node(ui, id, "", KBIT_W_CONTAINER, r, false);
    kbit_rect_t prev_clip = kbit_canvas_clip(&ui->canvas, r);

    kbit_layout_t *lay = &ui->stack[ui->stack_depth++];
    memset(lay, 0, sizeof(*lay));
    lay->bounds = r;
    lay->clip = ui->canvas.clip;
    lay->prev_clip = prev_clip;
    lay->pad = pad;
    lay->gap = gap;
    lay->cur_x = r.x + pad;
    lay->cur_y = r.y + pad;
    lay->dir = dir;
    lay->node_idx = nidx;
}

void kbit_ui_pop_box(kbit_ui_t *ui) {
    if (ui->stack_depth <= 1) return;
    kbit_layout_t *lay = &ui->stack[--ui->stack_depth];
    kbit_canvas_unclip(&ui->canvas, lay->prev_clip);
}

void kbit_vbox_begin(kbit_ui_t *ui, const char *id, int w, int h, int pad, int gap) {
    kbit_ui_push_box(ui, id, w, h, pad, gap, 0, false, 0, false, 0);
}

void kbit_vbox_end(kbit_ui_t *ui) { kbit_ui_pop_box(ui); }

void kbit_hbox_begin(kbit_ui_t *ui, const char *id, int w, int h, int pad, int gap) {
    kbit_ui_push_box(ui, id, w, h, pad, gap, 1, false, 0, false, 0);
}

void kbit_hbox_end(kbit_ui_t *ui) { kbit_ui_pop_box(ui); }

void kbit_topbar_begin(kbit_ui_t *ui, const char *id, int h_log) {
    int h = kbit_ui_sc_px(ui, h_log > 0 ? h_log : 32);
    kbit_ui_push_box(ui, id, 0, h, 8, 8, 1, true, ui->theme.bar_bg, false, 0);
    kbit_layout_t *lay = kbit_ui_cur_layout(ui);
    if (lay) {
        lay->cur_x = lay->bounds.x + kbit_ui_sc_px(ui, 12);
        kbit_draw_hline(&ui->canvas, lay->bounds.x, lay->bounds.y + lay->bounds.h - ui->canvas.scale,
                        lay->bounds.w, ui->theme.hairline, ui->canvas.scale);
    }
}

void kbit_topbar_end(kbit_ui_t *ui) { kbit_ui_pop_box(ui); }

void kbit_statusbar_begin(kbit_ui_t *ui, const char *id, int h_log) {
    int h = kbit_ui_sc_px(ui, h_log > 0 ? h_log : 24);
    if (ui->stack_depth >= KBIT_UI_MAX_STACK) return;
    kbit_rect_t r = { 0, ui->canvas.h - h, ui->canvas.w, h };
    kbit_draw_rect(&ui->canvas, r, ui->theme.bar_bg);
    kbit_draw_hline(&ui->canvas, r.x, r.y, r.w, ui->theme.hairline, ui->canvas.scale);

    int nidx = kbit_ui_add_node(ui, id, "", KBIT_W_CONTAINER, r, false);
    kbit_rect_t prev_clip = kbit_canvas_clip(&ui->canvas, r);

    kbit_layout_t *lay = &ui->stack[ui->stack_depth++];
    memset(lay, 0, sizeof(*lay));
    lay->bounds = r;
    lay->clip = ui->canvas.clip;
    lay->prev_clip = prev_clip;
    lay->pad = kbit_ui_sc_px(ui, 4);
    lay->gap = kbit_ui_sc_px(ui, 8);
    lay->cur_x = r.x + kbit_ui_sc_px(ui, 12);
    lay->cur_y = r.y + kbit_ui_sc_px(ui, 4);
    lay->dir = 1;
    lay->node_idx = nidx;
}

void kbit_statusbar_end(kbit_ui_t *ui) { kbit_ui_pop_box(ui); }

void kbit_body_begin(kbit_ui_t *ui, const char *id, int reserve_bottom_log,
                     int pad_log, int gap_log) {
    kbit_layout_t *lay = kbit_ui_cur_layout(ui);
    if (!lay) return;
    int reserve = kbit_ui_sc_px(ui, reserve_bottom_log > 0 ? reserve_bottom_log : 0);
    int avail_h = (lay->bounds.y + lay->bounds.h - lay->pad) - lay->cur_y - reserve;
    if (avail_h < 1) avail_h = 1;
    kbit_ui_push_box(ui, id, 0, avail_h, pad_log, gap_log, 0, false, 0, false, 0);
}

void kbit_body_end(kbit_ui_t *ui) { kbit_ui_pop_box(ui); }

void kbit_row_begin(kbit_ui_t *ui, const char *id, int h_log, int gap_log) {
    int h = kbit_ui_sc_px(ui, h_log > 0 ? h_log : 28);
    kbit_ui_push_box(ui, id, 0, h, 0, gap_log, 1, false, 0, false, 0);
}

void kbit_row_end(kbit_ui_t *ui) { kbit_ui_pop_box(ui); }

void kbit_panel_begin(kbit_ui_t *ui, const char *id, int w, int h, int pad, int gap,
                      uint32_t bg, uint32_t bdr) {
    uint32_t fill = bg ? bg : ui->theme.panel_bg;
    uint32_t line = bdr ? bdr : ui->theme.hairline;
    kbit_ui_push_box(ui, id, w, h, pad, gap, 0, true, fill, true, line);
}

void kbit_panel_end(kbit_ui_t *ui) { kbit_ui_pop_box(ui); }

void kbit_split_begin(kbit_ui_t *ui, const char *id, bool vertical, float ratio, int gap) {
    if (ui->stack_depth >= KBIT_UI_MAX_STACK) return;
    if (!isfinite(ratio) || ratio < 0.05f) ratio = 0.05f;
    if (ratio > 0.95f) ratio = 0.95f;
    int g = kbit_ui_sc_px(ui, gap > 0 ? gap : 0);
    kbit_rect_t r = kbit_alloc_rect(ui, 0, 0);
    int nidx = kbit_ui_add_node(ui, id, "", KBIT_W_CONTAINER, r, false);

    kbit_rect_t first, second;
    if (vertical) {
        int h1 = (int)((float)(r.h - g) * ratio);
        if (h1 < 1) h1 = 1;
        int h2 = r.h - g - h1;
        if (h2 < 0) h2 = 0;
        first = (kbit_rect_t){ r.x, r.y, r.w, h1 };
        second = (kbit_rect_t){ r.x, r.y + h1 + g, r.w, h2 };
        if (g > 0) {
            kbit_draw_hline(&ui->canvas, r.x, r.y + h1 + g / 2, r.w,
                            ui->theme.hairline, ui->canvas.scale);
        }
    } else {
        int w1 = (int)((float)(r.w - g) * ratio);
        if (w1 < 1) w1 = 1;
        int w2 = r.w - g - w1;
        if (w2 < 0) w2 = 0;
        first = (kbit_rect_t){ r.x, r.y, w1, r.h };
        second = (kbit_rect_t){ r.x + w1 + g, r.y, w2, r.h };
        if (g > 0) {
            kbit_draw_vline(&ui->canvas, r.x + w1 + g / 2, r.y, r.h,
                            ui->theme.hairline, ui->canvas.scale);
        }
    }

    kbit_rect_t prev_clip = kbit_canvas_clip(&ui->canvas, first);
    kbit_layout_t *lay = &ui->stack[ui->stack_depth++];
    memset(lay, 0, sizeof(*lay));
    lay->bounds = first;
    lay->clip = ui->canvas.clip;
    lay->prev_clip = prev_clip;
    lay->cur_x = first.x;
    lay->cur_y = first.y;
    lay->dir = 0;
    lay->node_idx = nidx;
    lay->is_split = true;
    lay->split_second = second;
}

void kbit_split_next(kbit_ui_t *ui) {
    kbit_layout_t *lay = kbit_ui_cur_layout(ui);
    if (!lay || !lay->is_split) return;
    kbit_canvas_unclip(&ui->canvas, lay->prev_clip);
    lay->bounds = lay->split_second;
    (void)kbit_canvas_clip(&ui->canvas, lay->bounds);
    lay->clip = ui->canvas.clip;
    lay->cur_x = lay->bounds.x;
    lay->cur_y = lay->bounds.y;
    lay->is_split = false;
}

void kbit_split_end(kbit_ui_t *ui) { kbit_ui_pop_box(ui); }

void kbit_spacer(kbit_ui_t *ui, int size_log) {
    kbit_layout_t *lay = kbit_ui_cur_layout(ui);
    if (!lay) return;
    int px = kbit_ui_sc_px(ui, size_log > 0 ? size_log : 8);
    if (lay->dir == 0) lay->cur_y += px;
    else lay->cur_x += px;
}

void kbit_spacer_flex(kbit_ui_t *ui, int reserve_tail_px) {
    kbit_layout_t *lay = kbit_ui_cur_layout(ui);
    if (!lay) return;
    if (reserve_tail_px < 0) reserve_tail_px = 0;
    if (lay->dir == 1) {
        int target_x = (lay->bounds.x + lay->bounds.w - lay->pad) - reserve_tail_px;
        if (target_x > lay->cur_x) lay->cur_x = target_x;
    } else {
        int target_y = (lay->bounds.y + lay->bounds.h - lay->pad) - reserve_tail_px;
        if (target_y > lay->cur_y) lay->cur_y = target_y;
    }
}

int kbit_measure_button_w(const kbit_ui_t *ui, const char *label) {
    int sc = ui ? ui->canvas.scale : 1;
    if (sc < 1) sc = 1;
    return kbit_font_text_width(label ? label : "", sc) + sc * 20;
}

int kbit_measure_badge_w(const kbit_ui_t *ui, const char *text) {
    int sc = ui ? ui->canvas.scale : 1;
    if (sc < 1) sc = 1;
    return kbit_font_text_width(text ? text : "", sc) + sc * 14;
}

void kbit_divider(kbit_ui_t *ui) {
    kbit_layout_t *lay = kbit_ui_cur_layout(ui);
    if (!lay) return;
    int t = ui->canvas.scale;
    kbit_rect_t r;
    if (lay->dir == 0) {
        r = kbit_alloc_rect(ui, 0, t);
        kbit_draw_hline(&ui->canvas, r.x, r.y, r.w, ui->theme.hairline, t);
    } else {
        r = kbit_alloc_rect(ui, t, 0);
        kbit_draw_vline(&ui->canvas, r.x, r.y, r.h, ui->theme.hairline, t);
    }
    (void)kbit_ui_add_node(ui, NULL, "", KBIT_W_DIVIDER, r, false);
}

int kbit_register_custom(kbit_ui_t *ui, const char *id, const char *label,
                         kbit_rect_t r, bool interactive,
                         bool *out_clicked, bool *out_hovered) {
    int idx = kbit_ui_add_node(ui, id, label, KBIT_W_CUSTOM, r, interactive);
    bool hov = interactive && kbit_ui_hit_visible(ui, r);
    bool clk = false;
    if (hov) {
        ui->cursor = KBIT_CURSOR_POINTER;
        if (ui->mouse_pressed) {
            clk = true;
            if (idx >= 0) kbit_ui_set_focus_id(ui, ui->nodes[idx].id);
        }
    }
    if (idx >= 0) {
        ui->nodes[idx].hovered = hov;
        ui->nodes[idx].active = clk;
        ui->nodes[idx].focused = (ui->focus_id[0] && strcmp(ui->focus_id, ui->nodes[idx].id) == 0);
    }
    if (out_clicked) *out_clicked = clk;
    if (out_hovered) *out_hovered = hov;
    return idx;
}
