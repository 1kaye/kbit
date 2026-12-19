#include "kbit_ui_internal.h"

#include <stdio.h>
#include <string.h>

/* Modal dialogs, popovers, context menus, dropdowns, and tooltips. */

#define KBIT_MENU_MAX_ITEMS  32
#define KBIT_DD_MAX_OPTS     64
#define KBIT_DD_MAX_DEFERRED 4
#define KBIT_TOOLTIP_DELAY_MS 400

typedef struct {
    char label[KBIT_UI_LABEL_MAX];
    char shortcut[32];
    int  y_off;
    int  h;
    bool disabled;
    bool is_sep;
} kbit_menu_item_buf_t;

typedef struct {
    bool                 active;
    const kbit_ui_t     *owner;
    char                 id[KBIT_UI_ID_MAX];
    kbit_rect_t          rect;
    int                  base_layer;
    int                  layer;
    int                  pad_x;
    int                  pad_y;
    int                  item_count;
    int                  kb_idx;
    kbit_menu_item_buf_t items[KBIT_MENU_MAX_ITEMS];
} kbit_def_menu_t;

typedef struct {
    bool            active;
    const kbit_ui_t *owner;
    char            menu_id[KBIT_UI_ID_MAX];
    kbit_rect_t     pop;
    int             base_layer;
    int             layer;
    int             pad_x;
    int             item_pad_y;
    int             item_h;
    int             cur_idx;
    int             kb_idx;
    int             opt_count;
    char            opts[KBIT_DD_MAX_OPTS][KBIT_UI_LABEL_MAX];
} kbit_def_dd_t;

typedef struct {
    bool            active;
    const kbit_ui_t *owner;
    char            tid[KBIT_UI_ID_MAX];
    char            text[256];
    kbit_rect_t     rect;
    int             pad_x;
    int             pad_y;
    int             base_layer;
    int             layer;
} kbit_def_tt_t;

static kbit_def_menu_t g_def_menu;
static kbit_def_dd_t   g_def_dd[KBIT_DD_MAX_DEFERRED];
static int             g_def_dd_count;
static kbit_def_tt_t   g_def_tt;

static struct {
    bool                 active;
    bool                 fresh;
    bool                 dismissed_by_item;
    bool                 has_state;
    char                 state_id[KBIT_UI_ID_MAX];
    char                 cur_id[KBIT_UI_ID_MAX];
    bool                *open_ptr;
    int                 *ax_ptr;
    int                 *ay_ptr;
    int                  orig_ax;
    int                  orig_ay;
    int                  w;
    int                  cur_y;
    int                  item_count;
    int                  last_item_count;
    int                  kb_idx;
    int                  kb_move;
    bool                 kb_activate;
    kbit_rect_t          last_rect;
    kbit_menu_item_buf_t items[KBIT_MENU_MAX_ITEMS];
} g_ctx;

static struct {
    bool has_state;
    char id[KBIT_UI_ID_MAX];
    int  kb_idx;
} g_dd;

static kbit_rect_t clamp_to_viewport(const kbit_ui_t *ui, int x, int y, int w, int h) {
    int sc = ui->canvas.scale > 0 ? ui->canvas.scale : 1;
    int margin = 4 * sc;
    int vw = ui->canvas.w;
    int vh = ui->canvas.h;
    if (vw > margin * 2 && w > vw - margin * 2) w = vw - margin * 2;
    if (vh > margin * 2 && h > vh - margin * 2) h = vh - margin * 2;
    if (w < 1) w = 1;
    if (h < 1) h = 1;
    if (x + w > vw - margin) x = vw - margin - w;
    if (y + h > vh - margin) y = vh - margin - h;
    if (x < margin) x = margin;
    if (y < margin) y = margin;
    if (x < 0) x = 0;
    if (y < 0) y = 0;
    return (kbit_rect_t){ x, y, w, h };
}

static kbit_rect_t anchor_popup_rect(const kbit_ui_t *ui, kbit_rect_t anchor, int w, int h) {
    int sc = ui->canvas.scale > 0 ? ui->canvas.scale : 1;
    int gap = 2 * sc;
    int margin = 4 * sc;
    int vw = ui->canvas.w;
    int vh = ui->canvas.h;
    if (vw > margin * 2 && w > vw - margin * 2) w = vw - margin * 2;
    if (vh > margin * 2 && h > vh - margin * 2) h = vh - margin * 2;
    if (w < 1) w = 1;
    if (h < 1) h = 1;

    int x = anchor.x;
    if (x + w > vw - margin) x = anchor.x + anchor.w - w;
    if (x + w > vw - margin) x = vw - margin - w;
    if (x < margin) x = margin;

    int y = anchor.y + anchor.h + gap;
    if (y + h > vh - margin) {
        int above_y = anchor.y - h - gap;
        if (above_y >= margin) {
            y = above_y;
        } else {
            int space_below = vh - (anchor.y + anchor.h);
            int space_above = anchor.y;
            y = (space_above > space_below) ? margin : (vh - margin - h);
        }
    }
    if (y < margin) y = margin;
    if (x < 0) x = 0;
    if (y < 0) y = 0;
    return (kbit_rect_t){ x, y, w, h };
}

static void draw_overlay_surface(kbit_canvas_t *c, kbit_rect_t r, const kbit_theme_t *th) {
    int sc = c->scale > 0 ? c->scale : 1;
    kbit_rect_t sh_r = { r.x + r.w, r.y + 2 * sc, 2 * sc, r.h - sc };
    kbit_rect_t sh_b = { r.x + 2 * sc, r.y + r.h, r.w, 2 * sc };
    if (sh_r.h > 0) kbit_draw_rect(c, sh_r, 0x050505u);
    if (sh_b.w > 0) kbit_draw_rect(c, sh_b, 0x050505u);
    kbit_draw_rect(c, r, th->panel_bg);
    kbit_draw_rect_outline(c, r, th->pill_bdr, sc);
}

