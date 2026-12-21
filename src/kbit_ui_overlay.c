#include "kbit_ui_internal.h"

#include <stdio.h>
#include <string.h>

/* Modal dialogs, popovers, context menus, dropdowns, and tooltips. */

#define KBIT_MENU_MAX_ITEMS     32
#define KBIT_DD_MAX_OPTS        64
#define KBIT_DD_MAX_DEFERRED    4
#define KBIT_POP_SCRATCH_MAX_PX (480 * 360)
#define KBIT_POP_MAX_DEFERRED   4
#define KBIT_POP_STACK_MAX      4
#define KBIT_TOOLTIP_DELAY_MS   400

typedef struct { char label[KBIT_UI_LABEL_MAX], shortcut[32]; int y_off, h; bool disabled, is_sep; } kbit_menu_item_buf_t;
typedef struct {
    bool active; const kbit_ui_t *owner; uint32_t owner_gen;
    char id[KBIT_UI_ID_MAX]; kbit_rect_t rect;
    int base_layer, layer, pad_x, pad_y, item_count, kb_idx;
    kbit_menu_item_buf_t items[KBIT_MENU_MAX_ITEMS];
} kbit_def_menu_t;
typedef struct {
    bool active; const kbit_ui_t *owner; uint32_t owner_gen;
    char menu_id[KBIT_UI_ID_MAX]; kbit_rect_t pop;
    int base_layer, layer, pad_x, item_pad_y, item_h, cur_idx, kb_idx, opt_count;
    char opts[KBIT_DD_MAX_OPTS][KBIT_UI_LABEL_MAX];
} kbit_def_dd_t;
typedef struct {
    bool active; const kbit_ui_t *owner; uint32_t owner_gen;
    char tid[KBIT_UI_ID_MAX], text[256]; kbit_rect_t rect;
    int pad_x, pad_y, base_layer, layer;
} kbit_def_tt_t;
typedef struct {
    bool active; const kbit_ui_t *owner; uint32_t owner_gen;
    int base_layer, stride, shadow_sc; kbit_rect_t dst; size_t arena_off;
} kbit_def_pop_t;
typedef struct {
    bool redirected, saved_ime_want; int off_x, off_y, start_node;
    kbit_canvas_t saved_canvas; kbit_rect_t saved_ime_rect;
} kbit_pop_rec_t;

static uint32_t        g_pop_arena[KBIT_POP_SCRATCH_MAX_PX];
static size_t          g_pop_arena_used;
static kbit_def_pop_t  g_def_pop[KBIT_POP_MAX_DEFERRED];
static kbit_pop_rec_t  g_pop_rec[KBIT_POP_STACK_MAX];
static int             g_def_pop_count, g_pop_rec_depth, g_pop_off_x, g_pop_off_y;
static kbit_def_menu_t g_def_menu;
static kbit_def_dd_t   g_def_dd[KBIT_DD_MAX_DEFERRED];
static int             g_def_dd_count;
static kbit_def_tt_t   g_def_tt;

static struct {
    const kbit_ui_t *owner; uint32_t owner_gen;
    kbit_rect_t rects[KBIT_UI_OVERLAY_STACK_MAX];
    int base_layer[KBIT_UI_OVERLAY_STACK_MAX], count;
} g_cur_ov;

static struct {
    bool open_prev, open_cur; const kbit_ui_t *owner; uint32_t owner_gen;
    int layer; kbit_rect_t win_pop;
} g_last_dd;

static struct {
    const kbit_ui_t *owner; uint32_t owner_gen;
    bool active, fresh, dismissed_by_item, has_state, kb_activate;
    char state_id[KBIT_UI_ID_MAX], cur_id[KBIT_UI_ID_MAX];
    bool *open_ptr;
    int orig_ax, orig_ay, w, cur_y, item_count, last_item_count, kb_idx, kb_move;
    kbit_rect_t last_rect;
    kbit_menu_item_buf_t items[KBIT_MENU_MAX_ITEMS];
} g_ctx;

static struct { const kbit_ui_t *owner; uint32_t owner_gen; bool has_state; char id[KBIT_UI_ID_MAX]; int kb_idx; } g_dd;
static struct { const kbit_ui_t *owner; uint32_t owner_gen; kbit_rect_t target; } g_tt_last;

static inline bool ov_owned(const kbit_ui_t *owner, uint32_t gen, const kbit_ui_t *ui) {
    return owner == ui && gen == ui->ui_gen;
}

static void overlay_record_rect(const kbit_ui_t *ui, kbit_rect_t win_r) {
    if (!ui) return;
    if (!ov_owned(g_cur_ov.owner, g_cur_ov.owner_gen, ui)) {
        g_cur_ov.owner = ui; g_cur_ov.owner_gen = ui->ui_gen; g_cur_ov.count = 0;
    }
    if (g_cur_ov.count < KBIT_UI_OVERLAY_STACK_MAX) {
        g_cur_ov.rects[g_cur_ov.count] = win_r;
        g_cur_ov.base_layer[g_cur_ov.count++] = ui->modal_depth;
    }
}

static void pop_shift_coords(kbit_ui_t *ui, int dx, int dy) {
    ui->mouse_x += dx; ui->mouse_y += dy;
    ui->mouse_prev_x += dx; ui->mouse_prev_y += dy;
    ui->drag_start_x += dx; ui->drag_start_y += dy;
    ui->last_click_x += dx; ui->last_click_y += dy;
    g_pop_off_x -= dx; g_pop_off_y -= dy;
}

static void overlay_set_public(kbit_ui_t *ui, const char *id, kbit_rect_t r) {
    kbit_ui_copy_str(ui->overlay_id, sizeof(ui->overlay_id), id ? id : "");
    ui->overlay_x = r.x; ui->overlay_y = r.y; ui->overlay_w = r.w; ui->overlay_h = r.h;
}

void kbit_overlay_push_layer(kbit_ui_t *ui, const char *id, kbit_rect_t r) {
    if (!ui || ui->overlay_depth >= KBIT_UI_OVERLAY_STACK_MAX) return;
    ui->overlay_stack[ui->overlay_depth] = r;
    kbit_ui_copy_str(ui->overlay_stack_id[ui->overlay_depth], sizeof(ui->overlay_stack_id[0]), id ? id : "");
    ui->overlay_depth++;
    overlay_set_public(ui, id, r);
}

