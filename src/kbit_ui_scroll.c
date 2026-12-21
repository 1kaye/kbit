#include "kbit_ui_internal.h"

#include <limits.h>
#include <math.h>
#include <stdio.h>
#include <string.h>

/* Unified axis-parameterized scrollbars, virtualized scroll list, 2D scroll
 * area, section headers, and sortable/resizable/scrollable tables. Zero malloc. */

static inline int ui_layer(const kbit_ui_t *ui) { return ui->modal_depth + ui->overlay_depth; }
static inline int clamp_int(int v, int lo, int hi) { return v < lo ? lo : (v > hi ? hi : v); }
static inline int64_t clamp_i64(int64_t v, int64_t lo, int64_t hi) { return v < lo ? lo : (v > hi ? hi : v); }
static inline int i64_to_int_pos(int64_t v) { return v < 0 ? 0 : (v > INT_MAX ? INT_MAX : (int)v); }
static inline bool left_drag_held(const kbit_ui_t *ui) {
    return kbit_ui_mouse_down(ui, KBIT_BTN_LEFT) && !kbit_ui_mouse_released(ui, KBIT_BTN_LEFT);
}

static void make_sb_id(char out[KBIT_UI_ID_MAX], const char *nid, const char *suf) {
    snprintf(out, KBIT_UI_ID_MAX, "%.58s%s", nid ? nid : "", suf);
}

static bool sb_is_dragging(const kbit_ui_t *ui, const char *nid, const char *suf) {
    if (!ui->scroll_drag_id[0]) return false;
    char sb_id[KBIT_UI_ID_MAX];
    make_sb_id(sb_id, nid, suf);
    return strcmp(ui->scroll_drag_id, sb_id) == 0;
}

static void scroll_sel_into_view(int sel, int ih, int vh, int64_t max_s, int64_t *sp) {
    int64_t top = (int64_t)sel * ih, bot = top + ih;
    if (top < *sp) *sp = top;
    if (bot > *sp + vh) *sp = bot - vh;
    *sp = clamp_i64(*sp, 0, max_s);
}

/* ---- Shared axis-parameterized scrollbar, wheel & list-nav helpers ---- */

kbit_ui_sb_layout_t kbit_ui_sb_rects(kbit_rect_t outer, int scale, bool need_v, bool need_h) {
    kbit_ui_sb_layout_t r = { 0 };
    int sc = scale > 0 ? scale : 1;
    int t = (int)clamp_i64((int64_t)8 * sc, 1, INT_MAX / 2);
    r.sb_thick = t;
    r.show_v = need_v && outer.w > 0 && outer.h > 0;
    r.show_h = need_h && outer.w > 0 && outer.h > 0;
    int vw = outer.w > (r.show_v ? t : 0) ? outer.w - (r.show_v ? t : 0) : 0;
    int vh = outer.h > (r.show_h ? t : 0) ? outer.h - (r.show_h ? t : 0) : 0;
    r.view = (kbit_rect_t){ outer.x, outer.y, vw, vh };
    if (r.show_v) {
        r.vtrack = (kbit_rect_t){ outer.w > t ? outer.x + outer.w - t : outer.x, outer.y,
                                  outer.w > t ? t : outer.w, r.show_h ? vh : outer.h };
    }
    if (r.show_h) {
        r.htrack = (kbit_rect_t){ outer.x, outer.h > t ? outer.y + outer.h - t : outer.y,
                                  r.show_v ? vw : outer.w, outer.h > t ? t : outer.h };
    }
    return r;
}

static kbit_rect_t sb_visual_track(kbit_rect_t t, bool horiz, int sc) {
    int dt = 3 * sc, ins = 2 * sc;
    if (horiz) {
        int h = t.h > dt ? dt : t.h, w = t.w > ins * 2 ? t.w - ins * 2 : t.w;
        return (kbit_rect_t){ t.w > ins * 2 ? t.x + ins : t.x,
                              t.h > dt + sc ? t.y + t.h - dt - sc : t.y,
                              w > 0 ? w : 0, h > 0 ? h : 0 };
    }
    int w = t.w > dt ? dt : t.w, h = t.h > ins * 2 ? t.h - ins * 2 : t.h;
    return (kbit_rect_t){ t.w > dt + sc ? t.x + t.w - dt - sc : t.x,
                          t.h > ins * 2 ? t.y + ins : t.y, w > 0 ? w : 0, h > 0 ? h : 0 };
}

static void sb_scale_i64(int64_t *tot, int64_t *vw, int64_t *scr) {
    while (*tot > INT_MAX) { *tot >>= 1; *vw = *vw > 1 ? (*vw >> 1) : 1; *scr >>= 1; }
}

static void sb_thumb_geom(kbit_rect_t dtrk, bool horiz, int64_t tot, int64_t vw,
                          int64_t scr, int sc, int *out_pos, int *out_len) {
    int span = horiz ? dtrk.w : dtrk.h, base = horiz ? dtrk.x : dtrk.y;
    if (span <= 0) { *out_pos = base; *out_len = 0; return; }
    int min_thm = (int)clamp_i64((int64_t)16 * sc, 1, span);
    if (vw <= 0) vw = 1;
    if (scr < 0) scr = 0;
    sb_scale_i64(&tot, &vw, &scr);
    int thm = clamp_int(tot > 0 ? (int)clamp_i64(((int64_t)span * vw) / tot, 0, span) : span,
                        min_thm, span);
    int64_t max_scr = tot > vw ? tot - vw : 0;
    if (scr > max_scr) scr = max_scr;
    int avail = span - thm;
    int64_t off = (max_scr > 0 && avail > 0) ? (((int64_t)avail * scr) / max_scr) : 0;
    *out_pos = (int)clamp_i64((int64_t)base + off, INT_MIN / 2, INT_MAX / 2);
    *out_len = thm;
}

