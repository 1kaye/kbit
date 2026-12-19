#include "kbit_ui_internal.h"

#include <limits.h>
#include <string.h>

/* Virtualized scroll list and table widgets. */

void kbit_scroll_list_begin(kbit_ui_t *ui, const char *id, kbit_scroll_state_t *st,
                            int item_count, int item_h_log, int h_px) {
    if (!ui || !st) return;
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

    bool hov = kbit_ui_hit_visible(ui, r);
    if (hov && ui->scroll_delta != 0.0) {
        int64_t step = (int64_t)(ui->scroll_delta * (double)ih * 1.5);
        if (step == 0) step = ui->scroll_delta > 0 ? ih : -ih;
        int64_t sp = (int64_t)st->scroll_px + step;
        if (sp < 0) sp = 0;
        if (sp > max_scroll) sp = max_scroll;
        st->scroll_px = (int)sp;
    }

    int idx = kbit_ui_add_node(ui, id, "", KBIT_W_SCROLL_LIST, r, true);
    st->list_node_idx = idx;
    const char *nid = (idx >= 0) ? ui->nodes[idx].id : "";
    bool focused = (ui->focus_id[0] && nid[0] && strcmp(ui->focus_id, nid) == 0);

    if (hov && ui->mouse_pressed && nid[0]) {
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
        } else if (ui->key_sym == KBIT_KEY_UP) {
            if (st->selected_idx < 0) st->selected_idx = st->item_count - 1;
            else if (st->selected_idx > 0) st->selected_idx--;
            nav_moved = true;
            ui->has_key = false;
        } else if (ui->key_sym == KBIT_KEY_PAGE_DOWN) {
            if (st->selected_idx < 0) st->selected_idx = 0;
            else st->selected_idx = (st->selected_idx <= st->item_count - 1 - page)
                                        ? (st->selected_idx + page)
                                        : (st->item_count - 1);
            nav_moved = true;
            ui->has_key = false;
        } else if (ui->key_sym == KBIT_KEY_PAGE_UP) {
            if (st->selected_idx < 0) st->selected_idx = 0;
            else st->selected_idx = (st->selected_idx > page) ? (st->selected_idx - page) : 0;
            nav_moved = true;
            ui->has_key = false;
        } else if (ui->key_sym == KBIT_KEY_HOME) {
            st->selected_idx = 0;
            nav_moved = true;
            ui->has_key = false;
        } else if (ui->key_sym == KBIT_KEY_END) {
            st->selected_idx = st->item_count - 1;
            nav_moved = true;
            ui->has_key = false;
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

    if (st->scroll_px < 0) st->scroll_px = 0;
    if (st->scroll_px > max_scroll) st->scroll_px = max_scroll;
    if (st->selected_idx >= st->item_count) st->selected_idx = st->item_count - 1;

    int64_t vf = (ih > 0) ? ((int64_t)st->scroll_px / (int64_t)ih) : 0;
    int64_t vl = (ih > 0) ? (((int64_t)st->scroll_px + (int64_t)r.h + (int64_t)ih - 1) / (int64_t)ih) : 0;
    if (vf < 0) vf = 0;
    if (vl > (int64_t)st->item_count) vl = (int64_t)st->item_count;
    if (vf > vl) vf = vl;
    st->visible_first = (int)vf;
    st->visible_last = (int)vl;

    if (idx >= 0) {
        ui->nodes[idx].hovered = hov;
        ui->nodes[idx].focused = focused;
    }
    st->prev_clip = kbit_canvas_clip(&ui->canvas, r);
}

bool kbit_scroll_list_item(kbit_ui_t *ui, kbit_scroll_state_t *st, int idx,
                           const char *id, const char *label,
                           kbit_rect_t *out_rect, bool *out_clicked, bool *out_hovered) {
    if (out_clicked) *out_clicked = false;
    if (out_hovered) *out_hovered = false;
    if (!ui || !st || idx < st->visible_first || idx >= st->visible_last) return false;

    int sc = ui->canvas.scale;
    int64_t total_h64 = (int64_t)st->item_count * (int64_t)st->item_h;
    int sb_w = (total_h64 > (int64_t)st->view_h) ? kbit_ui_sc_px(ui, 6) : 0;

    int64_t y64 = (int64_t)st->list_rect.y + (int64_t)idx * (int64_t)st->item_h - (int64_t)st->scroll_px;
    if (y64 < INT_MIN / 2) y64 = INT_MIN / 2;
    if (y64 > INT_MAX / 2) y64 = INT_MAX / 2;

    kbit_rect_t r = {
        st->list_rect.x,
        (int)y64,
        st->list_rect.w - sb_w,
        st->item_h
    };
    if (r.w < 0) r.w = 0;

    bool sel = (st->selected_idx == idx);
    bool hov = kbit_ui_hit_visible(ui, r);
    bool clicked = false;
    if (hov) {
        ui->cursor = KBIT_CURSOR_POINTER;
        if (ui->mouse_pressed) {
            st->selected_idx = idx;
            sel = true;
            clicked = true;
            if (st->list_node_idx >= 0) {
                kbit_ui_set_focus_id(ui, ui->nodes[st->list_node_idx].id);
            }
        }
    }

    /* Background + 2px pure-white left selection accent + row separator */
    if (sel) kbit_draw_rect(&ui->canvas, r, ui->theme.row_sel);
    else if (hov) kbit_draw_rect(&ui->canvas, r, ui->theme.row_hover);
    if (sel) kbit_draw_vline(&ui->canvas, r.x, r.y, r.h, ui->theme.accent, sc * 2);
    kbit_draw_hline(&ui->canvas, r.x, r.y + r.h - sc, r.w, ui->theme.row_sep, sc);

    /* Register clipped visible portion in node tree for clean linting & hit testing */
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
    int sc = ui->canvas.scale;
    int64_t total_h64 = (int64_t)st->item_count * (int64_t)st->item_h;
    if (total_h64 > (int64_t)st->view_h && st->view_h > 0) {
        int sb_w = kbit_ui_sc_px(ui, 3);
        kbit_rect_t trk = {
            st->list_rect.x + st->list_rect.w - sb_w - sc,
            st->list_rect.y + sc * 2,
            sb_w,
            st->list_rect.h - sc * 4
        };
        int64_t tot = total_h64;
        int64_t view = st->view_h;
        int64_t scr = st->scroll_px;
        while (tot > INT_MAX) {
            tot >>= 1;
            view = view > 1 ? (view >> 1) : 1;
            scr >>= 1;
        }
        kbit_draw_scrollbar(&ui->canvas, trk, (int)tot, (int)view, (int)scr,
                            ui->theme.scroll_trk, ui->theme.scroll_thm);
    }
    kbit_canvas_unclip(&ui->canvas, st->prev_clip);
}
