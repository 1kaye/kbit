#include "kbit_ui_internal.h"

#include <limits.h>
#include <stdio.h>
#include <string.h>

/* Virtualized scroll list (with draggable scrollbar thumb, track page-jump,
 * fractional wheel scrolling), grouped section headers, and sortable/resizable
 * tables. Zero heap allocations per frame. */

static inline int ui_layer(const kbit_ui_t *ui) {
    return ui->modal_depth + ui->overlay_depth;
}

static inline int clamp_int(int v, int lo, int hi) {
    if (v < lo) return lo;
    if (v > hi) return hi;
    return v;
}

/* ---- Shared overflow-safe interactive vertical scrollbar ---- */

static void scrollbar_geom_i64(kbit_rect_t trk, int64_t total_px, int view_px,
                               int scroll_px, int sc, kbit_rect_t *out_thumb) {
    int min_thm = 16 * sc;
    if (min_thm > trk.h) min_thm = trk.h;
    int64_t tot = total_px;
    int64_t vw = view_px > 0 ? (int64_t)view_px : 1;
    int64_t scr = scroll_px > 0 ? (int64_t)scroll_px : 0;
    while (tot > INT_MAX) {
        tot >>= 1;
        vw = vw > 1 ? (vw >> 1) : 1;
        scr >>= 1;
    }
    int64_t thm_h64 = tot > 0 ? (((int64_t)trk.h * vw) / tot) : (int64_t)trk.h;
    int thm_h = (int)thm_h64;
    if (thm_h < min_thm) thm_h = min_thm;
    if (thm_h > trk.h) thm_h = trk.h;

    int64_t max_scroll = tot > vw ? (tot - vw) : 0;
    if (scr > max_scroll) scr = max_scroll;
    int avail = trk.h - thm_h;
    int thm_y = trk.y + (max_scroll > 0 ? (int)(((int64_t)avail * scr) / max_scroll) : 0);
    *out_thumb = (kbit_rect_t){ trk.x, thm_y, trk.w, thm_h };
}

static void scrollbar_draw_i64(kbit_canvas_t *c, kbit_rect_t trk,
                               int64_t total_px, int view_px, int scroll_px,
                               uint32_t trk_rgb, uint32_t thm_rgb) {
    int64_t tot = total_px;
    int64_t vw = view_px;
    int64_t scr = scroll_px;
    while (tot > INT_MAX) {
        tot >>= 1;
        vw = vw > 1 ? (vw >> 1) : 1;
        scr >>= 1;
    }
    kbit_draw_scrollbar(c, trk, (int)tot, (int)vw, (int)scr, trk_rgb, thm_rgb);
}

static bool scrollbar_interact_i64(kbit_ui_t *ui, const char *sb_id,
                                   kbit_rect_t draw_trk, kbit_rect_t hit_trk,
                                   int64_t total_px, int view_px, int *scroll_px,
                                   int layer, bool *out_hov, bool *out_drag) {
    if (out_hov) *out_hov = false;
    if (out_drag) *out_drag = false;
    if (!ui || !scroll_px || total_px <= (int64_t)view_px || view_px <= 0) {
        if (ui && sb_id && ui->scroll_drag_id[0] != '\0' &&
            strcmp(ui->scroll_drag_id, sb_id) == 0) {
            ui->scroll_drag_id[0] = '\0';
        }
        return false;
    }

    int sc = ui->canvas.scale;
    int64_t max_scroll64 = total_px - (int64_t)view_px;
    int max_scroll = max_scroll64 > (int64_t)INT_MAX ? INT_MAX : (int)max_scroll64;
    *scroll_px = clamp_int(*scroll_px, 0, max_scroll);

    kbit_rect_t thumb;
    scrollbar_geom_i64(draw_trk, total_px, view_px, *scroll_px, sc, &thumb);

    bool is_drag = (ui->scroll_drag_id[0] != '\0' && sb_id && sb_id[0] != '\0' &&
                    strcmp(ui->scroll_drag_id, sb_id) == 0);
    bool changed = false;

    if (is_drag) {
        if (ui->mouse_down && !ui->mouse_released) {
            int avail = draw_trk.h - thumb.h;
            if (avail > 0) {
                int rel = clamp_int((ui->mouse_y - ui->scroll_drag_offset) - draw_trk.y, 0, avail);
                int64_t ns = (((int64_t)rel * (int64_t)max_scroll) + (avail / 2)) / (int64_t)avail;
                int clamped = ns > (int64_t)max_scroll ? max_scroll : (int)ns;
                if (clamped != *scroll_px) {
                    *scroll_px = clamped;
                    changed = true;
                }
            }
            ui->cursor = KBIT_CURSOR_GRABBING;
            ui->wants_redraw = true;
        } else {
            ui->scroll_drag_id[0] = '\0';
            is_drag = false;
        }
    } else if (kbit_ui_hit_visible_layer(ui, hit_trk, layer)) {
        if (out_hov) *out_hov = true;
        if (ui->mouse_pressed) {
            if (ui->mouse_y >= thumb.y && ui->mouse_y < thumb.y + thumb.h) {
                kbit_ui_copy_str(ui->scroll_drag_id, sizeof(ui->scroll_drag_id), sb_id);
                ui->scroll_drag_offset = ui->mouse_y - thumb.y;
                ui->scroll_drag_start_off = *scroll_px;
                is_drag = true;
                ui->cursor = KBIT_CURSOR_GRABBING;
                ui->wants_redraw = true;
            } else {
                int page = (view_px > sc * 16) ? (view_px * 7 / 8) : view_px;
                if (page < 1) page = 1;
                if (ui->mouse_y < thumb.y) {
                    *scroll_px = clamp_int(*scroll_px - page, 0, max_scroll);
                } else {
                    *scroll_px = clamp_int(*scroll_px + page, 0, max_scroll);
                }
                changed = true;
                ui->wants_redraw = true;
            }
        }
    }

    if (out_drag) *out_drag = is_drag;
    return changed;
}