bool kbit_ui_scrollbar_interact(kbit_ui_t *ui, const char *sb_id, kbit_rect_t track,
                                bool horiz, int64_t total_px, int64_t view_px,
                                int64_t *scroll_io, int layer) {
    if (!ui || !scroll_io) return false;
    bool is_drag = (sb_id && sb_id[0] && ui->scroll_drag_id[0] && strcmp(ui->scroll_drag_id, sb_id) == 0);
    if (total_px <= view_px || view_px <= 0 || track.w <= 0 || track.h <= 0) {
        if (is_drag) ui->scroll_drag_id[0] = '\0';
        *scroll_io = 0;
        return false;
    }

    int sc = ui->canvas.scale > 0 ? ui->canvas.scale : 1;
    int64_t max_scroll = total_px - view_px;
    *scroll_io = clamp_i64(*scroll_io, 0, max_scroll);
    kbit_rect_t dtrk = sb_visual_track(track, horiz, sc);
    int tpos = 0, tlen = 0;
    sb_thumb_geom(dtrk, horiz, total_px, view_px, *scroll_io, sc, &tpos, &tlen);
    int mc = horiz ? ui->mouse_x : ui->mouse_y;
    int tbase = horiz ? dtrk.x : dtrk.y, tspan = horiz ? dtrk.w : dtrk.h;
    bool changed = false;

    if (is_drag) {
        if (left_drag_held(ui)) {
            int avail = tspan - tlen;
            if (avail > 0) {
                int64_t rel = clamp_i64((int64_t)mc - ui->scroll_drag_offset - tbase, 0, avail);
                int64_t ns = (max_scroll > (INT64_MAX - avail) / avail)
                                 ? (int64_t)(((double)rel / avail) * (double)max_scroll + 0.5)
                                 : (rel * max_scroll + avail / 2) / avail;
                ns = clamp_i64(ns, 0, max_scroll);
                if (ns != *scroll_io) { *scroll_io = ns; changed = true; }
            }
            ui->cursor = KBIT_CURSOR_GRABBING;
            ui->wants_redraw = true;
        } else {
            ui->scroll_drag_id[0] = '\0';
        }
    } else if (kbit_ui_hit_visible_layer(ui, track, layer) && ui->mouse_pressed) {
        if (mc >= tpos && mc < tpos + tlen) {
            if (sb_id && sb_id[0]) kbit_ui_copy_str(ui->scroll_drag_id, sizeof(ui->scroll_drag_id), sb_id);
            ui->scroll_drag_offset = mc - tpos;
            ui->scroll_drag_start_off = i64_to_int_pos(*scroll_io);
            ui->cursor = KBIT_CURSOR_GRABBING;
        } else {
            int64_t pg = view_px > (int64_t)sc * 16 ? ((view_px / 8) * 7 + ((view_px % 8) * 7) / 8) : view_px;
            if (pg < 1) pg = 1;
            int64_t ns = mc < tpos ? (*scroll_io > pg ? *scroll_io - pg : 0)
                                   : (*scroll_io < max_scroll - pg ? *scroll_io + pg : max_scroll);
            if (ns != *scroll_io) { *scroll_io = ns; changed = true; }
        }
        ui->wants_redraw = true;
    }
    return changed;
}

void kbit_ui_scrollbar_draw(kbit_ui_t *ui, const char *sb_id, kbit_rect_t track,
                            bool horiz, int64_t total_px, int64_t view_px,
                            int64_t scroll_px, int layer) {
    if (!ui || total_px <= view_px || view_px <= 0 || track.w <= 0 || track.h <= 0) return;
    int sc = ui->canvas.scale > 0 ? ui->canvas.scale : 1;
    kbit_rect_t dtrk = sb_visual_track(track, horiz, sc);
    bool drag = (sb_id && sb_id[0] && ui->scroll_drag_id[0] && strcmp(ui->scroll_drag_id, sb_id) == 0);
    bool hov = kbit_ui_hit_visible_layer(ui, track, layer);
    uint32_t col = drag ? ui->theme.text_sec : (hov ? ui->theme.text_dim : ui->theme.scroll_thm);

    int64_t tot = total_px, vw = view_px, scr = scroll_px > 0 ? scroll_px : 0;
    sb_scale_i64(&tot, &vw, &scr);
    if (scr > tot - vw) scr = tot - vw;
    if (horiz) kbit_draw_scrollbar_h(&ui->canvas, dtrk, (int)tot, (int)vw, (int)scr, ui->theme.scroll_trk, col);
    else kbit_draw_scrollbar(&ui->canvas, dtrk, (int)tot, (int)vw, (int)scr, ui->theme.scroll_trk, col);
}

bool kbit_ui_apply_wheel(kbit_ui_t *ui, kbit_rect_t area, bool horiz, double step_px,
                         int64_t max_scroll, int64_t *scroll_io, int layer) {
    if (!ui || !scroll_io || max_scroll <= 0) return false;
    double delta = horiz ? ui->scroll_delta_x : ui->scroll_delta;
    if (delta == 0.0 || !isfinite(delta) || !isfinite(step_px) || step_px <= 0.0) return false;
    if (!kbit_ui_hit_visible_layer(ui, area, layer)) return false;

    if (delta > 1e6) delta = 1e6; else if (delta < -1e6) delta = -1e6;
    double prod = delta * step_px;
    if (!isfinite(prod)) return false;
    if (prod > 1e12) prod = 1e12; else if (prod < -1e12) prod = -1e12;
    int64_t step = (int64_t)prod;
    if (step == 0) step = delta > 0.0 ? 1 : -1;

    int64_t sp = clamp_i64(*scroll_io, 0, max_scroll);
    int64_t ns = step > 0 ? (sp > max_scroll - step ? max_scroll : sp + step)
                          : (sp < -step ? 0 : sp + step);
    *scroll_io = ns;
    ui->wants_redraw = true;
    return ns != sp;
}

bool kbit_ui_list_nav(kbit_ui_t *ui, int count, int page, int *sel_io, bool *out_activated) {
    if (out_activated) *out_activated = false;
    if (!ui || !sel_io || count <= 0 || !ui->has_key || ui->key_consumed) return false;
    if (page < 1) page = 1;
    int sel = *sel_io;
    bool moved = false, act = false;
    uint32_t sym = ui->key_sym;
    if (sym == KBIT_KEY_DOWN) { sel = sel < 0 ? 0 : (sel + 1 < count ? sel + 1 : sel); moved = true; }
    else if (sym == KBIT_KEY_UP) { sel = sel < 0 ? count - 1 : (sel > 0 ? sel - 1 : 0); moved = true; }
    else if (sym == KBIT_KEY_HOME) { sel = 0; moved = true; }
    else if (sym == KBIT_KEY_END) { sel = count - 1; moved = true; }
    else if (sym == KBIT_KEY_PAGE_DOWN) { sel = sel < 0 ? 0 : (sel <= count - 1 - page ? sel + page : count - 1); moved = true; }
    else if (sym == KBIT_KEY_PAGE_UP) { sel = sel < 0 ? 0 : (sel > page ? sel - page : 0); moved = true; }
    else if (out_activated && (kbit_ui_is_enter_key(sym) || sym == KBIT_KEY_SPACE)) {
        act = (sel >= 0 && sel < count);
        ui->has_key = false; ui->key_consumed = true; ui->wants_redraw = true;
    }
    if (!moved && !act) return false;
    if (moved) {
        *sel_io = clamp_int(sel, 0, count - 1);
        ui->has_key = false; ui->key_consumed = true; ui->wants_redraw = true;
    }
    if (act && out_activated) *out_activated = true;
    return true;
}