void kbit_overlay_pop_layer(kbit_ui_t *ui) {
    if (!ui || ui->overlay_depth <= 0) return;
    if (--ui->overlay_depth > 0) {
        int top = ui->overlay_depth - 1;
        overlay_set_public(ui, ui->overlay_stack_id[top], ui->overlay_stack[top]);
    } else {
        overlay_set_public(ui, "", (kbit_rect_t){ 0, 0, 0, 0 });
    }
}

static void viewport_size(const kbit_ui_t *ui, int *vw, int *vh) {
    const kbit_canvas_t *c = (g_pop_rec_depth > 0 && g_pop_rec[0].redirected)
                                 ? &g_pop_rec[0].saved_canvas : &ui->canvas;
    *vw = c->w; *vh = c->h;
}

static kbit_rect_t clamp_to_viewport(const kbit_ui_t *ui, int x, int y, int w, int h) {
    int margin = 4 * (ui->canvas.scale > 0 ? ui->canvas.scale : 1), vw = 0, vh = 0;
    viewport_size(ui, &vw, &vh);
    int wx = x + g_pop_off_x, wy = y + g_pop_off_y;
    if (vw > margin * 2 && w > vw - margin * 2) w = vw - margin * 2;
    if (vh > margin * 2 && h > vh - margin * 2) h = vh - margin * 2;
    if (w < 1) w = 1;
    if (h < 1) h = 1;
    if (wx + w > vw - margin) wx = vw - margin - w;
    if (wy + h > vh - margin) wy = vh - margin - h;
    if (wx < margin) wx = margin;
    if (wy < margin) wy = margin;
    return (kbit_rect_t){ (wx < 0 ? 0 : wx) - g_pop_off_x, (wy < 0 ? 0 : wy) - g_pop_off_y, w, h };
}

static kbit_rect_t anchor_popup_rect(const kbit_ui_t *ui, kbit_rect_t anc, int w, int h) {
    int sc = ui->canvas.scale > 0 ? ui->canvas.scale : 1;
    int gap = 2 * sc, margin = 4 * sc, vw = 0, vh = 0;
    viewport_size(ui, &vw, &vh);
    if (vw > margin * 2 && w > vw - margin * 2) w = vw - margin * 2;
    if (vh > margin * 2 && h > vh - margin * 2) h = vh - margin * 2;
    if (w < 1) w = 1;
    if (h < 1) h = 1;

    int ax = anc.x + g_pop_off_x, ay = anc.y + g_pop_off_y, x = ax, y = ay + anc.h + gap;
    if (x + w > vw - margin) x = ax + anc.w - w;
    if (x + w > vw - margin) x = vw - margin - w;
    if (x < margin) x = margin;
    if (y + h > vh - margin) {
        int above = ay - h - gap;
        y = (above >= margin) ? above : ((ay > vh - (ay + anc.h)) ? margin : (vh - margin - h));
    }
    if (y < margin) y = margin;
    return (kbit_rect_t){ (x < 0 ? 0 : x) - g_pop_off_x, (y < 0 ? 0 : y) - g_pop_off_y, w, h };
}

static kbit_rect_t deferred_begin(kbit_ui_t *ui, kbit_rect_t r, const char *id,
                                  const char *lbl, kbit_widget_kind_t kind, int layer, bool box) {
    kbit_rect_t prev = ui->canvas.clip;
    ui->canvas.clip = (kbit_rect_t){ 0, 0, ui->canvas.w, ui->canvas.h };
    if (box) kbit_ui_draw_shadow_box(&ui->canvas, r, ui->theme.panel_bg, ui->theme.pill_bdr);
    if (id) {
        int idx = kbit_ui_add_node(ui, id, lbl ? lbl : "", kind, r, false);
        if (idx >= 0) { ui->nodes[idx].parent_idx = -1; ui->nodes[idx].layer = layer; }
    }
    return prev;
}

static void draw_deferred_menu(kbit_ui_t *ui, const kbit_def_menu_t *m) {
    if (!m->active || !ov_owned(m->owner, m->owner_gen, ui) || (ui->modal_active && !m->base_layer)) return;
    int sc = ui->canvas.scale;
    kbit_rect_t r = m->rect, prev = deferred_begin(ui, r, m->id, "", KBIT_W_MENU, m->layer, true);
    for (int i = 0; i < m->item_count; i++) {
        const kbit_menu_item_buf_t *it = &m->items[i];
        int iy = r.y + m->pad_y + it->y_off;
        if (it->is_sep) {
            kbit_draw_hline(&ui->canvas, r.x + sc * 2, iy + it->h / 2, r.w - sc * 4, ui->theme.hairline, sc);
            continue;
        }
        kbit_rect_t ir = { r.x + sc, iy, r.w - sc * 2, it->h };
        bool hov = !it->disabled && ui->mouse_in && kbit_rect_contains(ir, ui->mouse_x, ui->mouse_y);
        bool sel = !it->disabled && (i == m->kb_idx);
        if (hov || sel) kbit_draw_rect(&ui->canvas, ir, sel ? ui->theme.row_sel : ui->theme.row_hover);
        int ty = ir.y + (ir.h - KBIT_FONT_H * sc) / 2, sc_w = 0;
        if (it->shortcut[0]) {
            sc_w = kbit_font_text_width(it->shortcut, sc);
            kbit_draw_text_clipped(&ui->canvas, r.x + r.w - m->pad_x - sc_w, ty, sc_w, it->shortcut,
                                   it->disabled ? ui->theme.btn_dis_fg : ui->theme.text_dim);
        }
        int mlw = (r.w - m->pad_x * 2) - sc_w - (sc_w > 0 ? kbit_ui_sc_px(ui, 12) : 0);
        if (mlw > 0 && it->label[0]) {
            kbit_draw_text_clipped(&ui->canvas, r.x + m->pad_x, ty, mlw, it->label,
                                   it->disabled ? ui->theme.btn_dis_fg : ((hov || sel) ? ui->theme.accent : ui->theme.text_pri));
        }
    }
    ui->canvas.clip = prev;
}