static void scroll_list_sb_rects(kbit_ui_t *ui, kbit_rect_t list_rect,
                                 kbit_rect_t *out_draw, kbit_rect_t *out_hit) {
    int sc = ui->canvas.scale;
    int draw_w = kbit_ui_sc_px(ui, 3);
    int hit_w = kbit_ui_sc_px(ui, 8);
    if (out_draw) {
        *out_draw = (kbit_rect_t){
            list_rect.x + list_rect.w - draw_w - sc,
            list_rect.y + sc * 2,
            draw_w,
            list_rect.h > sc * 4 ? (list_rect.h - sc * 4) : 0
        };
    }
    if (out_hit) {
        *out_hit = (kbit_rect_t){
            list_rect.x + list_rect.w - hit_w,
            list_rect.y,
            hit_w,
            list_rect.h
        };
    }
}

/* ---- Virtualized Scroll List ---- */

void kbit_scroll_list_begin(kbit_ui_t *ui, const char *id, kbit_scroll_state_t *st,
                            int item_count, int item_h_log, int h_px) {
    if (!ui || !st) return;
    int layer = ui_layer(ui);
    int ih = kbit_ui_sc_px(ui, item_h_log > 0 ? item_h_log : 28);
    kbit_rect_t r = kbit_alloc_rect(ui, 0, h_px);

    st->item_count = item_count > 0 ? item_count : 0;
    st->item_h = ih;
    st->view_h = r.h;
    st->list_rect = r;

    int64_t total_h64 = (st->item_count > 0 && ih > 0)
                            ? ((int64_t)st->item_count * (int64_t)ih)
                            : 0;
    int64_t max_scroll64 = total_h64 > (int64_t)r.h ? (total_h64 - (int64_t)r.h) : 0;
    int max_scroll = max_scroll64 > (int64_t)INT_MAX ? INT_MAX : (int)max_scroll64;

    int idx = kbit_ui_add_node(ui, id, "", KBIT_W_SCROLL_LIST, r, true);
    st->list_node_idx = idx;
    const char *nid = (idx >= 0) ? ui->nodes[idx].id : "";

    char sb_id[KBIT_UI_ID_MAX];
    snprintf(sb_id, sizeof(sb_id), "%.59s#sb", nid);

    /* Interactive scrollbar thumb drag / track click-to-jump */
    kbit_rect_t sb_draw, sb_hit;
    scroll_list_sb_rects(ui, r, &sb_draw, &sb_hit);
    bool sb_hov = false, sb_drag = false;
    (void)scrollbar_interact_i64(ui, sb_id, sb_draw, sb_hit, total_h64, r.h,
                                 &st->scroll_px, layer, &sb_hov, &sb_drag);

    bool hov = kbit_ui_hit_visible_layer(ui, r, layer);
    if (hov && !sb_drag && ui->scroll_delta != 0.0 && max_scroll > 0) {
        /* Snappy on ±1 notch, smooth pixel-level steps on fractional touchpad scroll */
        int64_t step = (int64_t)(ui->scroll_delta * (double)ih * 1.5);
        if (step == 0) step = ui->scroll_delta > 0.0 ? 1 : -1;
        int64_t sp = (int64_t)st->scroll_px + step;
        if (sp < 0) sp = 0;
        if (sp > max_scroll) sp = max_scroll;
        st->scroll_px = (int)sp;
        ui->wants_redraw = true;
    }

    bool focused = (ui->focus_id[0] != '\0' && nid[0] != '\0' &&
                    strcmp(ui->focus_id, nid) == 0);

    if ((hov || sb_drag) && ui->mouse_pressed && nid[0] != '\0') {
        kbit_ui_set_focus_id(ui, nid);
        focused = true;
    }

    if (focused && ui->has_key && st->item_count > 0) {
        int page = (ih > 0) ? (r.h / ih) : 1;
        if (page < 1) page = 1;
        bool nav_moved = false;
        if (ui->key_sym == KBIT_KEY_DOWN) {
            if (st->selected_idx < 0) st->selected_idx = 0;
            else if (st->selected_idx + 1 < st->item_count) st->selected_idx++;
            nav_moved = true;
            ui->has_key = false;
            ui->key_consumed = true;
        } else if (ui->key_sym == KBIT_KEY_UP) {
            if (st->selected_idx < 0) st->selected_idx = st->item_count - 1;
            else if (st->selected_idx > 0) st->selected_idx--;
            nav_moved = true;
            ui->has_key = false;
            ui->key_consumed = true;
        } else if (ui->key_sym == KBIT_KEY_PAGE_DOWN) {
            if (st->selected_idx < 0) st->selected_idx = 0;
            else st->selected_idx = (st->selected_idx <= st->item_count - 1 - page)
                                        ? (st->selected_idx + page)
                                        : (st->item_count - 1);
            nav_moved = true;
            ui->has_key = false;
            ui->key_consumed = true;
        } else if (ui->key_sym == KBIT_KEY_PAGE_UP) {
            if (st->selected_idx < 0) st->selected_idx = 0;
            else st->selected_idx = (st->selected_idx > page) ? (st->selected_idx - page) : 0;
            nav_moved = true;
            ui->has_key = false;
            ui->key_consumed = true;
        } else if (ui->key_sym == KBIT_KEY_HOME) {
            st->selected_idx = 0;
            nav_moved = true;
            ui->has_key = false;
            ui->key_consumed = true;
        } else if (ui->key_sym == KBIT_KEY_END) {
            st->selected_idx = st->item_count - 1;
            nav_moved = true;
            ui->has_key = false;
            ui->key_consumed = true;
        }
        /* Keep selected item in view using int64_t */
        if (nav_moved && st->selected_idx >= 0) {
            int64_t sel_top = (int64_t)st->selected_idx * (int64_t)ih;
            int64_t sel_bot = sel_top + (int64_t)ih;
            int64_t sp = (int64_t)st->scroll_px;
            if (sel_top < sp) sp = sel_top;
            if (sel_bot > sp + (int64_t)r.h) sp = sel_bot - (int64_t)r.h;
            if (sp < 0) sp = 0;
            if (sp > max_scroll) sp = max_scroll;
            st->scroll_px = (int)sp;
        }
    }

    st->scroll_px = clamp_int(st->scroll_px, 0, max_scroll);
    if (st->selected_idx >= st->item_count) st->selected_idx = st->item_count - 1;

    int64_t vf = (ih > 0) ? ((int64_t)st->scroll_px / (int64_t)ih) : 0;
    int64_t vl = (ih > 0)
                     ? (((int64_t)st->scroll_px + (int64_t)r.h + (int64_t)ih - 1) / (int64_t)ih)
                     : 0;
    if (vf < 0) vf = 0;
    if (vl > (int64_t)st->item_count) vl = (int64_t)st->item_count;
    if (vf > vl) vf = vl;
    st->visible_first = (int)vf;
    st->visible_last = (int)vl;

    if (idx >= 0) {
        ui->nodes[idx].hovered = hov || sb_hov;
        ui->nodes[idx].focused = focused;
    }
    st->prev_clip = kbit_canvas_clip(&ui->canvas, r);
}