static void sb_drive(kbit_ui_t *ui, const char *nid, const char *suf, kbit_rect_t trk,
                     bool horiz, bool active, int64_t total, int64_t view,
                     int64_t *scroll_io, int layer, bool *hov, bool *drag) {
    *hov = *drag = false;
    if (!active && !ui->scroll_drag_id[0]) return;
    char sb_id[KBIT_UI_ID_MAX];
    make_sb_id(sb_id, nid, suf);
    (void)kbit_ui_scrollbar_interact(ui, sb_id, trk, horiz, active ? total : 0, view, scroll_io, layer);
    *drag = (ui->scroll_drag_id[0] && strcmp(ui->scroll_drag_id, sb_id) == 0);
    *hov = active && kbit_ui_hit_visible_layer(ui, trk, layer);
}

static void sb_draw_pair(kbit_ui_t *ui, const char *nid, const char *vsuf, const char *hsuf,
                         kbit_rect_t outer, const kbit_ui_sb_layout_t *sbl,
                         bool dv, int64_t tv, int64_t vv, int64_t sv,
                         bool dh, int64_t th, int64_t vh, int64_t sh, int layer) {
    char sb_id[KBIT_UI_ID_MAX];
    if (dv && sbl->show_v) { make_sb_id(sb_id, nid, vsuf); kbit_ui_scrollbar_draw(ui, sb_id, sbl->vtrack, false, tv, vv, sv, layer); }
    if (dh && sbl->show_h) { make_sb_id(sb_id, nid, hsuf); kbit_ui_scrollbar_draw(ui, sb_id, sbl->htrack, true, th, vh, sh, layer); }
    if (sbl->show_v && sbl->show_h) {
        kbit_draw_rect(&ui->canvas, (kbit_rect_t){ outer.x + outer.w - sbl->sb_thick,
                                                   outer.y + outer.h - sbl->sb_thick,
                                                   sbl->sb_thick, sbl->sb_thick }, ui->theme.scroll_trk);
    }
}

/* ---- Pending table scroll_x registry (stale-safe across frames & UIs) ---- */

#define TABLE_SX_PENDING_MAX 8
typedef struct {
    const kbit_table_t *st;
    int                *ptr;
    const void         *ui;
    uint32_t            gen;
    int                 nodes;
    bool                seen, used;
} table_sx_pending_t;

static table_sx_pending_t g_tsx[TABLE_SX_PENDING_MAX];

static bool tsx_stale(const table_sx_pending_t *e, const kbit_ui_t *ui) {
    return ui && e->seen && (e->ui != ui || e->gen != ui->ui_gen || ui->node_count < e->nodes);
}

static void tsx_gc(const kbit_ui_t *ui, bool mark) {
    if (!ui) return;
    for (int i = 0; i < TABLE_SX_PENDING_MAX; i++) {
        if (!g_tsx[i].used) continue;
        if (tsx_stale(&g_tsx[i], ui)) g_tsx[i].used = false;
        else if (!g_tsx[i].seen && mark) {
            g_tsx[i].seen = true; g_tsx[i].ui = ui; g_tsx[i].gen = ui->ui_gen; g_tsx[i].nodes = ui->node_count;
        }
    }
}

static int *tsx_take(const kbit_ui_t *ui, const kbit_table_t *st) {
    if (!st) return NULL;
    for (int i = 0; i < TABLE_SX_PENDING_MAX; i++) {
        if (!g_tsx[i].used || g_tsx[i].st != st) continue;
        int *p = tsx_stale(&g_tsx[i], ui) ? NULL : g_tsx[i].ptr;
        g_tsx[i].used = false;
        return p;
    }
    return NULL;
}

/* ---- Virtualized Scroll List ---- */

void kbit_scroll_list_begin(kbit_ui_t *ui, const char *id, kbit_scroll_state_t *st,
                            int item_count, int item_h_log, int h_px) {
    if (!ui || !st) return;
    tsx_gc(ui, false);
    int layer = ui_layer(ui), ih = kbit_ui_sc_px(ui, item_h_log > 0 ? item_h_log : 28);
    kbit_rect_t r = kbit_alloc_rect(ui, 0, h_px);
    st->item_count = item_count > 0 ? item_count : 0;
    st->item_h = ih; st->view_h = r.h; st->list_rect = r;

    int64_t tot = (st->item_count > 0 && ih > 0) ? (int64_t)st->item_count * ih : 0;
    int64_t sp_cap = tot > r.h ? clamp_i64(tot - r.h, 0, INT_MAX) : 0;
    bool has_sb = (tot > r.h && r.h > 0);

    int idx = kbit_ui_add_node(ui, id, "", KBIT_W_SCROLL_LIST, r, true);
    st->list_node_idx = idx;
    const char *nid = idx >= 0 ? ui->nodes[idx].id : "";

    kbit_ui_sb_layout_t sbl = kbit_ui_sb_rects(r, ui->canvas.scale, has_sb, false);
    int64_t sp64 = clamp_i64(st->scroll_px, 0, sp_cap);
    bool sb_hov = false, sb_drag = false;
    sb_drive(ui, nid, "#sb", sbl.vtrack, false, has_sb, tot, r.h, &sp64, layer, &sb_hov, &sb_drag);
    if (!sb_drag && has_sb) (void)kbit_ui_apply_wheel(ui, r, false, (double)ih * 1.5, sp_cap, &sp64, layer);

    bool hov = kbit_ui_hit_visible_layer(ui, r, layer), focused = kbit_ui_is_focused(ui, nid);
    if ((hov || sb_drag) && ui->mouse_pressed && nid[0]) { kbit_ui_set_focus_id(ui, nid); focused = true; }
    if (focused && st->item_count > 0 &&
        kbit_ui_list_nav(ui, st->item_count, ih > 0 ? r.h / ih : 1, &st->selected_idx, NULL) &&
        st->selected_idx >= 0) {
        scroll_sel_into_view(st->selected_idx, ih, r.h, sp_cap, &sp64);
    }

    st->scroll_px = i64_to_int_pos(clamp_i64(sp64, 0, sp_cap));
    if (st->selected_idx >= st->item_count) st->selected_idx = st->item_count - 1;
    int64_t vf = ih > 0 ? clamp_i64((int64_t)st->scroll_px / ih, 0, st->item_count) : 0;
    int64_t vl = ih > 0 ? clamp_i64(((int64_t)st->scroll_px + r.h + ih - 1) / ih, vf, st->item_count) : 0;
    st->visible_first = (int)vf; st->visible_last = (int)vl;
    if (idx >= 0) { ui->nodes[idx].hovered = hov || sb_hov; ui->nodes[idx].focused = focused; }
    st->prev_clip = kbit_canvas_clip(&ui->canvas, r);
}