static void draw_deferred_dd(kbit_ui_t *ui, const kbit_def_dd_t *dd) {
    if (!dd->active || !ov_owned(dd->owner, dd->owner_gen, ui) || (ui->modal_active && !dd->base_layer)) return;
    int sc = ui->canvas.scale;
    kbit_rect_t pop = dd->pop, prev = deferred_begin(ui, pop, dd->menu_id, "", KBIT_W_DROPDOWN, dd->layer, true);
    for (int i = 0; i < dd->opt_count; i++) {
        kbit_rect_t ir = { pop.x + sc, pop.y + dd->item_pad_y + i * dd->item_h, pop.w - sc * 2, dd->item_h };
        if (ir.y + ir.h > pop.y + pop.h - sc) break;
        bool ih = ui->mouse_in && kbit_rect_contains(ir, ui->mouse_x, ui->mouse_y);
        bool cur = (i == dd->cur_idx), kb = (i == dd->kb_idx);
        if (ih || kb) kbit_draw_rect(&ui->canvas, ir, kb ? ui->theme.row_sel : ui->theme.row_hover);
        if (cur) kbit_draw_vline(&ui->canvas, ir.x, ir.y, ir.h, ui->theme.accent, sc * 2);
        kbit_draw_text_clipped(&ui->canvas, ir.x + dd->pad_x, ir.y + (ir.h - KBIT_FONT_H * sc) / 2,
                               ir.w - dd->pad_x * 2, dd->opts[i],
                               cur ? ui->theme.accent : ((ih || kb) ? ui->theme.text_pri : ui->theme.text_sec));
    }
    ui->canvas.clip = prev;
}

static void draw_deferred_popover(kbit_ui_t *ui, const kbit_def_pop_t *p) {
    if (!p->active || !ov_owned(p->owner, p->owner_gen, ui) || (ui->modal_active && !p->base_layer)) return;
    if (!ui->canvas.px || ui->canvas.w <= 0 || ui->canvas.h <= 0 || ui->canvas.stride <= 0) return;
    kbit_rect_t d = p->dst, prev = deferred_begin(ui, d, NULL, NULL, KBIT_W_POPOVER, 0, false);
    int sc = p->shadow_sc > 0 ? p->shadow_sc : 1;
    if (d.h - sc > 0) kbit_draw_rect(&ui->canvas, (kbit_rect_t){ d.x + d.w, d.y + 2 * sc, 2 * sc, d.h - sc }, 0x050505u);
    if (d.w > 0)      kbit_draw_rect(&ui->canvas, (kbit_rect_t){ d.x + 2 * sc, d.y + d.h, d.w, 2 * sc }, 0x050505u);
    int x0 = d.x < 0 ? 0 : d.x, y0 = d.y < 0 ? 0 : d.y;
    int x1 = d.x + d.w > ui->canvas.w ? ui->canvas.w : d.x + d.w;
    int y1 = d.y + d.h > ui->canvas.h ? ui->canvas.h : d.y + d.h;
    if (x1 > x0 && y1 > y0) {
        size_t rb = (size_t)(x1 - x0) * sizeof(uint32_t);
        const uint32_t *sb = g_pop_arena + p->arena_off;
        for (int y = y0; y < y1; y++) {
            memcpy(ui->canvas.px + (size_t)y * (size_t)ui->canvas.stride + (size_t)x0,
                   sb + (size_t)(y - d.y) * (size_t)p->stride + (size_t)(x0 - d.x), rb);
        }
    }
    ui->canvas.clip = prev;
}

static void overlay_clear_deferred_for(const kbit_ui_t *ui) {
    bool other_pop = false, other_dd = false;
    for (int i = 0; i < g_def_pop_count; i++) {
        if (!g_def_pop[i].active) continue;
        if (!ui || g_def_pop[i].owner == ui) g_def_pop[i].active = false; else other_pop = true;
    }
    if (!other_pop) { g_pop_arena_used = 0; g_def_pop_count = 0; }
    if (!ui || g_def_menu.owner == ui) { g_def_menu.active = false; g_def_menu.owner = NULL; }
    for (int i = 0; i < g_def_dd_count; i++) {
        if (!g_def_dd[i].active) continue;
        if (!ui || g_def_dd[i].owner == ui) g_def_dd[i].active = false; else other_dd = true;
    }
    if (!other_dd) g_def_dd_count = 0;
    if (!ui || g_def_tt.owner == ui) { g_def_tt.active = false; g_def_tt.owner = NULL; }
}

void kbit_overlay_reset(const kbit_ui_t *ui) {
    if (!ui) return;
    overlay_clear_deferred_for(ui);
    if (g_cur_ov.owner == ui) { g_cur_ov.owner = NULL; g_cur_ov.count = 0; }
    if (g_last_dd.owner == ui) memset(&g_last_dd, 0, sizeof(g_last_dd));
    if (g_ctx.owner == ui) memset(&g_ctx, 0, sizeof(g_ctx));
    if (g_dd.owner == ui) memset(&g_dd, 0, sizeof(g_dd));
    if (g_tt_last.owner == ui) g_tt_last.owner = NULL;
}

void kbit_overlay_begin_frame(kbit_ui_t *ui) {
    overlay_clear_deferred_for(ui);
    g_pop_rec_depth = g_pop_off_x = g_pop_off_y = 0;
    if (ui) { g_cur_ov.owner = ui; g_cur_ov.owner_gen = ui->ui_gen; g_cur_ov.count = 0; }
}

void kbit_overlay_draw_deferred(kbit_ui_t *ui) {
    if (!ui) return;
    while (g_pop_rec_depth > 0) kbit_popover_end(ui);
    for (int i = 0; i < g_def_pop_count; i++) draw_deferred_popover(ui, &g_def_pop[i]);
    draw_deferred_menu(ui, &g_def_menu);
    for (int i = 0; i < g_def_dd_count; i++) draw_deferred_dd(ui, &g_def_dd[i]);
    if (g_def_tt.active && ov_owned(g_def_tt.owner, g_def_tt.owner_gen, ui) &&
        !(ui->modal_active && !g_def_tt.base_layer)) {
        kbit_rect_t prev = deferred_begin(ui, g_def_tt.rect, g_def_tt.tid, g_def_tt.text,
                                          KBIT_W_TOOLTIP, g_def_tt.layer, true);
        kbit_draw_text_clipped(&ui->canvas, g_def_tt.rect.x + g_def_tt.pad_x,
                               g_def_tt.rect.y + g_def_tt.pad_y,
                               g_def_tt.rect.w - g_def_tt.pad_x * 2, g_def_tt.text, ui->theme.text_pri);
        ui->canvas.clip = prev;
    }

    ui->prev_overlay_count = 0;
    if (ov_owned(g_cur_ov.owner, g_cur_ov.owner_gen, ui)) {
        for (int i = 0; i < g_cur_ov.count && ui->prev_overlay_count < KBIT_UI_OVERLAY_STACK_MAX; i++) {
            if (ui->modal_active && g_cur_ov.base_layer[i] == 0) continue;
            ui->prev_overlay_rects[ui->prev_overlay_count++] = g_cur_ov.rects[i];
        }
    }
    if (ov_owned(g_last_dd.owner, g_last_dd.owner_gen, ui)) {
        g_last_dd.open_prev = g_last_dd.open_cur;
        g_last_dd.open_cur = false;
    }
    overlay_clear_deferred_for(ui);
}