void kbit_scroll_section(kbit_ui_t *ui, const char *title) {
    if (!ui) return;
    int sc = ui->canvas.scale;
    int h = KBIT_FONT_H * sc + kbit_ui_sc_px(ui, 8);
    kbit_rect_t r = kbit_alloc_rect(ui, 0, h);
    int pad_x = kbit_ui_sc_px(ui, 8);
    int ty = r.y + kbit_ui_sc_px(ui, 4);

    if (title && *title) {
        kbit_draw_text_clipped(&ui->canvas, r.x + pad_x, ty,
                               r.w > pad_x * 2 ? (r.w - pad_x * 2) : 0,
                               title, ui->theme.text_sec);
    }
    kbit_draw_hline(&ui->canvas, r.x, r.y + r.h - sc, r.w, ui->theme.hairline, sc);
    (void)kbit_ui_add_node(ui, NULL, title ? title : "", KBIT_W_LABEL, r, false);
}

bool kbit_scroll_list_item(kbit_ui_t *ui, kbit_scroll_state_t *st, int idx,
                           const char *id, const char *label,
                           kbit_rect_t *out_rect, bool *out_clicked, bool *out_hovered) {
    if (out_clicked) *out_clicked = false;
    if (out_hovered) *out_hovered = false;
    if (!ui || !st || idx < st->visible_first || idx >= st->visible_last) return false;

    int sc = ui->canvas.scale;
    int layer = ui_layer(ui);
    int64_t total_h64 = (int64_t)st->item_count * (int64_t)st->item_h;
    bool has_sb = (total_h64 > (int64_t)st->view_h && st->view_h > 0);
    int sb_w = has_sb ? kbit_ui_sc_px(ui, 8) : 0;

    int64_t y64 = (int64_t)st->list_rect.y + (int64_t)idx * (int64_t)st->item_h -
                  (int64_t)st->scroll_px;
    if (y64 < INT_MIN / 2) y64 = INT_MIN / 2;
    if (y64 > INT_MAX / 2) y64 = INT_MAX / 2;

    kbit_rect_t r = {
        st->list_rect.x,
        (int)y64,
        st->list_rect.w - sb_w,
        st->item_h
    };
    if (r.w < 0) r.w = 0;

    const char *list_nid = (st->list_node_idx >= 0) ? ui->nodes[st->list_node_idx].id : "";
    char sb_id[KBIT_UI_ID_MAX];
    snprintf(sb_id, sizeof(sb_id), "%.59s#sb", list_nid);
    bool sb_dragging = (ui->scroll_drag_id[0] != '\0' && strcmp(ui->scroll_drag_id, sb_id) == 0);

    bool sel = (st->selected_idx == idx);
    bool hov = !sb_dragging && kbit_ui_hit_visible_layer(ui, r, layer);
    bool clicked = false;
    if (hov) {
        ui->cursor = KBIT_CURSOR_POINTER;
        if (ui->mouse_pressed) {
            st->selected_idx = idx;
            sel = true;
            clicked = true;
            if (st->list_node_idx >= 0) {
                kbit_ui_set_focus_id(ui, list_nid);
            }
        }
    }

    if (sel) kbit_draw_rect(&ui->canvas, r, ui->theme.row_sel);
    else if (hov) kbit_draw_rect(&ui->canvas, r, ui->theme.row_hover);
    if (sel) kbit_draw_vline(&ui->canvas, r.x, r.y, r.h, ui->theme.accent, sc * 2);
    kbit_draw_hline(&ui->canvas, r.x, r.y + r.h - sc, r.w, ui->theme.row_sep, sc);

    kbit_rect_t vis = kbit_rect_intersect(r, st->list_rect);
    int nidx = kbit_ui_add_node(ui, id, label ? label : "", KBIT_W_LIST_ITEM, vis, true);
    if (nidx >= 0) {
        ui->nodes[nidx].hovered = hov;
        ui->nodes[nidx].active = sel;
        ui->nodes[nidx].parent_idx = st->list_node_idx;
    }

    if (out_rect) *out_rect = r;
    if (out_clicked) *out_clicked = clicked;
    if (out_hovered) *out_hovered = hov;
    return true;
}