static uint32_t fnv1a_str(uint32_t h, const char *s) {
    for (const unsigned char *p = (const unsigned char *)s; *p; p++) {
        h ^= *p;
        h *= 16777619u;
    }
    return h;
}

static inline bool overlay_hit_visible(const kbit_ui_t *ui, kbit_rect_t r) {
    if (!ui->mouse_in) return false;
    if (ui->prev_modal_active && ui->modal_depth == 0) return false;
    return kbit_ui_hit_visible_layer(ui, r, ui->modal_depth + ui->overlay_depth);
}

static void draw_deferred_menu(kbit_ui_t *ui, const kbit_def_menu_t *m) {
    if (!m->active || m->owner != ui) return;
    if (ui->modal_active && m->base_layer == 0) return;

    int sc = ui->canvas.scale;
    kbit_rect_t r = m->rect;
    kbit_rect_t prev_clip = ui->canvas.clip;
    ui->canvas.clip = (kbit_rect_t){ 0, 0, ui->canvas.w, ui->canvas.h };

    draw_overlay_surface(&ui->canvas, r, &ui->theme);

    int nidx = kbit_ui_add_node(ui, m->id, "", KBIT_W_MENU, r, false);
    if (nidx >= 0) {
        ui->nodes[nidx].parent_idx = -1;
        ui->nodes[nidx].layer = m->layer;
    }

    for (int i = 0; i < m->item_count; i++) {
        const kbit_menu_item_buf_t *it = &m->items[i];
        int iy = r.y + m->pad_y + it->y_off;
        if (it->is_sep) {
            int ly = iy + it->h / 2;
            kbit_draw_hline(&ui->canvas, r.x + sc * 2, ly, r.w - sc * 4,
                            ui->theme.hairline, sc);
            continue;
        }
        kbit_rect_t item_r = { r.x + sc, iy, r.w - sc * 2, it->h };
        bool hov = !it->disabled && ui->mouse_in &&
                   kbit_rect_contains(item_r, ui->mouse_x, ui->mouse_y);
        bool sel = !it->disabled && (i == m->kb_idx);
        if (hov || sel) {
            kbit_draw_rect(&ui->canvas, item_r,
                           sel ? ui->theme.row_sel : ui->theme.row_hover);
        }

        int ty = item_r.y + (item_r.h - KBIT_FONT_H * sc) / 2;
        int sc_w = 0;
        if (it->shortcut[0]) {
            sc_w = kbit_font_text_width(it->shortcut, sc);
            int sx = r.x + r.w - m->pad_x - sc_w;
            kbit_draw_text_clipped(&ui->canvas, sx, ty, sc_w, it->shortcut,
                                   it->disabled ? ui->theme.btn_dis_fg : ui->theme.text_dim);
        }
        int lbl_gap = sc_w > 0 ? kbit_ui_sc_px(ui, 12) : 0;
        int max_lw = (r.w - m->pad_x * 2) - sc_w - lbl_gap;
        if (max_lw > 0 && it->label[0]) {
            uint32_t fg = it->disabled ? ui->theme.btn_dis_fg
                                       : ((hov || sel) ? ui->theme.accent : ui->theme.text_pri);
            kbit_draw_text_clipped(&ui->canvas, r.x + m->pad_x, ty, max_lw, it->label, fg);
        }
    }

    ui->canvas.clip = prev_clip;
}

static void draw_deferred_dd(kbit_ui_t *ui, const kbit_def_dd_t *dd) {
    if (!dd->active || dd->owner != ui) return;
    if (ui->modal_active && dd->base_layer == 0) return;

    int sc = ui->canvas.scale;
    kbit_rect_t pop = dd->pop;
    kbit_rect_t prev_clip = ui->canvas.clip;
    ui->canvas.clip = (kbit_rect_t){ 0, 0, ui->canvas.w, ui->canvas.h };

    draw_overlay_surface(&ui->canvas, pop, &ui->theme);

    int midx = kbit_ui_add_node(ui, dd->menu_id, "", KBIT_W_DROPDOWN, pop, false);
    if (midx >= 0) {
        ui->nodes[midx].parent_idx = -1;
        ui->nodes[midx].layer = dd->layer;
    }

    for (int i = 0; i < dd->opt_count; i++) {
        kbit_rect_t ir = {
            pop.x + sc,
            pop.y + dd->item_pad_y + i * dd->item_h,
            pop.w - sc * 2,
            dd->item_h
        };
        if (ir.y + ir.h > pop.y + pop.h - sc) break;
        bool ihov = ui->mouse_in && kbit_rect_contains(ir, ui->mouse_x, ui->mouse_y);
        bool is_cur = (i == dd->cur_idx);
        bool is_kb = (i == dd->kb_idx);
        if (ihov || is_kb) {
            kbit_draw_rect(&ui->canvas, ir,
                           is_kb ? ui->theme.row_sel : ui->theme.row_hover);
        }
        if (is_cur) {
            kbit_draw_vline(&ui->canvas, ir.x, ir.y, ir.h, ui->theme.accent, sc * 2);
        }
        int ity = ir.y + (ir.h - KBIT_FONT_H * sc) / 2;
        uint32_t fg = is_cur ? ui->theme.accent
                             : ((ihov || is_kb) ? ui->theme.text_pri : ui->theme.text_sec);
        kbit_draw_text_clipped(&ui->canvas, ir.x + dd->pad_x, ity,
                               ir.w - dd->pad_x * 2, dd->opts[i], fg);
    }

    ui->canvas.clip = prev_clip;
}

