#include "kbit_ui_internal.h"

#include <math.h>
#include <stdio.h>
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
        /* Vertically center items inside hbox (fall back to full height when rh exceeds inner height) */
        int inner_h = lay->bounds.h - lay->pad * 2;
        if (inner_h > rh) {
            r.y = lay->bounds.y + lay->pad + (inner_h - rh) / 2;
        } else if (lay->bounds.h > rh) {
            r.y = lay->bounds.y + (lay->bounds.h - rh) / 2;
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

bool kbit_split_begin_drag(kbit_ui_t *ui, const char *id, bool vertical,
                           float *ratio, float min_frac, float max_frac, int gap) {
    if (!ui || !ratio || ui->stack_depth >= KBIT_UI_MAX_STACK) return false;
    if (!isfinite(min_frac) || min_frac < 0.05f) min_frac = 0.05f;
    if (!isfinite(max_frac) || max_frac > 0.95f) max_frac = 0.95f;
    if (max_frac < min_frac) max_frac = min_frac;

    float old_ratio = *ratio;
    float cur_ratio = isfinite(old_ratio) ? old_ratio : 0.5f;
    if (cur_ratio < min_frac) cur_ratio = min_frac;
    if (cur_ratio > max_frac) cur_ratio = max_frac;

    int sc = (ui->canvas.scale >= 1) ? ui->canvas.scale : 1;
    int g = kbit_ui_sc_px(ui, gap > 0 ? gap : 0);
    kbit_rect_t r = kbit_alloc_rect(ui, 0, 0);
    int nidx = kbit_ui_add_node(ui, id, "", KBIT_W_CONTAINER, r, false);
    const char *cid = (nidx >= 0) ? ui->nodes[nidx].id : (id ? id : "");

    char handle_id[KBIT_UI_ID_MAX];
    snprintf(handle_id, sizeof(handle_id), "%s_split", cid);

    int raw_span = (vertical ? r.h : r.w) - g;
    int span = (raw_span > 0) ? raw_span : 0;
    int drag_span = (span > 0) ? span : 1;
    int hit_half = kbit_ui_sc_px(ui, 3);
    if (g / 2 > hit_half) hit_half = g / 2;

    int p1 = (int)((float)span * cur_ratio);
    if (span > 0 && p1 < 1) p1 = 1;
    if (p1 > span) p1 = span;

    kbit_rect_t handle_hit;
    if (vertical) {
        int cy = r.y + p1 + g / 2;
        handle_hit = (kbit_rect_t){ r.x, cy - hit_half, r.w, hit_half * 2 };
    } else {
        int cx = r.x + p1 + g / 2;
        handle_hit = (kbit_rect_t){ cx - hit_half, r.y, hit_half * 2, r.h };
    }
    handle_hit = kbit_rect_intersect(handle_hit, r);

    bool hov = kbit_ui_hit_visible(ui, handle_hit);
    bool dragging = (ui->resize_id[0] && handle_id[0] &&
                     strcmp(ui->resize_id, handle_id) == 0 && ui->mouse_down);

    if (hov && kbit_ui_mouse_pressed(ui, KBIT_BTN_LEFT)) {
        if (ui->click_count >= 2) {
            float reset = 0.5f;
            if (reset < min_frac) reset = min_frac;
            if (reset > max_frac) reset = max_frac;
            cur_ratio = reset;
            ui->resize_id[0] = '\0';
            dragging = false;
            ui->wants_redraw = true;
        } else {
            kbit_ui_copy_str(ui->resize_id, sizeof(ui->resize_id), handle_id);
            ui->resize_start_val = cur_ratio;
            ui->resize_start_px = vertical ? ui->mouse_y : ui->mouse_x;
            dragging = true;
            ui->wants_redraw = true;
        }
    }

    if (dragging && ui->mouse_down) {
        int cur_px = vertical ? ui->mouse_y : ui->mouse_x;
        float delta = (float)(cur_px - ui->resize_start_px) / (float)drag_span;
        float next_r = ui->resize_start_val + delta;
        if (next_r < min_frac) next_r = min_frac;
        if (next_r > max_frac) next_r = max_frac;
        cur_ratio = next_r;
        ui->wants_redraw = true;
    }

    if (hov || dragging) {
        ui->cursor = vertical ? KBIT_CURSOR_ROW_RESIZE : KBIT_CURSOR_COL_RESIZE;
    }

    *ratio = cur_ratio;
    bool changed = (fabsf(cur_ratio - old_ratio) > 1e-6f);

    p1 = (int)((float)span * cur_ratio);
    if (span > 0 && p1 < 1) p1 = 1;
    if (p1 > span) p1 = span;
    int p2 = span - p1;

    uint32_t line_col = dragging ? ui->theme.accent
                                 : (hov ? ui->theme.text_dim : ui->theme.hairline);
    int line_thick = (hov || dragging) ? (sc * 2) : sc;

    kbit_rect_t first, second, handle_rect;
    if (vertical) {
        first = (kbit_rect_t){ r.x, r.y, r.w, p1 };
        second = (kbit_rect_t){ r.x, r.y + p1 + g, r.w, p2 };
        int ly = r.y + p1 + g / 2;
        handle_rect = (kbit_rect_t){ r.x, r.y + p1, r.w, g > 0 ? g : sc };
        kbit_draw_hline(&ui->canvas, r.x, ly - (line_thick - sc) / 2, r.w,
                        line_col, line_thick);
    } else {
        first = (kbit_rect_t){ r.x, r.y, p1, r.h };
        second = (kbit_rect_t){ r.x + p1 + g, r.y, p2, r.h };
        int lx = r.x + p1 + g / 2;
        handle_rect = (kbit_rect_t){ r.x + p1, r.y, g > 0 ? g : sc, r.h };
        kbit_draw_vline(&ui->canvas, lx - (line_thick - sc) / 2, r.y, r.h,
                        line_col, line_thick);
    }
    handle_rect = kbit_rect_intersect(handle_rect, r);

    int hidx = kbit_ui_add_node(ui, handle_id, "", KBIT_W_SPLIT_HANDLE, handle_rect, true);
    if (hidx >= 0) {
        ui->nodes[hidx].hovered = hov;
        ui->nodes[hidx].active = dragging;
        ui->nodes[hidx].parent_idx = nidx;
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

    return changed;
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

void kbit_grid_begin(kbit_ui_t *ui, const char *id, kbit_grid_t *g,
                     int cols, int gap_log, int row_h_log) {
    if (!ui || !g) return;
    memset(g, 0, sizeof(*g));
    g->cols = (cols > 0) ? cols : 1;
    g->gap = kbit_ui_sc_px(ui, gap_log > 0 ? gap_log : 0);
    g->row_h = kbit_ui_sc_px(ui, row_h_log > 0 ? row_h_log : 28);
    g->cur_col = 0;
    g->cur_row = 0;

    kbit_layout_t *lay = kbit_ui_cur_layout(ui);
    if (!lay) return;
    int avail_w = (lay->bounds.x + lay->bounds.w - lay->pad) - lay->cur_x;
    int avail_h = (lay->bounds.y + lay->bounds.h - lay->pad) - lay->cur_y;
    if (avail_w < 0) avail_w = 0;
    if (avail_h < 0) avail_h = 0;
    g->bounds = (kbit_rect_t){ lay->cur_x, lay->cur_y, avail_w, avail_h };
    g->prev_clip = kbit_canvas_clip(&ui->canvas, g->bounds);
    (void)kbit_ui_add_node(ui, id, "", KBIT_W_CONTAINER, g->bounds, false);
}

kbit_rect_t kbit_grid_cell(kbit_ui_t *ui, kbit_grid_t *g, int colspan) {
    (void)ui;
    if (!g || g->cols <= 0) return (kbit_rect_t){ 0, 0, 0, 0 };
    if (colspan < 1) colspan = 1;
    if (colspan > g->cols) colspan = g->cols;

    if (g->cur_col + colspan > g->cols) {
        g->cur_col = 0;
        g->cur_row++;
    }

    int64_t total_gaps = (int64_t)g->gap * (int64_t)(g->cols - 1);
    int64_t usable_w = (int64_t)g->bounds.w - total_gaps;
    if (usable_w < 0) usable_w = 0;

    int end_col = g->cur_col + colspan;
    int x0 = g->bounds.x + (int)((usable_w * (int64_t)g->cur_col) / g->cols) +
             g->gap * g->cur_col;
    int x1 = g->bounds.x + (int)((usable_w * (int64_t)end_col) / g->cols) +
             g->gap * (end_col - 1);
    int cw = x1 - x0;
    if (cw < 0) cw = 0;

    int cy = g->bounds.y + g->cur_row * (g->row_h + g->gap);
    kbit_rect_t cell = { x0, cy, cw, g->row_h };

    g->cur_col += colspan;
    if (g->cur_col >= g->cols) {
        g->cur_col = 0;
        g->cur_row++;
    }
    return cell;
}

void kbit_grid_end(kbit_ui_t *ui, kbit_grid_t *g) {
    if (!ui || !g) return;
    kbit_canvas_unclip(&ui->canvas, g->prev_clip);
    int rows_used = g->cur_row + (g->cur_col > 0 ? 1 : 0);
    int total_h = (rows_used > 0)
                      ? (rows_used * g->row_h + (rows_used - 1) * g->gap)
                      : 0;
    kbit_layout_t *lay = kbit_ui_cur_layout(ui);
    if (lay) {
        if (lay->dir == 0) {
            lay->cur_y += total_h + (total_h > 0 ? lay->gap : 0);
        } else {
            lay->cur_x += g->bounds.w + lay->gap;
        }
    }
}

bool kbit_canvas_begin(kbit_ui_t *ui, const char *id, int w, int h,
                       kbit_canvas_state_t *out) {
    if (out) memset(out, 0, sizeof(*out));
    if (!ui || ui->stack_depth >= KBIT_UI_MAX_STACK) return false;

    kbit_rect_t r = kbit_alloc_rect(ui, w, h);
    int nidx = kbit_ui_add_node(ui, id, "", KBIT_W_CANVAS, r, true);
    const char *nid = (nidx >= 0) ? ui->nodes[nidx].id : "";

    bool hov = kbit_ui_hit_visible_layer(ui, r, ui->modal_depth + ui->overlay_depth);
    bool is_active = (ui->active_id[0] && nid[0] && strcmp(ui->active_id, nid) == 0);
    bool left_pressed = hov && kbit_ui_mouse_pressed(ui, KBIT_BTN_LEFT);
    bool right_pressed = hov && kbit_ui_mouse_pressed(ui, KBIT_BTN_RIGHT);

    if (left_pressed || right_pressed) {
        kbit_ui_copy_str(ui->active_id, sizeof(ui->active_id), nid);
        is_active = true;
        if (left_pressed && nid[0]) kbit_ui_set_focus_id(ui, nid);
    }

    bool dragging = is_active && (ui->mouse_down_mask != 0);
    bool pressed = left_pressed || (is_active && kbit_ui_mouse_down(ui, KBIT_BTN_LEFT));

    if (nidx >= 0) {
        ui->nodes[nidx].hovered = hov;
        ui->nodes[nidx].active = dragging || left_pressed || right_pressed;
        ui->nodes[nidx].focused = (ui->focus_id[0] && nid[0] &&
                                   strcmp(ui->focus_id, nid) == 0);
    }

    if (out) {
        out->rect = r;
        out->local_mx = ui->mouse_x - r.x;
        out->local_my = ui->mouse_y - r.y;
        out->drag_dx = dragging ? (ui->mouse_x - ui->drag_start_x) : 0;
        out->drag_dy = dragging ? (ui->mouse_y - ui->drag_start_y) : 0;
        out->hovered = hov;
        out->pressed = pressed;
        out->dragging = dragging;
        out->clicked = left_pressed;
        out->right_clicked = right_pressed;
        out->double_clicked = left_pressed && (ui->click_count >= 2);
        out->scroll_x = hov ? ui->scroll_delta_x : 0.0;
        out->scroll_y = hov ? ui->scroll_delta : 0.0;
    }

    if (r.w <= 0 || r.h <= 0) return false;

    kbit_rect_t prev_clip = kbit_canvas_clip(&ui->canvas, r);
    kbit_layout_t *lay = &ui->stack[ui->stack_depth++];
    memset(lay, 0, sizeof(*lay));
    lay->bounds = r;
    lay->clip = ui->canvas.clip;
    lay->prev_clip = prev_clip;
    lay->cur_x = r.x;
    lay->cur_y = r.y;
    lay->dir = 0;
    lay->node_idx = nidx;
    return true;
}

void kbit_canvas_end(kbit_ui_t *ui) { kbit_ui_pop_box(ui); }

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