void kbit_scroll_section(kbit_ui_t *ui, const char *title) {
    if (!ui) return;
    int sc = ui->canvas.scale, px = kbit_ui_sc_px(ui, 8);
    kbit_rect_t r = kbit_alloc_rect(ui, 0, KBIT_FONT_H * sc + kbit_ui_sc_px(ui, 8));
    if (title && *title) {
        kbit_draw_text_clipped(&ui->canvas, r.x + px, r.y + kbit_ui_sc_px(ui, 4),
                               r.w > px * 2 ? r.w - px * 2 : 0, title, ui->theme.text_sec);
    }
    kbit_draw_hline(&ui->canvas, r.x, r.y + r.h - sc, r.w, ui->theme.hairline, sc);
    (void)kbit_ui_add_node(ui, NULL, title ? title : "", KBIT_W_LABEL, r, false);
}

bool kbit_scroll_list_item(kbit_ui_t *ui, kbit_scroll_state_t *st, int idx, const char *id,
                           const char *label, kbit_rect_t *out_rect, bool *out_clicked, bool *out_hovered) {
    if (out_clicked) *out_clicked = false;
    if (out_hovered) *out_hovered = false;
    if (!ui || !st || idx < st->visible_first || idx >= st->visible_last) return false;

    int sc = ui->canvas.scale;
    int64_t tot = (int64_t)st->item_count * st->item_h;
    int sb_w = (tot > st->view_h && st->view_h > 0) ? kbit_ui_sc_px(ui, 8) : 0;
    int y = (int)clamp_i64((int64_t)st->list_rect.y + (int64_t)idx * st->item_h - st->scroll_px, INT_MIN / 2, INT_MAX / 2);
    kbit_rect_t r = { st->list_rect.x, y, st->list_rect.w > sb_w ? st->list_rect.w - sb_w : 0, st->item_h };

    const char *lnid = st->list_node_idx >= 0 ? ui->nodes[st->list_node_idx].id : "";
    bool sel = (st->selected_idx == idx), clicked = false;
    bool hov = !sb_is_dragging(ui, lnid, "#sb") && kbit_ui_hit_visible_layer(ui, r, ui_layer(ui));
    if (hov) {
        ui->cursor = KBIT_CURSOR_POINTER;
        if (ui->mouse_pressed) {
            st->selected_idx = idx; sel = clicked = true;
            if (st->list_node_idx >= 0) kbit_ui_set_focus_id(ui, lnid);
        }
    }
    if (sel) { kbit_draw_rect(&ui->canvas, r, ui->theme.row_sel); kbit_draw_vline(&ui->canvas, r.x, r.y, r.h, ui->theme.accent, sc * 2); }
    else if (hov) kbit_draw_rect(&ui->canvas, r, ui->theme.row_hover);
    kbit_draw_hline(&ui->canvas, r.x, r.y + r.h - sc, r.w, ui->theme.row_sep, sc);

    int nidx = kbit_ui_add_node(ui, id, label ? label : "", KBIT_W_LIST_ITEM, kbit_rect_intersect(r, st->list_rect), true);
    if (nidx >= 0) { ui->nodes[nidx].hovered = hov; ui->nodes[nidx].active = sel; ui->nodes[nidx].parent_idx = st->list_node_idx; }
    if (out_rect) *out_rect = r;
    if (out_clicked) *out_clicked = clicked;
    if (out_hovered) *out_hovered = hov;
    return true;
}

void kbit_scroll_list_end(kbit_ui_t *ui, kbit_scroll_state_t *st) {
    if (!ui || !st) return;
    int64_t tot = (int64_t)st->item_count * st->item_h;
    if (tot > st->view_h && st->view_h > 0) {
        kbit_ui_sb_layout_t sbl = kbit_ui_sb_rects(st->list_rect, ui->canvas.scale, true, false);
        char sb_id[KBIT_UI_ID_MAX];
        make_sb_id(sb_id, st->list_node_idx >= 0 ? ui->nodes[st->list_node_idx].id : "", "#sb");
        kbit_ui_scrollbar_draw(ui, sb_id, sbl.vtrack, false, tot, st->view_h, st->scroll_px, ui_layer(ui));
    }
    kbit_canvas_unclip(&ui->canvas, st->prev_clip);
}

/* ---- Generic 2D Scroll Area ---- */

