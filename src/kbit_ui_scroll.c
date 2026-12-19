#include "kbit_ui_internal.h"

#include <limits.h>
#include <stdio.h>
#include <string.h>

/* Virtualized scroll list, generic 2D scroll area (with auto-measure height and
 * draggable X/Y scrollbars), grouped section headers, and sortable/resizable/
 * scrollable/keyboard-navigable tables. Zero heap allocations per frame. */

static inline int ui_layer(const kbit_ui_t *ui) {
    return ui->modal_depth + ui->overlay_depth;
}

static inline int clamp_int(int v, int lo, int hi) {
    if (v < lo) return lo;
    if (v > hi) return hi;
    return v;
}

/* ---- Shared overflow-safe interactive vertical & horizontal scrollbars ---- */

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

static void scrollbar_geom_h_i64(kbit_rect_t trk, int64_t total_px, int view_px,
                                 int scroll_px, int sc, kbit_rect_t *out_thumb) {
    int min_thm = 16 * sc;
    if (min_thm > trk.w) min_thm = trk.w;
    int64_t tot = total_px;
    int64_t vw = view_px > 0 ? (int64_t)view_px : 1;
    int64_t scr = scroll_px > 0 ? (int64_t)scroll_px : 0;
    while (tot > INT_MAX) {
        tot >>= 1;
        vw = vw > 1 ? (vw >> 1) : 1;
        scr >>= 1;
    }
    int64_t thm_w64 = tot > 0 ? (((int64_t)trk.w * vw) / tot) : (int64_t)trk.w;
    int thm_w = (int)thm_w64;
    if (thm_w < min_thm) thm_w = min_thm;
    if (thm_w > trk.w) thm_w = trk.w;

    int64_t max_scroll = tot > vw ? (tot - vw) : 0;
    if (scr > max_scroll) scr = max_scroll;
    int avail = trk.w - thm_w;
    int thm_x = trk.x + (max_scroll > 0 ? (int)(((int64_t)avail * scr) / max_scroll) : 0);
    *out_thumb = (kbit_rect_t){ thm_x, trk.y, thm_w, trk.h };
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

static void scrollbar_draw_h_i64(kbit_canvas_t *c, kbit_rect_t trk,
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
    kbit_draw_scrollbar_h(c, trk, (int)tot, (int)vw, (int)scr, trk_rgb, thm_rgb);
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

static bool scrollbar_interact_h_i64(kbit_ui_t *ui, const char *sb_id,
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
    scrollbar_geom_h_i64(draw_trk, total_px, view_px, *scroll_px, sc, &thumb);

    bool is_drag = (ui->scroll_drag_id[0] != '\0' && sb_id && sb_id[0] != '\0' &&
                    strcmp(ui->scroll_drag_id, sb_id) == 0);
    bool changed = false;

    if (is_drag) {
        if (ui->mouse_down && !ui->mouse_released) {
            int avail = draw_trk.w - thumb.w;
            if (avail > 0) {
                int rel = clamp_int((ui->mouse_x - ui->scroll_drag_offset) - draw_trk.x, 0, avail);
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
            if (ui->mouse_x >= thumb.x && ui->mouse_x < thumb.x + thumb.w) {
                kbit_ui_copy_str(ui->scroll_drag_id, sizeof(ui->scroll_drag_id), sb_id);
                ui->scroll_drag_offset = ui->mouse_x - thumb.x;
                ui->scroll_drag_start_off = *scroll_px;
                is_drag = true;
                ui->cursor = KBIT_CURSOR_GRABBING;
                ui->wants_redraw = true;
            } else {
                int page = (view_px > sc * 16) ? (view_px * 7 / 8) : view_px;
                if (page < 1) page = 1;
                if (ui->mouse_x < thumb.x) {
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

    kbit_rect_t sb_draw, sb_hit;
    scroll_list_sb_rects(ui, r, &sb_draw, &sb_hit);
    bool sb_hov = false, sb_drag = false;
    (void)scrollbar_interact_i64(ui, sb_id, sb_draw, sb_hit, total_h64, r.h,
                                 &st->scroll_px, layer, &sb_hov, &sb_drag);

    bool hov = kbit_ui_hit_visible_layer(ui, r, layer);
    if (hov && !sb_drag && ui->scroll_delta != 0.0 && max_scroll > 0) {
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

/* ---- Generic 2D Scroll Area ---- */

static void scroll_area_sb_rects(const kbit_scroll_area_t *st, int sc,
                                 kbit_rect_t *v_draw, kbit_rect_t *v_hit,
                                 kbit_rect_t *h_draw, kbit_rect_t *h_hit) {
    int draw_t = 3 * sc;
    int hit_t = 8 * sc;
    int vh = st->show_hbar ? st->view_rect.h : st->rect.h;
    int vw = st->show_vbar ? st->view_rect.w : st->rect.w;

    if (v_draw) {
        *v_draw = (kbit_rect_t){
            st->rect.x + st->rect.w - draw_t - sc,
            st->rect.y + sc * 2,
            draw_t,
            vh > sc * 4 ? (vh - sc * 4) : 0
        };
    }
    if (v_hit) {
        *v_hit = (kbit_rect_t){
            st->rect.x + st->rect.w - hit_t,
            st->rect.y,
            hit_t,
            vh > 0 ? vh : 0
        };
    }
    if (h_draw) {
        *h_draw = (kbit_rect_t){
            st->rect.x + sc * 2,
            st->rect.y + st->rect.h - draw_t - sc,
            vw > sc * 4 ? (vw - sc * 4) : 0,
            draw_t
        };
    }
    if (h_hit) {
        *h_hit = (kbit_rect_t){
            st->rect.x,
            st->rect.y + st->rect.h - hit_t,
            vw > 0 ? vw : 0,
            hit_t
        };
    }
}

bool kbit_scroll_area_begin(kbit_ui_t *ui, const char *id,
                            kbit_scroll_area_t *st, int w_px, int h_px,
                            int content_w, int content_h) {
    if (!ui || !st) return false;
    int sc = ui->canvas.scale;
    int layer = ui_layer(ui);

    kbit_rect_t r = kbit_alloc_rect(ui, w_px, h_px);
    st->rect = r;
    st->prev_clip = ui->canvas.clip;
    st->start_node = -1;
    st->show_vbar = false;
    st->show_hbar = false;

    if (r.w <= 0 || r.h <= 0 || ui->stack_depth >= KBIT_UI_MAX_STACK) {
        st->view_rect = (kbit_rect_t){ r.x, r.y, 0, 0 };
        return false;
    }

    int idx = kbit_ui_add_node(ui, id, "", KBIT_W_SCROLL_AREA, r, true);
    st->start_node = idx;
    const char *nid = (idx >= 0) ? ui->nodes[idx].id : "";

    /* Determine effective content size. Negative st->max_y sentinel tells
     * _end to auto-measure height from emitted children and update content_h. */
    int eff_w = (content_w > 0) ? content_w : 0;
    int eff_h = (content_h > 0) ? content_h : (st->content_h > 0 ? st->content_h : 0);
    st->content_w = eff_w;
    if (content_h > 0) {
        st->content_h = content_h;
        st->max_y = content_h;
    } else {
        st->max_y = -1;
    }

    int sb_size = kbit_ui_sc_px(ui, 8);
    bool show_v = (eff_h > r.h && r.h > 0);
    bool show_h = (eff_w > (r.w - (show_v ? sb_size : 0)) && r.w > 0);
    if (show_h && !show_v && eff_h > (r.h - sb_size) && (r.h - sb_size) > 0) {
        show_v = true;
    }

    kbit_rect_t view = {
        r.x,
        r.y,
        r.w > (show_v ? sb_size : 0) ? (r.w - (show_v ? sb_size : 0)) : 0,
        r.h > (show_h ? sb_size : 0) ? (r.h - (show_h ? sb_size : 0)) : 0
    };
    st->show_vbar = show_v;
    st->show_hbar = show_h;
    st->view_rect = view;

    int max_x = (eff_w > view.w && view.w > 0) ? (eff_w - view.w) : 0;
    int max_y = (eff_h > view.h && view.h > 0) ? (eff_h - view.h) : 0;
    st->scroll_x = clamp_int(st->scroll_x, 0, max_x);
    st->scroll_y = clamp_int(st->scroll_y, 0, max_y);

    char vsb_id[KBIT_UI_ID_MAX];
    char hsb_id[KBIT_UI_ID_MAX];
    snprintf(vsb_id, sizeof(vsb_id), "%.58s#vsb", nid);
    snprintf(hsb_id, sizeof(hsb_id), "%.58s#hsb", nid);

    kbit_rect_t vd, vh, hd, hh;
    scroll_area_sb_rects(st, sc, &vd, &vh, &hd, &hh);

    bool vsb_hov = false, vsb_drag = false;
    bool hsb_hov = false, hsb_drag = false;
    if (show_v) {
        (void)scrollbar_interact_i64(ui, vsb_id, vd, vh, (int64_t)eff_h, view.h,
                                     &st->scroll_y, layer, &vsb_hov, &vsb_drag);
    }
    if (show_h) {
        (void)scrollbar_interact_h_i64(ui, hsb_id, hd, hh, (int64_t)eff_w, view.w,
                                       &st->scroll_x, layer, &hsb_hov, &hsb_drag);
    }

    bool hov = kbit_ui_hit_visible_layer(ui, r, layer);
    if (hov && !vsb_drag && !hsb_drag) {
        int step_base = kbit_ui_sc_px(ui, 28);
        if (show_v && ui->scroll_delta != 0.0 && max_y > 0) {
            int step = (int)(ui->scroll_delta * (double)step_base * 1.5);
            if (step == 0) step = ui->scroll_delta > 0.0 ? 1 : -1;
            st->scroll_y = clamp_int(st->scroll_y + step, 0, max_y);
            ui->wants_redraw = true;
        }
        if (show_h && ui->scroll_delta_x != 0.0 && max_x > 0) {
            int step = (int)(ui->scroll_delta_x * (double)step_base * 1.5);
            if (step == 0) step = ui->scroll_delta_x > 0.0 ? 1 : -1;
            st->scroll_x = clamp_int(st->scroll_x + step, 0, max_x);
            ui->wants_redraw = true;
        }
    }

    if (idx >= 0) {
        ui->nodes[idx].hovered = hov || vsb_hov || hsb_hov;
    }

    /* Clip to viewport and push vbox layout shifted by (-scroll_x, -scroll_y) */
    st->prev_clip = kbit_canvas_clip(&ui->canvas, view);
    int lay_w = eff_w > view.w ? eff_w : view.w;
    int lay_h = eff_h > view.h ? eff_h : view.h;

    kbit_layout_t *lay = &ui->stack[ui->stack_depth++];
    memset(lay, 0, sizeof(*lay));
    lay->bounds = (kbit_rect_t){
        view.x - st->scroll_x,
        view.y - st->scroll_y,
        lay_w,
        lay_h
    };
    lay->clip = ui->canvas.clip;
    lay->prev_clip = st->prev_clip;
    lay->pad = 0;
    lay->gap = 0;
    lay->cur_x = view.x - st->scroll_x;
    lay->cur_y = view.y - st->scroll_y;
    lay->dir = 0;
    lay->node_idx = idx;

    st->saved_cx = lay->cur_x;
    st->saved_cy = lay->cur_y;
    return true;
}

void kbit_scroll_area_end(kbit_ui_t *ui, kbit_scroll_area_t *st) {
    if (!ui || !st || st->view_rect.w <= 0 || st->view_rect.h <= 0) return;
    if (ui->stack_depth <= 1) return;

    kbit_layout_t *lay = &ui->stack[ui->stack_depth - 1];
    int measured_h = lay->cur_y - st->saved_cy;
    if (measured_h < 0) measured_h = 0;

    if (st->start_node >= 0 && st->start_node < ui->node_count) {
        for (int i = st->start_node + 1; i < ui->node_count; i++) {
            if (ui->nodes[i].parent_idx == st->start_node) {
                int bot = (ui->nodes[i].rect.y + ui->nodes[i].rect.h) - st->saved_cy;
                if (bot > measured_h) measured_h = bot;
            }
        }
    }

    if (st->max_y < 0) {
        int prev_ch = st->content_h;
        st->content_h = measured_h;
        st->max_y = measured_h;
        if (prev_ch != measured_h &&
            ((prev_ch <= st->view_rect.h) != (measured_h <= st->view_rect.h))) {
            ui->wants_redraw = true;
        }
    } else {
        st->max_y = measured_h;
    }

    ui->stack_depth--;
    kbit_canvas_unclip(&ui->canvas, st->prev_clip);

    int sc = ui->canvas.scale;
    int layer = ui_layer(ui);
    const char *nid = (st->start_node >= 0 && st->start_node < ui->node_count)
                          ? ui->nodes[st->start_node].id
                          : "";
    kbit_rect_t vd, vh, hd, hh;
    scroll_area_sb_rects(st, sc, &vd, &vh, &hd, &hh);

    if (st->show_vbar) {
        char vsb_id[KBIT_UI_ID_MAX];
        snprintf(vsb_id, sizeof(vsb_id), "%.58s#vsb", nid);
        bool is_drag = (ui->scroll_drag_id[0] != '\0' && strcmp(ui->scroll_drag_id, vsb_id) == 0);
        bool is_hov = kbit_ui_hit_visible_layer(ui, vh, layer);
        uint32_t thm_col = is_drag ? ui->theme.text_sec
                                   : (is_hov ? ui->theme.text_dim : ui->theme.scroll_thm);
        scrollbar_draw_i64(&ui->canvas, vd, (int64_t)st->content_h, st->view_rect.h,
                           st->scroll_y, ui->theme.scroll_trk, thm_col);
    }
    if (st->show_hbar) {
        char hsb_id[KBIT_UI_ID_MAX];
        snprintf(hsb_id, sizeof(hsb_id), "%.58s#hsb", nid);
        bool is_drag = (ui->scroll_drag_id[0] != '\0' && strcmp(ui->scroll_drag_id, hsb_id) == 0);
        bool is_hov = kbit_ui_hit_visible_layer(ui, hh, layer);
        uint32_t thm_col = is_drag ? ui->theme.text_sec
                                   : (is_hov ? ui->theme.text_dim : ui->theme.scroll_thm);
        scrollbar_draw_h_i64(&ui->canvas, hd, (int64_t)st->content_w, st->view_rect.w,
                             st->scroll_x, ui->theme.scroll_trk, thm_col);
    }
    if (st->show_vbar && st->show_hbar) {
        int sb_size = kbit_ui_sc_px(ui, 8);
        kbit_draw_rect(&ui->canvas,
                       (kbit_rect_t){ st->rect.x + st->rect.w - sb_size,
                                      st->rect.y + st->rect.h - sb_size,
                                      sb_size, sb_size },
                       ui->theme.scroll_trk);
    }
}

/* ---- Sortable, Resizable, Scrollable, Keyboard-Navigable Table ---- */

/* Pending scroll_x_ptr table so kbit_table_set_scroll_x works cleanly whether
 * called BEFORE or AFTER kbit_table_begin without risking uninitialized stack reads. */
#define TABLE_SX_PENDING_MAX 8
typedef struct {
    const kbit_table_t *st;
    int                *scroll_x_ptr;
    bool                used;
} table_sx_pending_t;

static table_sx_pending_t g_table_sx_pending[TABLE_SX_PENDING_MAX];

static void table_sx_pending_set(const kbit_table_t *st, int *ptr) {
    if (!st) return;
    int pick = 0;
    for (int i = 0; i < TABLE_SX_PENDING_MAX; i++) {
        if (g_table_sx_pending[i].used && g_table_sx_pending[i].st == st) {
            pick = i;
            break;
        }
        if (!g_table_sx_pending[i].used) {
            pick = i;
            break;
        }
    }
    g_table_sx_pending[pick].st = st;
    g_table_sx_pending[pick].scroll_x_ptr = ptr;
    g_table_sx_pending[pick].used = (ptr != NULL);
}

static int *table_sx_pending_take(const kbit_table_t *st) {
    if (!st) return NULL;
    for (int i = 0; i < TABLE_SX_PENDING_MAX; i++) {
        if (g_table_sx_pending[i].used && g_table_sx_pending[i].st == st) {
            int *p = g_table_sx_pending[i].scroll_x_ptr;
            g_table_sx_pending[i].used = false;
            g_table_sx_pending[i].st = NULL;
            g_table_sx_pending[i].scroll_x_ptr = NULL;
            return p;
        }
    }
    return NULL;
}

static int table_total_col_w(const kbit_table_t *st) {
    int total = 0;
    for (int i = 0; i < st->ncols; i++) {
        total += st->col_w[i];
    }
    return total;
}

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
    int rows = 3;
    for (int r = 0; r < rows; r++) {
        int half = desc ? (rows - 1 - r) : r;
        int w = (half * 2 + 1) * sc;
        int x = cx - half * sc;
        int y = cy + r * sc;
        kbit_draw_rect(c, (kbit_rect_t){ x, y, w, sc }, col);
    }
}

static void table_sb_rects(const kbit_table_t *st, int sc, bool has_hsb,
                           kbit_rect_t *out_draw, kbit_rect_t *out_hit) {
    int hsb_reserve = has_hsb ? (8 * sc) : 0;
    int body_y = st->rect.y + st->header_h;
    int body_h = st->rect.h - st->header_h - hsb_reserve;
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

static void table_hsb_rects(const kbit_table_t *st, int sc, bool has_vsb,
                            kbit_rect_t *out_draw, kbit_rect_t *out_hit) {
    int vsb_reserve = has_vsb ? (8 * sc) : 0;
    int vw = st->rect.w - vsb_reserve;
    if (vw < 0) vw = 0;
    int draw_h = 3 * sc;
    int hit_h = 8 * sc;
    if (out_draw) {
        *out_draw = (kbit_rect_t){
            st->rect.x + sc * 2,
            st->rect.y + st->rect.h - draw_h - sc,
            vw > sc * 4 ? (vw - sc * 4) : 0,
            draw_h
        };
    }
    if (out_hit) {
        *out_hit = (kbit_rect_t){
            st->rect.x,
            st->rect.y + st->rect.h - hit_h,
            vw,
            hit_h
        };
    }
}

void kbit_table_set_scroll_x(kbit_table_t *st, int *scroll_x_ptr) {
    if (!st) return;
    /* Register in pending slot so pre-begin calls survive memset in kbit_table_begin. */
    table_sx_pending_set(st, scroll_x_ptr);
    st->scroll_x_ptr = scroll_x_ptr;
    if (scroll_x_ptr) {
        st->scroll_x = *scroll_x_ptr > 0 ? *scroll_x_ptr : 0;
    } else {
        st->scroll_x = 0;
    }
}

bool kbit_table_begin(kbit_ui_t *ui, const char *id, kbit_table_t *st,
                      kbit_table_col_t *cols, int ncols, int *scroll_px,
                      int content_h, kbit_table_sort_t *sort_io, int h_px) {
    if (!ui || !st) return false;
    int *pending_sx = table_sx_pending_take(st);
    memset(st, 0, sizeof(*st));
    st->prev_clip = ui->canvas.clip;
    st->node_idx = -1;
    st->cur_row = -1;
    st->scroll_x_ptr = pending_sx;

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

    int sb_size = kbit_ui_sc_px(ui, 8);
    kbit_rect_t body = { r.x, r.y + header_h, r.w, r.h - header_h };
    bool has_sb = (st->content_h > body.h && body.h > 0);
    int sb_reserve = has_sb ? sb_size : 0;
    int avail_w = body.w > sb_reserve ? (body.w - sb_reserve) : 0;

    int idx = kbit_ui_add_node(ui, id, "", KBIT_W_TABLE, r, true);
    st->node_idx = idx;
    const char *nid = (idx >= 0) ? ui->nodes[idx].id : "";

    table_compute_cols(st, avail_w, sc);
    int total_col_w = table_total_col_w(st);
    bool has_hsb = (st->scroll_x_ptr != NULL && total_col_w > avail_w && avail_w > 0);
    if (has_hsb) {
        body.h = body.h > sb_size ? (body.h - sb_size) : 0;
        if (!has_sb && st->content_h > body.h && body.h > 0) {
            has_sb = true;
            sb_reserve = sb_size;
            avail_w = body.w > sb_reserve ? (body.w - sb_reserve) : 0;
            table_compute_cols(st, avail_w, sc);
            total_col_w = table_total_col_w(st);
        }
    }

    int max_sx = has_hsb ? (total_col_w - avail_w) : 0;
    if (st->scroll_x_ptr) {
        *st->scroll_x_ptr = clamp_int(*st->scroll_x_ptr, 0, max_sx);
        st->scroll_x = *st->scroll_x_ptr;
    } else {
        st->scroll_x = 0;
    }

    /* Horizontal scrollbar interaction */
    bool hsb_hov = false, hsb_drag = false;
    if (has_hsb && st->scroll_x_ptr) {
        char hsb_id[KBIT_UI_ID_MAX];
        snprintf(hsb_id, sizeof(hsb_id), "%.58s#hsb", nid);
        kbit_rect_t hsb_draw, hsb_hit;
        table_hsb_rects(st, sc, has_sb, &hsb_draw, &hsb_hit);
        (void)scrollbar_interact_h_i64(ui, hsb_id, hsb_draw, hsb_hit,
                                       (int64_t)total_col_w, avail_w,
                                       st->scroll_x_ptr, layer, &hsb_hov, &hsb_drag);
        st->scroll_x = *st->scroll_x_ptr;
    }

    /* Column divider resize handling (offset by -scroll_x) */
    int hovered_div = -1;
    int active_div = -1;
    int handle_hw = kbit_ui_sc_px(ui, 4);
    kbit_rect_t hdr_clip_rect = { r.x, r.y, avail_w, header_h };
    for (int i = 0; i < st->ncols; i++) {
        if (!cols[i].resizable) continue;
        char rid[KBIT_UI_ID_MAX];
        snprintf(rid, sizeof(rid), "%.56s#c%d", nid, i);

        int edge_x = (st->col_x[i] - st->scroll_x) + st->col_w[i];
        kbit_rect_t hr = { edge_x - handle_hw, r.y, handle_hw * 2, header_h };
        hr = kbit_rect_intersect(hr, hdr_clip_rect);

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
        } else if (!st->resizing && !hsb_drag && kbit_ui_hit_visible_layer(ui, hr, layer)) {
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
        total_col_w = table_total_col_w(st);
        has_hsb = (st->scroll_x_ptr != NULL && total_col_w > avail_w && avail_w > 0);
        max_sx = has_hsb ? (total_col_w - avail_w) : 0;
        if (st->scroll_x_ptr) {
            *st->scroll_x_ptr = clamp_int(*st->scroll_x_ptr, 0, max_sx);
            st->scroll_x = *st->scroll_x_ptr;
        }
    }

    /* Draw header background & columns clipped to avail_w */
    kbit_rect_t hdr = { r.x, r.y, r.w, header_h };
    kbit_draw_rect(&ui->canvas, hdr, ui->theme.bar_bg);

    kbit_rect_t prev_hdr_clip = kbit_canvas_clip(&ui->canvas, hdr_clip_rect);
    int pad_x = kbit_ui_sc_px(ui, 6);
    int label_y = r.y + (header_h - KBIT_FONT_H * sc) / 2;
    for (int i = 0; i < st->ncols; i++) {
        int cx = st->col_x[i] - st->scroll_x;
        int cw = st->col_w[i];
        if (cw <= 0 || cx + cw <= r.x || cx >= r.x + avail_w) continue;

        int inset_l = (i > 0 && cols[i - 1].resizable) ? handle_hw : 0;
        int inset_r = cols[i].resizable ? handle_hw : 0;
        int click_w = cw - inset_l - inset_r;
        kbit_rect_t click_r = kbit_rect_intersect(
            (kbit_rect_t){ cx + inset_l, r.y, click_w > 0 ? click_w : 0, header_h },
            hdr_clip_rect);

        if (cols[i].sortable && !st->resizing && !hsb_drag && hovered_div < 0 &&
            kbit_ui_hit_visible_layer(ui, click_r, layer)) {
            ui->cursor = KBIT_CURSOR_POINTER;
            kbit_draw_rect(&ui->canvas, (kbit_rect_t){ cx, r.y, cw, header_h },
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
        int text_w = cw - pad_x * 2 - arrow_space;
        if (cols[i].label && text_w > 0) {
            kbit_draw_text_clipped(&ui->canvas, cx + pad_x, label_y, text_w,
                                   cols[i].label,
                                   is_sorted ? ui->theme.text_pri : ui->theme.text_sec);
        }
        if (is_sorted && cw >= pad_x * 2 + 6 * sc) {
            int ax = cx + cw - pad_x - 3 * sc;
            int ay = r.y + (header_h - 3 * sc) / 2;
            draw_sort_arrow(&ui->canvas, ax, ay, sort_io->sort_desc, sc, ui->theme.accent);
        }

        if (cols[i].resizable && cx + cw < r.x + r.w) {
            uint32_t dcol = (active_div == i || hovered_div == i)
                                ? ui->theme.text_dim
                                : ui->theme.hairline;
            kbit_draw_vline(&ui->canvas, cx + cw - sc, r.y + sc * 2,
                            header_h > sc * 4 ? (header_h - sc * 4) : header_h,
                            dcol, sc);
        }
    }
    kbit_canvas_unclip(&ui->canvas, prev_hdr_clip);
    kbit_draw_hline(&ui->canvas, r.x, r.y + header_h - sc, r.w, ui->theme.hairline, sc);

    /* Vertical scrollbar & wheel handling for table body */
    int local_scroll = 0;
    int *sp_ptr = scroll_px ? scroll_px : &local_scroll;
    int max_scroll = has_sb ? (st->content_h - body.h) : 0;
    *sp_ptr = clamp_int(*sp_ptr, 0, max_scroll);

    bool sb_hov = false, sb_drag = false;
    if (has_sb && scroll_px) {
        char sb_id[KBIT_UI_ID_MAX];
        snprintf(sb_id, sizeof(sb_id), "%.59s#sb", nid);
        kbit_rect_t sb_draw, sb_hit;
        table_sb_rects(st, sc, has_hsb, &sb_draw, &sb_hit);
        (void)scrollbar_interact_i64(ui, sb_id, sb_draw, sb_hit,
                                     (int64_t)st->content_h, body.h,
                                     sp_ptr, layer, &sb_hov, &sb_drag);
    }

    bool body_hov = kbit_ui_hit_visible_layer(ui, body, layer);
    if (body_hov && !sb_drag && !hsb_drag) {
        if (has_sb && scroll_px && ui->scroll_delta != 0.0) {
            int step_base = kbit_ui_sc_px(ui, 24);
            int step = (int)(ui->scroll_delta * (double)step_base * 1.5);
            if (step == 0) step = ui->scroll_delta > 0.0 ? 1 : -1;
            *sp_ptr = clamp_int(*sp_ptr + step, 0, max_scroll);
            ui->wants_redraw = true;
        }
        if (has_hsb && st->scroll_x_ptr && ui->scroll_delta_x != 0.0) {
            int step_base = kbit_ui_sc_px(ui, 24);
            int step = (int)(ui->scroll_delta_x * (double)step_base * 1.5);
            if (step == 0) step = ui->scroll_delta_x > 0.0 ? 1 : -1;
            *st->scroll_x_ptr = clamp_int(*st->scroll_x_ptr + step, 0, max_sx);
            st->scroll_x = *st->scroll_x_ptr;
            ui->wants_redraw = true;
        }
        if (ui->mouse_pressed && nid[0] != '\0') {
            kbit_ui_set_focus_id(ui, nid);
            kbit_ui_copy_str(ui->table_focus_id, sizeof(ui->table_focus_id), nid);
        }
    }

    if (idx >= 0) {
        ui->nodes[idx].hovered = body_hov || sb_hov || hsb_hov;
        ui->nodes[idx].focused = (nid[0] != '\0' && strcmp(ui->focus_id, nid) == 0);
    }

    st->scroll_px = *sp_ptr;
    st->row_y = body.y - st->scroll_px;
    kbit_rect_t body_clip = { body.x, body.y, avail_w, body.h };
    st->prev_clip = kbit_canvas_clip(&ui->canvas, body_clip);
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
    int total_col_w = table_total_col_w(st);
    int vsb_w = 0;
    if (st->content_h > body_h && body_h > 0) vsb_w = kbit_ui_sc_px(ui, 8);
    int avail_w = st->rect.w > vsb_w ? (st->rect.w - vsb_w) : 0;
    bool has_hsb = (st->scroll_x_ptr != NULL && total_col_w > avail_w && avail_w > 0);
    if (has_hsb) {
        body_h = body_h > kbit_ui_sc_px(ui, 8) ? (body_h - kbit_ui_sc_px(ui, 8)) : 0;
        if (!vsb_w && st->content_h > body_h && body_h > 0) {
            vsb_w = kbit_ui_sc_px(ui, 8);
            avail_w = st->rect.w > vsb_w ? (st->rect.w - vsb_w) : 0;
        }
    }
    if (body_h <= 0) return false;

    int64_t y64 = (row_idx >= 0)
                      ? ((int64_t)body_y + (int64_t)row_idx * (int64_t)rh - (int64_t)st->scroll_px)
                      : (int64_t)st->row_y;
    if (y64 < INT_MIN / 2) y64 = INT_MIN / 2;
    if (y64 > INT_MAX / 2) y64 = INT_MAX / 2;

    kbit_rect_t r = {
        st->rect.x,
        (int)y64,
        avail_w,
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
    char hsb_id[KBIT_UI_ID_MAX];
    snprintf(sb_id, sizeof(sb_id), "%.59s#sb", nid);
    snprintf(hsb_id, sizeof(hsb_id), "%.58s#hsb", nid);
    bool sb_dragging = (ui->scroll_drag_id[0] != '\0' &&
                        (strcmp(ui->scroll_drag_id, sb_id) == 0 ||
                         strcmp(ui->scroll_drag_id, hsb_id) == 0));

    bool hov = !st->resizing && !sb_dragging &&
               kbit_ui_hit_visible_layer(ui, r, ui_layer(ui));
    bool clicked = false;
    if (hov) {
        if (clicked_out) ui->cursor = KBIT_CURSOR_POINTER;
        if (ui->mouse_pressed) {
            clicked = true;
            if (nid[0] != '\0') {
                kbit_ui_set_focus_id(ui, nid);
                kbit_ui_copy_str(ui->table_focus_id, sizeof(ui->table_focus_id), nid);
            }
        }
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
    return (kbit_rect_t){
        st->col_x[col_idx] - st->scroll_x + pad_x,
        st->row_rect.y,
        w,
        st->row_rect.h
    };
}

void kbit_table_row_end(kbit_ui_t *ui, kbit_table_t *st) {
    (void)ui;
    if (!st) return;
    st->row_y += st->row_rect.h;
}

bool kbit_table_nav(kbit_ui_t *ui, kbit_table_t *st, int row_count,
                    int row_h_px, int *sel_row_io, bool *out_activated) {
    if (out_activated) *out_activated = false;
    if (!ui || !st || !sel_row_io || row_count <= 0) return false;
    if (ui->prev_modal_active && ui->modal_depth == 0) return false;
    if (!ui->has_key || ui->key_consumed) return false;

    const char *nid = (st->node_idx >= 0) ? ui->nodes[st->node_idx].id : "";
    bool focused = (nid[0] != '\0' &&
                    (strcmp(ui->focus_id, nid) == 0 ||
                     (ui->focus_id[0] == '\0' && strcmp(ui->table_focus_id, nid) == 0)));
    if (!focused) return false;

    int sc = ui->canvas.scale;
    int rh = row_h_px > 0 ? row_h_px : kbit_ui_sc_px(ui, 24);
    int body_h = st->rect.h - st->header_h;
    int total_col_w = table_total_col_w(st);
    int vsb_w = (st->content_h > body_h && body_h > 0) ? (8 * sc) : 0;
    int avail_w = st->rect.w > vsb_w ? (st->rect.w - vsb_w) : 0;
    if (st->scroll_x_ptr != NULL && total_col_w > avail_w && avail_w > 0) {
        body_h = body_h > (8 * sc) ? (body_h - 8 * sc) : 0;
    }

    int page = (rh > 0 && body_h > 0) ? (body_h / rh) : 1;
    if (page < 1) page = 1;

    int sel = *sel_row_io;
    bool moved = false;
    bool activated = false;
    uint32_t sym = ui->key_sym;

    if (sym == KBIT_KEY_DOWN) {
        if (sel < 0) sel = 0;
        else if (sel + 1 < row_count) sel++;
        moved = true;
    } else if (sym == KBIT_KEY_UP) {
        if (sel < 0) sel = row_count - 1;
        else if (sel > 0) sel--;
        moved = true;
    } else if (sym == KBIT_KEY_HOME) {
        sel = 0;
        moved = true;
    } else if (sym == KBIT_KEY_END) {
        sel = row_count - 1;
        moved = true;
    } else if (sym == KBIT_KEY_PAGE_DOWN) {
        if (sel < 0) sel = 0;
        else sel = (sel <= row_count - 1 - page) ? (sel + page) : (row_count - 1);
        moved = true;
    } else if (sym == KBIT_KEY_PAGE_UP) {
        if (sel < 0) sel = 0;
        else sel = (sel > page) ? (sel - page) : 0;
        moved = true;
    } else if (kbit_ui_is_enter_key(sym) || sym == KBIT_KEY_SPACE) {
        if (sel >= 0 && sel < row_count) {
            activated = true;
        }
        ui->has_key = false;
        ui->key_consumed = true;
        ui->wants_redraw = true;
    }

    if (!moved && !activated) return false;

    bool changed = false;
    if (moved) {
        sel = clamp_int(sel, 0, row_count - 1);
        if (sel != *sel_row_io) {
            *sel_row_io = sel;
            changed = true;
        }
        if (st->scroll_ptr && body_h > 0) {
            int64_t total_h64 = (int64_t)row_count * (int64_t)rh;
            int64_t max_scroll64 = total_h64 > (int64_t)body_h ? (total_h64 - (int64_t)body_h) : 0;
            int64_t sel_top = (int64_t)sel * (int64_t)rh;
            int64_t sel_bot = sel_top + (int64_t)rh;
            int64_t sp = (int64_t)*st->scroll_ptr;
            if (sel_top < sp) sp = sel_top;
            if (sel_bot > sp + (int64_t)body_h) sp = sel_bot - (int64_t)body_h;
            if (sp < 0) sp = 0;
            if (sp > max_scroll64) sp = max_scroll64;
            int nsp = sp > (int64_t)INT_MAX ? INT_MAX : (int)sp;
            *st->scroll_ptr = nsp;
            st->scroll_px = nsp;
        }
        ui->has_key = false;
        ui->key_consumed = true;
        ui->wants_redraw = true;
    }
    if (activated && out_activated) {
        *out_activated = true;
    }
    return changed || activated;
}

void kbit_table_end(kbit_ui_t *ui, kbit_table_t *st) {
    if (!ui || !st) return;
    table_sx_pending_take(st);
    int sc = ui->canvas.scale;
    int layer = ui_layer(ui);
    if (st->ncols > 0) {
        kbit_canvas_unclip(&ui->canvas, st->prev_clip);
        int sb_size = 8 * sc;
        int raw_body_h = st->rect.h - st->header_h;
        int total_col_w = table_total_col_w(st);
        bool has_vsb = (st->content_h > raw_body_h && raw_body_h > 0);
        int avail_w = st->rect.w > (has_vsb ? sb_size : 0) ? (st->rect.w - (has_vsb ? sb_size : 0)) : 0;
        bool has_hsb = (st->scroll_x_ptr != NULL && total_col_w > avail_w && avail_w > 0);
        int body_h = raw_body_h;
        if (has_hsb) {
            body_h = body_h > sb_size ? (body_h - sb_size) : 0;
            if (!has_vsb && st->content_h > body_h && body_h > 0) {
                has_vsb = true;
                avail_w = st->rect.w > sb_size ? (st->rect.w - sb_size) : 0;
            }
        }

        const char *nid = (st->node_idx >= 0) ? ui->nodes[st->node_idx].id : "";
        if (has_vsb && body_h > 0 && st->scroll_ptr) {
            kbit_rect_t sb_draw, sb_hit;
            table_sb_rects(st, sc, has_hsb, &sb_draw, &sb_hit);
            char sb_id[KBIT_UI_ID_MAX];
            snprintf(sb_id, sizeof(sb_id), "%.59s#sb", nid);
            bool is_drag = (ui->scroll_drag_id[0] != '\0' && strcmp(ui->scroll_drag_id, sb_id) == 0);
            bool is_hov = kbit_ui_hit_visible_layer(ui, sb_hit, layer);
            uint32_t thm_col = is_drag ? ui->theme.text_sec
                                       : (is_hov ? ui->theme.text_dim : ui->theme.scroll_thm);
            scrollbar_draw_i64(&ui->canvas, sb_draw, (int64_t)st->content_h, body_h,
                               st->scroll_px, ui->theme.scroll_trk, thm_col);
        }
        if (has_hsb && avail_w > 0 && st->scroll_x_ptr) {
            kbit_rect_t hsb_draw, hsb_hit;
            table_hsb_rects(st, sc, has_vsb, &hsb_draw, &hsb_hit);
            char hsb_id[KBIT_UI_ID_MAX];
            snprintf(hsb_id, sizeof(hsb_id), "%.58s#hsb", nid);
            bool is_drag = (ui->scroll_drag_id[0] != '\0' && strcmp(ui->scroll_drag_id, hsb_id) == 0);
            bool is_hov = kbit_ui_hit_visible_layer(ui, hsb_hit, layer);
            uint32_t thm_col = is_drag ? ui->theme.text_sec
                                       : (is_hov ? ui->theme.text_dim : ui->theme.scroll_thm);
            scrollbar_draw_h_i64(&ui->canvas, hsb_draw, (int64_t)total_col_w, avail_w,
                                 st->scroll_x, ui->theme.scroll_trk, thm_col);
        }
        if (has_vsb && has_hsb) {
            kbit_draw_rect(&ui->canvas,
                           (kbit_rect_t){ st->rect.x + st->rect.w - sb_size,
                                          st->rect.y + st->rect.h - sb_size,
                                          sb_size, sb_size },
                           ui->theme.scroll_trk);
        }
    }
    if (st->rect.w > 0 && st->rect.h > 0) {
        kbit_draw_rect_outline(&ui->canvas, st->rect, ui->theme.hairline, sc);
    }
}
