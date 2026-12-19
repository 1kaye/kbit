#include "kbit_ui_internal.h"

#include <limits.h>
#include <stdio.h>
#include <string.h>

/* Core UI lifecycle, input state, focus cycling, hit-testing, and toast. */

void kbit_ui_copy_str(char *dst, size_t cap, const char *src) {
    if (!dst || cap == 0) return;
    if (!src) {
        dst[0] = '\0';
        return;
    }
    snprintf(dst, cap, "%s", src);
}

void kbit_ui_make_id(kbit_ui_t *ui, const char *id, char *out, size_t cap) {
    if (id && *id) {
        kbit_ui_copy_str(out, cap, id);
    } else {
        snprintf(out, cap, "_w%d", ++ui->auto_id_seq);
    }
}

kbit_layout_t *kbit_ui_cur_layout(kbit_ui_t *ui) {
    if (ui->stack_depth <= 0) return NULL;
    return &ui->stack[ui->stack_depth - 1];
}

void kbit_ui_set_focus_id(kbit_ui_t *ui, const char *id) {
    if (!ui) return;
    const char *nid = id ? id : "";
    if (strcmp(ui->focus_id, nid) != 0) {
        kbit_ui_copy_str(ui->focus_id, sizeof(ui->focus_id), nid);
        ui->text_select_all = false;
    }
}

int kbit_ui_add_node(kbit_ui_t *ui, const char *id, const char *label,
                    kbit_widget_kind_t kind, kbit_rect_t r, bool interactive) {
    if (ui->node_count >= KBIT_UI_MAX_NODES) return -1;
    int idx = ui->node_count++;
    kbit_node_t *n = &ui->nodes[idx];
    memset(n, 0, sizeof(*n));
    kbit_ui_make_id(ui, id, n->id, sizeof(n->id));
    kbit_ui_copy_str(n->label, sizeof(n->label), label);
    n->kind = kind;
    n->rect = r;
    n->clip = ui->canvas.clip;
    kbit_layout_t *lay = kbit_ui_cur_layout(ui);
    n->parent_idx = lay ? lay->node_idx : -1;
    n->interactive = interactive;
    n->layer = ui->modal_depth;
    return idx;
}

bool kbit_ui_hit_visible(const kbit_ui_t *ui, kbit_rect_t r) {
    if (!ui->mouse_in) return false;
    if (ui->prev_modal_active && ui->modal_depth == 0) return false;
    kbit_rect_t vis = kbit_rect_intersect(r, ui->canvas.clip);
    return kbit_rect_contains(vis, ui->mouse_x, ui->mouse_y);
}


bool kbit_ui_hit_visible_layer(const kbit_ui_t *ui, kbit_rect_t r, int layer) {
    if (!ui->mouse_in) return false;
    if (ui->prev_modal_active && layer < ui->modal_depth) return false;
    if (ui->prev_overlay_active && ui->overlay_hit_block && layer == 0) return false;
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

void kbit_ui_cycle_focus(kbit_ui_t *ui, bool reverse) {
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
    kbit_ui_set_focus_id(ui, ui->nodes[indices[next]].id);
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
            kbit_ui_cycle_focus(ui, rev);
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

bool kbit_ui_mouse_move(kbit_ui_t *ui, int x, int y) {
    if (!ui) return false;
    ui->mouse_x = x;
    ui->mouse_y = y;
    ui->mouse_in = true;
    ui->wants_redraw = true;
    return true;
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
    kbit_ui_copy_str(ui->key_utf8, sizeof(ui->key_utf8), utf8 ? utf8 : "");
    ui->wants_redraw = true;
}

void kbit_ui_set_focus(kbit_ui_t *ui, const char *id) {
    if (!ui) return;
    kbit_ui_set_focus_id(ui, id ? id : "");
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

void kbit_toast_show(kbit_ui_t *ui, const char *msg, int64_t duration_ms, int64_t now_ms) {
    if (!ui) return;
    if (!msg || !*msg) {
        ui->toast_msg[0] = '\0';
        ui->toast_until_ms = 0;
        return;
    }
    kbit_ui_copy_str(ui->toast_msg, sizeof(ui->toast_msg), msg);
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
    int pad_x = kbit_ui_sc_px(ui, 12);
    int pad_y = kbit_ui_sc_px(ui, 6);
    int tw = kbit_font_text_width(ui->toast_msg, sc);
    int w = tw + pad_x * 2;
    int max_w = ui->canvas.w - kbit_ui_sc_px(ui, 24);
    if (w > max_w) w = max_w;
    if (w <= 0) return;
    int h = KBIT_FONT_H * sc + pad_y * 2;
    kbit_rect_t r = {
        (ui->canvas.w - w) / 2,
        ui->canvas.h - h - kbit_ui_sc_px(ui, 30),
        w, h
    };
    if (r.y < 0) r.y = 0;
    kbit_rect_t prev = ui->canvas.clip;
    ui->canvas.clip = (kbit_rect_t){ 0, 0, ui->canvas.w, ui->canvas.h };
    kbit_draw_rect(&ui->canvas, r, ui->theme.bar_bg);
    kbit_draw_rect_outline(&ui->canvas, r, ui->theme.pill_bdr, sc);
    kbit_draw_text_clipped(&ui->canvas, r.x + pad_x, r.y + pad_y, r.w - pad_x * 2,
                           ui->toast_msg, ui->theme.text_pri);
    int tidx = kbit_ui_add_node(ui, "_toast", ui->toast_msg, KBIT_W_TOAST, r, false);
    if (tidx >= 0) {
        ui->nodes[tidx].parent_idx = -1;
        ui->nodes[tidx].layer = ui->modal_active ? 2 : 1;
    }
    ui->canvas.clip = prev;
}
