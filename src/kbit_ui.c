#include "kbit.h"

#include <ctype.h>
#include <limits.h>
#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

/* Fix: zero Wayland headers, zero malloc per frame. */

static inline int sc_px(const kbit_ui_t *ui, int logical) {
    return logical * ui->canvas.scale;
}

static void copy_str(char *dst, size_t cap, const char *src) {
    if (!dst || cap == 0) return;
    if (!src) {
        dst[0] = '\0';
        return;
    }
    snprintf(dst, cap, "%s", src);
}

static void make_id(kbit_ui_t *ui, const char *id, char *out, size_t cap) {
    if (id && *id) {
        copy_str(out, cap, id);
    } else {
        snprintf(out, cap, "_w%d", ++ui->auto_id_seq);
    }
}

static kbit_layout_t *cur_layout(kbit_ui_t *ui) {
    if (ui->stack_depth <= 0) return NULL;
    return &ui->stack[ui->stack_depth - 1];
}

static void set_focus_id(kbit_ui_t *ui, const char *id) {
    if (!ui) return;
    const char *nid = id ? id : "";
    if (strcmp(ui->focus_id, nid) != 0) {
        copy_str(ui->focus_id, sizeof(ui->focus_id), nid);
        ui->text_select_all = false;
    }
}

static bool is_enter_key(uint32_t sym) {
    return sym == KBIT_KEY_RETURN || sym == KBIT_KEY_KP_ENTER;
}

static int add_node(kbit_ui_t *ui, const char *id, const char *label,
                    kbit_widget_kind_t kind, kbit_rect_t r, bool interactive) {
    if (ui->node_count >= KBIT_UI_MAX_NODES) return -1;
    int idx = ui->node_count++;
    kbit_node_t *n = &ui->nodes[idx];
    memset(n, 0, sizeof(*n));
    make_id(ui, id, n->id, sizeof(n->id));
    copy_str(n->label, sizeof(n->label), label);
    n->kind = kind;
    n->rect = r;
    n->clip = ui->canvas.clip;
    kbit_layout_t *lay = cur_layout(ui);
    n->parent_idx = lay ? lay->node_idx : -1;
    n->interactive = interactive;
    n->layer = ui->modal_depth;
    return idx;
}

static bool hit_visible(const kbit_ui_t *ui, kbit_rect_t r) {
    if (!ui->mouse_in) return false;
    if (ui->prev_modal_active && ui->modal_depth == 0) return false;
    kbit_rect_t vis = kbit_rect_intersect(r, ui->canvas.clip);
    return kbit_rect_contains(vis, ui->mouse_x, ui->mouse_y);
}

void kbit_ui_init(kbit_ui_t *ui) {
    if (!ui) return;
    memset(ui, 0, sizeof(*ui));
    ui->theme = kbit_theme_default();
    ui->cursor = KBIT_CURSOR_DEFAULT;
}

void kbit_ui_set_theme(kbit_ui_t *ui, const kbit_theme_t *theme) {
    if (!ui || !theme) return;
    ui->theme = *theme;
}

void kbit_ui_set_clipboard(kbit_ui_t *ui, kbit_clip_read_cb read_cb,
                           kbit_clip_write_cb write_cb, void *user) {
    if (!ui) return;
    ui->clip_read_cb = read_cb;
    ui->clip_write_cb = write_cb;
    ui->clip_user = user;
}

void kbit_ui_begin(kbit_ui_t *ui, kbit_canvas_t canvas, int64_t now_ms) {
    if (!ui) return;
    ui->canvas = canvas;
    ui->now_ms = now_ms;
    ui->cursor = KBIT_CURSOR_DEFAULT;
    ui->wants_redraw = false;
    ui->stack_depth = 0;
    ui->node_count = 0;
    ui->auto_id_seq = 0;
    ui->modal_depth = 0;
    ui->modal_active = false;
    ui->modal_input_stashed = false;

    if (ui->prev_modal_active) {
        ui->stash_mouse_pressed = ui->mouse_pressed;
        ui->stash_has_key = ui->has_key;
        ui->stash_scroll_delta = ui->scroll_delta;
        ui->mouse_pressed = false;
        ui->has_key = false;
        ui->scroll_delta = 0.0;
        ui->modal_input_stashed = true;
    }

    kbit_draw_clear(&ui->canvas, ui->theme.bg);

    /* Root virtual layout covering the full canvas */
    kbit_layout_t *root = &ui->stack[ui->stack_depth++];
    memset(root, 0, sizeof(*root));
    root->bounds = (kbit_rect_t){ 0, 0, canvas.w, canvas.h };
    root->clip = canvas.clip;
    root->prev_clip = canvas.clip;
    root->cur_x = 0;
    root->cur_y = 0;
    root->dir = 0;
    root->node_idx = -1;
}

static void cycle_focus(kbit_ui_t *ui, bool reverse) {
    int indices[KBIT_UI_MAX_NODES];
    int top_layer = 0;
    for (int i = 0; i < ui->node_count; i++) {
        if (ui->nodes[i].interactive && !ui->nodes[i].disabled &&
            ui->nodes[i].kind != KBIT_W_LIST_ITEM) {
            if (ui->nodes[i].layer > top_layer) top_layer = ui->nodes[i].layer;
        }
    }
    int n = 0;
    int cur = -1;
    for (int i = 0; i < ui->node_count; i++) {
        if (ui->nodes[i].interactive && !ui->nodes[i].disabled &&
            ui->nodes[i].kind != KBIT_W_LIST_ITEM &&
            ui->nodes[i].layer == top_layer) {
            if (ui->focus_id[0] && strcmp(ui->nodes[i].id, ui->focus_id) == 0) {
                cur = n;
            }
            indices[n++] = i;
        }
    }
    if (n == 0) return;
    int next;
    if (cur < 0) {
        next = reverse ? (n - 1) : 0;
    } else {
        next = reverse ? ((cur - 1 + n) % n) : ((cur + 1) % n);
    }
    set_focus_id(ui, ui->nodes[indices[next]].id);
    ui->caret_pos = INT_MAX;
    ui->wants_redraw = true;
}

void kbit_ui_end(kbit_ui_t *ui) {
    if (!ui) return;

    /* Handle Tab / Shift+Tab focus cycling if key wasn't consumed */
    if (ui->has_key) {
        if (ui->key_sym == KBIT_KEY_TAB || ui->key_sym == KBIT_KEY_ISO_LEFT_TAB) {
            bool rev = (ui->key_sym == KBIT_KEY_ISO_LEFT_TAB) ||
                       ((ui->key_mods & KBIT_MOD_SHIFT) != 0);
            cycle_focus(ui, rev);
        }
    }

    /* Draw toast on top if active */
    kbit_toast_draw(ui);

    ui->prev_modal_active = ui->modal_active;
    ui->modal_input_stashed = false;
    ui->modal_depth = 0;

    if (ui->mouse_released) {
        ui->active_id[0] = '\0';
    }
    ui->mouse_pressed = false;
    ui->mouse_released = false;
    ui->scroll_delta = 0.0;
    ui->has_key = false;
    ui->key_sym = 0;
    ui->key_mods = 0;
    ui->key_utf8[0] = '\0';
    ui->stack_depth = 0;
}

void kbit_ui_mouse_move(kbit_ui_t *ui, int x, int y) {
    if (!ui) return;
    ui->mouse_x = x;
    ui->mouse_y = y;
    ui->mouse_in = true;
    ui->wants_redraw = true;
}

void kbit_ui_mouse_button(kbit_ui_t *ui, int x, int y, uint32_t btn, bool pressed) {
    if (!ui) return;
    ui->mouse_x = x;
    ui->mouse_y = y;
    ui->mouse_in = true;
    if (btn == KBIT_BTN_LEFT) {
        if (pressed) {
            ui->mouse_down = true;
            ui->mouse_pressed = true;
        } else {
            ui->mouse_down = false;
            ui->mouse_released = true;
        }
    }
    ui->wants_redraw = true;
}

void kbit_ui_mouse_leave(kbit_ui_t *ui) {
    if (!ui) return;
    ui->mouse_in = false;
    ui->wants_redraw = true;
}

void kbit_ui_scroll(kbit_ui_t *ui, double delta_y) {
    if (!ui) return;
    ui->scroll_delta += delta_y;
    ui->wants_redraw = true;
}

void kbit_ui_key(kbit_ui_t *ui, uint32_t keysym, uint32_t mods, const char *utf8) {
    if (!ui) return;
    ui->has_key = true;
    ui->key_sym = keysym;
    ui->key_mods = mods;
    copy_str(ui->key_utf8, sizeof(ui->key_utf8), utf8 ? utf8 : "");
    ui->wants_redraw = true;
}

void kbit_ui_set_focus(kbit_ui_t *ui, const char *id) {
    if (!ui) return;
    set_focus_id(ui, id ? id : "");
    ui->caret_pos = INT_MAX;
    ui->wants_redraw = true;
}

const char *kbit_ui_focused_id(const kbit_ui_t *ui) {
    return ui ? ui->focus_id : "";
}

void kbit_ui_clear_focus(kbit_ui_t *ui) {
    if (!ui) return;
    ui->focus_id[0] = '\0';
    ui->text_select_all = false;
    ui->wants_redraw = true;
}

