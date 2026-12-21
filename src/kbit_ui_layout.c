#include "kbit_ui_internal.h"

#include <math.h>
#include <stdio.h>
#include <string.h>

/* Layout containers, split panes, measurement, and custom widget registration. */

kbit_layout_t *kbit_ui_push_layout(kbit_ui_t *ui, kbit_rect_t r, int pad, int gap,
                                   int dir, int node_idx) {
    if (!ui) return NULL;
    if (ui->stack_depth >= KBIT_UI_MAX_STACK) { ui->stack_overflow_depth++; return NULL; }
    kbit_rect_t prev_clip = kbit_canvas_clip(&ui->canvas, r);
    kbit_layout_t *lay = &ui->stack[ui->stack_depth++];
    *lay = (kbit_layout_t){
        .bounds = r, .clip = ui->canvas.clip, .prev_clip = prev_clip,
        .cur_x = r.x + pad, .cur_y = r.y + pad, .gap = gap, .pad = pad,
        .dir = dir, .node_idx = node_idx
    };
    return lay;
}

void kbit_ui_pop_layout(kbit_ui_t *ui) {
    if (!ui) return;
    if (ui->stack_overflow_depth > 0) { ui->stack_overflow_depth--; return; }
    if (ui->stack_depth <= 1) return;
    kbit_canvas_unclip(&ui->canvas, ui->stack[--ui->stack_depth].prev_clip);
}

void kbit_ui_alloc_labeled_ctrl(kbit_ui_t *ui, const char *label, int ctrl_w, int ctrl_h,
                                kbit_rect_t *out_row, kbit_rect_t *out_ctrl) {
    if (!ui) {
        if (out_row) *out_row = (kbit_rect_t){ 0, 0, 0, 0 };
        if (out_ctrl) *out_ctrl = (kbit_rect_t){ 0, 0, 0, 0 };
        return;
    }
    const char *lbl = label ? label : "";
    int sc = ui->canvas.scale, lbl_w = lbl[0] ? kbit_font_text_width(lbl, sc) : 0;
    int gap = lbl_w > 0 ? kbit_ui_sc_px(ui, 10) : 0;
    kbit_layout_t *lay = kbit_ui_cur_layout(ui);
    kbit_rect_t r = kbit_alloc_rect(ui, (lay && lay->dir == 0) ? 0 : (lbl_w + gap + ctrl_w), ctrl_h);
    int cw = ctrl_w > r.w ? r.w : ctrl_w;
    kbit_rect_t ctrl = (lay && lay->dir == 0) ? (kbit_rect_t){ r.x + r.w - cw, r.y, cw, r.h }
                                              : (kbit_rect_t){ r.x + lbl_w + gap, r.y, cw, r.h };
    if (ctrl.x < r.x) { ctrl.x = r.x; ctrl.w = r.w; }
    if (lbl_w > 0 && ctrl.x > r.x + kbit_ui_sc_px(ui, 4)) {
        kbit_draw_text_clipped(&ui->canvas, r.x, r.y + (r.h - KBIT_FONT_H * sc) / 2,
                               ctrl.x - r.x - kbit_ui_sc_px(ui, 6), lbl, ui->theme.text_pri);
    }
    if (out_row) *out_row = r;
    if (out_ctrl) *out_ctrl = ctrl;
}

kbit_rect_t kbit_alloc_rect(kbit_ui_t *ui, int w, int h) {
    kbit_layout_t *lay = kbit_ui_cur_layout(ui);
    if (!lay) return (kbit_rect_t){ 0, 0, 0, 0 };
    int aw = (lay->bounds.x + lay->bounds.w - lay->pad) - lay->cur_x;
    int ah = (lay->bounds.y + lay->bounds.h - lay->pad) - lay->cur_y;
    int rw = (w <= 0) ? (aw > 0 ? aw : 0) : w;
    int rh = (h <= 0) ? (ah > 0 ? ah : 0) : h;
    kbit_rect_t r = { lay->cur_x, lay->cur_y, rw, rh };
    if (lay->dir == 0) {
        lay->cur_y += rh + lay->gap;
    } else {
        int ih = lay->bounds.h - lay->pad * 2;
        if (ih > rh) r.y = lay->bounds.y + lay->pad + (ih - rh) / 2;
        else if (lay->bounds.h > rh) r.y = lay->bounds.y + (lay->bounds.h - rh) / 2;
        lay->cur_x += rw + lay->gap;
    }
    return r;
}