bool kbit_scroll_area_begin(kbit_ui_t *ui, const char *id, kbit_scroll_area_t *st,
                            int w_px, int h_px, int content_w, int content_h) {
    if (!ui || !st) return false;
    tsx_gc(ui, false);
    int sc = ui->canvas.scale, layer = ui_layer(ui);
    kbit_rect_t r = kbit_alloc_rect(ui, w_px, h_px);
    st->rect = r; st->prev_clip = ui->canvas.clip; st->start_node = -1;
    st->show_vbar = st->show_hbar = st->pushed = false;
    st->view_rect = (kbit_rect_t){ r.x, r.y, 0, 0 };
    if (r.w <= 0 || r.h <= 0 || ui->stack_depth >= KBIT_UI_MAX_STACK) return false;

    int eff_w = content_w > 0 ? content_w : 0;
    int eff_h = content_h > 0 ? content_h : (st->content_h > 0 ? st->content_h : 0);
    st->content_w = eff_w;
    if (content_h > 0) { st->content_h = st->max_y = content_h; } else st->max_y = -1;

    int sbs = kbit_ui_sc_px(ui, 8);
    bool sv = eff_h > r.h && r.h > 0;
    bool sh = eff_w > r.w - (sv ? sbs : 0) && r.w > 0;
    if (sh && !sv && eff_h > r.h - sbs && r.h > sbs) sv = true;
    kbit_ui_sb_layout_t sbl = kbit_ui_sb_rects(r, sc, sv, sh);
    st->show_vbar = sbl.show_v; st->show_hbar = sbl.show_h; st->view_rect = sbl.view;

    int idx = kbit_ui_add_node(ui, id, "", KBIT_W_SCROLL_AREA, r, true);
    st->start_node = idx;
    const char *nid = idx >= 0 ? ui->nodes[idx].id : "";
    if (sbl.view.w <= 0 || sbl.view.h <= 0) {
        if (sb_is_dragging(ui, nid, "#vsb") || sb_is_dragging(ui, nid, "#hsb")) ui->scroll_drag_id[0] = '\0';
        return false;
    }

    int64_t mx = eff_w > sbl.view.w ? (int64_t)eff_w - sbl.view.w : 0;
    int64_t my = eff_h > sbl.view.h ? (int64_t)eff_h - sbl.view.h : 0;
    int64_t sx64 = clamp_i64(st->scroll_x, 0, mx), sy64 = clamp_i64(st->scroll_y, 0, my);
    bool vh = false, vd = false, hh = false, hd = false;
    sb_drive(ui, nid, "#vsb", sbl.vtrack, false, sbl.show_v, eff_h, sbl.view.h, &sy64, layer, &vh, &vd);
    sb_drive(ui, nid, "#hsb", sbl.htrack, true, sbl.show_h, eff_w, sbl.view.w, &sx64, layer, &hh, &hd);
    if (!vd && !hd) {
        double step = (double)kbit_ui_sc_px(ui, 28) * 1.5;
        if (sbl.show_v) (void)kbit_ui_apply_wheel(ui, r, false, step, my, &sy64, layer);
        if (sbl.show_h) (void)kbit_ui_apply_wheel(ui, r, true, step, mx, &sx64, layer);
    }
    st->scroll_x = i64_to_int_pos(clamp_i64(sx64, 0, mx));
    st->scroll_y = i64_to_int_pos(clamp_i64(sy64, 0, my));
    if (idx >= 0) ui->nodes[idx].hovered = kbit_ui_hit_visible_layer(ui, r, layer) || vh || hh;

    st->prev_clip = kbit_canvas_clip(&ui->canvas, sbl.view);
    kbit_rect_t b = { sbl.view.x - st->scroll_x, sbl.view.y - st->scroll_y,
                      eff_w > sbl.view.w ? eff_w : sbl.view.w, eff_h > sbl.view.h ? eff_h : sbl.view.h };
    kbit_layout_t *lay = kbit_ui_push_layout(ui, b, 0, 0, 0, idx);
    if (!lay) { kbit_canvas_unclip(&ui->canvas, st->prev_clip); return false; }
    st->saved_cx = lay->cur_x; st->saved_cy = lay->cur_y; st->pushed = true;
    return true;
}

void kbit_scroll_area_end(kbit_ui_t *ui, kbit_scroll_area_t *st) {
    if (!ui || !st || !st->pushed) return;
    st->pushed = false;
    kbit_layout_t *lay = kbit_ui_cur_layout(ui);
    int mh = lay && lay->cur_y > st->saved_cy ? lay->cur_y - st->saved_cy : 0;
    if (st->start_node >= 0 && st->start_node < ui->node_count) {
        for (int i = st->start_node + 1; i < ui->node_count; i++) {
            if (ui->nodes[i].parent_idx == st->start_node) {
                int bot = ui->nodes[i].rect.y + ui->nodes[i].rect.h - st->saved_cy;
                if (bot > mh) mh = bot;
            }
        }
    }
    if (st->max_y < 0) {
        int prev = st->content_h;
        st->content_h = st->max_y = mh;
        if (prev != mh && ((prev <= st->view_rect.h) != (mh <= st->view_rect.h))) ui->wants_redraw = true;
    } else st->max_y = mh;

    kbit_ui_pop_layout(ui);
    kbit_canvas_unclip(&ui->canvas, st->prev_clip);
    const char *nid = (st->start_node >= 0 && st->start_node < ui->node_count) ? ui->nodes[st->start_node].id : "";
    kbit_ui_sb_layout_t sbl = kbit_ui_sb_rects(st->rect, ui->canvas.scale, st->show_vbar, st->show_hbar);
    sb_draw_pair(ui, nid, "#vsb", "#hsb", st->rect, &sbl,
                 true, st->content_h, st->view_rect.h, st->scroll_y,
                 true, st->content_w, st->view_rect.w, st->scroll_x, ui_layer(ui));
}

/* ---- Sortable, Resizable, Scrollable, Keyboard-Navigable Table ---- */

static int table_total_col_w(const kbit_table_t *st) {
    int64_t tot = 0;
    for (int i = 0; i < st->ncols; i++) if (st->col_w[i] > 0) tot += st->col_w[i];
    return tot > INT_MAX / 2 ? INT_MAX / 2 : (int)tot;
}

static int clamp_f_px(double v, int lo) {
    return (!isfinite(v) || v < (double)lo) ? lo : (v > (double)(INT_MAX / 4) ? INT_MAX / 4 : (int)v);
}