void kbit_modal_begin(kbit_ui_t *ui, const char *id, const char *title, int w_log, int h_log) {
    if (!ui) return;
    if (ui->stack_depth >= KBIT_UI_MAX_STACK) { ui->stack_overflow_depth++; return; }
    ui->modal_active = true;
    ui->modal_depth++;
    ui->overlay_hit_block = false;
    if (ui->modal_input_stashed) {
        ui->mouse_pressed = ui->stash_mouse_pressed;
        ui->mouse_pressed_mask = ui->stash_mouse_pressed_mask;
        ui->mouse_released_mask = ui->stash_mouse_released_mask;
        ui->has_key = ui->stash_has_key;
        ui->scroll_delta = ui->stash_scroll_delta;
        ui->scroll_delta_x = ui->stash_scroll_delta_x;
        ui->modal_input_stashed = false;
    }

    uint32_t *px = ui->canvas.px;
    int cw = ui->canvas.w, ch = ui->canvas.h, stride = ui->canvas.stride;
    if (px && cw > 0 && ch > 0 && stride >= cw) {
        for (int y = 0; y < ch; y++) {
            uint32_t *row = px + (size_t)y * (size_t)stride;
            for (int x = 0; x < cw; x++) row[x] = 0xFF000000u | ((row[x] >> 1) & 0x007F7F7Fu);
        }
    }

    int sc = ui->canvas.scale, mw = kbit_ui_sc_px(ui, w_log > 0 ? w_log : 380);
    int mh = kbit_ui_sc_px(ui, h_log > 0 ? h_log : 220);
    int max_w = cw - kbit_ui_sc_px(ui, 24), max_h = ch - kbit_ui_sc_px(ui, 24);
    if (max_w > 0 && mw > max_w) mw = max_w;
    if (max_h > 0 && mh > max_h) mh = max_h;
    if (mw < 1) mw = 1;
    if (mh < 1) mh = 1;
    kbit_rect_t r = { (cw - mw) > 0 ? (cw - mw) / 2 : 0, (ch - mh) > 0 ? (ch - mh) / 2 : 0, mw, mh };

    kbit_rect_t prev_clip = ui->canvas.clip;
    ui->canvas.clip = (kbit_rect_t){ 0, 0, cw, ch };
    kbit_draw_rect(&ui->canvas, r, ui->theme.panel_bg);
    kbit_draw_rect_outline(&ui->canvas, r, ui->theme.accent, sc);
    int nidx = kbit_ui_add_node(ui, id, title ? title : "", KBIT_W_MODAL, r, false);
    if (nidx >= 0) { ui->nodes[nidx].parent_idx = -1; ui->nodes[nidx].layer = ui->modal_depth; }

    int pad = kbit_ui_sc_px(ui, 12), gap = kbit_ui_sc_px(ui, 10), top_y = r.y + pad;
    if (title && *title) {
        int hh = KBIT_FONT_H * sc + kbit_ui_sc_px(ui, 12);
        kbit_rect_t hdr = { r.x + sc, r.y + sc, r.w - sc * 2, hh };
        kbit_draw_rect(&ui->canvas, hdr, ui->theme.bar_bg);
        kbit_draw_hline(&ui->canvas, hdr.x, r.y + sc + hh, hdr.w, ui->theme.hairline, sc);
        kbit_draw_text_clipped(&ui->canvas, r.x + pad, hdr.y + (hh - KBIT_FONT_H * sc) / 2,
                               r.w - pad * 2, title, ui->theme.accent);
        top_y = r.y + sc + hh + gap;
    }
    kbit_layout_t *lay = kbit_ui_push_layout(ui, r, pad, gap, 0, nidx);
    if (lay) { lay->prev_clip = prev_clip; lay->cur_y = top_y; }
}

void kbit_modal_end(kbit_ui_t *ui) {
    if (!ui) return;
    if (ui->stack_overflow_depth > 0) { ui->stack_overflow_depth--; return; }
    kbit_ui_pop_layout(ui);
    if (ui->modal_depth > 0) ui->modal_depth--;
}