void kbit_ui_push_box(kbit_ui_t *ui, const char *id, int w, int h,
                      int pad_log, int gap_log, int dir, bool draw_bg,
                      uint32_t bg, bool draw_bdr, uint32_t bdr) {
    if (!ui) return;
    if (ui->stack_depth >= KBIT_UI_MAX_STACK) { ui->stack_overflow_depth++; return; }
    kbit_rect_t r = kbit_alloc_rect(ui, w, h);
    if (draw_bg) kbit_draw_rect(&ui->canvas, r, bg);
    if (draw_bdr) kbit_draw_rect_outline(&ui->canvas, r, bdr, ui->canvas.scale);
    int nidx = kbit_ui_add_node(ui, id, "", KBIT_W_CONTAINER, r, false);
    (void)kbit_ui_push_layout(ui, r, kbit_ui_sc_px(ui, pad_log),
                              kbit_ui_sc_px(ui, gap_log), dir, nidx);
}

void kbit_ui_pop_box(kbit_ui_t *ui) { kbit_ui_pop_layout(ui); }
void kbit_vbox_begin(kbit_ui_t *ui, const char *id, int w, int h, int p, int g) { kbit_ui_push_box(ui, id, w, h, p, g, 0, false, 0, false, 0); }
void kbit_vbox_end(kbit_ui_t *ui) { kbit_ui_pop_layout(ui); }
void kbit_hbox_begin(kbit_ui_t *ui, const char *id, int w, int h, int p, int g) { kbit_ui_push_box(ui, id, w, h, p, g, 1, false, 0, false, 0); }
void kbit_hbox_end(kbit_ui_t *ui) { kbit_ui_pop_layout(ui); }
void kbit_topbar_end(kbit_ui_t *ui) { kbit_ui_pop_layout(ui); }
void kbit_statusbar_end(kbit_ui_t *ui) { kbit_ui_pop_layout(ui); }
void kbit_body_end(kbit_ui_t *ui) { kbit_ui_pop_layout(ui); }
void kbit_row_end(kbit_ui_t *ui) { kbit_ui_pop_layout(ui); }
void kbit_panel_end(kbit_ui_t *ui) { kbit_ui_pop_layout(ui); }
void kbit_split_end(kbit_ui_t *ui) { kbit_ui_pop_layout(ui); }
void kbit_canvas_end(kbit_ui_t *ui) { kbit_ui_pop_layout(ui); }

void kbit_topbar_begin(kbit_ui_t *ui, const char *id, int h_log) {
    if (!ui) return;
    kbit_ui_push_box(ui, id, 0, kbit_ui_sc_px(ui, h_log > 0 ? h_log : 32),
                     8, 8, 1, true, ui->theme.bar_bg, false, 0);
    if (ui->stack_overflow_depth > 0) return;
    kbit_layout_t *lay = kbit_ui_cur_layout(ui);
    if (lay) {
        lay->cur_x = lay->bounds.x + kbit_ui_sc_px(ui, 12);
        kbit_draw_hline(&ui->canvas, lay->bounds.x,
                        lay->bounds.y + lay->bounds.h - ui->canvas.scale,
                        lay->bounds.w, ui->theme.hairline, ui->canvas.scale);
    }
}

void kbit_statusbar_begin(kbit_ui_t *ui, const char *id, int h_log) {
    if (!ui) return;
    if (ui->stack_depth >= KBIT_UI_MAX_STACK) { ui->stack_overflow_depth++; return; }
    int h = kbit_ui_sc_px(ui, h_log > 0 ? h_log : 24);
    kbit_rect_t r = { 0, ui->canvas.h - h, ui->canvas.w, h };
    kbit_draw_rect(&ui->canvas, r, ui->theme.bar_bg);
    kbit_draw_hline(&ui->canvas, r.x, r.y, r.w, ui->theme.hairline, ui->canvas.scale);
    int nidx = kbit_ui_add_node(ui, id, "", KBIT_W_CONTAINER, r, false);
    kbit_layout_t *lay = kbit_ui_push_layout(ui, r, kbit_ui_sc_px(ui, 4),
                                             kbit_ui_sc_px(ui, 8), 1, nidx);
    if (lay) lay->cur_x = r.x + kbit_ui_sc_px(ui, 12);
}