static void table_compute_cols(kbit_table_t *st, int avail_w, int sc) {
    int64_t used = 0;
    int flex = 0, min_px[KBIT_TABLE_MAX_COLS], def_min = sc > INT_MAX / 48 ? INT_MAX / 2 : 24 * sc;
    for (int i = 0; i < st->ncols; i++) {
        kbit_table_col_t *c = &st->cols[i];
        int mp = (isfinite(c->min_width) && c->min_width > 0.0f) ? clamp_f_px((double)c->min_width * sc + 0.5, 1) : def_min;
        min_px[i] = mp;
        if (isfinite(c->width) && c->width > 1.0f) {
            st->col_w[i] = clamp_f_px((double)c->width * sc + 0.5, mp); used += st->col_w[i];
        } else if (isfinite(c->width) && c->width > 0.0f && c->width <= 1.0f) {
            st->col_w[i] = clamp_f_px((double)c->width * (avail_w > 0 ? avail_w : 0) + 0.5, mp); used += st->col_w[i];
        } else { st->col_w[i] = 0; flex++; }
    }
    if (flex > 0) {
        int64_t rem = (int64_t)avail_w > used ? (int64_t)avail_w - used : 0;
        int64_t each = rem / flex, extra = rem - each * flex;
        for (int i = 0; i < st->ncols; i++) {
            if (!isfinite(st->cols[i].width) || st->cols[i].width <= 0.0f) {
                int64_t cw = each + (extra > 0 ? (extra--, 1) : 0);
                st->col_w[i] = (int)clamp_i64(cw, min_px[i], INT_MAX / 4);
            }
        }
    }
    int64_t cx = st->rect.x;
    for (int i = 0; i < st->ncols; i++) { st->col_x[i] = (int)clamp_i64(cx, INT_MIN / 2, INT_MAX / 2); cx += st->col_w[i]; }
}

typedef struct {
    int body_y, body_h, avail_w, total_col_w;
    bool has_vsb, has_hsb;
    kbit_ui_sb_layout_t sb;
} table_metrics_t;

static table_metrics_t table_layout_metrics(const kbit_table_t *st, int sc, kbit_table_t *mut_st) {
    table_metrics_t m = { 0 };
    int sbs = sc > INT_MAX / 16 ? INT_MAX / 2 : 8 * sc;
    m.body_y = st->rect.y + st->header_h;
    int rbh = st->rect.h > st->header_h ? st->rect.h - st->header_h : 0;
    m.has_vsb = st->content_h > rbh && rbh > 0;
    m.avail_w = st->rect.w > (m.has_vsb ? sbs : 0) ? st->rect.w - (m.has_vsb ? sbs : 0) : 0;
    if (mut_st) table_compute_cols(mut_st, m.avail_w, sc);
    m.total_col_w = table_total_col_w(st);
    m.has_hsb = st->scroll_x_ptr != NULL && m.total_col_w > m.avail_w && m.avail_w > 0;
    m.body_h = m.has_hsb ? (rbh > sbs ? rbh - sbs : 0) : rbh;
    if (m.has_hsb && !m.has_vsb && st->content_h > m.body_h && m.body_h > 0) {
        m.has_vsb = true; m.avail_w = st->rect.w > sbs ? st->rect.w - sbs : 0;
        if (mut_st) { table_compute_cols(mut_st, m.avail_w, sc); m.total_col_w = table_total_col_w(st); }
    }
    m.sb = kbit_ui_sb_rects((kbit_rect_t){ st->rect.x, m.body_y, st->rect.w, rbh }, sc, m.has_vsb, m.has_hsb);
    return m;
}

void kbit_table_set_scroll_x(kbit_table_t *st, int *scroll_x_ptr) {
    if (!st) return;
    int pick = -1;
    for (int i = 0; i < TABLE_SX_PENDING_MAX; i++) {
        if (g_tsx[i].used && g_tsx[i].st == st) { pick = i; break; }
        if (!g_tsx[i].used && pick < 0) pick = i;
    }
    if (pick < 0) pick = 0;
    g_tsx[pick] = (table_sx_pending_t){ .st = st, .ptr = scroll_x_ptr, .used = scroll_x_ptr != NULL };
    st->scroll_x_ptr = scroll_x_ptr;
    st->scroll_x = (scroll_x_ptr && *scroll_x_ptr > 0) ? *scroll_x_ptr : 0;
}