bool kbit_popover_begin(kbit_ui_t *ui, const char *id, kbit_rect_t anchor,
                        int w_log, int h_log, bool *open) {
    if (!ui || !open || !*open || ui->stack_depth >= KBIT_UI_MAX_STACK ||
        g_pop_rec_depth >= KBIT_POP_STACK_MAX || ui->overlay_depth >= KBIT_UI_OVERLAY_STACK_MAX) {
        return false;
    }
    int sc = ui->canvas.scale > 0 ? ui->canvas.scale : 1;
    kbit_rect_t r = anchor_popup_rect(ui, anchor, kbit_ui_sc_px(ui, w_log > 0 ? w_log : 220),
                                      kbit_ui_sc_px(ui, h_log > 0 ? h_log : 140));
    kbit_rect_t win_r = { r.x + g_pop_off_x, r.y + g_pop_off_y, r.w, r.h };
    bool child_dd = g_last_dd.open_prev && ov_owned(g_last_dd.owner, g_last_dd.owner_gen, ui) &&
                    g_last_dd.layer > ui->modal_depth + ui->overlay_depth;

    if (ui->has_key && ui->key_sym == KBIT_KEY_ESCAPE && !child_dd) {
        *open = false; ui->has_key = false; ui->key_consumed = ui->wants_redraw = true;
        return false;
    }
    bool press = kbit_ui_mouse_pressed(ui, KBIT_BTN_LEFT) || kbit_ui_mouse_pressed(ui, KBIT_BTN_RIGHT);
    bool in_pop = ui->mouse_in && kbit_rect_contains(r, ui->mouse_x, ui->mouse_y);
    bool in_anc = ui->mouse_in && kbit_rect_contains(anchor, ui->mouse_x, ui->mouse_y);
    bool in_dd = child_dd && ui->mouse_in &&
                 kbit_rect_contains(g_last_dd.win_pop, ui->mouse_x + g_pop_off_x, ui->mouse_y + g_pop_off_y);
    if (press && !in_pop && !in_anc && !in_dd) {
        *open = false; ui->overlay_hit_block = ui->wants_redraw = true;
        return false;
    }

    char nid[KBIT_UI_ID_MAX];
    kbit_ui_make_id(ui, id, nid, sizeof(nid));
    kbit_overlay_push_layer(ui, nid, r);
    overlay_record_rect(ui, win_r);
    if (in_pop) ui->overlay_hit_block = true;

    bool redir = (r.w > 0 && r.h > 0 && (size_t)r.w <= KBIT_POP_SCRATCH_MAX_PX / (size_t)r.h &&
                  g_pop_arena_used + (size_t)r.w * (size_t)r.h <= KBIT_POP_SCRATCH_MAX_PX &&
                  g_def_pop_count < KBIT_POP_MAX_DEFERRED);
    kbit_rect_t draw_r = r, prev_clip = ui->canvas.clip;
    kbit_pop_rec_t *rec = &g_pop_rec[g_pop_rec_depth++];
    *rec = (kbit_pop_rec_t){ 0 };

    if (redir) {
        size_t off = g_pop_arena_used;
        g_pop_arena_used += (size_t)r.w * (size_t)r.h;
        g_def_pop[g_def_pop_count++] = (kbit_def_pop_t){
            .active = true, .owner = ui, .owner_gen = ui->ui_gen,
            .base_layer = ui->modal_depth, .dst = win_r, .arena_off = off, .stride = r.w, .shadow_sc = sc
        };
        *rec = (kbit_pop_rec_t){
            .redirected = true, .off_x = r.x, .off_y = r.y, .saved_canvas = ui->canvas,
            .saved_ime_want = ui->ime_want_active, .saved_ime_rect = ui->ime_rect, .start_node = ui->node_count
        };
        ui->canvas = kbit_canvas_make(g_pop_arena + off, r.w, r.h, r.w, sc);
        pop_shift_coords(ui, -r.x, -r.y);
        draw_r = (kbit_rect_t){ 0, 0, r.w, r.h };
        prev_clip = ui->canvas.clip;
        if (ui->overlay_depth > 0) ui->overlay_stack[ui->overlay_depth - 1] = draw_r;
        overlay_set_public(ui, nid, win_r);
        kbit_draw_rect(&ui->canvas, draw_r, ui->theme.panel_bg);
        kbit_draw_rect_outline(&ui->canvas, draw_r, ui->theme.pill_bdr, sc);
    } else {
        ui->canvas.clip = (kbit_rect_t){ 0, 0, ui->canvas.w, ui->canvas.h };
        kbit_ui_draw_shadow_box(&ui->canvas, draw_r, ui->theme.panel_bg, ui->theme.pill_bdr);
    }

    int nidx = kbit_ui_add_node(ui, nid, "", KBIT_W_POPOVER, draw_r, false);
    if (nidx >= 0) { ui->nodes[nidx].parent_idx = -1; ui->nodes[nidx].layer = ui->modal_depth + ui->overlay_depth; }
    kbit_layout_t *lay = kbit_ui_push_layout(ui, draw_r, kbit_ui_sc_px(ui, 8), kbit_ui_sc_px(ui, 6), 0, nidx);
    if (lay) {
        (void)kbit_canvas_clip(&ui->canvas, (kbit_rect_t){
            draw_r.x + sc, draw_r.y + sc,
            draw_r.w > sc * 2 ? draw_r.w - sc * 2 : 0, draw_r.h > sc * 2 ? draw_r.h - sc * 2 : 0
        });
        lay->clip = ui->canvas.clip;
        lay->prev_clip = prev_clip;
    }
    return true;
}

void kbit_popover_end(kbit_ui_t *ui) {
    if (!ui) return;
    kbit_ui_pop_layout(ui);
    if (g_pop_rec_depth > 0) {
        kbit_pop_rec_t *rec = &g_pop_rec[--g_pop_rec_depth];
        if (rec->redirected) {
            for (int i = rec->start_node; i < ui->node_count; i++) {
                ui->nodes[i].rect.x += rec->off_x; ui->nodes[i].rect.y += rec->off_y;
                ui->nodes[i].clip.x += rec->off_x; ui->nodes[i].clip.y += rec->off_y;
            }
            if (ui->ime_want_active && (ui->ime_want_active != rec->saved_ime_want ||
                memcmp(&ui->ime_rect, &rec->saved_ime_rect, sizeof(ui->ime_rect)) != 0)) {
                ui->ime_rect.x += rec->off_x; ui->ime_rect.y += rec->off_y;
            }
            ui->canvas = rec->saved_canvas;
            pop_shift_coords(ui, rec->off_x, rec->off_y);
        }
    }
    kbit_overlay_pop_layer(ui);
}

static int popup_poll_list_key(kbit_ui_t *ui, bool allow_act) {
    if (!ui->has_key) return 0;
    int a = (ui->key_sym == KBIT_KEY_ESCAPE) ? 3 : (ui->key_sym == KBIT_KEY_DOWN) ? 1
          : (ui->key_sym == KBIT_KEY_UP) ? -1
          : (allow_act && (kbit_ui_is_enter_key(ui->key_sym) || ui->key_sym == KBIT_KEY_SPACE)) ? 2 : 0;
    if (a) { ui->has_key = false; ui->key_consumed = ui->wants_redraw = true; }
    return a;
}