void kbit_body_begin(kbit_ui_t *ui, const char *id, int reserve_bottom_log,
                     int pad_log, int gap_log) {
    kbit_layout_t *lay = kbit_ui_cur_layout(ui);
    if (!lay) return;
    int res = kbit_ui_sc_px(ui, reserve_bottom_log > 0 ? reserve_bottom_log : 0);
    int ah = (lay->bounds.y + lay->bounds.h - lay->pad) - lay->cur_y - res;
    kbit_ui_push_box(ui, id, 0, ah > 1 ? ah : 1, pad_log, gap_log, 0, false, 0, false, 0);
}

void kbit_row_begin(kbit_ui_t *ui, const char *id, int h_log, int gap_log) {
    if (ui) kbit_ui_push_box(ui, id, 0, kbit_ui_sc_px(ui, h_log > 0 ? h_log : 28),
                             0, gap_log, 1, false, 0, false, 0);
}

void kbit_panel_begin(kbit_ui_t *ui, const char *id, int w, int h, int pad, int gap,
                      uint32_t bg, uint32_t bdr) {
    if (ui) kbit_ui_push_box(ui, id, w, h, pad, gap, 0, true,
                             bg ? bg : ui->theme.panel_bg, true,
                             bdr ? bdr : ui->theme.hairline);
}