void kbit_scroll_list_end(kbit_ui_t *ui, kbit_scroll_state_t *st) {
    if (!ui || !st) return;
    int64_t total_h64 = (int64_t)st->item_count * (int64_t)st->item_h;
    if (total_h64 > (int64_t)st->view_h && st->view_h > 0) {
        kbit_rect_t sb_draw, sb_hit;
        scroll_list_sb_rects(ui, st->list_rect, &sb_draw, &sb_hit);
        const char *nid = (st->list_node_idx >= 0) ? ui->nodes[st->list_node_idx].id : "";
        char sb_id[KBIT_UI_ID_MAX];
        snprintf(sb_id, sizeof(sb_id), "%.59s#sb", nid);
        bool is_drag = (ui->scroll_drag_id[0] != '\0' && strcmp(ui->scroll_drag_id, sb_id) == 0);
        bool is_hov = kbit_ui_hit_visible_layer(ui, sb_hit, ui_layer(ui));
        uint32_t thm_col = is_drag ? ui->theme.text_sec
                                   : (is_hov ? ui->theme.text_dim : ui->theme.scroll_thm);
        scrollbar_draw_i64(&ui->canvas, sb_draw, total_h64, st->view_h, st->scroll_px,
                           ui->theme.scroll_trk, thm_col);
    }
    kbit_canvas_unclip(&ui->canvas, st->prev_clip);
}