bool kbit_context_menu_begin(kbit_ui_t *ui, const char *id, bool *open, int *ax, int *ay, int w_log) {
    if (!ui || !open) return false;
    char nid[KBIT_UI_ID_MAX];
    kbit_ui_make_id(ui, id, nid, sizeof(nid));
    bool same = g_ctx.has_state && ov_owned(g_ctx.owner, g_ctx.owner_gen, ui) && !strcmp(g_ctx.state_id, nid);
    if (!*open) { if (same) { g_ctx.has_state = false; g_ctx.kb_idx = -1; } return false; }
    if (ui->overlay_depth >= KBIT_UI_OVERLAY_STACK_MAX) return false;

    bool fresh = !same;
    int cur_ax = ax ? *ax : 0, cur_ay = ay ? *ay : 0, w = kbit_ui_sc_px(ui, w_log > 0 ? w_log : 180);
    if (ui->has_key && ui->key_sym == KBIT_KEY_ESCAPE) {
        *open = false; g_ctx.has_state = false; g_ctx.kb_idx = -1;
        ui->has_key = false; ui->key_consumed = ui->wants_redraw = true;
        return false;
    }

    bool in_last = !fresh && ui->mouse_in && kbit_rect_contains(g_ctx.last_rect, ui->mouse_x, ui->mouse_y);
    bool lp = kbit_ui_mouse_pressed(ui, KBIT_BTN_LEFT), rp = kbit_ui_mouse_pressed(ui, KBIT_BTN_RIGHT);
    if (!fresh && (lp || rp) && !in_last) {
        if (!(rp && (cur_ax != g_ctx.orig_ax || cur_ay != g_ctx.orig_ay))) {
            *open = false; g_ctx.has_state = false; g_ctx.kb_idx = -1;
            ui->overlay_hit_block = ui->wants_redraw = true;
            return false;
        }
        fresh = true;
    }

    if (fresh) {
        kbit_ui_set_focus_id(ui, "");
        g_ctx.kb_idx = -1; g_ctx.last_item_count = 0;
        g_ctx.last_rect = (kbit_rect_t){ cur_ax, cur_ay, w, 0 };
    }
    int ka = !fresh ? popup_poll_list_key(ui, g_ctx.kb_idx >= 0 && g_ctx.kb_idx < g_ctx.last_item_count) : 0;
    g_ctx.kb_move = (ka == 1 || ka == -1) ? ka : 0;
    g_ctx.kb_activate = (ka == 2);
    g_ctx.owner = ui; g_ctx.owner_gen = ui->ui_gen;
    g_ctx.active = true; g_ctx.fresh = fresh; g_ctx.dismissed_by_item = false;
    g_ctx.open_ptr = open; g_ctx.orig_ax = cur_ax; g_ctx.orig_ay = cur_ay;
    g_ctx.w = w; g_ctx.cur_y = g_ctx.item_count = 0;
    kbit_ui_copy_str(g_ctx.cur_id, sizeof(g_ctx.cur_id), nid);

    kbit_overlay_push_layer(ui, nid, fresh ? (kbit_rect_t){ cur_ax, cur_ay, w, 0 } : g_ctx.last_rect);
    if (in_last || fresh) ui->overlay_hit_block = true;
    return true;
}

bool kbit_context_menu_item(kbit_ui_t *ui, const char *label, const char *shortcut, bool disabled) {
    if (!ui || !g_ctx.active || g_ctx.dismissed_by_item ||
        !ov_owned(g_ctx.owner, g_ctx.owner_gen, ui) || g_ctx.item_count >= KBIT_MENU_MAX_ITEMS) return false;
    int sc = ui->canvas.scale, pad_y = kbit_ui_sc_px(ui, 4), ih = KBIT_FONT_H * sc + kbit_ui_sc_px(ui, 8);
    int idx = g_ctx.item_count++;
    kbit_menu_item_buf_t *it = &g_ctx.items[idx];
    kbit_ui_copy_str(it->label, sizeof(it->label), label ? label : "");
    kbit_ui_copy_str(it->shortcut, sizeof(it->shortcut), shortcut ? shortcut : "");
    it->y_off = g_ctx.cur_y; it->h = ih; it->disabled = disabled; it->is_sep = false;
    g_ctx.cur_y += ih;

    kbit_rect_t ir = { g_ctx.last_rect.x + sc, g_ctx.last_rect.y + pad_y + it->y_off, g_ctx.last_rect.w - sc * 2, ih };
    bool hov = !g_ctx.fresh && !disabled && ui->mouse_in && kbit_rect_contains(ir, ui->mouse_x, ui->mouse_y);
    if (hov) { ui->cursor = KBIT_CURSOR_POINTER; g_ctx.kb_idx = idx; }
    if (!disabled && ((hov && kbit_ui_mouse_pressed(ui, KBIT_BTN_LEFT)) || (g_ctx.kb_activate && g_ctx.kb_idx == idx))) {
        if (g_ctx.open_ptr) *g_ctx.open_ptr = false;
        g_ctx.has_state = false; g_ctx.kb_idx = -1; g_ctx.dismissed_by_item = true;
        ui->overlay_hit_block = ui->wants_redraw = true;
        return true;
    }
    return false;
}

void kbit_context_menu_sep(kbit_ui_t *ui) {
    if (!ui || !g_ctx.active || g_ctx.dismissed_by_item ||
        !ov_owned(g_ctx.owner, g_ctx.owner_gen, ui) || g_ctx.item_count >= KBIT_MENU_MAX_ITEMS) return;
    int sh = kbit_ui_sc_px(ui, 9);
    g_ctx.items[g_ctx.item_count++] = (kbit_menu_item_buf_t){ .y_off = g_ctx.cur_y, .h = sh, .disabled = true, .is_sep = true };
    g_ctx.cur_y += sh;
}

void kbit_context_menu_end(kbit_ui_t *ui) {
    if (!ui || !g_ctx.active || !ov_owned(g_ctx.owner, g_ctx.owner_gen, ui)) return;
    g_ctx.active = false;
    if (g_ctx.dismissed_by_item) { kbit_overlay_pop_layer(ui); return; }

    int sc = ui->canvas.scale, pad_x = kbit_ui_sc_px(ui, 10), pad_y = kbit_ui_sc_px(ui, 4), n = g_ctx.item_count;
    if (g_ctx.kb_move && n > 0) {
        int cur = (g_ctx.kb_idx < 0 || g_ctx.kb_idx >= n) ? (g_ctx.kb_move > 0 ? -1 : n) : g_ctx.kb_idx, next = -1;
        for (int s = 0; s < n; s++) {
            cur = (cur + g_ctx.kb_move + n) % n;
            if (!g_ctx.items[cur].is_sep && !g_ctx.items[cur].disabled) { next = cur; break; }
        }
        g_ctx.kb_idx = next;
    }

    kbit_rect_t r = clamp_to_viewport(ui, g_ctx.orig_ax, g_ctx.orig_ay, g_ctx.w, pad_y * 2 + g_ctx.cur_y);
    kbit_rect_t win_r = { r.x + g_pop_off_x, r.y + g_pop_off_y, r.w, r.h };
    g_ctx.last_rect = r; g_ctx.last_item_count = n; g_ctx.has_state = true;
    kbit_ui_copy_str(g_ctx.state_id, sizeof(g_ctx.state_id), g_ctx.cur_id);
    if (ui->overlay_depth > 0 && ui->overlay_depth <= KBIT_UI_OVERLAY_STACK_MAX) {
        ui->overlay_stack[ui->overlay_depth - 1] = r;
    }
    overlay_set_public(ui, g_ctx.cur_id, r);
    overlay_record_rect(ui, win_r);
    if (ui->mouse_in && kbit_rect_contains(r, ui->mouse_x, ui->mouse_y)) ui->overlay_hit_block = true;

    g_def_menu = (kbit_def_menu_t){
        .active = true, .owner = ui, .owner_gen = ui->ui_gen, .rect = win_r,
        .base_layer = ui->modal_depth, .layer = ui->modal_depth + ui->overlay_depth,
        .pad_x = pad_x, .pad_y = pad_y, .item_count = n, .kb_idx = g_ctx.kb_idx
    };
    kbit_ui_copy_str(g_def_menu.id, sizeof(g_def_menu.id), g_ctx.cur_id);
    for (int i = 0; i < n; i++) {
        g_def_menu.items[i] = g_ctx.items[i];
        if (!g_ctx.items[i].is_sep && !g_ctx.items[i].disabled && ui->mouse_in &&
            kbit_rect_contains((kbit_rect_t){ r.x + sc, r.y + pad_y + g_ctx.items[i].y_off, r.w - sc * 2, g_ctx.items[i].h },
                               ui->mouse_x, ui->mouse_y)) ui->cursor = KBIT_CURSOR_POINTER;
    }
    kbit_overlay_pop_layer(ui);
}