static bool split_begin_impl(kbit_ui_t *ui, const char *id, bool vertical,
                             float *ratio_ptr, float init_ratio,
                             float min_f, float max_f, int gap) {
    if (!ui) return false;
    if (ui->stack_depth >= KBIT_UI_MAX_STACK) { ui->stack_overflow_depth++; return false; }
    if (!isfinite(min_f) || min_f < 0.05f) min_f = 0.05f;
    if (!isfinite(max_f) || max_f > 0.95f) max_f = 0.95f;
    if (max_f < min_f) max_f = min_f;

    float old_r = ratio_ptr ? *ratio_ptr : init_ratio;
    float cur_r = isfinite(old_r) ? old_r : 0.5f;
    if (cur_r < min_f) cur_r = min_f;
    if (cur_r > max_f) cur_r = max_f;

    int sc = ui->canvas.scale >= 1 ? ui->canvas.scale : 1;
    int g = kbit_ui_sc_px(ui, gap > 0 ? gap : 0);
    kbit_rect_t r = kbit_alloc_rect(ui, 0, 0);
    int nidx = kbit_ui_add_node(ui, id, "", KBIT_W_CONTAINER, r, false);
    int raw = (vertical ? r.h : r.w) - g, span = raw > 0 ? raw : 0;

    bool changed = false, hov = false, dragging = false;
    char hid[KBIT_UI_ID_MAX] = "";
    if (ratio_ptr) {
        const char *cid = (nidx >= 0) ? ui->nodes[nidx].id : (id ? id : "");
        snprintf(hid, sizeof(hid), "%.57s_split", cid);
        int hh = kbit_ui_sc_px(ui, 3);
        if (g / 2 > hh) hh = g / 2;
        int p0 = (int)((float)span * cur_r);
        if (span > 0 && p0 < 1) p0 = 1;
        if (p0 > span) p0 = span;
        kbit_rect_t hhit = vertical
            ? (kbit_rect_t){ r.x, r.y + p0 + g / 2 - hh, r.w, hh * 2 }
            : (kbit_rect_t){ r.x + p0 + g / 2 - hh, r.y, hh * 2, r.h };
        hov = kbit_ui_hit_visible(ui, kbit_rect_intersect(hhit, r));
        dragging = ui->resize_id[0] && hid[0] && strcmp(ui->resize_id, hid) == 0 && ui->mouse_down;

        if (hov && kbit_ui_mouse_pressed(ui, KBIT_BTN_LEFT)) {
            if (ui->click_count >= 2) {
                cur_r = 0.5f < min_f ? min_f : (0.5f > max_f ? max_f : 0.5f);
                ui->resize_id[0] = '\0';
                dragging = false;
            } else {
                kbit_ui_copy_str(ui->resize_id, sizeof(ui->resize_id), hid);
                ui->resize_start_val = cur_r;
                ui->resize_start_px = vertical ? ui->mouse_y : ui->mouse_x;
                dragging = true;
            }
            ui->wants_redraw = true;
        }
        if (dragging && ui->mouse_down) {
            float nr = ui->resize_start_val +
                       (float)((vertical ? ui->mouse_y : ui->mouse_x) - ui->resize_start_px) /
                       (float)(span > 0 ? span : 1);
            cur_r = nr < min_f ? min_f : (nr > max_f ? max_f : nr);
            ui->wants_redraw = true;
        }
        if (hov || dragging) ui->cursor = vertical ? KBIT_CURSOR_ROW_RESIZE : KBIT_CURSOR_COL_RESIZE;
        *ratio_ptr = cur_r;
        changed = fabsf(cur_r - old_r) > 1e-6f;
    }

    int p1 = (int)((float)span * cur_r);
    if (p1 < 1) p1 = ratio_ptr ? (span > 0 ? 1 : 0) : 1;
    if (ratio_ptr && p1 > span) p1 = span;
    int p2 = (vertical ? r.h : r.w) - g - p1;
    if (p2 < 0) p2 = 0;

    uint32_t col = dragging ? ui->theme.accent : (hov ? ui->theme.text_dim : ui->theme.hairline);
    int th = (hov || dragging) ? (sc * 2) : sc;
    kbit_rect_t first, second, hr;
    if (vertical) {
        first = (kbit_rect_t){ r.x, r.y, r.w, p1 };
        second = (kbit_rect_t){ r.x, r.y + p1 + g, r.w, p2 };
        hr = (kbit_rect_t){ r.x, r.y + p1, r.w, g > 0 ? g : sc };
        if (ratio_ptr || g > 0) kbit_draw_hline(&ui->canvas, r.x, r.y + p1 + g / 2 - (th - sc) / 2, r.w, col, th);
    } else {
        first = (kbit_rect_t){ r.x, r.y, p1, r.h };
        second = (kbit_rect_t){ r.x + p1 + g, r.y, p2, r.h };
        hr = (kbit_rect_t){ r.x + p1, r.y, g > 0 ? g : sc, r.h };
        if (ratio_ptr || g > 0) kbit_draw_vline(&ui->canvas, r.x + p1 + g / 2 - (th - sc) / 2, r.y, r.h, col, th);
    }
    if (ratio_ptr) {
        int hidx = kbit_ui_add_node(ui, hid, "", KBIT_W_SPLIT_HANDLE, kbit_rect_intersect(hr, r), true);
        if (hidx >= 0) { ui->nodes[hidx].hovered = hov; ui->nodes[hidx].active = dragging; ui->nodes[hidx].parent_idx = nidx; }
    }
    kbit_layout_t *lay = kbit_ui_push_layout(ui, first, 0, 0, 0, nidx);
    if (lay) { lay->is_split = true; lay->split_second = second; }
    return changed;
}

void kbit_split_begin(kbit_ui_t *ui, const char *id, bool vertical, float ratio, int gap) {
    (void)split_begin_impl(ui, id, vertical, NULL, ratio, 0.05f, 0.95f, gap);
}

bool kbit_split_begin_drag(kbit_ui_t *ui, const char *id, bool vertical,
                           float *ratio, float min_frac, float max_frac, int gap) {
    return (ui && ratio) && split_begin_impl(ui, id, vertical, ratio, *ratio, min_frac, max_frac, gap);
}

void kbit_split_next(kbit_ui_t *ui) {
    if (!ui || ui->stack_overflow_depth > 0) return;
    kbit_layout_t *lay = kbit_ui_cur_layout(ui);
    if (!lay || !lay->is_split) return;
    kbit_canvas_unclip(&ui->canvas, lay->prev_clip);
    lay->bounds = lay->split_second;
    (void)kbit_canvas_clip(&ui->canvas, lay->bounds);
    lay->clip = ui->canvas.clip;
    lay->cur_x = lay->bounds.x; lay->cur_y = lay->bounds.y;
    lay->is_split = false;
}