/* ---- Sortable, Resizable, Scrollable Table ---- */

static void table_compute_cols(kbit_table_t *st, int avail_w, int sc) {
    int used_w = 0;
    int flex_count = 0;
    int min_px[KBIT_TABLE_MAX_COLS];

    for (int i = 0; i < st->ncols; i++) {
        kbit_table_col_t *c = &st->cols[i];
        int mp = c->min_width > 0.0f ? (int)(c->min_width * (float)sc + 0.5f) : (24 * sc);
        if (mp <= 0) mp = 24 * sc;
        min_px[i] = mp;

        if (c->width > 1.0f) {
            int cw = (int)(c->width * (float)sc + 0.5f);
            if (cw < mp) cw = mp;
            st->col_w[i] = cw;
            used_w += cw;
        } else if (c->width > 0.0f && c->width <= 1.0f) {
            int cw = (int)(c->width * (float)avail_w + 0.5f);
            if (cw < mp) cw = mp;
            st->col_w[i] = cw;
            used_w += cw;
        } else {
            st->col_w[i] = 0;
            flex_count++;
        }
    }

    if (flex_count > 0) {
        int rem = avail_w - used_w;
        if (rem < 0) rem = 0;
        int each = rem / flex_count;
        int extra = rem - each * flex_count;
        for (int i = 0; i < st->ncols; i++) {
            if (st->cols[i].width <= 0.0f) {
                int cw = each + (extra > 0 ? 1 : 0);
                if (extra > 0) extra--;
                if (cw < min_px[i]) cw = min_px[i];
                st->col_w[i] = cw;
            }
        }
    }

    int cx = st->rect.x;
    for (int i = 0; i < st->ncols; i++) {
        st->col_x[i] = cx;
        cx += st->col_w[i];
    }
}

static void draw_sort_arrow(kbit_canvas_t *c, int cx, int cy, bool desc, int sc, uint32_t col) {
    /* Crisp small 5x3 monochrome triangle scaled by sc */
    int rows = 3;
    for (int r = 0; r < rows; r++) {
        int half = desc ? (rows - 1 - r) : r;
        int w = (half * 2 + 1) * sc;
        int x = cx - half * sc;
        int y = cy + r * sc;
        kbit_draw_rect(c, (kbit_rect_t){ x, y, w, sc }, col);
    }
}

static void table_sb_rects(const kbit_table_t *st, int sc,
                           kbit_rect_t *out_draw, kbit_rect_t *out_hit) {
    int body_y = st->rect.y + st->header_h;
    int body_h = st->rect.h - st->header_h;
    if (body_h < 0) body_h = 0;
    int draw_w = 3 * sc;
    int hit_w = 8 * sc;
    if (out_draw) {
        *out_draw = (kbit_rect_t){
            st->rect.x + st->rect.w - draw_w - sc,
            body_y + sc * 2,
            draw_w,
            body_h > sc * 4 ? (body_h - sc * 4) : 0
        };
    }
    if (out_hit) {
        *out_hit = (kbit_rect_t){
            st->rect.x + st->rect.w - hit_w,
            body_y,
            hit_w,
            body_h
        };
    }
}