bool kbit_table_begin(kbit_ui_t *ui, const char *id, kbit_table_t *st, kbit_table_col_t *cols,
                      int ncols, int *scroll_px, int content_h, kbit_table_sort_t *sort_io, int h_px) {
    if (!ui || !st) return false;
    int *psx = tsx_take(ui, st);
    memset(st, 0, sizeof(*st));
    st->prev_clip = ui->canvas.clip; st->node_idx = st->cur_row = -1; st->scroll_x_ptr = psx;
    kbit_rect_t r = kbit_alloc_rect(ui, 0, h_px);
    st->rect = r;
    if (!cols || ncols <= 0 || r.w <= 0 || r.h <= 0) { tsx_gc(ui, true); return false; }

    int sc = ui->canvas.scale, layer = ui_layer(ui);
    st->cols = cols; st->ncols = ncols > KBIT_TABLE_MAX_COLS ? KBIT_TABLE_MAX_COLS : ncols;
    st->scroll_ptr = scroll_px; st->content_h = content_h > 0 ? content_h : 0;
    st->header_h = KBIT_FONT_H * sc + kbit_ui_sc_px(ui, 8);
    if (st->header_h > r.h) st->header_h = r.h;

    int idx = kbit_ui_add_node(ui, id, "", KBIT_W_TABLE, r, true);
    st->node_idx = idx;
    const char *nid = idx >= 0 ? ui->nodes[idx].id : "";
    tsx_gc(ui, true);

    table_metrics_t m = table_layout_metrics(st, sc, st);
    int64_t max_sx = m.has_hsb ? (int64_t)m.total_col_w - m.avail_w : 0;
    int64_t sx64 = st->scroll_x_ptr ? clamp_i64(*st->scroll_x_ptr, 0, max_sx) : 0;
    bool hsb_hov = false, hsb_drag = false;
    sb_drive(ui, nid, "#hsb", m.sb.htrack, true, m.has_hsb && st->scroll_x_ptr,
             m.total_col_w, m.avail_w, &sx64, layer, &hsb_hov, &hsb_drag);
    if (st->scroll_x_ptr) st->scroll_x = *st->scroll_x_ptr = i64_to_int_pos(clamp_i64(sx64, 0, max_sx));

    int hdiv = -1, adiv = -1, hw = kbit_ui_sc_px(ui, 4);
    kbit_rect_t hclip = { r.x, r.y, m.avail_w, st->header_h };
    for (int i = 0; i < st->ncols; i++) {
        if (!cols[i].resizable) continue;
        char rid[KBIT_UI_ID_MAX];
        snprintf(rid, sizeof(rid), "%.56s#c%d", nid, i);
        int ex = (st->col_x[i] - st->scroll_x) + st->col_w[i];
        kbit_rect_t hr = kbit_rect_intersect((kbit_rect_t){ ex - hw, r.y, hw * 2, st->header_h }, hclip);
        if (ui->resize_id[0] && strcmp(ui->resize_id, rid) == 0) {
            if (left_drag_held(ui)) {
                float nw = ui->resize_start_val + (float)(ui->mouse_x - ui->resize_start_px) / sc;
                float ml = (isfinite(cols[i].min_width) && cols[i].min_width > 2.0f) ? cols[i].min_width : (cols[i].min_width > 0.0f ? 2.0f : 24.0f);
                cols[i].width = (!isfinite(nw) || nw < ml) ? ml : (nw > 1e6f ? 1e6f : nw);
                st->resizing = true; adiv = i; ui->cursor = KBIT_CURSOR_COL_RESIZE; ui->wants_redraw = true;
            } else ui->resize_id[0] = '\0';
        } else if (!st->resizing && !hsb_drag && kbit_ui_hit_visible_layer(ui, hr, layer)) {
            hdiv = i; ui->cursor = KBIT_CURSOR_COL_RESIZE;
            if (ui->mouse_pressed) {
                kbit_ui_copy_str(ui->resize_id, sizeof(ui->resize_id), rid);
                ui->resize_start_val = (float)st->col_w[i] / sc; ui->resize_start_px = ui->mouse_x;
                st->resizing = true; adiv = i; ui->wants_redraw = true;
            }
        }
    }
    if (st->resizing) {
        m = table_layout_metrics(st, sc, st); hclip.w = m.avail_w;
        max_sx = m.has_hsb ? (int64_t)m.total_col_w - m.avail_w : 0;
        if (st->scroll_x_ptr) st->scroll_x = *st->scroll_x_ptr = i64_to_int_pos(clamp_i64(*st->scroll_x_ptr, 0, max_sx));
    }

    kbit_draw_rect(&ui->canvas, (kbit_rect_t){ r.x, r.y, r.w, st->header_h }, ui->theme.bar_bg);
    kbit_rect_t phc = kbit_canvas_clip(&ui->canvas, hclip);
    int pad_x = kbit_ui_sc_px(ui, 6), ly = r.y + (st->header_h - KBIT_FONT_H * sc) / 2;
    for (int i = 0; i < st->ncols; i++) {
        int cx = st->col_x[i] - st->scroll_x, cw = st->col_w[i];
        if (cw <= 0 || cx + cw <= r.x || cx >= r.x + m.avail_w) continue;
        int il = (i > 0 && cols[i - 1].resizable) ? hw : 0, ir = cols[i].resizable ? hw : 0;
        kbit_rect_t cr = kbit_rect_intersect((kbit_rect_t){ cx + il, r.y, cw > il + ir ? cw - il - ir : 0, st->header_h }, hclip);
        if (cols[i].sortable && !st->resizing && !hsb_drag && hdiv < 0 && kbit_ui_hit_visible_layer(ui, cr, layer)) {
            ui->cursor = KBIT_CURSOR_POINTER;
            kbit_draw_rect(&ui->canvas, (kbit_rect_t){ cx, r.y, cw, st->header_h }, ui->theme.row_hover);
            if (ui->mouse_pressed) {
                if (sort_io) { sort_io->sort_desc = (sort_io->sort_col == i) ? !sort_io->sort_desc : false; sort_io->sort_col = i; }
                st->sort_changed = true; ui->wants_redraw = true;
            }
        }
        bool srt = (sort_io && sort_io->sort_col == i);
        int tw = cw - pad_x * 2 - (srt ? 10 * sc : 0);
        if (cols[i].label && tw > 0) {
            kbit_draw_text_clipped(&ui->canvas, cx + pad_x, ly, tw, cols[i].label,
                                   srt ? ui->theme.text_pri : ui->theme.text_sec);
        }
        if (srt && cw >= pad_x * 2 + 6 * sc) {
            int ax = cx + cw - pad_x - 3 * sc, ay = r.y + (st->header_h - 3 * sc) / 2;
            for (int ar = 0; ar < 3; ar++) {
                int half = sort_io->sort_desc ? (2 - ar) : ar;
                kbit_draw_rect(&ui->canvas, (kbit_rect_t){ ax - half * sc, ay + ar * sc, (half * 2 + 1) * sc, sc }, ui->theme.accent);
            }
        }
        if (cols[i].resizable && cx + cw < r.x + r.w) {
            kbit_draw_vline(&ui->canvas, cx + cw - sc, r.y + sc * 2, st->header_h > sc * 4 ? st->header_h - sc * 4 : st->header_h,
                            (adiv == i || hdiv == i) ? ui->theme.text_dim : ui->theme.hairline, sc);
        }
    }
    kbit_canvas_unclip(&ui->canvas, phc);
    kbit_draw_hline(&ui->canvas, r.x, r.y + st->header_h - sc, r.w, ui->theme.hairline, sc);

    int lscr = 0, *sp_ptr = scroll_px ? scroll_px : &lscr;
    int64_t max_sy = m.has_vsb ? (int64_t)st->content_h - m.body_h : 0;
    int64_t sy64 = clamp_i64(*sp_ptr, 0, max_sy);
    bool sb_hov = false, sb_drag = false;
    sb_drive(ui, nid, "#sb", m.sb.vtrack, false, m.has_vsb && scroll_px,
             st->content_h, m.body_h, &sy64, layer, &sb_hov, &sb_drag);

    kbit_rect_t body = { r.x, m.body_y, r.w, m.body_h };
    bool bhov = kbit_ui_hit_visible_layer(ui, body, layer);
    if (bhov && !sb_drag && !hsb_drag) {
        double step = (double)kbit_ui_sc_px(ui, 24) * 1.5;
        if (m.has_vsb && scroll_px) (void)kbit_ui_apply_wheel(ui, body, false, step, max_sy, &sy64, layer);
        if (m.has_hsb && st->scroll_x_ptr) {
            int64_t sxw = *st->scroll_x_ptr;
            if (kbit_ui_apply_wheel(ui, body, true, step, max_sx, &sxw, layer)) st->scroll_x = *st->scroll_x_ptr = i64_to_int_pos(sxw);
        }
        if (ui->mouse_pressed && nid[0]) { kbit_ui_set_focus_id(ui, nid); kbit_ui_copy_str(ui->table_focus_id, sizeof(ui->table_focus_id), nid); }
    }
    *sp_ptr = st->scroll_px = i64_to_int_pos(clamp_i64(sy64, 0, max_sy));
    if (idx >= 0) { ui->nodes[idx].hovered = bhov || sb_hov || hsb_hov; ui->nodes[idx].focused = kbit_ui_is_focused(ui, nid); }
    st->row_y = m.body_y - st->scroll_px;
    st->prev_clip = kbit_canvas_clip(&ui->canvas, m.sb.view);
    return true;
}