static bool dd_is_state(const kbit_ui_t *ui, const char *nid) {
    return g_dd.has_state && ov_owned(g_dd.owner, g_dd.owner_gen, ui) && !strcmp(g_dd.id, nid);
}

static void dd_set_state(const kbit_ui_t *ui, const char *nid, int kb) {
    g_dd.owner = ui; g_dd.owner_gen = ui->ui_gen; g_dd.has_state = true;
    kbit_ui_copy_str(g_dd.id, sizeof(g_dd.id), nid); g_dd.kb_idx = kb;
}

bool kbit_dropdown(kbit_ui_t *ui, const char *id, const char *label,
                   const char *const *options, int count, int *idx, bool *open) {
    if (!ui || !options || count <= 0 || !idx || !open) return false;
    if (count > KBIT_DD_MAX_OPTS) count = KBIT_DD_MAX_OPTS;
    if (*idx < 0) *idx = 0;
    if (*idx >= count) *idx = count - 1;
    int old_idx = *idx, sc = ui->canvas.scale, px = kbit_ui_sc_px(ui, 10), max_ow = 0;
    for (int i = 0; i < count; i++) {
        int ow = kbit_font_text_width(options[i] ? options[i] : "", sc);
        if (ow > max_ow) max_ow = ow;
    }
    kbit_rect_t box;
    kbit_ui_alloc_labeled_ctrl(ui, label, max_ow + KBIT_FONT_W * sc * 3 + px * 2,
                               KBIT_FONT_H * sc + kbit_ui_sc_px(ui, 8), NULL, &box);

    int nidx = kbit_ui_add_node(ui, id, label ? label : "", KBIT_W_DROPDOWN, box, true);
    const char *nid = (nidx >= 0) ? ui->nodes[nidx].id : "";
    bool hov = kbit_ui_hit_visible(ui, box), foc = kbit_ui_is_focused(ui, nid);
    bool changed = false, just_opened = false;

    if (hov) {
        ui->cursor = KBIT_CURSOR_POINTER;
        if (kbit_ui_mouse_pressed(ui, KBIT_BTN_LEFT)) {
            *open = !*open; kbit_ui_set_focus_id(ui, nid); foc = ui->wants_redraw = true;
            if (*open) { just_opened = true; dd_set_state(ui, nid, *idx); }
            else if (dd_is_state(ui, nid)) g_dd.has_state = false;
        }
    }
    if (foc && !*open && ui->has_key &&
        (kbit_ui_is_enter_key(ui->key_sym) || ui->key_sym == KBIT_KEY_SPACE ||
         ui->key_sym == KBIT_KEY_DOWN || ui->key_sym == KBIT_KEY_UP)) {
        *open = just_opened = true; dd_set_state(ui, nid, *idx);
        ui->has_key = false; ui->key_consumed = ui->wants_redraw = true;
    }

    const char *cur = options[*idx] ? options[*idx] : "";
    kbit_draw_rect(&ui->canvas, box, (hov || *open) ? ui->theme.pill_hover : ui->theme.pill_bg);
    kbit_draw_rect_outline(&ui->canvas, box, (foc || *open) ? ui->theme.accent : ui->theme.pill_bdr, sc);
    int bty = box.y + (box.h - KBIT_FONT_H * sc) / 2, cx = box.x + box.w - px - KBIT_FONT_W * sc;
    int ow = cx - (box.x + px) - KBIT_FONT_W * sc, cur_tw = kbit_font_text_width(cur, sc);
    kbit_draw_text(&ui->canvas, cx, bty, *open ? "^" : "v", ui->theme.text_sec);
    if (ow > 0) kbit_draw_text_clipped(&ui->canvas, box.x + px, bty, ow, cur, ui->theme.text_pri);

    if (*open) {
        int ipy = kbit_ui_sc_px(ui, 4), ih = KBIT_FONT_H * sc + kbit_ui_sc_px(ui, 8);
        int64_t ph64 = (int64_t)ipy * 2 + (int64_t)count * ih;
        kbit_rect_t pop = anchor_popup_rect(ui, box, box.w, ph64 > INT_MAX / 2 ? INT_MAX / 2 : (int)ph64);
        bool in_pop = ui->mouse_in && kbit_rect_contains(pop, ui->mouse_x, ui->mouse_y);
        bool in_btn = ui->mouse_in && kbit_rect_contains(box, ui->mouse_x, ui->mouse_y);
        bool lp = kbit_ui_mouse_pressed(ui, KBIT_BTN_LEFT), rp = kbit_ui_mouse_pressed(ui, KBIT_BTN_RIGHT);

        if (!dd_is_state(ui, nid)) dd_set_state(ui, nid, *idx);
        if (g_dd.kb_idx < 0) g_dd.kb_idx = 0;
        if (g_dd.kb_idx >= count) g_dd.kb_idx = count - 1;

        int ka = !just_opened ? popup_poll_list_key(ui, true) : 0;
        if (ka == 3) { *open = false; g_dd.has_state = false; }
        else if (!just_opened && (lp || rp) && !in_pop && !in_btn) {
            *open = false; g_dd.has_state = false; ui->overlay_hit_block = ui->wants_redraw = true;
        } else {
            if (ka == 1 || ka == -1) g_dd.kb_idx = (g_dd.kb_idx + ka + count) % count;
            else if (ka == 2) { *idx = g_dd.kb_idx; changed = (*idx != old_idx); *open = false; g_dd.has_state = false; }

            for (int i = 0; *open && i < count; i++) {
                kbit_rect_t ir = { pop.x + sc, pop.y + ipy + i * ih, pop.w - sc * 2, ih };
                if (ir.y + ir.h > pop.y + pop.h - sc) break;
                if (ui->mouse_in && kbit_rect_contains(ir, ui->mouse_x, ui->mouse_y)) {
                    ui->cursor = KBIT_CURSOR_POINTER; g_dd.kb_idx = i;
                    if (!just_opened && lp) {
                        *idx = i; changed = (*idx != old_idx); *open = false;
                        g_dd.has_state = false; ui->overlay_hit_block = ui->wants_redraw = true;
                    }
                    break;
                }
            }
            if (*open) {
                char mid[KBIT_UI_ID_MAX];
                snprintf(mid, sizeof(mid), "%.58s_menu", nid);
                bool pushed = ui->overlay_depth < KBIT_UI_OVERLAY_STACK_MAX;
                if (pushed) kbit_overlay_push_layer(ui, mid, pop);
                if (in_pop) ui->overlay_hit_block = true;
                kbit_rect_t wp = { pop.x + g_pop_off_x, pop.y + g_pop_off_y, pop.w, pop.h };
                overlay_record_rect(ui, wp);
                g_last_dd.open_cur = true; g_last_dd.owner = ui; g_last_dd.owner_gen = ui->ui_gen;
                g_last_dd.layer = ui->modal_depth + ui->overlay_depth; g_last_dd.win_pop = wp;

                if (g_def_dd_count < KBIT_DD_MAX_DEFERRED) {
                    kbit_def_dd_t *dd = &g_def_dd[g_def_dd_count++];
                    *dd = (kbit_def_dd_t){
                        .active = true, .owner = ui, .owner_gen = ui->ui_gen, .pop = wp,
                        .base_layer = ui->modal_depth, .layer = ui->modal_depth + ui->overlay_depth,
                        .pad_x = px, .item_pad_y = ipy, .item_h = ih,
                        .cur_idx = *idx, .kb_idx = g_dd.kb_idx, .opt_count = count
                    };
                    kbit_ui_copy_str(dd->menu_id, sizeof(dd->menu_id), mid);
                    for (int i = 0; i < count; i++) {
                        kbit_ui_copy_str(dd->opts[i], sizeof(dd->opts[i]), options[i] ? options[i] : "");
                    }
                }
                if (pushed) kbit_overlay_pop_layer(ui);
            }
        }
    }

    if (nidx >= 0) {
        cur = options[*idx] ? options[*idx] : "";
        ui->nodes[nidx].hovered = hov; ui->nodes[nidx].focused = foc; ui->nodes[nidx].active = *open || changed;
        ui->nodes[nidx].clipped_label = (ow > 0 && cur_tw > ow);
        kbit_ui_copy_str(ui->nodes[nidx].value, sizeof(ui->nodes[nidx].value), cur);
    }
    return changed;
}