static void draw_deferred_tooltip(kbit_ui_t *ui, const kbit_def_tt_t *tt) {
    if (!tt->active || tt->owner != ui) return;
    if (ui->modal_active && tt->base_layer == 0) return;

    kbit_rect_t r = tt->rect;
    kbit_rect_t prev_clip = ui->canvas.clip;
    ui->canvas.clip = (kbit_rect_t){ 0, 0, ui->canvas.w, ui->canvas.h };

    draw_overlay_surface(&ui->canvas, r, &ui->theme);
    kbit_draw_text_clipped(&ui->canvas, r.x + tt->pad_x, r.y + tt->pad_y,
                           r.w - tt->pad_x * 2, tt->text, ui->theme.text_pri);

    int tidx = kbit_ui_add_node(ui, tt->tid, tt->text, KBIT_W_TOOLTIP, r, false);
    if (tidx >= 0) {
        ui->nodes[tidx].parent_idx = -1;
        ui->nodes[tidx].layer = tt->layer;
    }

    ui->canvas.clip = prev_clip;
}

void kbit_overlay_begin_frame(kbit_ui_t *ui) {
    (void)ui;
    g_def_menu.active = false;
    g_def_menu.owner = NULL;
    g_def_dd_count = 0;
    g_def_tt.active = false;
    g_def_tt.owner = NULL;
}

void kbit_overlay_draw_deferred(kbit_ui_t *ui) {
    if (!ui) return;
    if (g_def_menu.active && g_def_menu.owner == ui) {
        draw_deferred_menu(ui, &g_def_menu);
    }
    for (int i = 0; i < g_def_dd_count; i++) {
        if (g_def_dd[i].active && g_def_dd[i].owner == ui) {
            draw_deferred_dd(ui, &g_def_dd[i]);
        }
    }
    if (g_def_tt.active && g_def_tt.owner == ui) {
        draw_deferred_tooltip(ui, &g_def_tt);
    }
    kbit_overlay_begin_frame(ui);
}

void kbit_modal_begin(kbit_ui_t *ui, const char *id, const char *title,
                      int w_log, int h_log) {
    if (!ui || ui->stack_depth >= KBIT_UI_MAX_STACK) return;
    ui->modal_active = true;
    ui->modal_depth++;
    if (ui->modal_input_stashed) {
        ui->mouse_pressed = ui->stash_mouse_pressed;
        ui->has_key = ui->stash_has_key;
        ui->scroll_delta = ui->stash_scroll_delta;
        ui->modal_input_stashed = false;
    }

    /* Dim backdrop by 50% (zero-malloc integer shift) */
    if (ui->canvas.px && ui->canvas.w > 0 && ui->canvas.h > 0 && ui->canvas.stride > 0) {
        for (int y = 0; y < ui->canvas.h; y++) {
            uint32_t *row = ui->canvas.px + (size_t)y * (size_t)ui->canvas.stride;
            for (int x = 0; x < ui->canvas.w; x++) {
                row[x] = 0xFF000000u | ((row[x] >> 1) & 0x007F7F7Fu);
            }
        }
    }

    int sc = ui->canvas.scale;
    int mw = kbit_ui_sc_px(ui, w_log > 0 ? w_log : 380);
    int mh = kbit_ui_sc_px(ui, h_log > 0 ? h_log : 220);
    int max_w = ui->canvas.w - kbit_ui_sc_px(ui, 24);
    int max_h = ui->canvas.h - kbit_ui_sc_px(ui, 24);
    if (max_w > 0 && mw > max_w) mw = max_w;
    if (max_h > 0 && mh > max_h) mh = max_h;
    if (mw < 1) mw = 1;
    if (mh < 1) mh = 1;
    kbit_rect_t r = { (ui->canvas.w - mw) / 2, (ui->canvas.h - mh) / 2, mw, mh };
    if (r.x < 0) r.x = 0;
    if (r.y < 0) r.y = 0;

    kbit_rect_t prev_clip = ui->canvas.clip;
    ui->canvas.clip = (kbit_rect_t){ 0, 0, ui->canvas.w, ui->canvas.h };

    kbit_draw_rect(&ui->canvas, r, ui->theme.panel_bg);
    kbit_draw_rect_outline(&ui->canvas, r, ui->theme.accent, sc);

    int nidx = kbit_ui_add_node(ui, id, title ? title : "", KBIT_W_MODAL, r, false);
    if (nidx >= 0) {
        ui->nodes[nidx].parent_idx = -1;
        ui->nodes[nidx].layer = ui->modal_depth;
    }

    int pad = kbit_ui_sc_px(ui, 12);
    int gap = kbit_ui_sc_px(ui, 10);
    int content_top = r.y + pad;
    if (title && *title) {
        int hdr_h = KBIT_FONT_H * sc + kbit_ui_sc_px(ui, 12);
        kbit_rect_t hdr = { r.x + sc, r.y + sc, r.w - sc * 2, hdr_h };
        kbit_draw_rect(&ui->canvas, hdr, ui->theme.bar_bg);
        kbit_draw_hline(&ui->canvas, r.x + sc, r.y + sc + hdr_h, r.w - sc * 2,
                        ui->theme.hairline, sc);
        int ty = hdr.y + (hdr.h - KBIT_FONT_H * sc) / 2;
        kbit_draw_text_clipped(&ui->canvas, r.x + pad, ty, r.w - pad * 2,
                               title, ui->theme.accent);
        content_top = r.y + sc + hdr_h + gap;
    }

    (void)kbit_canvas_clip(&ui->canvas, r);
    kbit_layout_t *lay = &ui->stack[ui->stack_depth++];
    memset(lay, 0, sizeof(*lay));
    lay->bounds = r;
    lay->clip = ui->canvas.clip;
    lay->prev_clip = prev_clip;
    lay->pad = pad;
    lay->gap = gap;
    lay->cur_x = r.x + pad;
    lay->cur_y = content_top;
    lay->dir = 0;
    lay->node_idx = nidx;
}