void kbit_grid_begin(kbit_ui_t *ui, const char *id, kbit_grid_t *g,
                     int cols, int gap_log, int row_h_log) {
    if (!ui || !g) return;
    *g = (kbit_grid_t){
        .cols = cols > 0 ? cols : 1,
        .gap = kbit_ui_sc_px(ui, gap_log > 0 ? gap_log : 0),
        .row_h = kbit_ui_sc_px(ui, row_h_log > 0 ? row_h_log : 28)
    };
    kbit_layout_t *lay = kbit_ui_cur_layout(ui);
    if (!lay) return;
    int aw = (lay->bounds.x + lay->bounds.w - lay->pad) - lay->cur_x;
    int ah = (lay->bounds.y + lay->bounds.h - lay->pad) - lay->cur_y;
    g->bounds = (kbit_rect_t){ lay->cur_x, lay->cur_y, aw > 0 ? aw : 0, ah > 0 ? ah : 0 };
    g->prev_clip = kbit_canvas_clip(&ui->canvas, g->bounds);
    (void)kbit_ui_add_node(ui, id, "", KBIT_W_CONTAINER, g->bounds, false);
}

kbit_rect_t kbit_grid_cell(kbit_ui_t *ui, kbit_grid_t *g, int colspan) {
    (void)ui;
    if (!g || g->cols <= 0) return (kbit_rect_t){ 0, 0, 0, 0 };
    if (colspan < 1) colspan = 1;
    if (colspan > g->cols) colspan = g->cols;
    if (g->cur_col + colspan > g->cols) { g->cur_col = 0; g->cur_row++; }

    int64_t uw = (int64_t)g->bounds.w - (int64_t)g->gap * (g->cols - 1);
    if (uw < 0) uw = 0;
    int ec = g->cur_col + colspan;
    int x0 = g->bounds.x + (int)((uw * g->cur_col) / g->cols) + g->gap * g->cur_col;
    int x1 = g->bounds.x + (int)((uw * ec) / g->cols) + g->gap * (ec - 1);
    kbit_rect_t cell = { x0, g->bounds.y + g->cur_row * (g->row_h + g->gap), x1 > x0 ? x1 - x0 : 0, g->row_h };
    if ((g->cur_col = ec) >= g->cols) { g->cur_col = 0; g->cur_row++; }
    return cell;
}

void kbit_grid_end(kbit_ui_t *ui, kbit_grid_t *g) {
    if (!ui || !g) return;
    kbit_canvas_unclip(&ui->canvas, g->prev_clip);
    int rows = g->cur_row + (g->cur_col > 0 ? 1 : 0);
    int th = rows > 0 ? (rows * g->row_h + (rows - 1) * g->gap) : 0;
    kbit_layout_t *lay = kbit_ui_cur_layout(ui);
    if (!lay) return;
    if (lay->dir == 0) lay->cur_y += th + (th > 0 ? lay->gap : 0);
    else               lay->cur_x += g->bounds.w + lay->gap;
}