void kbit_tooltip(kbit_ui_t *ui, kbit_rect_t target, const char *text) {
    if (!ui || !text || !*text) return;
    bool hov = kbit_ui_hit_visible(ui, target);
    if (!hov) {
        if (!ui->tooltip_id[0]) return;
        if (ov_owned(g_tt_last.owner, g_tt_last.owner_gen, ui) &&
            (g_tt_last.target.x != target.x || g_tt_last.target.y != target.y ||
             g_tt_last.target.w != target.w || g_tt_last.target.h != target.h)) return;
    }

    uint32_t h = kbit_ui_fnv1a(text) ^ ((uint32_t)target.w * 2654435761u) ^ ((uint32_t)target.h * 2246822519u);
    char tid[KBIT_UI_ID_MAX];
    snprintf(tid, sizeof(tid), "tt:%d,%d:%08x", target.x, target.y, h);

    if (!hov) {
        if (!strcmp(ui->tooltip_id, tid)) { ui->tooltip_id[0] = '\0'; ui->tooltip_hover_ms = 0; }
        return;
    }
    if (strcmp(ui->tooltip_id, tid) != 0) {
        kbit_ui_copy_str(ui->tooltip_id, sizeof(ui->tooltip_id), tid);
        ui->tooltip_hover_ms = ui->now_ms;
        ui->tooltip_x = ui->mouse_x; ui->tooltip_y = ui->mouse_y;
        g_tt_last.owner = ui; g_tt_last.owner_gen = ui->ui_gen; g_tt_last.target = target;
        return;
    }
    if (ui->now_ms - ui->tooltip_hover_ms < KBIT_TOOLTIP_DELAY_MS) {
        ui->tooltip_x = ui->mouse_x; ui->tooltip_y = ui->mouse_y;
        return;
    }

    int sc = ui->canvas.scale, px = kbit_ui_sc_px(ui, 8), py = kbit_ui_sc_px(ui, 4);
    int w = kbit_font_text_width(text, sc) + px * 2, bh = KBIT_FONT_H * sc + py * 2;
    int tx = ui->tooltip_x + kbit_ui_sc_px(ui, 10), ty = ui->tooltip_y + kbit_ui_sc_px(ui, 18);
    kbit_rect_t r = clamp_to_viewport(ui, tx, ty, w, bh);
    if (r.y <= ui->tooltip_y && ui->tooltip_y < r.y + r.h) {
        r = clamp_to_viewport(ui, tx, ui->tooltip_y - r.h - kbit_ui_sc_px(ui, 8), w, bh);
    }
    g_def_tt = (kbit_def_tt_t){
        .active = true, .owner = ui, .owner_gen = ui->ui_gen,
        .rect = { r.x + g_pop_off_x, r.y + g_pop_off_y, r.w, r.h },
        .pad_x = px, .pad_y = py, .base_layer = ui->modal_depth,
        .layer = ui->modal_depth + ui->overlay_depth + 1
    };
    kbit_ui_copy_str(g_def_tt.tid, sizeof(g_def_tt.tid), tid);
    kbit_ui_copy_str(g_def_tt.text, sizeof(g_def_tt.text), text);
}