bool kbit_table_row_begin(kbit_ui_t *ui, kbit_table_t *st, int row_idx,
                          int row_h_log, bool selected, bool *clicked_out) {
    if (clicked_out) *clicked_out = false;
    if (!ui || !st || st->ncols <= 0) return false;
    int sc = ui->canvas.scale, rh = kbit_ui_sc_px(ui, row_h_log > 0 ? row_h_log : 24);
    table_metrics_t m = table_layout_metrics(st, sc, NULL);
    if (m.body_h <= 0) return false;

    int64_t y64 = row_idx >= 0 ? (int64_t)m.body_y + (int64_t)row_idx * rh - st->scroll_px : st->row_y;
    kbit_rect_t r = { st->rect.x, (int)clamp_i64(y64, INT_MIN / 2, INT_MAX / 2), m.avail_w, rh };
    st->row_rect = r; st->cur_row = row_idx;
    if (r.y + r.h <= m.body_y || r.y >= m.body_y + m.body_h) { if (row_idx < 0) st->row_y += rh; return false; }

    const char *nid = st->node_idx >= 0 ? ui->nodes[st->node_idx].id : "";
    bool sb_d = sb_is_dragging(ui, nid, "#sb") || sb_is_dragging(ui, nid, "#hsb");
    bool hov = !st->resizing && !sb_d && kbit_ui_hit_visible_layer(ui, r, ui_layer(ui)), clicked = false;
    if (hov) {
        if (clicked_out) ui->cursor = KBIT_CURSOR_POINTER;
        if (ui->mouse_pressed) {
            clicked = true;
            if (nid[0]) { kbit_ui_set_focus_id(ui, nid); kbit_ui_copy_str(ui->table_focus_id, sizeof(ui->table_focus_id), nid); }
        }
    }
    if (selected) { kbit_draw_rect(&ui->canvas, r, ui->theme.row_sel); kbit_draw_vline(&ui->canvas, r.x, r.y, r.h, ui->theme.accent, sc * 2); }
    else if (hov) kbit_draw_rect(&ui->canvas, r, ui->theme.row_hover);
    else if (row_idx >= 0 && (row_idx & 1)) kbit_draw_rect(&ui->canvas, r, ui->theme.sub_bg);
    kbit_draw_hline(&ui->canvas, r.x, r.y + r.h - sc, r.w, ui->theme.row_sep, sc);
    if (clicked_out) *clicked_out = clicked;
    return true;
}

kbit_rect_t kbit_table_cell(kbit_ui_t *ui, const kbit_table_t *st, int col_idx) {
    if (!ui || !st || col_idx < 0 || col_idx >= st->ncols) return (kbit_rect_t){ 0, 0, 0, 0 };
    int px = kbit_ui_sc_px(ui, 6), w = st->col_w[col_idx] - px * 2;
    return (kbit_rect_t){ st->col_x[col_idx] - st->scroll_x + px, st->row_rect.y, w > 0 ? w : 0, st->row_rect.h };
}

void kbit_table_row_end(kbit_ui_t *ui, kbit_table_t *st) { (void)ui; if (st) st->row_y += st->row_rect.h; }

bool kbit_table_nav(kbit_ui_t *ui, kbit_table_t *st, int row_count, int row_h_px, int *sel_row_io, bool *out_activated) {
    if (out_activated) *out_activated = false;
    if (!ui || !st || !sel_row_io || row_count <= 0) return false;
    if ((ui->prev_modal_active && ui->modal_depth == 0) || !ui->has_key || ui->key_consumed) return false;
    const char *nid = st->node_idx >= 0 ? ui->nodes[st->node_idx].id : "";
    if (!nid[0] || (!kbit_ui_is_focused(ui, nid) && (ui->focus_id[0] || strcmp(ui->table_focus_id, nid) != 0))) return false;

    int rh = row_h_px > 0 ? row_h_px : kbit_ui_sc_px(ui, 24), prev_sel = *sel_row_io;
    table_metrics_t m = table_layout_metrics(st, ui->canvas.scale, NULL);
    bool act = false;
    if (!kbit_ui_list_nav(ui, row_count, (rh > 0 && m.body_h > 0) ? m.body_h / rh : 1, sel_row_io, &act)) return false;
    if (!act && st->scroll_ptr && m.body_h > 0 && *sel_row_io >= 0) {
        int64_t tot = (int64_t)row_count * rh, sp = *st->scroll_ptr;
        scroll_sel_into_view(*sel_row_io, rh, m.body_h, tot > m.body_h ? tot - m.body_h : 0, &sp);
        st->scroll_px = *st->scroll_ptr = i64_to_int_pos(sp);
    }
    if (act && out_activated) *out_activated = true;
    return (*sel_row_io != prev_sel) || act;
}

void kbit_table_end(kbit_ui_t *ui, kbit_table_t *st) {
    if (!ui || !st) return;
    (void)tsx_take(ui, st);
    int sc = ui->canvas.scale;
    if (st->ncols > 0) {
        kbit_canvas_unclip(&ui->canvas, st->prev_clip);
        table_metrics_t m = table_layout_metrics(st, sc, NULL);
        sb_draw_pair(ui, st->node_idx >= 0 ? ui->nodes[st->node_idx].id : "", "#sb", "#hsb",
                     st->rect, &m.sb, m.body_h > 0 && st->scroll_ptr, st->content_h, m.body_h, st->scroll_px,
                     m.avail_w > 0 && st->scroll_x_ptr, m.total_col_w, m.avail_w, st->scroll_x, ui_layer(ui));
    }
    if (st->rect.w > 0 && st->rect.h > 0) kbit_draw_rect_outline(&ui->canvas, st->rect, ui->theme.hairline, sc);
}