bool kbit_canvas_begin(kbit_ui_t *ui, const char *id, int w, int h, kbit_canvas_state_t *out) {
    if (out) memset(out, 0, sizeof(*out));
    if (!ui || ui->stack_depth >= KBIT_UI_MAX_STACK) return false;

    kbit_rect_t r = kbit_alloc_rect(ui, w, h);
    int nidx = kbit_ui_add_node(ui, id, "", KBIT_W_CANVAS, r, true);
    const char *nid = (nidx >= 0) ? ui->nodes[nidx].id : "";
    bool hov = kbit_ui_hit_visible(ui, r);
    bool act = ui->active_id[0] && nid[0] && strcmp(ui->active_id, nid) == 0;
    bool lp = hov && kbit_ui_mouse_pressed(ui, KBIT_BTN_LEFT);
    bool rp = hov && kbit_ui_mouse_pressed(ui, KBIT_BTN_RIGHT);
    if (lp || rp) {
        kbit_ui_copy_str(ui->active_id, sizeof(ui->active_id), nid);
        act = true;
        if (lp && nid[0]) kbit_ui_set_focus_id(ui, nid);
    }
    bool drag = act && ui->mouse_down_mask != 0;
    if (nidx >= 0) {
        ui->nodes[nidx].hovered = hov;
        ui->nodes[nidx].active = drag || lp || rp;
        ui->nodes[nidx].focused = kbit_ui_is_focused(ui, nid);
    }
    if (out) {
        *out = (kbit_canvas_state_t){
            .rect = r, .local_mx = ui->mouse_x - r.x, .local_my = ui->mouse_y - r.y,
            .drag_dx = drag ? (ui->mouse_x - ui->drag_start_x) : 0,
            .drag_dy = drag ? (ui->mouse_y - ui->drag_start_y) : 0,
            .hovered = hov, .pressed = lp || (act && kbit_ui_mouse_down(ui, KBIT_BTN_LEFT)),
            .dragging = drag, .clicked = lp, .right_clicked = rp,
            .double_clicked = lp && (ui->click_count >= 2),
            .scroll_x = hov ? ui->scroll_delta_x : 0.0, .scroll_y = hov ? ui->scroll_delta : 0.0
        };
    }
    return (r.w > 0 && r.h > 0) && kbit_ui_push_layout(ui, r, 0, 0, 0, nidx) != NULL;
}

void kbit_spacer(kbit_ui_t *ui, int size_log) {
    kbit_layout_t *lay = kbit_ui_cur_layout(ui);
    if (!lay) return;
    int px = kbit_ui_sc_px(ui, size_log > 0 ? size_log : 8);
    if (lay->dir == 0) lay->cur_y += px; else lay->cur_x += px;
}

void kbit_spacer_flex(kbit_ui_t *ui, int reserve_tail_px) {
    kbit_layout_t *lay = kbit_ui_cur_layout(ui);
    if (!lay) return;
    int rt = reserve_tail_px > 0 ? reserve_tail_px : 0;
    if (lay->dir == 1) {
        int tx = (lay->bounds.x + lay->bounds.w - lay->pad) - rt;
        if (tx > lay->cur_x) lay->cur_x = tx;
    } else {
        int ty = (lay->bounds.y + lay->bounds.h - lay->pad) - rt;
        if (ty > lay->cur_y) lay->cur_y = ty;
    }
}

static int measure_padded(const kbit_ui_t *ui, const char *s, int pad_log) {
    int sc = (ui && ui->canvas.scale >= 1) ? ui->canvas.scale : 1;
    return kbit_font_text_width(s ? s : "", sc) + sc * pad_log;
}
int kbit_measure_button_w(const kbit_ui_t *ui, const char *label) { return measure_padded(ui, label, 20); }
int kbit_measure_badge_w(const kbit_ui_t *ui, const char *text) { return measure_padded(ui, text, 14); }

void kbit_divider(kbit_ui_t *ui) {
    kbit_layout_t *lay = kbit_ui_cur_layout(ui);
    if (!lay) return;
    int t = ui->canvas.scale;
    kbit_rect_t r = (lay->dir == 0) ? kbit_alloc_rect(ui, 0, t) : kbit_alloc_rect(ui, t, 0);
    if (lay->dir == 0) kbit_draw_hline(&ui->canvas, r.x, r.y, r.w, ui->theme.hairline, t);
    else               kbit_draw_vline(&ui->canvas, r.x, r.y, r.h, ui->theme.hairline, t);
    (void)kbit_ui_add_node(ui, NULL, "", KBIT_W_DIVIDER, r, false);
}

int kbit_register_custom(kbit_ui_t *ui, const char *id, const char *label,
                         kbit_rect_t r, bool interactive,
                         bool *out_clicked, bool *out_hovered) {
    kbit_ui_act_t a = kbit_ui_interact(ui, id, label, KBIT_W_CUSTOM, r, interactive, false, true);
    if (out_clicked) *out_clicked = a.clicked;
    if (out_hovered) *out_hovered = a.hovered;
    return a.node_idx;
}