kbit_cursor_t kbit_ui_cursor(const kbit_ui_t *ui) {
    return ui ? ui->cursor : KBIT_CURSOR_DEFAULT;
}

bool kbit_ui_wants_redraw(const kbit_ui_t *ui) {
    return ui ? ui->wants_redraw : false;
}

int64_t kbit_ui_next_timer_ms(const kbit_ui_t *ui) {
    if (!ui) return -1;
    if (ui->toast_msg[0] && ui->toast_until_ms > 0) {
        int64_t rem = ui->toast_until_ms - ui->now_ms;
        return rem > 0 ? rem : 1;
    }
    return -1;
}

const kbit_node_t *kbit_ui_nodes(const kbit_ui_t *ui, int *out_count) {
    if (out_count) *out_count = ui ? ui->node_count : 0;
    return ui ? ui->nodes : NULL;
}

const kbit_node_t *kbit_ui_find_node(const kbit_ui_t *ui, const char *id) {
    if (!ui || !id || !*id) return NULL;
    for (int i = 0; i < ui->node_count; i++) {
        if (strcmp(ui->nodes[i].id, id) == 0) return &ui->nodes[i];
    }
    return NULL;
}

/* ---- Layout containers ---- */

kbit_rect_t kbit_alloc_rect(kbit_ui_t *ui, int w, int h) {
    kbit_layout_t *lay = cur_layout(ui);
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

static void push_box(kbit_ui_t *ui, const char *id, int w, int h,
                     int pad_log, int gap_log, int dir, bool draw_bg,
                     uint32_t bg, bool draw_bdr, uint32_t bdr) {
    if (ui->stack_depth >= KBIT_UI_MAX_STACK) return;
    int pad = sc_px(ui, pad_log);
    int gap = sc_px(ui, gap_log);
    kbit_rect_t r = kbit_alloc_rect(ui, w, h);

    if (draw_bg) kbit_draw_rect(&ui->canvas, r, bg);
    if (draw_bdr) kbit_draw_rect_outline(&ui->canvas, r, bdr, ui->canvas.scale);

    int nidx = add_node(ui, id, "", KBIT_W_CONTAINER, r, false);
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

static void pop_box(kbit_ui_t *ui) {
    if (ui->stack_depth <= 1) return;
    kbit_layout_t *lay = &ui->stack[--ui->stack_depth];
    kbit_canvas_unclip(&ui->canvas, lay->prev_clip);
}

void kbit_vbox_begin(kbit_ui_t *ui, const char *id, int w, int h, int pad, int gap) {
    push_box(ui, id, w, h, pad, gap, 0, false, 0, false, 0);
}

void kbit_vbox_end(kbit_ui_t *ui) { pop_box(ui); }

void kbit_hbox_begin(kbit_ui_t *ui, const char *id, int w, int h, int pad, int gap) {
    push_box(ui, id, w, h, pad, gap, 1, false, 0, false, 0);
}

void kbit_hbox_end(kbit_ui_t *ui) { pop_box(ui); }

void kbit_topbar_begin(kbit_ui_t *ui, const char *id, int h_log) {
    int h = sc_px(ui, h_log > 0 ? h_log : 32);
    push_box(ui, id, 0, h, 8, 8, 1, true, ui->theme.bar_bg, false, 0);
    kbit_layout_t *lay = cur_layout(ui);
    if (lay) {
        lay->cur_x = lay->bounds.x + sc_px(ui, 12);
        kbit_draw_hline(&ui->canvas, lay->bounds.x, lay->bounds.y + lay->bounds.h - ui->canvas.scale,
                        lay->bounds.w, ui->theme.hairline, ui->canvas.scale);
    }
}

void kbit_topbar_end(kbit_ui_t *ui) { pop_box(ui); }

void kbit_statusbar_begin(kbit_ui_t *ui, const char *id, int h_log) {
    int h = sc_px(ui, h_log > 0 ? h_log : 24);
    if (ui->stack_depth >= KBIT_UI_MAX_STACK) return;
    kbit_rect_t r = { 0, ui->canvas.h - h, ui->canvas.w, h };
    kbit_draw_rect(&ui->canvas, r, ui->theme.bar_bg);
    kbit_draw_hline(&ui->canvas, r.x, r.y, r.w, ui->theme.hairline, ui->canvas.scale);

    int nidx = add_node(ui, id, "", KBIT_W_CONTAINER, r, false);
    kbit_rect_t prev_clip = kbit_canvas_clip(&ui->canvas, r);

    kbit_layout_t *lay = &ui->stack[ui->stack_depth++];
    memset(lay, 0, sizeof(*lay));
    lay->bounds = r;
    lay->clip = ui->canvas.clip;
    lay->prev_clip = prev_clip;
    lay->pad = sc_px(ui, 4);
    lay->gap = sc_px(ui, 8);
    lay->cur_x = r.x + sc_px(ui, 12);
    lay->cur_y = r.y + sc_px(ui, 4);
    lay->dir = 1;
    lay->node_idx = nidx;
}

void kbit_statusbar_end(kbit_ui_t *ui) { pop_box(ui); }

void kbit_body_begin(kbit_ui_t *ui, const char *id, int reserve_bottom_log,
                     int pad_log, int gap_log) {
    kbit_layout_t *lay = cur_layout(ui);
    if (!lay) return;
    int reserve = sc_px(ui, reserve_bottom_log > 0 ? reserve_bottom_log : 0);
    int avail_h = (lay->bounds.y + lay->bounds.h - lay->pad) - lay->cur_y - reserve;
    if (avail_h < 1) avail_h = 1;
    push_box(ui, id, 0, avail_h, pad_log, gap_log, 0, false, 0, false, 0);
}

void kbit_body_end(kbit_ui_t *ui) { pop_box(ui); }

void kbit_row_begin(kbit_ui_t *ui, const char *id, int h_log, int gap_log) {
    int h = sc_px(ui, h_log > 0 ? h_log : 28);
    push_box(ui, id, 0, h, 0, gap_log, 1, false, 0, false, 0);
}

void kbit_row_end(kbit_ui_t *ui) { pop_box(ui); }

void kbit_panel_begin(kbit_ui_t *ui, const char *id, int w, int h, int pad, int gap,
                      uint32_t bg, uint32_t bdr) {
    uint32_t fill = bg ? bg : ui->theme.panel_bg;
    uint32_t line = bdr ? bdr : ui->theme.hairline;
    push_box(ui, id, w, h, pad, gap, 0, true, fill, true, line);
}

void kbit_panel_end(kbit_ui_t *ui) { pop_box(ui); }

void kbit_split_begin(kbit_ui_t *ui, const char *id, bool vertical, float ratio, int gap) {
    if (ui->stack_depth >= KBIT_UI_MAX_STACK) return;
    if (!isfinite(ratio) || ratio < 0.05f) ratio = 0.05f;
    if (ratio > 0.95f) ratio = 0.95f;
    int g = sc_px(ui, gap > 0 ? gap : 0);
    kbit_rect_t r = kbit_alloc_rect(ui, 0, 0);
    int nidx = add_node(ui, id, "", KBIT_W_CONTAINER, r, false);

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
    kbit_layout_t *lay = cur_layout(ui);
    if (!lay || !lay->is_split) return;
    kbit_canvas_unclip(&ui->canvas, lay->prev_clip);
    lay->bounds = lay->split_second;
    lay->clip = kbit_canvas_clip(&ui->canvas, lay->bounds);
    lay->clip = ui->canvas.clip;
    lay->cur_x = lay->bounds.x;
    lay->cur_y = lay->bounds.y;
    lay->is_split = false;
}

void kbit_split_end(kbit_ui_t *ui) { pop_box(ui); }

void kbit_spacer(kbit_ui_t *ui, int size_log) {
    kbit_layout_t *lay = cur_layout(ui);
    if (!lay) return;
    int px = sc_px(ui, size_log > 0 ? size_log : 8);
    if (lay->dir == 0) lay->cur_y += px;
    else lay->cur_x += px;
}

void kbit_spacer_flex(kbit_ui_t *ui, int reserve_tail_px) {
    kbit_layout_t *lay = cur_layout(ui);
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
    kbit_layout_t *lay = cur_layout(ui);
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
    (void)add_node(ui, NULL, "", KBIT_W_DIVIDER, r, false);
}

int kbit_register_custom(kbit_ui_t *ui, const char *id, const char *label,
                         kbit_rect_t r, bool interactive,
                         bool *out_clicked, bool *out_hovered) {
    int idx = add_node(ui, id, label, KBIT_W_CUSTOM, r, interactive);
    bool hov = interactive && hit_visible(ui, r);
    bool clk = false;
    if (hov) {
        ui->cursor = KBIT_CURSOR_POINTER;
        if (ui->mouse_pressed) {
            clk = true;
            if (idx >= 0) set_focus_id(ui, ui->nodes[idx].id);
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

/* ---- Widgets ---- */

void kbit_label(kbit_ui_t *ui, const char *id, const char *text, uint32_t color) {
    if (!text) text = "";
    int sc = ui->canvas.scale;
    int tw = kbit_font_text_width(text, sc);
    int th = KBIT_FONT_H * sc;
    kbit_layout_t *lay = cur_layout(ui);
    int avail_w = lay ? (lay->bounds.x + lay->bounds.w - lay->pad - lay->cur_x) : tw;
    int rw = (lay && lay->dir == 0) ? avail_w : (tw < avail_w ? tw : avail_w);
    if (rw < 0) rw = 0;

    kbit_rect_t r = kbit_alloc_rect(ui, rw, th);
    uint32_t col = color ? color : ui->theme.text_pri;
    kbit_draw_text_clipped(&ui->canvas, r.x, r.y, r.w, text, col);
    int idx = add_node(ui, id, text, KBIT_W_LABEL, r, false);
    if (idx >= 0) {
        ui->nodes[idx].clipped_label = (tw > r.w && r.w > 0);
    }
}

void kbit_label_centered(kbit_ui_t *ui, const char *id, const char *text, uint32_t color) {
    if (!text) text = "";
    int sc = ui->canvas.scale;
    int tw = kbit_font_text_width(text, sc);
    int th = KBIT_FONT_H * sc;
    kbit_layout_t *lay = cur_layout(ui);
    int avail_w = lay ? (lay->bounds.x + lay->bounds.w - lay->pad - lay->cur_x) : tw;
    int rw = (lay && lay->dir == 0) ? avail_w : (tw < avail_w ? tw : avail_w);
    if (rw < 0) rw = 0;

    kbit_rect_t r = kbit_alloc_rect(ui, rw, th);
    uint32_t col = color ? color : ui->theme.text_pri;
    int dx = (tw < r.w) ? (r.x + (r.w - tw) / 2) : r.x;
    kbit_draw_text_clipped(&ui->canvas, dx, r.y, r.w, text, col);
    int idx = add_node(ui, id, text, KBIT_W_LABEL, r, false);
    if (idx >= 0) {
        ui->nodes[idx].clipped_label = (tw > r.w && r.w > 0);
    }
}

bool kbit_badge(kbit_ui_t *ui, const char *id, const char *text,
                uint32_t fg, uint32_t bg, uint32_t bdr, bool clickable) {
    if (!text) text = "";
    int sc = ui->canvas.scale;
    int pad_x = sc_px(ui, 7);
    int pad_y = sc_px(ui, 2);
    int tw = kbit_font_text_width(text, sc);
    int w = tw + pad_x * 2;
    int h = KBIT_FONT_H * sc + pad_y * 2;
    kbit_rect_t r = kbit_alloc_rect(ui, w, h);

    int idx = add_node(ui, id, text, KBIT_W_BADGE, r, clickable);
    bool hov = clickable && hit_visible(ui, r);
    bool focused = clickable && idx >= 0 && ui->focus_id[0] &&
                   strcmp(ui->focus_id, ui->nodes[idx].id) == 0;
    bool clicked = false;

    if (hov) {
        ui->cursor = KBIT_CURSOR_POINTER;
        if (ui->mouse_pressed) {
            clicked = true;
            if (idx >= 0) set_focus_id(ui, ui->nodes[idx].id);
        }
    }
    if (focused && ui->has_key &&
        (is_enter_key(ui->key_sym) || ui->key_sym == KBIT_KEY_SPACE)) {
        clicked = true;
        ui->has_key = false;
    }

    uint32_t use_bg = bg ? bg : ui->theme.pill_bg;
    uint32_t use_bdr = focused ? ui->theme.accent : (bdr ? bdr : ui->theme.pill_bdr);
    uint32_t use_fg = fg ? fg : ui->theme.text_pri;
    kbit_draw_rect(&ui->canvas, r, hov ? ui->theme.pill_hover : use_bg);
    kbit_draw_rect_outline(&ui->canvas, r, use_bdr, sc);
    kbit_draw_text_clipped(&ui->canvas, r.x + pad_x, r.y + pad_y, r.w - pad_x * 2, text, use_fg);

    if (idx >= 0) {
        ui->nodes[idx].hovered = hov;
        ui->nodes[idx].focused = focused;
        ui->nodes[idx].active = clicked;
        ui->nodes[idx].clipped_label = (tw > r.w - pad_x * 2);
    }
    return clicked;
}

bool kbit_button(kbit_ui_t *ui, const char *id, const char *label, kbit_btn_style_t style) {
    if (!label) label = "";
    int sc = ui->canvas.scale;
    int pad_x = sc_px(ui, 10);
    int pad_y = sc_px(ui, 4);
    int tw = kbit_font_text_width(label, sc);
    int w = tw + pad_x * 2;
    int h = KBIT_FONT_H * sc + pad_y * 2;
    kbit_rect_t r = kbit_alloc_rect(ui, w, h);

    bool disabled = (style == KBIT_BTN_DISABLED);
    int idx = add_node(ui, id, label, KBIT_W_BUTTON, r, !disabled);
    bool hov = !disabled && hit_visible(ui, r);
    bool focused = !disabled && idx >= 0 && ui->focus_id[0] &&
                   strcmp(ui->focus_id, ui->nodes[idx].id) == 0;
    bool clicked = false;

    if (hov) {
        ui->cursor = KBIT_CURSOR_POINTER;
        if (ui->mouse_pressed) {
            clicked = true;
            if (idx >= 0) set_focus_id(ui, ui->nodes[idx].id);
        }
    }
    if (focused && ui->has_key &&
        (is_enter_key(ui->key_sym) || ui->key_sym == KBIT_KEY_SPACE)) {
        clicked = true;
        ui->has_key = false;
    }

    uint32_t bg = ui->theme.pill_bg;
    uint32_t fg = ui->theme.text_pri;
    uint32_t bdr = ui->theme.pill_bdr;
    if (disabled) {
        bg = ui->theme.btn_dis_bg;
        fg = ui->theme.btn_dis_fg;
        bdr = ui->theme.hairline;
    } else if (style == KBIT_BTN_PRIMARY || style == KBIT_BTN_ACTIVE) {
        bg = hov ? 0xFFFFFFu : ui->theme.pill_act_bg;
        fg = ui->theme.pill_act_fg;
        bdr = bg;
    } else if (style == KBIT_BTN_DANGER) {
        bg = hov ? 0x2B1111u : ui->theme.red_bg;
        fg = ui->theme.red;
        bdr = ui->theme.red_bdr;
    } else if (style == KBIT_BTN_GHOST) {
        bg = hov ? ui->theme.hover_bg : ui->theme.bg;
        bdr = hov ? ui->theme.pill_bdr : bg;
    } else {
        if (hov) bg = ui->theme.pill_hover;
    }
    if (focused) bdr = ui->theme.accent;

    kbit_draw_rect(&ui->canvas, r, bg);
    kbit_draw_rect_outline(&ui->canvas, r, bdr, sc);
    kbit_draw_text_clipped(&ui->canvas, r.x + pad_x, r.y + pad_y, r.w - pad_x * 2, label, fg);

    if (idx >= 0) {
        ui->nodes[idx].hovered = hov;
        ui->nodes[idx].focused = focused;
        ui->nodes[idx].active = clicked;
        ui->nodes[idx].disabled = disabled;
        ui->nodes[idx].clipped_label = (tw > r.w - pad_x * 2);
    }
    return clicked;
}

bool kbit_toggle(kbit_ui_t *ui, const char *id, const char *label, bool *val) {
    if (!val) return false;
    if (!label) label = "";
    int sc = ui->canvas.scale;
    int sw_w = sc_px(ui, 30);
    int sw_h = sc_px(ui, 16);
    int gap = sc_px(ui, 8);
    int tw = kbit_font_text_width(label, sc);
    int w = sw_w + (tw > 0 ? gap + tw : 0);
    int h = KBIT_FONT_H * sc + sc_px(ui, 4);
    kbit_rect_t r = kbit_alloc_rect(ui, w, h);

    int idx = add_node(ui, id, label, KBIT_W_TOGGLE, r, true);
    bool hov = hit_visible(ui, r);
    bool focused = idx >= 0 && ui->focus_id[0] && strcmp(ui->focus_id, ui->nodes[idx].id) == 0;
    bool changed = false;

    if (hov) {
        ui->cursor = KBIT_CURSOR_POINTER;
        if (ui->mouse_pressed) {
            *val = !*val;
            changed = true;
            if (idx >= 0) set_focus_id(ui, ui->nodes[idx].id);
        }
    }
    if (focused && ui->has_key &&
        (is_enter_key(ui->key_sym) || ui->key_sym == KBIT_KEY_SPACE)) {
        *val = !*val;
        changed = true;
        ui->has_key = false;
    }

    int sy = r.y + (r.h - sw_h) / 2;
    kbit_rect_t trk = { r.x, sy, sw_w, sw_h };
    kbit_draw_rect(&ui->canvas, trk, *val ? ui->theme.green_bg : ui->theme.pill_bg);
    kbit_draw_rect_outline(&ui->canvas, trk,
                           focused ? ui->theme.accent : (*val ? ui->theme.green : ui->theme.pill_bdr),
                           sc);
    int knob = sw_h - sc * 4;
    if (knob < sc * 2) knob = sc * 2;
    int kx = *val ? (trk.x + trk.w - knob - sc * 2) : (trk.x + sc * 2);
    kbit_draw_rect(&ui->canvas, (kbit_rect_t){ kx, trk.y + sc * 2, knob, knob },
                   *val ? ui->theme.green : ui->theme.text_sec);

    if (tw > 0) {
        int ty = r.y + (r.h - KBIT_FONT_H * sc) / 2;
        kbit_draw_text(&ui->canvas, r.x + sw_w + gap, ty, label,
                       hov ? ui->theme.accent : ui->theme.text_pri);
    }

    if (idx >= 0) {
        ui->nodes[idx].hovered = hov;
        ui->nodes[idx].focused = focused;
        ui->nodes[idx].active = *val;
        copy_str(ui->nodes[idx].value, sizeof(ui->nodes[idx].value), *val ? "true" : "false");
    }
    return changed;
}

bool kbit_checkbox(kbit_ui_t *ui, const char *id, const char *label, bool *val) {
    if (!val) return false;
    if (!label) label = "";
    int sc = ui->canvas.scale;
    int box = sc_px(ui, 14);
    int gap = sc_px(ui, 8);
    int tw = kbit_font_text_width(label, sc);
    int w = box + (tw > 0 ? gap + tw : 0);
    int h = KBIT_FONT_H * sc + sc_px(ui, 4);
    kbit_rect_t r = kbit_alloc_rect(ui, w, h);

    int idx = add_node(ui, id, label, KBIT_W_CHECKBOX, r, true);
    bool hov = hit_visible(ui, r);
    bool focused = idx >= 0 && ui->focus_id[0] && strcmp(ui->focus_id, ui->nodes[idx].id) == 0;
    bool changed = false;

    if (hov) {
        ui->cursor = KBIT_CURSOR_POINTER;
        if (ui->mouse_pressed) {
            *val = !*val;
            changed = true;
            if (idx >= 0) set_focus_id(ui, ui->nodes[idx].id);
        }
    }
    if (focused && ui->has_key &&
        (is_enter_key(ui->key_sym) || ui->key_sym == KBIT_KEY_SPACE)) {
        *val = !*val;
        changed = true;
        ui->has_key = false;
    }

    kbit_rect_t b = { r.x, r.y + (r.h - box) / 2, box, box };
    kbit_draw_rect(&ui->canvas, b, *val ? ui->theme.pill_act_bg : ui->theme.input_bg);
    kbit_draw_rect_outline(&ui->canvas, b,
                           focused ? ui->theme.accent : (*val ? ui->theme.pill_act_bg : ui->theme.input_bdr),
                           sc);
    if (*val) {
        int inset = sc * 3;
        kbit_draw_rect(&ui->canvas, (kbit_rect_t){ b.x + inset, b.y + inset, box - inset * 2, box - inset * 2 },
                       ui->theme.pill_act_fg);
    }
    if (tw > 0) {
        int ty = r.y + (r.h - KBIT_FONT_H * sc) / 2;
        kbit_draw_text(&ui->canvas, r.x + box + gap, ty, label,
                       hov ? ui->theme.accent : ui->theme.text_pri);
    }

    if (idx >= 0) {
        ui->nodes[idx].hovered = hov;
        ui->nodes[idx].focused = focused;
        ui->nodes[idx].active = *val;
        copy_str(ui->nodes[idx].value, sizeof(ui->nodes[idx].value), *val ? "true" : "false");
    }
    return changed;
}

bool kbit_radio(kbit_ui_t *ui, const char *id, const char *label, int *val, int option_val) {
    if (!val) return false;
    if (!label) label = "";
    int sc = ui->canvas.scale;
    int diam = sc_px(ui, 14);
    int gap = sc_px(ui, 8);
    int tw = kbit_font_text_width(label, sc);
    int w = diam + (tw > 0 ? gap + tw : 0);
    int h = KBIT_FONT_H * sc + sc_px(ui, 4);
    kbit_rect_t r = kbit_alloc_rect(ui, w, h);

    int idx = add_node(ui, id, label, KBIT_W_RADIO, r, true);
    bool hov = hit_visible(ui, r);
    bool focused = idx >= 0 && ui->focus_id[0] && strcmp(ui->focus_id, ui->nodes[idx].id) == 0;
    bool selected = (*val == option_val);
    bool changed = false;

    if (hov) {
        ui->cursor = KBIT_CURSOR_POINTER;
        if (ui->mouse_pressed) {
            if (!selected) {
                *val = option_val;
                selected = true;
                changed = true;
            }
            if (idx >= 0) set_focus_id(ui, ui->nodes[idx].id);
        }
    }
    if (focused && ui->has_key &&
        (is_enter_key(ui->key_sym) || ui->key_sym == KBIT_KEY_SPACE)) {
        if (!selected) {
            *val = option_val;
            selected = true;
            changed = true;
        }
        ui->has_key = false;
    }

    int rad = diam / 2;
    int cx = r.x + rad;
    int cy = r.y + r.h / 2;
    kbit_draw_circle(&ui->canvas, cx, cy, rad,
                     focused ? ui->theme.accent : (selected ? ui->theme.pill_act_bg : ui->theme.input_bdr));
    kbit_draw_circle(&ui->canvas, cx, cy, rad - sc, ui->theme.input_bg);
    if (selected) {
        kbit_draw_circle(&ui->canvas, cx, cy, rad - sc * 3 > 1 ? rad - sc * 3 : 1,
                         ui->theme.pill_act_bg);
    }
    if (tw > 0) {
        int ty = r.y + (r.h - KBIT_FONT_H * sc) / 2;
        kbit_draw_text(&ui->canvas, r.x + diam + gap, ty, label,
                       hov ? ui->theme.accent : ui->theme.text_pri);
    }

    if (idx >= 0) {
        ui->nodes[idx].hovered = hov;
        ui->nodes[idx].focused = focused;
        ui->nodes[idx].active = selected;
        snprintf(ui->nodes[idx].value, sizeof(ui->nodes[idx].value), "%d", option_val);
    }
    return changed;
}

static bool draw_choice_strip(kbit_ui_t *ui, const char *id, const char *const *labels,
                              int count, int *active_idx, bool is_tabs) {
    if (!labels || count <= 0 || !active_idx) return false;
    int sc = ui->canvas.scale;
    int pad_x = sc_px(ui, 10);
    int pad_y = sc_px(ui, 4);
    int gap = sc_px(ui, is_tabs ? 2 : 6);
    int h = KBIT_FONT_H * sc + pad_y * 2;
    int total_w = 0;
    for (int i = 0; i < count; i++) {
        total_w += kbit_font_text_width(labels[i] ? labels[i] : "", sc) + pad_x * 2;
        if (i + 1 < count) total_w += gap;
    }
    kbit_rect_t strip = kbit_alloc_rect(ui, total_w, h);
    int cx = strip.x;
    bool changed = false;

    for (int i = 0; i < count; i++) {
        const char *lbl = labels[i] ? labels[i] : "";
        int tw = kbit_font_text_width(lbl, sc);
        int bw = tw + pad_x * 2;
        kbit_rect_t r = { cx, strip.y, bw, h };
        cx += bw + gap;

        char item_id[KBIT_UI_ID_MAX];
        snprintf(item_id, sizeof(item_id), "%s_%d", (id && *id) ? id : (is_tabs ? "tab" : "pill"), i);
        int idx = add_node(ui, item_id, lbl, is_tabs ? KBIT_W_TAB : KBIT_W_PILL, r, true);
        bool sel = (*active_idx == i);
        bool hov = hit_visible(ui, r);
        bool focused = idx >= 0 && ui->focus_id[0] && strcmp(ui->focus_id, ui->nodes[idx].id) == 0;

        if (hov) {
            ui->cursor = KBIT_CURSOR_POINTER;
            if (ui->mouse_pressed) {
                if (*active_idx != i) {
                    *active_idx = i;
                    sel = true;
                    changed = true;
                }
                if (idx >= 0) set_focus_id(ui, ui->nodes[idx].id);
            }
        }
        if (focused && ui->has_key) {
            if (is_enter_key(ui->key_sym) || ui->key_sym == KBIT_KEY_SPACE) {
                if (*active_idx != i) {
                    *active_idx = i;
                    sel = true;
                    changed = true;
                }
                ui->has_key = false;
            } else if (ui->key_sym == KBIT_KEY_RIGHT && i + 1 < count) {
                *active_idx = i + 1;
                changed = true;
                char next_id[KBIT_UI_ID_MAX];
                snprintf(next_id, sizeof(next_id), "%s_%d",
                         (id && *id) ? id : (is_tabs ? "tab" : "pill"), i + 1);
                set_focus_id(ui, next_id);
                ui->has_key = false;
            } else if (ui->key_sym == KBIT_KEY_LEFT && i > 0) {
                *active_idx = i - 1;
                changed = true;
                char prev_id[KBIT_UI_ID_MAX];
                snprintf(prev_id, sizeof(prev_id), "%s_%d",
                         (id && *id) ? id : (is_tabs ? "tab" : "pill"), i - 1);
                set_focus_id(ui, prev_id);
                ui->has_key = false;
            }
        }

        if (is_tabs) {
            uint32_t bg = sel ? ui->theme.row_sel : (hov ? ui->theme.hover_bg : ui->theme.bar_bg);
            uint32_t fg = sel ? ui->theme.accent : (hov ? ui->theme.text_pri : ui->theme.text_sec);
            kbit_draw_rect(&ui->canvas, r, bg);
            if (sel) {
                kbit_draw_hline(&ui->canvas, r.x, r.y + r.h - sc * 2, r.w, ui->theme.accent, sc * 2);
            } else if (focused) {
                kbit_draw_rect_outline(&ui->canvas, r, ui->theme.accent, sc);
            }
            kbit_draw_text(&ui->canvas, r.x + pad_x, r.y + pad_y, lbl, fg);
        } else {
            uint32_t bg = sel ? ui->theme.pill_act_bg : (hov ? ui->theme.pill_hover : ui->theme.pill_bg);
            uint32_t fg = sel ? ui->theme.pill_act_fg : ui->theme.text_pri;
            uint32_t bdr = focused ? ui->theme.accent : (sel ? ui->theme.pill_act_bg : ui->theme.pill_bdr);
            kbit_draw_rect(&ui->canvas, r, bg);
            kbit_draw_rect_outline(&ui->canvas, r, bdr, sc);
            kbit_draw_text(&ui->canvas, r.x + pad_x, r.y + pad_y, lbl, fg);
        }

        if (idx >= 0) {
            ui->nodes[idx].hovered = hov;
            ui->nodes[idx].focused = focused;
            ui->nodes[idx].active = sel;
        }
    }
    return changed;
}

bool kbit_tabs(kbit_ui_t *ui, const char *id, const char *const *labels, int count, int *active_idx) {
    return draw_choice_strip(ui, id, labels, count, active_idx, true);
}

bool kbit_pills(kbit_ui_t *ui, const char *id, const char *const *labels, int count, int *active_idx) {
    return draw_choice_strip(ui, id, labels, count, active_idx, false);
}

bool kbit_select(kbit_ui_t *ui, const char *id, const char *label,
                 const char *const *options, int count, int *idx) {
    if (!ui || !options || count <= 0 || !idx) return false;
    if (*idx < 0) *idx = 0;
    if (*idx >= count) *idx = count - 1;

    int sc = ui->canvas.scale;
    int pad_x = sc_px(ui, 10);
    int pad_y = sc_px(ui, 4);
    int h = KBIT_FONT_H * sc + pad_y * 2;

    int max_opt_w = 0;
    for (int i = 0; i < count; i++) {
        int ow = kbit_font_text_width(options[i] ? options[i] : "", sc);
        if (ow > max_opt_w) max_opt_w = ow;
    }
    int arrow_w = kbit_font_text_width("< ", sc) + kbit_font_text_width(" >", sc);
    int box_w = max_opt_w + arrow_w + pad_x * 2;

    const char *lbl = label ? label : "";
    int lbl_w = lbl[0] ? kbit_font_text_width(lbl, sc) : 0;
    int gap = lbl_w > 0 ? sc_px(ui, 10) : 0;

    kbit_layout_t *lay = cur_layout(ui);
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

    int nidx = add_node(ui, id, lbl, KBIT_W_SELECT, box, true);
    const char *nid = (nidx >= 0) ? ui->nodes[nidx].id : "";
    bool hov = hit_visible(ui, box);
    bool focused = (ui->focus_id[0] && nid[0] && strcmp(ui->focus_id, nid) == 0);
    bool changed = false;

    if (hov) {
        ui->cursor = KBIT_CURSOR_POINTER;
        if (ui->mouse_pressed) {
            *idx = (*idx + 1) % count;
            changed = true;
            set_focus_id(ui, nid);
            focused = true;
        }
    }
    if (focused && ui->has_key) {
        if (is_enter_key(ui->key_sym) || ui->key_sym == KBIT_KEY_SPACE ||
            ui->key_sym == KBIT_KEY_RIGHT) {
            *idx = (*idx + 1) % count;
            changed = true;
            ui->has_key = false;
        } else if (ui->key_sym == KBIT_KEY_LEFT) {
            *idx = (*idx - 1 + count) % count;
            changed = true;
            ui->has_key = false;
        }
    }

    if (lbl_w > 0 && box.x > r.x + sc_px(ui, 4)) {
        int ty = r.y + (r.h - KBIT_FONT_H * sc) / 2;
        kbit_draw_text_clipped(&ui->canvas, r.x, ty, box.x - r.x - sc_px(ui, 6),
                               lbl, ui->theme.text_pri);
    }

    const char *cur_opt = options[*idx] ? options[*idx] : "";
    kbit_draw_rect(&ui->canvas, box, hov ? ui->theme.pill_hover : ui->theme.pill_bg);
    kbit_draw_rect_outline(&ui->canvas, box,
                           focused ? ui->theme.accent : ui->theme.pill_bdr, sc);
    int ty = box.y + (box.h - KBIT_FONT_H * sc) / 2;
    kbit_draw_text(&ui->canvas, box.x + pad_x, ty, "<", ui->theme.text_sec);
    int rarrow_x = box.x + box.w - pad_x - KBIT_FONT_W * sc;
    kbit_draw_text(&ui->canvas, rarrow_x, ty, ">", ui->theme.text_sec);

    int opt_area_x = box.x + pad_x + KBIT_FONT_W * sc * 2;
    int opt_area_w = rarrow_x - opt_area_x - KBIT_FONT_W * sc;
    int cur_tw = kbit_font_text_width(cur_opt, sc);
    if (opt_area_w > 0) {
        int ox = (cur_tw < opt_area_w) ? (opt_area_x + (opt_area_w - cur_tw) / 2) : opt_area_x;
        kbit_draw_text_clipped(&ui->canvas, ox, ty, opt_area_w, cur_opt, ui->theme.text_pri);
    }

    if (nidx >= 0) {
        ui->nodes[nidx].hovered = hov;
        ui->nodes[nidx].focused = focused;
        ui->nodes[nidx].active = changed;
        ui->nodes[nidx].clipped_label = (opt_area_w > 0 && cur_tw > opt_area_w);
        copy_str(ui->nodes[nidx].value, sizeof(ui->nodes[nidx].value), cur_opt);
    }
    return changed;
}

bool kbit_kv_row(kbit_ui_t *ui, const char *id, const char *key,
                 const char *val, uint32_t val_color, bool clickable) {
    if (!ui) return false;
    if (!key) key = "";
    if (!val) val = "";
    int sc = ui->canvas.scale;
    int pad_x = sc_px(ui, 8);
    int h = KBIT_FONT_H * sc + sc_px(ui, 8);
    kbit_rect_t r = kbit_alloc_rect(ui, 0, h);

    int nidx = add_node(ui, id, key, KBIT_W_KV_ROW, r, clickable);
    const char *nid = (nidx >= 0) ? ui->nodes[nidx].id : "";
    bool hov = clickable && hit_visible(ui, r);
    bool focused = clickable && ui->focus_id[0] && nid[0] && strcmp(ui->focus_id, nid) == 0;
    bool clicked = false;

    if (hov) {
        ui->cursor = KBIT_CURSOR_POINTER;
        if (ui->mouse_pressed) {
            clicked = true;
            set_focus_id(ui, nid);
            focused = true;
        }
    }
    if (focused && ui->has_key &&
        (is_enter_key(ui->key_sym) || ui->key_sym == KBIT_KEY_SPACE)) {
        clicked = true;
        ui->has_key = false;
    }

    if (hov) kbit_draw_rect(&ui->canvas, r, ui->theme.row_hover);
    if (focused) kbit_draw_rect_outline(&ui->canvas, r, ui->theme.accent, sc);
    kbit_draw_hline(&ui->canvas, r.x, r.y + r.h - sc, r.w, ui->theme.row_sep, sc);

    int ty = r.y + (r.h - KBIT_FONT_H * sc) / 2;
    int inner_w = r.w - pad_x * 2;
    int gap = sc_px(ui, 12);
    int kw = kbit_font_text_width(key, sc);
    int vw = kbit_font_text_width(val, sc);
    int max_val_w = inner_w > gap ? (inner_w - gap) : inner_w;
    int use_vw = vw < max_val_w ? vw : max_val_w;
    int max_key_w = inner_w - use_vw - gap;
    if (max_key_w < inner_w / 3 && kw > 0) {
        max_key_w = inner_w / 3;
        use_vw = inner_w - max_key_w - gap;
        if (use_vw < 0) use_vw = 0;
    }

    if (max_key_w > 0 && key[0]) {
        kbit_draw_text_clipped(&ui->canvas, r.x + pad_x, ty, max_key_w, key,
                               hov ? ui->theme.text_pri : ui->theme.text_sec);
    }
    if (use_vw > 0 && val[0]) {
        int draw_vw = vw < use_vw ? vw : use_vw;
        kbit_draw_text_clipped(&ui->canvas, r.x + r.w - pad_x - draw_vw, ty, use_vw, val,
                               val_color ? val_color : ui->theme.text_pri);
    }

    if (nidx >= 0) {
        ui->nodes[nidx].hovered = hov;
        ui->nodes[nidx].focused = focused;
        ui->nodes[nidx].active = clicked;
        ui->nodes[nidx].clipped_label = (max_key_w > 0 && kw > max_key_w);
        copy_str(ui->nodes[nidx].value, sizeof(ui->nodes[nidx].value), val);
    }
    return clicked;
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
    int mw = sc_px(ui, w_log > 0 ? w_log : 380);
    int mh = sc_px(ui, h_log > 0 ? h_log : 220);
    int max_w = ui->canvas.w - sc_px(ui, 24);
    int max_h = ui->canvas.h - sc_px(ui, 24);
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

    int nidx = add_node(ui, id, title ? title : "", KBIT_W_MODAL, r, false);
    if (nidx >= 0) {
        ui->nodes[nidx].parent_idx = -1;
        ui->nodes[nidx].layer = ui->modal_depth;
    }

    int pad = sc_px(ui, 12);
    int gap = sc_px(ui, 10);
    int content_top = r.y + pad;
    if (title && *title) {
        int hdr_h = KBIT_FONT_H * sc + sc_px(ui, 12);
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
    pop_box(ui);
    if (ui->modal_depth > 0) ui->modal_depth--;
}

static bool slider_core(kbit_ui_t *ui, const char *id, const char *label,
                        float *norm, const char *val_text, int width_log, float step_norm) {
    int sc = ui->canvas.scale;
    int trk_w = sc_px(ui, width_log > 0 ? width_log : 180);
    int trk_h = sc_px(ui, 18);
    int lbl_h = (label && *label) ? (KBIT_FONT_H * sc + sc_px(ui, 4)) : 0;
    kbit_rect_t r = kbit_alloc_rect(ui, trk_w, lbl_h + trk_h);
    kbit_rect_t trk_hit = { r.x, r.y + lbl_h, r.w, trk_h };

    int idx = add_node(ui, id, label ? label : "", KBIT_W_SLIDER, trk_hit, true);
    const char *nid = (idx >= 0) ? ui->nodes[idx].id : "";
    bool hov = hit_visible(ui, trk_hit);
    bool dragging = (ui->active_id[0] && nid[0] && strcmp(ui->active_id, nid) == 0 && ui->mouse_down);
    bool focused = (ui->focus_id[0] && nid[0] && strcmp(ui->focus_id, nid) == 0);
    bool changed = false;

    if (hov || dragging) {
        ui->cursor = KBIT_CURSOR_EW_RESIZE;
    }
    if (hov && ui->mouse_pressed) {
        copy_str(ui->active_id, sizeof(ui->active_id), nid);
        set_focus_id(ui, nid);
        dragging = true;
        focused = true;
    }

    if (dragging && trk_hit.w > 1) {
        float nf = (float)(ui->mouse_x - trk_hit.x) / (float)(trk_hit.w - 1);
        if (nf < 0.0f) nf = 0.0f;
        if (nf > 1.0f) nf = 1.0f;
        if (fabsf(nf - *norm) > 1e-6f) {
            *norm = nf;
            changed = true;
        }
    } else if (focused && ui->has_key) {
        float delta = 0.0f;
        if (ui->key_sym == KBIT_KEY_LEFT) delta = -step_norm;
        else if (ui->key_sym == KBIT_KEY_RIGHT) delta = step_norm;
        else if (ui->key_sym == KBIT_KEY_HOME) delta = -(*norm);
        else if (ui->key_sym == KBIT_KEY_END) delta = 1.0f - (*norm);
        if (delta != 0.0f) {
            float nf = *norm + delta;
            if (nf < 0.0f) nf = 0.0f;
            if (nf > 1.0f) nf = 1.0f;
            if (fabsf(nf - *norm) > 1e-6f) {
                *norm = nf;
                changed = true;
            }
            ui->has_key = false;
        }
    }

    if (lbl_h > 0) {
        int val_w = kbit_font_text_width(val_text, sc);
        kbit_draw_text_clipped(&ui->canvas, r.x, r.y, r.w - val_w - sc_px(ui, 6),
                               label, ui->theme.text_pri);
        kbit_draw_text(&ui->canvas, r.x + r.w - val_w, r.y, val_text, ui->theme.text_sec);
    }

    int bar_h = sc_px(ui, 6);
    int bar_y = trk_hit.y + (trk_hit.h - bar_h) / 2;
    kbit_rect_t bar = { trk_hit.x, bar_y, trk_hit.w, bar_h };
    kbit_draw_progress(&ui->canvas, bar, *norm, ui->theme.track_bg,
                       (hov || dragging) ? ui->theme.accent : ui->theme.prog_run);

    int thumb_w = sc_px(ui, 8);
    int thumb_h = sc_px(ui, 14);
    int tx = trk_hit.x + (int)((float)(trk_hit.w - thumb_w) * (*norm) + 0.5f);
    int ty = trk_hit.y + (trk_hit.h - thumb_h) / 2;
    kbit_rect_t thm = { tx, ty, thumb_w, thumb_h };
    kbit_draw_rect(&ui->canvas, thm, (dragging || focused) ? ui->theme.accent : ui->theme.pill_act_bg);
    if (focused) {
        kbit_draw_rect_outline(&ui->canvas, trk_hit, ui->theme.input_focus, sc);
    }

    if (idx >= 0) {
        ui->nodes[idx].hovered = hov;
        ui->nodes[idx].focused = focused;
        ui->nodes[idx].active = dragging;
        copy_str(ui->nodes[idx].value, sizeof(ui->nodes[idx].value), val_text);
    }
    return changed;
}

bool kbit_slider_f(kbit_ui_t *ui, const char *id, const char *label,
                   float *val, float min_v, float max_v, int width_log) {
    if (!val || max_v <= min_v) return false;
    if (!isfinite(*val) || *val < min_v) *val = min_v;
    if (*val > max_v) *val = max_v;
    float norm = (*val - min_v) / (max_v - min_v);
    char vbuf[32];
    snprintf(vbuf, sizeof(vbuf), "%.2f", (double)*val);
    bool ch = slider_core(ui, id, label, &norm, vbuf, width_log, 0.05f);
    if (ch) {
        *val = min_v + norm * (max_v - min_v);
        if (*val < min_v) *val = min_v;
        if (*val > max_v) *val = max_v;
        const kbit_node_t *n = kbit_ui_find_node(ui, id);
        if (n) {
            int idx = (int)(n - ui->nodes);
            snprintf(ui->nodes[idx].value, sizeof(ui->nodes[idx].value), "%.2f", (double)*val);
        }
    }
    return ch;
}

bool kbit_slider_i(kbit_ui_t *ui, const char *id, const char *label,
                   int *val, int min_v, int max_v, int width_log) {
    if (!val || max_v <= min_v) return false;
    if (*val < min_v) *val = min_v;
    if (*val > max_v) *val = max_v;
    float span = (float)(max_v - min_v);
    float norm = (float)(*val - min_v) / span;
    char vbuf[32];
    snprintf(vbuf, sizeof(vbuf), "%d", *val);
    bool ch = slider_core(ui, id, label, &norm, vbuf, width_log, 1.0f / span);
    if (ch) {
        int nv = min_v + (int)(norm * span + 0.5f);
        if (nv < min_v) nv = min_v;
        if (nv > max_v) nv = max_v;
        bool actually = (nv != *val);
        *val = nv;
        const kbit_node_t *n = kbit_ui_find_node(ui, id);
        if (n) {
            int idx = (int)(n - ui->nodes);
            snprintf(ui->nodes[idx].value, sizeof(ui->nodes[idx].value), "%d", *val);
        }
        return actually;
    }
    return false;
}

void kbit_progress(kbit_ui_t *ui, const char *id, float frac, int height_log,
                   uint32_t fill_rgb, const char *label) {
    int sc = ui->canvas.scale;
    int bh = sc_px(ui, height_log > 0 ? height_log : 6);
    int lbl_h = (label && *label) ? (KBIT_FONT_H * sc + sc_px(ui, 3)) : 0;
    kbit_rect_t r = kbit_alloc_rect(ui, 0, lbl_h + bh);
    if (lbl_h > 0) {
        kbit_draw_text_clipped(&ui->canvas, r.x, r.y, r.w, label, ui->theme.text_sec);
    }
    kbit_rect_t bar = { r.x, r.y + lbl_h, r.w, bh };
    kbit_draw_progress(&ui->canvas, bar, frac, ui->theme.track_bg,
                       fill_rgb ? fill_rgb : ui->theme.prog_run);
    int idx = add_node(ui, id, label ? label : "", KBIT_W_PROGRESS, bar, false);
    if (idx >= 0) {
        float clamped = (!isfinite(frac) || frac < 0.0f) ? 0.0f : (frac > 1.0f ? 1.0f : frac);
        snprintf(ui->nodes[idx].value, sizeof(ui->nodes[idx].value), "%.0f%%", (double)(clamped * 100.0f));
    }
}

static int utf8_prev_byte(const char *s, int pos) {
    if (pos <= 0) return 0;
    pos--;
    while (pos > 0 && ((unsigned char)s[pos] & 0xC0u) == 0x80u) pos--;
    return pos;
}

static int utf8_next_byte(const char *s, int len, int pos) {
    if (pos >= len) return len;
    pos++;
    while (pos < len && ((unsigned char)s[pos] & 0xC0u) == 0x80u) pos++;
    return pos;
}

static int utf8_prev_word(const char *s, int pos) {
    while (pos > 0 && isspace((unsigned char)s[pos - 1])) pos--;
    while (pos > 0 && !isspace((unsigned char)s[pos - 1])) pos = utf8_prev_byte(s, pos);
    return pos;
}

static int utf8_next_word(const char *s, int len, int pos) {
    while (pos < len && !isspace((unsigned char)s[pos])) pos = utf8_next_byte(s, len, pos);
    while (pos < len && isspace((unsigned char)s[pos])) pos++;
    return pos;
}

static int text_caret_px(const char *buf, int byte_pos, int sc) {
    int chars = 0;
    const char *p = buf;
    while (p < buf + byte_pos && kbit_utf8_next(&p) != 0) chars++;
    return chars * KBIT_FONT_W * sc;
}

static int text_byte_for_px(const char *buf, int len, int target_px, int sc) {
    int adv = KBIT_FONT_W * sc;
    if (target_px <= 0 || adv <= 0) return 0;
    int target_chars = (target_px + adv / 2) / adv;
    int chars = 0;
    const char *p = buf;
    while (p < buf + len && chars < target_chars) {
        if (kbit_utf8_next(&p) == 0) break;
        chars++;
    }
    return (int)(p - buf);
}

static bool text_insert_utf8(char *buf, size_t cap, int *len, int *caret,
                             const char *src, size_t slen) {
    if (!src || slen == 0 || (size_t)(*len) + 1 >= cap) return false;
    size_t avail = cap - 1 - (size_t)(*len);
    size_t take = slen <= avail ? slen : avail;
    /* Do not split a multi-byte UTF-8 sequence */
    while (take > 0 && take < slen && (((unsigned char)src[take] & 0xC0u) == 0x80u)) {
        take--;
    }
    if (take == 0) return false;
    memmove(buf + *caret + take, buf + *caret, (size_t)(*len - *caret + 1));
    memcpy(buf + *caret, src, take);
    *caret += (int)take;
    *len += (int)take;
    return true;
}

bool kbit_text_input(kbit_ui_t *ui, const char *id, char *buf, size_t cap,
                     const char *placeholder, int width_log, bool *out_submitted) {
    if (out_submitted) *out_submitted = false;
    if (!buf || cap < 2) return false;
    int sc = ui->canvas.scale;
    int pad_x = sc_px(ui, 8);
    int pad_y = sc_px(ui, 4);
    int w = (width_log > 0) ? sc_px(ui, width_log) : 0;
    int h = KBIT_FONT_H * sc + pad_y * 2;
    kbit_rect_t r = kbit_alloc_rect(ui, w, h);

    int idx = add_node(ui, id, placeholder ? placeholder : "", KBIT_W_TEXT_INPUT, r, true);
    const char *nid = (idx >= 0) ? ui->nodes[idx].id : "";
    bool hov = hit_visible(ui, r);
    bool was_focused = (ui->focus_id[0] && nid[0] && strcmp(ui->focus_id, nid) == 0);
    bool focused = was_focused;
    bool edited = false;

    int len = (int)strlen(buf);
    kbit_rect_t inner = { r.x + pad_x, r.y + pad_y, r.w - pad_x * 2, r.h - pad_y * 2 };

    if (hov) {
        ui->cursor = KBIT_CURSOR_TEXT;
        if (ui->mouse_pressed) {
            int prev_scroll = 0;
            if (was_focused && inner.w > 0) {
                int cp_clamped = ui->caret_pos < 0 ? 0 : (ui->caret_pos > len ? len : ui->caret_pos);
                int cpx = text_caret_px(buf, cp_clamped, sc);
                if (cpx > inner.w - sc * 4) prev_scroll = cpx - (inner.w - sc * 4);
            }
            set_focus_id(ui, nid);
            focused = true;
            ui->text_select_all = false;
            ui->caret_pos = text_byte_for_px(buf, len, (ui->mouse_x - inner.x) + prev_scroll, sc);
        }
    }

    if (focused) {
        if (ui->caret_pos < 0) ui->caret_pos = 0;
        if (ui->caret_pos > len) ui->caret_pos = len;

        if (ui->has_key) {
            uint32_t sym = ui->key_sym;
            bool ctrl = (ui->key_mods & KBIT_MOD_CTRL) != 0;
            bool alt = (ui->key_mods & KBIT_MOD_ALT) != 0;

            if (is_enter_key(sym)) {
                if (out_submitted) *out_submitted = true;
                ui->has_key = false;
            } else if (sym == KBIT_KEY_ESCAPE) {
                ui->focus_id[0] = '\0';
                ui->text_select_all = false;
                focused = false;
                ui->has_key = false;
            } else if (ctrl && (sym == 'a' || sym == 'A')) {
                ui->text_select_all = (len > 0);
                ui->caret_pos = len;
                ui->has_key = false;
            } else if (ctrl && (sym == 'c' || sym == 'C')) {
                if (ui->clip_write_cb && len > 0) {
                    (void)ui->clip_write_cb(ui->clip_user, buf);
                }
                ui->has_key = false;
            } else if (ctrl && (sym == 'v' || sym == 'V')) {
                if (ui->clip_read_cb) {
                    char clip[2048];
                    size_t clen = 0;
                    if (ui->clip_read_cb(ui->clip_user, clip, sizeof(clip), &clen) && clen > 0) {
                        while (clen > 0 && (clip[clen - 1] == '\n' || clip[clen - 1] == '\r')) {
                            clen--;
                        }
                        char clean[2048];
                        size_t o = 0;
                        for (size_t i = 0; i < clen && o + 1 < sizeof(clean); i++) {
                            unsigned char ch = (unsigned char)clip[i];
                            if (ch == '\r' || ch == '\n' || ch == '\t') clean[o++] = ' ';
                            else if (ch >= 0x20u && ch != 0x7Fu) clean[o++] = (char)ch;
                        }
                        clean[o] = '\0';
                        if (ui->text_select_all) {
                            buf[0] = '\0';
                            len = 0;
                            ui->caret_pos = 0;
                            ui->text_select_all = false;
                            edited = true;
                        }
                        if (text_insert_utf8(buf, cap, &len, &ui->caret_pos, clean, o)) {
                            edited = true;
                        }
                    }
                }
                ui->has_key = false;
            } else if (ctrl && (sym == 'u' || sym == 'U')) {
                if (len > 0) {
                    buf[0] = '\0';
                    len = 0;
                    ui->caret_pos = 0;
                    edited = true;
                }
                ui->text_select_all = false;
                ui->has_key = false;
            } else if (ctrl && (sym == 'w' || sym == 'W')) {
                if (ui->text_select_all) {
                    buf[0] = '\0';
                    len = 0;
                    ui->caret_pos = 0;
                    ui->text_select_all = false;
                    edited = true;
                } else if (ui->caret_pos > 0) {
                    int prev = utf8_prev_word(buf, ui->caret_pos);
                    memmove(buf + prev, buf + ui->caret_pos, (size_t)(len - ui->caret_pos + 1));
                    len -= (ui->caret_pos - prev);
                    ui->caret_pos = prev;
                    edited = true;
                }
                ui->has_key = false;
            } else if (sym == KBIT_KEY_LEFT) {
                ui->text_select_all = false;
                ui->caret_pos = ctrl ? utf8_prev_word(buf, ui->caret_pos)
                                     : utf8_prev_byte(buf, ui->caret_pos);
                ui->has_key = false;
            } else if (sym == KBIT_KEY_RIGHT) {
                ui->text_select_all = false;
                ui->caret_pos = ctrl ? utf8_next_word(buf, len, ui->caret_pos)
                                     : utf8_next_byte(buf, len, ui->caret_pos);
                ui->has_key = false;
            } else if (sym == KBIT_KEY_HOME) {
                ui->text_select_all = false;
                ui->caret_pos = 0;
                ui->has_key = false;
            } else if (sym == KBIT_KEY_END) {
                ui->text_select_all = false;
                ui->caret_pos = len;
                ui->has_key = false;
            } else if (sym == KBIT_KEY_BACKSPACE) {
                if (ui->text_select_all) {
                    buf[0] = '\0';
                    len = 0;
                    ui->caret_pos = 0;
                    ui->text_select_all = false;
                    edited = true;
                } else if (ui->caret_pos > 0) {
                    int prev = utf8_prev_byte(buf, ui->caret_pos);
                    memmove(buf + prev, buf + ui->caret_pos, (size_t)(len - ui->caret_pos + 1));
                    len -= (ui->caret_pos - prev);
                    ui->caret_pos = prev;
                    edited = true;
                }
                ui->has_key = false;
            } else if (sym == KBIT_KEY_DELETE) {
                if (ui->text_select_all) {
                    buf[0] = '\0';
                    len = 0;
                    ui->caret_pos = 0;
                    ui->text_select_all = false;
                    edited = true;
                } else if (ui->caret_pos < len) {
                    int next = utf8_next_byte(buf, len, ui->caret_pos);
                    memmove(buf + ui->caret_pos, buf + next, (size_t)(len - next + 1));
                    len -= (next - ui->caret_pos);
                    edited = true;
                }
                ui->has_key = false;
            } else if (ui->key_utf8[0] && !ctrl && !alt) {
                unsigned char c0 = (unsigned char)ui->key_utf8[0];
                if (c0 >= 0x20u && c0 != 0x7Fu) {
                    if (ui->text_select_all) {
                        buf[0] = '\0';
                        len = 0;
                        ui->caret_pos = 0;
                        ui->text_select_all = false;
                        edited = true;
                    }
                    if (text_insert_utf8(buf, cap, &len, &ui->caret_pos,
                                         ui->key_utf8, strlen(ui->key_utf8))) {
                        edited = true;
                    }
                    ui->has_key = false;
                }
            }
        }
    }

    kbit_draw_rect(&ui->canvas, r, ui->theme.input_bg);
    kbit_draw_rect_outline(&ui->canvas, r,
                           focused ? ui->theme.input_focus : ui->theme.input_bdr, sc);

    kbit_rect_t prev_clip = kbit_canvas_clip(&ui->canvas, inner);
    int tx = inner.x;
    if (len == 0 && placeholder && *placeholder && !focused) {
        kbit_draw_text_clipped(&ui->canvas, tx, inner.y, inner.w, placeholder, ui->theme.text_dim);
    } else {
        /* Scroll text horizontally to keep caret visible */
        int caret_px = text_caret_px(buf, ui->caret_pos, sc);
        int scroll_x = 0;
        if (focused && inner.w > 0 && caret_px > inner.w - sc * 4) {
            scroll_x = caret_px - (inner.w - sc * 4);
        }
        if (focused && ui->text_select_all && len > 0) {
            int full_w = kbit_font_text_width(buf, sc);
            kbit_draw_rect(&ui->canvas,
                           (kbit_rect_t){ tx - scroll_x, inner.y, full_w, KBIT_FONT_H * sc },
                           ui->theme.pill_hover);
        }
        kbit_draw_text(&ui->canvas, tx - scroll_x, inner.y, buf, ui->theme.text_pri);
        if (focused) {
            int cx = tx + caret_px - scroll_x;
            kbit_draw_rect(&ui->canvas, (kbit_rect_t){ cx, inner.y, sc * 2, KBIT_FONT_H * sc },
                           ui->theme.accent);
        }
    }
    kbit_canvas_unclip(&ui->canvas, prev_clip);

    if (idx >= 0) {
        ui->nodes[idx].hovered = hov;
        ui->nodes[idx].focused = focused;
        copy_str(ui->nodes[idx].value, sizeof(ui->nodes[idx].value), buf);
    }
    return edited;
}

void kbit_scroll_list_begin(kbit_ui_t *ui, const char *id, kbit_scroll_state_t *st,
                            int item_count, int item_h_log, int h_px) {
    if (!ui || !st) return;
    int ih = sc_px(ui, item_h_log > 0 ? item_h_log : 28);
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

    bool hov = hit_visible(ui, r);
    if (hov && ui->scroll_delta != 0.0) {
        int64_t step = (int64_t)(ui->scroll_delta * (double)ih * 1.5);
        if (step == 0) step = ui->scroll_delta > 0 ? ih : -ih;
        int64_t sp = (int64_t)st->scroll_px + step;
        if (sp < 0) sp = 0;
        if (sp > max_scroll) sp = max_scroll;
        st->scroll_px = (int)sp;
    }

    int idx = add_node(ui, id, "", KBIT_W_SCROLL_LIST, r, true);
    st->list_node_idx = idx;
    const char *nid = (idx >= 0) ? ui->nodes[idx].id : "";
    bool focused = (ui->focus_id[0] && nid[0] && strcmp(ui->focus_id, nid) == 0);

    if (hov && ui->mouse_pressed && nid[0]) {
        set_focus_id(ui, nid);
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
    int sb_w = (total_h64 > (int64_t)st->view_h) ? sc_px(ui, 6) : 0;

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
    bool hov = hit_visible(ui, r);
    bool clicked = false;
    if (hov) {
        ui->cursor = KBIT_CURSOR_POINTER;
        if (ui->mouse_pressed) {
            st->selected_idx = idx;
            sel = true;
            clicked = true;
            if (st->list_node_idx >= 0) {
                set_focus_id(ui, ui->nodes[st->list_node_idx].id);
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
    int nidx = add_node(ui, id, label ? label : "", KBIT_W_LIST_ITEM, vis, true);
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
        int sb_w = sc_px(ui, 3);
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

void kbit_toast_show(kbit_ui_t *ui, const char *msg, int64_t duration_ms, int64_t now_ms) {
    if (!ui) return;
    if (!msg || !*msg) {
        ui->toast_msg[0] = '\0';
        ui->toast_until_ms = 0;
        return;
    }
    copy_str(ui->toast_msg, sizeof(ui->toast_msg), msg);
    ui->toast_until_ms = now_ms + (duration_ms > 0 ? duration_ms : 3000);
    ui->wants_redraw = true;
}

void kbit_toast_draw(kbit_ui_t *ui) {
    if (!ui || !ui->toast_msg[0]) return;
    if (ui->toast_until_ms > 0 && ui->now_ms >= ui->toast_until_ms) {
        ui->toast_msg[0] = '\0';
        ui->toast_until_ms = 0;
        return;
    }
    int sc = ui->canvas.scale;
    int pad_x = sc_px(ui, 12);
    int pad_y = sc_px(ui, 6);
    int tw = kbit_font_text_width(ui->toast_msg, sc);
    int w = tw + pad_x * 2;
    int max_w = ui->canvas.w - sc_px(ui, 24);
    if (w > max_w) w = max_w;
    if (w <= 0) return;
    int h = KBIT_FONT_H * sc + pad_y * 2;
    kbit_rect_t r = {
        (ui->canvas.w - w) / 2,
        ui->canvas.h - h - sc_px(ui, 30),
        w, h
    };
    if (r.y < 0) r.y = 0;
    kbit_rect_t prev = ui->canvas.clip;
    ui->canvas.clip = (kbit_rect_t){ 0, 0, ui->canvas.w, ui->canvas.h };
    kbit_draw_rect(&ui->canvas, r, ui->theme.bar_bg);
    kbit_draw_rect_outline(&ui->canvas, r, ui->theme.pill_bdr, sc);
    kbit_draw_text_clipped(&ui->canvas, r.x + pad_x, r.y + pad_y, r.w - pad_x * 2,
                           ui->toast_msg, ui->theme.text_pri);
    int tidx = add_node(ui, "_toast", ui->toast_msg, KBIT_W_TOAST, r, false);
    if (tidx >= 0) {
        ui->nodes[tidx].parent_idx = -1;
        ui->nodes[tidx].layer = ui->modal_active ? 2 : 1;
    }
    ui->canvas.clip = prev;
}

kbit_csd_action_t kbit_csd_titlebar(kbit_ui_t *ui, const char *title, bool maximized) {
    if (!ui) return KBIT_CSD_NONE;
    int sc = ui->canvas.scale;
    int h = sc_px(ui, 28);
    kbit_rect_t bar = kbit_alloc_rect(ui, 0, h);
    kbit_draw_rect(&ui->canvas, bar, ui->theme.bar_bg);
    kbit_draw_hline(&ui->canvas, bar.x, bar.y + bar.h - sc, bar.w, ui->theme.hairline, sc);

    int btn_w = sc_px(ui, 28);
    int btn_h = bar.h - sc;
    kbit_rect_t r_close = { bar.x + bar.w - btn_w, bar.y, btn_w, btn_h };
    kbit_rect_t r_max   = { r_close.x - btn_w, bar.y, btn_w, btn_h };
    kbit_rect_t r_min   = { r_max.x - btn_w, bar.y, btn_w, btn_h };
    kbit_rect_t r_drag  = { bar.x, bar.y, r_min.x - bar.x, btn_h };

    int ty = bar.y + (btn_h - KBIT_FONT_H * sc) / 2;
    kbit_draw_text_clipped(&ui->canvas, bar.x + sc_px(ui, 10), ty,
                           r_drag.w - sc_px(ui, 16), title ? title : "", ui->theme.text_pri);

    kbit_csd_action_t act = KBIT_CSD_NONE;
    bool hc = hit_visible(ui, r_close);
    bool hx = hit_visible(ui, r_max);
    bool hm = hit_visible(ui, r_min);
    bool hd = hit_visible(ui, r_drag);

    kbit_draw_rect(&ui->canvas, r_min, hm ? ui->theme.hover_bg : ui->theme.bar_bg);
    kbit_draw_text(&ui->canvas, r_min.x + (btn_w - KBIT_FONT_W * sc) / 2, ty, "-", ui->theme.text_pri);

    kbit_draw_rect(&ui->canvas, r_max, hx ? ui->theme.hover_bg : ui->theme.bar_bg);
    kbit_draw_text(&ui->canvas, r_max.x + (btn_w - KBIT_FONT_W * sc) / 2, ty,
                   maximized ? "=" : "+", ui->theme.text_pri);

    kbit_draw_rect(&ui->canvas, r_close, hc ? ui->theme.red_bg : ui->theme.bar_bg);
    kbit_draw_text(&ui->canvas, r_close.x + (btn_w - KBIT_FONT_W * sc) / 2, ty, "x",
                   hc ? ui->theme.red : ui->theme.text_pri);

    if (hc || hx || hm) ui->cursor = KBIT_CURSOR_POINTER;
    if (ui->mouse_pressed) {
        if (hc) act = KBIT_CSD_CLOSE;
        else if (hx) act = KBIT_CSD_MAXIMIZE;
        else if (hm) act = KBIT_CSD_MINIMIZE;
        else if (hd) act = KBIT_CSD_MOVE;
    }

    (void)add_node(ui, "_csd_min", "-", KBIT_W_BUTTON, r_min, true);
    (void)add_node(ui, "_csd_max", maximized ? "=" : "+", KBIT_W_BUTTON, r_max, true);
    (void)add_node(ui, "_csd_close", "x", KBIT_W_BUTTON, r_close, true);
    return act;
}