void kbit_modal_end(kbit_ui_t *ui) {
    if (!ui) return;
    kbit_ui_pop_box(ui);
    if (ui->modal_depth > 0) ui->modal_depth--;
}

bool kbit_popover_begin(kbit_ui_t *ui, const char *id, kbit_rect_t anchor,
                        int w_log, int h_log, bool *open) {
    if (!ui || !open || !*open) return false;
    if (ui->stack_depth >= KBIT_UI_MAX_STACK) return false;

    int sc = ui->canvas.scale;
    int w = kbit_ui_sc_px(ui, w_log > 0 ? w_log : 220);
    int h = kbit_ui_sc_px(ui, h_log > 0 ? h_log : 140);
    kbit_rect_t r = anchor_popup_rect(ui, anchor, w, h);

    if (ui->has_key && ui->key_sym == KBIT_KEY_ESCAPE) {
        *open = false;
        ui->has_key = false;
        ui->key_consumed = true;
        ui->wants_redraw = true;
        return false;
    }

    bool l_press = kbit_ui_mouse_pressed(ui, KBIT_BTN_LEFT);
    bool r_press = kbit_ui_mouse_pressed(ui, KBIT_BTN_RIGHT);
    bool in_pop = ui->mouse_in && kbit_rect_contains(r, ui->mouse_x, ui->mouse_y);
    bool in_anc = ui->mouse_in && kbit_rect_contains(anchor, ui->mouse_x, ui->mouse_y);

    if ((l_press || r_press) && !in_pop && !in_anc) {
        *open = false;
        ui->overlay_hit_block = true;
        ui->wants_redraw = true;
        return false;
    }

    char nid[KBIT_UI_ID_MAX];
    kbit_ui_make_id(ui, id, nid, sizeof(nid));

    ui->overlay_depth++;
    kbit_ui_copy_str(ui->overlay_id, sizeof(ui->overlay_id), nid);
    ui->overlay_x = r.x;
    ui->overlay_y = r.y;
    ui->overlay_w = r.w;
    ui->overlay_h = r.h;
    if (in_pop) {
        ui->overlay_hit_block = true;
    }

    kbit_rect_t prev_clip = ui->canvas.clip;
    ui->canvas.clip = (kbit_rect_t){ 0, 0, ui->canvas.w, ui->canvas.h };

    draw_overlay_surface(&ui->canvas, r, &ui->theme);

    int nidx = kbit_ui_add_node(ui, nid, "", KBIT_W_POPOVER, r, false);
    if (nidx >= 0) {
        ui->nodes[nidx].parent_idx = -1;
        ui->nodes[nidx].layer = ui->modal_depth + ui->overlay_depth;
    }

    int pad = kbit_ui_sc_px(ui, 8);
    int gap = kbit_ui_sc_px(ui, 6);
    kbit_rect_t inner = { r.x + sc, r.y + sc, r.w - sc * 2, r.h - sc * 2 };
    if (inner.w < 0) inner.w = 0;
    if (inner.h < 0) inner.h = 0;
    (void)kbit_canvas_clip(&ui->canvas, inner);

    kbit_layout_t *lay = &ui->stack[ui->stack_depth++];
    memset(lay, 0, sizeof(*lay));
    lay->bounds = r;
    lay->clip = ui->canvas.clip;
    lay->prev_clip = prev_clip;
    lay->pad = pad;
    lay->gap = gap;
    lay->cur_x = r.x + pad;
    lay->cur_y = r.y + pad;
    lay->dir = 0;
    lay->node_idx = nidx;
    return true;
}

void kbit_popover_end(kbit_ui_t *ui) {
    if (!ui) return;
    kbit_ui_pop_box(ui);
    if (ui->overlay_depth > 0) ui->overlay_depth--;
}