bool kbit_table_begin(kbit_ui_t *ui, const char *id, kbit_table_t *st,
                      kbit_table_col_t *cols, int ncols, int *scroll_px,
                      int content_h, kbit_table_sort_t *sort_io, int h_px) {
    if (!ui || !st) return false;
    memset(st, 0, sizeof(*st));
    st->prev_clip = ui->canvas.clip;
    st->node_idx = -1;
    st->cur_row = -1;

    kbit_rect_t r = kbit_alloc_rect(ui, 0, h_px);
    st->rect = r;
    if (!cols || ncols <= 0 || r.w <= 0 || r.h <= 0) {
        return false;
    }

    int sc = ui->canvas.scale;
    int layer = ui_layer(ui);
    st->cols = cols;
    st->ncols = ncols > KBIT_TABLE_MAX_COLS ? KBIT_TABLE_MAX_COLS : ncols;
    st->scroll_ptr = scroll_px;
    st->content_h = content_h > 0 ? content_h : 0;

    int header_h = KBIT_FONT_H * sc + kbit_ui_sc_px(ui, 8);
    if (header_h > r.h) header_h = r.h;
    st->header_h = header_h;

    kbit_rect_t body = { r.x, r.y + header_h, r.w, r.h - header_h };
    bool has_sb = (st->content_h > body.h && body.h > 0);
    int sb_reserve = has_sb ? kbit_ui_sc_px(ui, 8) : 0;
    int avail_w = body.w - sb_reserve;
    if (avail_w < 0) avail_w = 0;

    int idx = kbit_ui_add_node(ui, id, "", KBIT_W_TABLE, r, true);
    st->node_idx = idx;
    const char *nid = (idx >= 0) ? ui->nodes[idx].id : "";

    table_compute_cols(st, avail_w, sc);

    /* Column divider resize handling */
    int hovered_div = -1;
    int active_div = -1;
    int handle_hw = kbit_ui_sc_px(ui, 4);
    for (int i = 0; i < st->ncols; i++) {
        if (!cols[i].resizable) continue;
        char rid[KBIT_UI_ID_MAX];
        snprintf(rid, sizeof(rid), "%.56s#c%d", nid, i);

        int edge_x = st->col_x[i] + st->col_w[i];
        kbit_rect_t hr = { edge_x - handle_hw, r.y, handle_hw * 2, header_h };

        if (ui->resize_id[0] != '\0' && strcmp(ui->resize_id, rid) == 0) {
            if (ui->mouse_down && !ui->mouse_released) {
                float dx_log = (float)(ui->mouse_x - ui->resize_start_px) / (float)sc;
                float new_w = ui->resize_start_val + dx_log;
                float min_log = cols[i].min_width > 0.0f ? cols[i].min_width : 24.0f;
                if (min_log < 2.0f) min_log = 2.0f;
                if (new_w < min_log) new_w = min_log;
                cols[i].width = new_w;
                st->resizing = true;
                active_div = i;
                ui->cursor = KBIT_CURSOR_COL_RESIZE;
                ui->wants_redraw = true;
            } else {
                ui->resize_id[0] = '\0';
            }
        } else if (!st->resizing && kbit_ui_hit_visible_layer(ui, hr, layer)) {
            hovered_div = i;
            ui->cursor = KBIT_CURSOR_COL_RESIZE;
            if (ui->mouse_pressed) {
                kbit_ui_copy_str(ui->resize_id, sizeof(ui->resize_id), rid);
                ui->resize_start_val = (float)st->col_w[i] / (float)sc;
                ui->resize_start_px = ui->mouse_x;
                st->resizing = true;
                active_div = i;
                ui->cursor = KBIT_CURSOR_COL_RESIZE;
                ui->wants_redraw = true;
            }
        }
    }
    if (st->resizing) {
        table_compute_cols(st, avail_w, sc);
    }

    /* Draw header background & columns */
    kbit_rect_t hdr = { r.x, r.y, r.w, header_h };
    kbit_draw_rect(&ui->canvas, hdr, ui->theme.bar_bg);

    int pad_x = kbit_ui_sc_px(ui, 6);
    int label_y = r.y + (header_h - KBIT_FONT_H * sc) / 2;
    for (int i = 0; i < st->ncols; i++) {
        int cx = st->col_x[i];
        int cw = st->col_w[i];
        if (cw <= 0 || cx >= r.x + avail_w) continue;
        int vis_w = (cx + cw > r.x + avail_w) ? (r.x + avail_w - cx) : cw;

        int inset_l = (i > 0 && cols[i - 1].resizable) ? handle_hw : 0;
        int inset_r = cols[i].resizable ? handle_hw : 0;
        int click_w = vis_w - inset_l - inset_r;
        kbit_rect_t click_r = { cx + inset_l, r.y, click_w > 0 ? click_w : 0, header_h };

        if (cols[i].sortable && !st->resizing && hovered_div < 0 &&
            kbit_ui_hit_visible_layer(ui, click_r, layer)) {
            ui->cursor = KBIT_CURSOR_POINTER;
            kbit_draw_rect(&ui->canvas, (kbit_rect_t){ cx, r.y, vis_w, header_h },
                           ui->theme.row_hover);
            if (ui->mouse_pressed) {
                if (sort_io) {
                    if (sort_io->sort_col == i) {
                        sort_io->sort_desc = !sort_io->sort_desc;
                    } else {
                        sort_io->sort_col = i;
                        sort_io->sort_desc = false;
                    }
                }
                st->sort_changed = true;
                ui->wants_redraw = true;
            }
        }

        bool is_sorted = (sort_io && sort_io->sort_col == i);
        int arrow_space = is_sorted ? (10 * sc) : 0;
        int text_w = vis_w - pad_x * 2 - arrow_space;
        if (cols[i].label && text_w > 0) {
            kbit_draw_text_clipped(&ui->canvas, cx + pad_x, label_y, text_w,
                                   cols[i].label,
                                   is_sorted ? ui->theme.text_pri : ui->theme.text_sec);
        }
        if (is_sorted && vis_w >= pad_x * 2 + 6 * sc) {
            int ax = cx + vis_w - pad_x - 3 * sc;
            int ay = r.y + (header_h - 3 * sc) / 2;
            draw_sort_arrow(&ui->canvas, ax, ay, sort_io->sort_desc, sc, ui->theme.accent);
        }

        if (cols[i].resizable && cx + vis_w < r.x + r.w) {
            uint32_t dcol = (active_div == i || hovered_div == i)
                                ? ui->theme.text_dim
                                : ui->theme.hairline;
            kbit_draw_vline(&ui->canvas, cx + vis_w - sc, r.y + sc * 2,
                            header_h > sc * 4 ? (header_h - sc * 4) : header_h,
                            dcol, sc);
        }
    }
    kbit_draw_hline(&ui->canvas, r.x, r.y + header_h - sc, r.w, ui->theme.hairline, sc);

    /* Scrollbar & wheel handling for table body */
    int local_scroll = 0;
    int *sp_ptr = scroll_px ? scroll_px : &local_scroll;
    int max_scroll = has_sb ? (st->content_h - body.h) : 0;
    *sp_ptr = clamp_int(*sp_ptr, 0, max_scroll);

    if (has_sb && scroll_px) {
        char sb_id[KBIT_UI_ID_MAX];
        snprintf(sb_id, sizeof(sb_id), "%.59s#sb", nid);
        kbit_rect_t sb_draw, sb_hit;
        table_sb_rects(st, sc, &sb_draw, &sb_hit);
        bool sb_hov = false, sb_drag = false;
        (void)scrollbar_interact_i64(ui, sb_id, sb_draw, sb_hit,
                                     (int64_t)st->content_h, body.h,
                                     sp_ptr, layer, &sb_hov, &sb_drag);
        if (!sb_drag && ui->scroll_delta != 0.0 &&
            kbit_ui_hit_visible_layer(ui, body, layer)) {
            int step_base = kbit_ui_sc_px(ui, 24);
            int step = (int)(ui->scroll_delta * (double)step_base * 1.5);
            if (step == 0) step = ui->scroll_delta > 0.0 ? 1 : -1;
            *sp_ptr = clamp_int(*sp_ptr + step, 0, max_scroll);
            ui->wants_redraw = true;
        }
    }

    st->scroll_px = *sp_ptr;
    st->row_y = body.y - st->scroll_px;
    st->prev_clip = kbit_canvas_clip(&ui->canvas, body);
    return true;
}