bool kbit_context_menu_begin(kbit_ui_t *ui, const char *id, bool *open,
                             int *ax, int *ay, int w_log) {
    if (!ui || !open) return false;

    char nid[KBIT_UI_ID_MAX];
    kbit_ui_make_id(ui, id, nid, sizeof(nid));

    if (!*open) {
        if (g_ctx.has_state && strcmp(g_ctx.state_id, nid) == 0) {
            g_ctx.has_state = false;
            g_ctx.kb_idx = -1;
        }
        return false;
    }

    bool fresh = !(g_ctx.has_state && strcmp(g_ctx.state_id, nid) == 0);
    int cur_ax = ax ? *ax : 0;
    int cur_ay = ay ? *ay : 0;
    int w = kbit_ui_sc_px(ui, w_log > 0 ? w_log : 180);

    if (ui->has_key && ui->key_sym == KBIT_KEY_ESCAPE) {
        *open = false;
        ui->has_key = false;
        ui->key_consumed = true;
        g_ctx.has_state = false;
        g_ctx.kb_idx = -1;
        ui->wants_redraw = true;
        return false;
    }

    bool in_last = !fresh && ui->mouse_in &&
                   kbit_rect_contains(g_ctx.last_rect, ui->mouse_x, ui->mouse_y);
    bool l_press = kbit_ui_mouse_pressed(ui, KBIT_BTN_LEFT);
    bool r_press = kbit_ui_mouse_pressed(ui, KBIT_BTN_RIGHT);

    if (!fresh && (l_press || r_press) && !in_last) {
        bool reposition = r_press && (cur_ax != g_ctx.orig_ax || cur_ay != g_ctx.orig_ay);
        if (!reposition) {
            *open = false;
            g_ctx.has_state = false;
            g_ctx.kb_idx = -1;
            ui->overlay_hit_block = true;
            ui->wants_redraw = true;
            return false;
        }
        fresh = true;
    }

    if (fresh) {
        ui->focus_id[0] = '\0';
        g_ctx.kb_idx = -1;
        g_ctx.last_item_count = 0;
        g_ctx.last_rect = (kbit_rect_t){ cur_ax, cur_ay, w, 0 };
    }

    g_ctx.kb_move = 0;
    g_ctx.kb_activate = false;
    if (!fresh && ui->has_key) {
        if (ui->key_sym == KBIT_KEY_DOWN) {
            g_ctx.kb_move = 1;
            ui->has_key = false;
            ui->key_consumed = true;
        } else if (ui->key_sym == KBIT_KEY_UP) {
            g_ctx.kb_move = -1;
            ui->has_key = false;
            ui->key_consumed = true;
        } else if (kbit_ui_is_enter_key(ui->key_sym) || ui->key_sym == KBIT_KEY_SPACE) {
            if (g_ctx.kb_idx >= 0 && g_ctx.kb_idx < g_ctx.last_item_count) {
                g_ctx.kb_activate = true;
                ui->has_key = false;
                ui->key_consumed = true;
            }
        }
    }

    g_ctx.active = true;
    g_ctx.fresh = fresh;
    g_ctx.dismissed_by_item = false;
    g_ctx.open_ptr = open;
    g_ctx.ax_ptr = ax;
    g_ctx.ay_ptr = ay;
    g_ctx.orig_ax = cur_ax;
    g_ctx.orig_ay = cur_ay;
    g_ctx.w = w;
    g_ctx.cur_y = 0;
    g_ctx.item_count = 0;
    kbit_ui_copy_str(g_ctx.cur_id, sizeof(g_ctx.cur_id), nid);

    ui->overlay_depth++;
    kbit_ui_copy_str(ui->overlay_id, sizeof(ui->overlay_id), nid);
    if (!fresh) {
        ui->overlay_x = g_ctx.last_rect.x;
        ui->overlay_y = g_ctx.last_rect.y;
        ui->overlay_w = g_ctx.last_rect.w;
        ui->overlay_h = g_ctx.last_rect.h;
    }
    if (in_last || fresh) {
        ui->overlay_hit_block = true;
    }
    return true;
}

bool kbit_context_menu_item(kbit_ui_t *ui, const char *label,
                            const char *shortcut, bool disabled) {
    if (!ui || !g_ctx.active || g_ctx.dismissed_by_item) return false;
    if (g_ctx.item_count >= KBIT_MENU_MAX_ITEMS) return false;

    int sc = ui->canvas.scale;
    int pad_y = kbit_ui_sc_px(ui, 4);
    int item_h = KBIT_FONT_H * sc + kbit_ui_sc_px(ui, 8);
    int idx = g_ctx.item_count++;

    kbit_menu_item_buf_t *it = &g_ctx.items[idx];
    kbit_ui_copy_str(it->label, sizeof(it->label), label ? label : "");
    kbit_ui_copy_str(it->shortcut, sizeof(it->shortcut), shortcut ? shortcut : "");
    it->y_off = g_ctx.cur_y;
    it->h = item_h;
    it->disabled = disabled;
    it->is_sep = false;
    g_ctx.cur_y += item_h;

    kbit_rect_t item_r = {
        g_ctx.last_rect.x + sc,
        g_ctx.last_rect.y + pad_y + it->y_off,
        g_ctx.last_rect.w - sc * 2,
        it->h
    };
    bool hov = !g_ctx.fresh && !disabled && ui->mouse_in &&
               kbit_rect_contains(item_r, ui->mouse_x, ui->mouse_y);
    if (hov) {
        ui->cursor = KBIT_CURSOR_POINTER;
        g_ctx.kb_idx = idx;
    }

    bool l_click = !disabled && hov && kbit_ui_mouse_pressed(ui, KBIT_BTN_LEFT);
    bool k_click = !disabled && g_ctx.kb_activate && g_ctx.kb_idx == idx;
    if (l_click || k_click) {
        if (g_ctx.open_ptr) *g_ctx.open_ptr = false;
        g_ctx.has_state = false;
        g_ctx.kb_idx = -1;
        g_ctx.dismissed_by_item = true;
        ui->overlay_hit_block = true;
        ui->wants_redraw = true;
        return true;
    }
    return false;
}

void kbit_context_menu_sep(kbit_ui_t *ui) {
    if (!ui || !g_ctx.active || g_ctx.dismissed_by_item) return;
    if (g_ctx.item_count >= KBIT_MENU_MAX_ITEMS) return;

    int sep_h = kbit_ui_sc_px(ui, 9);
    int idx = g_ctx.item_count++;
    kbit_menu_item_buf_t *it = &g_ctx.items[idx];
    it->label[0] = '\0';
    it->shortcut[0] = '\0';
    it->y_off = g_ctx.cur_y;
    it->h = sep_h;
    it->disabled = true;
    it->is_sep = true;
    g_ctx.cur_y += sep_h;
}

void kbit_context_menu_end(kbit_ui_t *ui) {
    if (!ui || !g_ctx.active) return;
    if (g_ctx.dismissed_by_item) {
        g_ctx.active = false;
        if (ui->overlay_depth > 0) ui->overlay_depth--;
        return;
    }

    int sc = ui->canvas.scale;
    int pad_x = kbit_ui_sc_px(ui, 10);
    int pad_y = kbit_ui_sc_px(ui, 4);
    int n = g_ctx.item_count;

    if (g_ctx.kb_move != 0 && n > 0) {
        int cur = g_ctx.kb_idx;
        if (cur < 0 || cur >= n) {
            cur = (g_ctx.kb_move > 0) ? -1 : n;
        }
        int next = -1;
        for (int step = 0; step < n; step++) {
            cur = (cur + g_ctx.kb_move + n) % n;
            if (!g_ctx.items[cur].is_sep && !g_ctx.items[cur].disabled) {
                next = cur;
                break;
            }
        }
        g_ctx.kb_idx = next;
    }

    int total_h = pad_y * 2 + g_ctx.cur_y;
    kbit_rect_t r = clamp_to_viewport(ui, g_ctx.orig_ax, g_ctx.orig_ay, g_ctx.w, total_h);

    g_ctx.last_rect = r;
    g_ctx.last_item_count = n;
    g_ctx.has_state = true;
    kbit_ui_copy_str(g_ctx.state_id, sizeof(g_ctx.state_id), g_ctx.cur_id);

    ui->overlay_x = r.x;
    ui->overlay_y = r.y;
    ui->overlay_w = r.w;
    ui->overlay_h = r.h;
    if (ui->mouse_in && kbit_rect_contains(r, ui->mouse_x, ui->mouse_y)) {
        ui->overlay_hit_block = true;
    }

    /* Defer context menu paint to kbit_ui_end() so later widgets never paint over it. */
    g_def_menu.active = true;
    g_def_menu.owner = ui;
    kbit_ui_copy_str(g_def_menu.id, sizeof(g_def_menu.id), g_ctx.cur_id);
    g_def_menu.rect = r;
    g_def_menu.base_layer = ui->modal_depth;
    g_def_menu.layer = ui->modal_depth + ui->overlay_depth;
    g_def_menu.pad_x = pad_x;
    g_def_menu.pad_y = pad_y;
    g_def_menu.item_count = n;
    g_def_menu.kb_idx = g_ctx.kb_idx;
    for (int i = 0; i < n; i++) {
        g_def_menu.items[i] = g_ctx.items[i];
        if (!g_ctx.items[i].is_sep && !g_ctx.items[i].disabled && ui->mouse_in) {
            kbit_rect_t item_r = { r.x + sc, r.y + pad_y + g_ctx.items[i].y_off,
                                   r.w - sc * 2, g_ctx.items[i].h };
            if (kbit_rect_contains(item_r, ui->mouse_x, ui->mouse_y)) {
                ui->cursor = KBIT_CURSOR_POINTER;
            }
        }
    }

    g_ctx.active = false;
    if (ui->overlay_depth > 0) ui->overlay_depth--;
}