bool kbit_table_row_begin(kbit_ui_t *ui, kbit_table_t *st, int row_idx,
                          int row_h_log, bool selected, bool *clicked_out) {
    if (clicked_out) *clicked_out = false;
    if (!ui || !st || st->ncols <= 0) return false;

    int sc = ui->canvas.scale;
    int rh = kbit_ui_sc_px(ui, row_h_log > 0 ? row_h_log : 24);
    int body_y = st->rect.y + st->header_h;
    int body_h = st->rect.h - st->header_h;
    if (body_h <= 0) return false;

    bool has_sb = (st->content_h > body_h);
    int sb_w = has_sb ? kbit_ui_sc_px(ui, 8) : 0;

    int64_t y64 = (row_idx >= 0)
                      ? ((int64_t)body_y + (int64_t)row_idx * (int64_t)rh - (int64_t)st->scroll_px)
                      : (int64_t)st->row_y;
    if (y64 < INT_MIN / 2) y64 = INT_MIN / 2;
    if (y64 > INT_MAX / 2) y64 = INT_MAX / 2;

    kbit_rect_t r = {
        st->rect.x,
        (int)y64,
        st->rect.w > sb_w ? (st->rect.w - sb_w) : 0,
        rh
    };
    st->row_rect = r;
    st->cur_row = row_idx;

    if (r.y + r.h <= body_y || r.y >= body_y + body_h) {
        if (row_idx < 0) st->row_y += rh;
        return false;
    }

    const char *nid = (st->node_idx >= 0) ? ui->nodes[st->node_idx].id : "";
    char sb_id[KBIT_UI_ID_MAX];
    snprintf(sb_id, sizeof(sb_id), "%.59s#sb", nid);
    bool sb_dragging = (ui->scroll_drag_id[0] != '\0' && strcmp(ui->scroll_drag_id, sb_id) == 0);

    bool hov = !st->resizing && !sb_dragging &&
               kbit_ui_hit_visible_layer(ui, r, ui_layer(ui));
    bool clicked = false;
    if (hov) {
        if (clicked_out) ui->cursor = KBIT_CURSOR_POINTER;
        if (ui->mouse_pressed) clicked = true;
    }

    if (selected) {
        kbit_draw_rect(&ui->canvas, r, ui->theme.row_sel);
        kbit_draw_vline(&ui->canvas, r.x, r.y, r.h, ui->theme.accent, sc * 2);
    } else if (hov) {
        kbit_draw_rect(&ui->canvas, r, ui->theme.row_hover);
    } else if (row_idx >= 0 && (row_idx & 1) != 0) {
        kbit_draw_rect(&ui->canvas, r, ui->theme.sub_bg);
    }
    kbit_draw_hline(&ui->canvas, r.x, r.y + r.h - sc, r.w, ui->theme.row_sep, sc);

    if (clicked_out) *clicked_out = clicked;
    return true;
}

kbit_rect_t kbit_table_cell(kbit_ui_t *ui, const kbit_table_t *st, int col_idx) {
    if (!ui || !st || col_idx < 0 || col_idx >= st->ncols) {
        return (kbit_rect_t){ 0, 0, 0, 0 };
    }
    int pad_x = kbit_ui_sc_px(ui, 6);
    int w = st->col_w[col_idx] - pad_x * 2;
    if (w < 0) w = 0;
    return (kbit_rect_t){ st->col_x[col_idx] + pad_x, st->row_rect.y, w, st->row_rect.h };
}

void kbit_table_row_end(kbit_ui_t *ui, kbit_table_t *st) {
    (void)ui;
    if (!st) return;
    st->row_y += st->row_rect.h;
}

void kbit_table_end(kbit_ui_t *ui, kbit_table_t *st) {
    if (!ui || !st) return;
    int sc = ui->canvas.scale;
    if (st->ncols > 0) {
        kbit_canvas_unclip(&ui->canvas, st->prev_clip);
        int body_h = st->rect.h - st->header_h;
        if (st->content_h > body_h && body_h > 0 && st->scroll_ptr) {
            kbit_rect_t sb_draw, sb_hit;
            table_sb_rects(st, sc, &sb_draw, &sb_hit);
            const char *nid = (st->node_idx >= 0) ? ui->nodes[st->node_idx].id : "";
            char sb_id[KBIT_UI_ID_MAX];
            snprintf(sb_id, sizeof(sb_id), "%.59s#sb", nid);
            bool is_drag = (ui->scroll_drag_id[0] != '\0' && strcmp(ui->scroll_drag_id, sb_id) == 0);
            bool is_hov = kbit_ui_hit_visible_layer(ui, sb_hit, ui_layer(ui));
            uint32_t thm_col = is_drag ? ui->theme.text_sec
                                       : (is_hov ? ui->theme.text_dim : ui->theme.scroll_thm);
            scrollbar_draw_i64(&ui->canvas, sb_draw, (int64_t)st->content_h, body_h,
                               st->scroll_px, ui->theme.scroll_trk, thm_col);
        }
    }
    if (st->rect.w > 0 && st->rect.h > 0) {
        kbit_draw_rect_outline(&ui->canvas, st->rect, ui->theme.hairline, sc);
    }
}