bool kbit_dropdown(kbit_ui_t *ui, const char *id, const char *label,
                   const char *const *options, int count, int *idx, bool *open) {
    if (!ui || !options || count <= 0 || !idx || !open) return false;
    if (*idx < 0) *idx = 0;
    if (*idx >= count) *idx = count - 1;
    int old_idx = *idx;

    int sc = ui->canvas.scale;
    int pad_x = kbit_ui_sc_px(ui, 10);
    int pad_y = kbit_ui_sc_px(ui, 4);
    int h = KBIT_FONT_H * sc + pad_y * 2;

    int max_opt_w = 0;
    for (int i = 0; i < count; i++) {
        int ow = kbit_font_text_width(options[i] ? options[i] : "", sc);
        if (ow > max_opt_w) max_opt_w = ow;
    }
    int chev_w = kbit_font_text_width("  v", sc);
    int box_w = max_opt_w + chev_w + pad_x * 2;

    const char *lbl = label ? label : "";
    int lbl_w = lbl[0] ? kbit_font_text_width(lbl, sc) : 0;
    int gap = lbl_w > 0 ? kbit_ui_sc_px(ui, 10) : 0;

    kbit_layout_t *lay = kbit_ui_cur_layout(ui);
    int req_w = (lay && lay->dir == 0) ? 0 : (lbl_w + gap + box_w);
    kbit_rect_t r = kbit_alloc_rect(ui, req_w, h);
    if (box_w > r.w) box_w = r.w;
    kbit_rect_t box = (lay && lay->dir == 0)
        ? (kbit_rect_t){ r.x + r.w - box_w, r.y, box_w, r.h }
        : (kbit_rect_t){ r.x + lbl_w + gap, r.y, box_w, r.h };
    if (box.x < r.x) {
        box.x = r.x;
        box.w = r.w;
    }

    int nidx = kbit_ui_add_node(ui, id, lbl, KBIT_W_DROPDOWN, box, true);
    const char *nid = (nidx >= 0) ? ui->nodes[nidx].id : "";
    bool hov_btn = overlay_hit_visible(ui, box);
    bool focused = (ui->focus_id[0] && nid[0] && strcmp(ui->focus_id, nid) == 0);
    bool changed = false;
    bool just_opened = false;

    if (hov_btn) {
        ui->cursor = KBIT_CURSOR_POINTER;
        if (kbit_ui_mouse_pressed(ui, KBIT_BTN_LEFT)) {
            *open = !*open;
            kbit_ui_set_focus_id(ui, nid);
            focused = true;
            ui->wants_redraw = true;
            if (*open) {
                just_opened = true;
                g_dd.has_state = true;
                kbit_ui_copy_str(g_dd.id, sizeof(g_dd.id), nid);
                g_dd.kb_idx = *idx;
            } else if (g_dd.has_state && strcmp(g_dd.id, nid) == 0) {
                g_dd.has_state = false;
            }
        }
    }

    if (focused && !*open && ui->has_key) {
        if (kbit_ui_is_enter_key(ui->key_sym) || ui->key_sym == KBIT_KEY_SPACE ||
            ui->key_sym == KBIT_KEY_DOWN || ui->key_sym == KBIT_KEY_UP) {
            *open = true;
            just_opened = true;
            g_dd.has_state = true;
            kbit_ui_copy_str(g_dd.id, sizeof(g_dd.id), nid);
            g_dd.kb_idx = *idx;
            ui->has_key = false;
            ui->key_consumed = true;
            ui->wants_redraw = true;
        }
    }

    if (lbl_w > 0 && box.x > r.x + kbit_ui_sc_px(ui, 4)) {
        int ty = r.y + (r.h - KBIT_FONT_H * sc) / 2;
        kbit_draw_text_clipped(&ui->canvas, r.x, ty, box.x - r.x - kbit_ui_sc_px(ui, 6),
                               lbl, ui->theme.text_pri);
    }

    const char *cur_opt = options[*idx] ? options[*idx] : "";
    kbit_draw_rect(&ui->canvas, box, (hov_btn || *open) ? ui->theme.pill_hover : ui->theme.pill_bg);
    kbit_draw_rect_outline(&ui->canvas, box,
                           (focused || *open) ? ui->theme.accent : ui->theme.pill_bdr, sc);
    int bty = box.y + (box.h - KBIT_FONT_H * sc) / 2;
    int cx = box.x + box.w - pad_x - KBIT_FONT_W * sc;
    kbit_draw_text(&ui->canvas, cx, bty, *open ? "^" : "v", ui->theme.text_sec);
    int opt_area_w = cx - (box.x + pad_x) - KBIT_FONT_W * sc;
    int cur_tw = kbit_font_text_width(cur_opt, sc);
    if (opt_area_w > 0) {
        kbit_draw_text_clipped(&ui->canvas, box.x + pad_x, bty, opt_area_w, cur_opt,
                               ui->theme.text_pri);
    }

    if (*open) {
        int item_pad_y = kbit_ui_sc_px(ui, 4);
        int item_h = KBIT_FONT_H * sc + kbit_ui_sc_px(ui, 8);
        int pop_h = item_pad_y * 2 + count * item_h;
        kbit_rect_t pop = anchor_popup_rect(ui, box, box.w, pop_h);

        bool in_pop = ui->mouse_in && kbit_rect_contains(pop, ui->mouse_x, ui->mouse_y);
        bool in_btn = ui->mouse_in && kbit_rect_contains(box, ui->mouse_x, ui->mouse_y);
        bool l_press = kbit_ui_mouse_pressed(ui, KBIT_BTN_LEFT);
        bool r_press = kbit_ui_mouse_pressed(ui, KBIT_BTN_RIGHT);

        if (!just_opened && ui->has_key && ui->key_sym == KBIT_KEY_ESCAPE) {
            *open = false;
            if (g_dd.has_state && strcmp(g_dd.id, nid) == 0) g_dd.has_state = false;
            ui->has_key = false;
            ui->key_consumed = true;
            ui->wants_redraw = true;
        } else if (!just_opened && (l_press || r_press) && !in_pop && !in_btn) {
            *open = false;
            if (g_dd.has_state && strcmp(g_dd.id, nid) == 0) g_dd.has_state = false;
            ui->overlay_hit_block = true;
            ui->wants_redraw = true;
        } else {
            if (!g_dd.has_state || strcmp(g_dd.id, nid) != 0) {
                g_dd.has_state = true;
                kbit_ui_copy_str(g_dd.id, sizeof(g_dd.id), nid);
                g_dd.kb_idx = *idx;
            }
            if (g_dd.kb_idx < 0) g_dd.kb_idx = 0;
            if (g_dd.kb_idx >= count) g_dd.kb_idx = count - 1;

            if (!just_opened && ui->has_key) {
                if (ui->key_sym == KBIT_KEY_DOWN) {
                    g_dd.kb_idx = (g_dd.kb_idx + 1) % count;
                    ui->has_key = false;
                    ui->key_consumed = true;
                    ui->wants_redraw = true;
                } else if (ui->key_sym == KBIT_KEY_UP) {
                    g_dd.kb_idx = (g_dd.kb_idx - 1 + count) % count;
                    ui->has_key = false;
                    ui->key_consumed = true;
                    ui->wants_redraw = true;
                } else if (kbit_ui_is_enter_key(ui->key_sym) || ui->key_sym == KBIT_KEY_SPACE) {
                    *idx = g_dd.kb_idx;
                    changed = (*idx != old_idx);
                    *open = false;
                    g_dd.has_state = false;
                    ui->has_key = false;
                    ui->key_consumed = true;
                    ui->wants_redraw = true;
                }
            }

            if (*open) {
                for (int i = 0; i < count; i++) {
                    kbit_rect_t ir = {
                        pop.x + sc,
                        pop.y + item_pad_y + i * item_h,
                        pop.w - sc * 2,
                        item_h
                    };
                    if (ir.y + ir.h > pop.y + pop.h - sc) break;
                    if (ui->mouse_in && kbit_rect_contains(ir, ui->mouse_x, ui->mouse_y)) {
                        ui->cursor = KBIT_CURSOR_POINTER;
                        g_dd.kb_idx = i;
                        if (!just_opened && l_press) {
                            *idx = i;
                            changed = (*idx != old_idx);
                            *open = false;
                            g_dd.has_state = false;
                            ui->overlay_hit_block = true;
                            ui->wants_redraw = true;
                        }
                        break;
                    }
                }
            }

            if (*open) {
                char menu_id[KBIT_UI_ID_MAX];
                snprintf(menu_id, sizeof(menu_id), "%.58s_menu", nid);

                ui->overlay_depth++;
                kbit_ui_copy_str(ui->overlay_id, sizeof(ui->overlay_id), menu_id);
                ui->overlay_x = pop.x;
                ui->overlay_y = pop.y;
                ui->overlay_w = pop.w;
                ui->overlay_h = pop.h;
                if (in_pop) ui->overlay_hit_block = true;

                /* Defer popup paint to kbit_ui_end() so later widgets never paint over it. */
                if (g_def_dd_count < KBIT_DD_MAX_DEFERRED) {
                    kbit_def_dd_t *dd = &g_def_dd[g_def_dd_count++];
                    dd->active = true;
                    dd->owner = ui;
                    kbit_ui_copy_str(dd->menu_id, sizeof(dd->menu_id), menu_id);
                    dd->pop = pop;
                    dd->base_layer = ui->modal_depth;
                    dd->layer = ui->modal_depth + ui->overlay_depth;
                    dd->pad_x = pad_x;
                    dd->item_pad_y = item_pad_y;
                    dd->item_h = item_h;
                    dd->cur_idx = *idx;
                    dd->kb_idx = g_dd.kb_idx;
                    int copy_n = count < KBIT_DD_MAX_OPTS ? count : KBIT_DD_MAX_OPTS;
                    dd->opt_count = copy_n;
                    for (int i = 0; i < copy_n; i++) {
                        kbit_ui_copy_str(dd->opts[i], sizeof(dd->opts[i]),
                                         options[i] ? options[i] : "");
                    }
                }

                if (ui->overlay_depth > 0) ui->overlay_depth--;
            }
        }
    }

    if (nidx >= 0) {
        cur_opt = options[*idx] ? options[*idx] : "";
        ui->nodes[nidx].hovered = hov_btn;
        ui->nodes[nidx].focused = focused;
        ui->nodes[nidx].active = *open || changed;
        ui->nodes[nidx].clipped_label = (opt_area_w > 0 && cur_tw > opt_area_w);
        kbit_ui_copy_str(ui->nodes[nidx].value, sizeof(ui->nodes[nidx].value), cur_opt);
    }
    return changed;
}

void kbit_tooltip(kbit_ui_t *ui, kbit_rect_t target, const char *text) {
    if (!ui || !text || !*text) return;

    uint32_t h = fnv1a_str(2166136261u, text);
    h ^= (uint32_t)target.w * 2654435761u;
    h ^= (uint32_t)target.h * 2246822519u;
    char tid[KBIT_UI_ID_MAX];
    snprintf(tid, sizeof(tid), "tt:%d,%d:%08x", target.x, target.y, h);

    bool blocked = (ui->prev_modal_active && ui->modal_depth == 0) ||
                   (ui->prev_overlay_active && ui->overlay_hit_block &&
                    (ui->modal_depth + ui->overlay_depth) == 0);
    bool hov = ui->mouse_in && !blocked &&
               kbit_rect_contains(kbit_rect_intersect(target, ui->canvas.clip),
                                  ui->mouse_x, ui->mouse_y);

    if (!hov) {
        if (strcmp(ui->tooltip_id, tid) == 0) {
            ui->tooltip_id[0] = '\0';
            ui->tooltip_hover_ms = 0;
        }
        return;
    }

    if (strcmp(ui->tooltip_id, tid) != 0) {
        kbit_ui_copy_str(ui->tooltip_id, sizeof(ui->tooltip_id), tid);
        ui->tooltip_hover_ms = ui->now_ms;
        ui->tooltip_x = ui->mouse_x;
        ui->tooltip_y = ui->mouse_y;
        return;
    }

    int64_t elapsed = ui->now_ms - ui->tooltip_hover_ms;
    if (elapsed < KBIT_TOOLTIP_DELAY_MS) {
        ui->tooltip_x = ui->mouse_x;
        ui->tooltip_y = ui->mouse_y;
        return;
    }

    int sc = ui->canvas.scale;
    int pad_x = kbit_ui_sc_px(ui, 8);
    int pad_y = kbit_ui_sc_px(ui, 4);
    int tw = kbit_font_text_width(text, sc);
    int w = tw + pad_x * 2;
    int box_h = KBIT_FONT_H * sc + pad_y * 2;

    int tx = ui->tooltip_x + kbit_ui_sc_px(ui, 10);
    int ty = ui->tooltip_y + kbit_ui_sc_px(ui, 18);
    kbit_rect_t r = clamp_to_viewport(ui, tx, ty, w, box_h);
    if (r.y <= ui->tooltip_y && ui->tooltip_y < r.y + r.h) {
        int above_y = ui->tooltip_y - r.h - kbit_ui_sc_px(ui, 8);
        r = clamp_to_viewport(ui, tx, above_y, w, box_h);
    }

    /* Defer tooltip paint to kbit_ui_end() so later widgets never paint over it. */
    g_def_tt.active = true;
    g_def_tt.owner = ui;
    kbit_ui_copy_str(g_def_tt.tid, sizeof(g_def_tt.tid), tid);
    kbit_ui_copy_str(g_def_tt.text, sizeof(g_def_tt.text), text);
    g_def_tt.rect = r;
    g_def_tt.pad_x = pad_x;
    g_def_tt.pad_y = pad_y;
    g_def_tt.base_layer = ui->modal_depth;
    g_def_tt.layer = ui->modal_depth + ui->overlay_depth + 1;
}
