#include "kbit_ui_internal.h"

#include <limits.h>
#include <math.h>
#include <stdio.h>
#include <string.h>

/* Core UI lifecycle, input state, O(1) node/focus/hit caches, DnD, and toast. */

#define UI_HT_SIZE 512u
#define UI_HT_MASK (UI_HT_SIZE - 1u)

typedef struct {
    int32_t x0, y0, x1, y1;
    int16_t idx, layer;
} ui_hit_entry_t;

static uint32_t g_ui_gen_seq;

static struct {
    const kbit_ui_t *owner;
    uint32_t         owner_gen, frame_seq;
    int              node_count;
    uint32_t         slot_seq[UI_HT_SIZE], slot_hash[UI_HT_SIZE];
    int16_t          slot_idx[UI_HT_SIZE];
} g_node_ht;

static struct {
    const kbit_ui_t *owner;
    uint32_t         owner_gen, hash;
    char             first;
} g_focus_cache;

static struct {
    const kbit_ui_t *owner;
    uint32_t         owner_gen, frame_seq;
    int              node_count, count;
    int32_t          min_x, min_y, max_x, max_y;
    const kbit_ui_t *hov_owner;
    uint32_t         hov_gen, hov_seq;
    int              last_idx, last_x, last_y;
    ui_hit_entry_t   items[KBIT_UI_MAX_NODES];
} g_hit;

static inline bool ui_pt_in_rect(kbit_rect_t r, int x, int y) {
    return r.w > 0 && r.h > 0 && x >= r.x && y >= r.y &&
           (int64_t)x < (int64_t)r.x + r.w && (int64_t)y < (int64_t)r.y + r.h;
}

static inline int32_t ui_clamp_i32(int64_t v) {
    return v > INT_MAX ? INT_MAX : (v < INT_MIN ? INT_MIN : (int32_t)v);
}

static void ui_sync_focus_cache(const kbit_ui_t *ui) {
    g_focus_cache.owner = ui;
    g_focus_cache.owner_gen = ui->ui_gen;
    g_focus_cache.first = ui->focus_id[0];
    g_focus_cache.hash = ui->focus_id[0] ? kbit_ui_fnv1a(ui->focus_id) : 0u;
}

static void ui_clear_dnd(kbit_ui_t *ui) {
    ui->dnd_active = false;
    ui->dnd_src_id[0] = ui->dnd_type[0] = ui->dnd_label[0] = '\0';
    ui->dnd_data = NULL;
    ui->dnd_size = 0;
}

static void ui_clear_drags(kbit_ui_t *ui) {
    ui->active_id[0] = ui->scroll_drag_id[0] = ui->resize_id[0] = '\0';
    ui->text_dragging = false;
}

void kbit_ui_copy_str(char *dst, size_t cap, const char *src) {
    if (!dst || cap == 0) return;
    if (!src || !src[0]) { dst[0] = '\0'; return; }
    size_t n = strnlen(src, cap - 1);
    memcpy(dst, src, n);
    dst[n] = '\0';
}

void kbit_ui_make_id(kbit_ui_t *ui, const char *id, char *out, size_t cap) {
    if (id && *id) kbit_ui_copy_str(out, cap, id);
    else if (out && cap > 0) snprintf(out, cap, "_w%d", ++ui->auto_id_seq);
}

kbit_layout_t *kbit_ui_cur_layout(kbit_ui_t *ui) {
    return (ui && ui->stack_depth > 0) ? &ui->stack[ui->stack_depth - 1] : NULL;
}

void kbit_ui_set_focus_id(kbit_ui_t *ui, const char *id) {
    if (!ui) return;
    const char *nid = id ? id : "";
    if (strcmp(ui->focus_id, nid) != 0) {
        kbit_ui_copy_str(ui->focus_id, sizeof(ui->focus_id), nid);
        ui->text_select_all = false;
    }
    ui_sync_focus_cache(ui);
}

static inline bool ui_is_focused_hashed(const kbit_ui_t *ui, const char *id, uint32_t h) {
    if (!ui->focus_id[0] || !id[0] || ui->focus_id[0] != id[0]) return false;
    if (g_focus_cache.owner == ui && g_focus_cache.owner_gen == ui->ui_gen &&
        g_focus_cache.first == ui->focus_id[0] && h != g_focus_cache.hash) {
        return false;
    }
    return strcmp(ui->focus_id, id) == 0;
}

bool kbit_ui_is_focused(const kbit_ui_t *ui, const char *id) {
    if (!ui || !id || !id[0] || ui->focus_id[0] != id[0]) return false;
    return ui_is_focused_hashed(ui, id, kbit_ui_fnv1a(id));
}

static int ui_add_node_hashed(kbit_ui_t *ui, const char *id, const char *label,
                              kbit_widget_kind_t kind, kbit_rect_t r,
                              bool interactive, uint32_t *out_hash) {
    if (!ui) return -1;
    if (ui->node_count >= KBIT_UI_MAX_NODES) { ui->node_overflow_count++; return -1; }
    int idx = ui->node_count++;
    kbit_node_t *n = &ui->nodes[idx];
    kbit_ui_make_id(ui, id, n->id, sizeof(n->id));
    kbit_ui_copy_str(n->label, sizeof(n->label), label);
    n->value[0] = '\0';
    n->kind = kind;
    n->rect = r;
    n->clip = ui->canvas.clip;
    kbit_layout_t *lay = kbit_ui_cur_layout(ui);
    n->parent_idx = lay ? lay->node_idx : -1;
    n->interactive = interactive;
    n->hovered = n->focused = n->active = n->disabled = n->clipped_label = false;
    n->layer = ui->modal_depth + ui->overlay_depth;

    uint32_t h = kbit_ui_fnv1a(n->id);
    if (out_hash) *out_hash = h;

    if (g_node_ht.owner == ui && g_node_ht.owner_gen == ui->ui_gen && g_node_ht.frame_seq) {
        uint32_t seq = g_node_ht.frame_seq;
        for (uint32_t k = 0; k < UI_HT_SIZE; k++) {
            uint32_t s = (h + k) & UI_HT_MASK;
            if (g_node_ht.slot_seq[s] != seq) {
                g_node_ht.slot_seq[s] = seq;
                g_node_ht.slot_hash[s] = h;
                g_node_ht.slot_idx[s] = (int16_t)idx;
                break;
            }
            if (g_node_ht.slot_hash[s] == h &&
                strcmp(ui->nodes[g_node_ht.slot_idx[s]].id, n->id) == 0) break;
        }
        g_node_ht.node_count = ui->node_count;
    }
    return idx;
}

int kbit_ui_add_node(kbit_ui_t *ui, const char *id, const char *label,
                     kbit_widget_kind_t kind, kbit_rect_t r, bool interactive) {
    return ui_add_node_hashed(ui, id, label, kind, r, interactive, NULL);
}

static bool ui_point_hit_visible_layer(const kbit_ui_t *ui, kbit_rect_t r,
                                       int layer, int px, int py) {
    if (!ui) return false;
    if (ui->prev_modal_active && (ui->modal_depth == 0 || layer < ui->modal_depth)) return false;
    if (ui->overlay_depth > 0) {
        if (layer < ui->modal_depth + ui->overlay_depth) return false;
        int top = ui->overlay_depth - 1;
        if (top >= KBIT_UI_OVERLAY_STACK_MAX) top = KBIT_UI_OVERLAY_STACK_MAX - 1;
        kbit_rect_t top_r = ui->overlay_stack[top];
        if (top_r.w > 0 && top_r.h > 0 && !ui_pt_in_rect(top_r, px, py)) return false;
    } else if (layer <= ui->modal_depth && !(ui->modal_active && !ui->prev_modal_active)) {
        if (ui->prev_overlay_active || ui->overlay_hit_block) return false;
        int n_ov = ui->prev_overlay_count;
        if (n_ov > KBIT_UI_OVERLAY_STACK_MAX) n_ov = KBIT_UI_OVERLAY_STACK_MAX;
        for (int i = 0; i < n_ov; i++) {
            if (ui_pt_in_rect(ui->prev_overlay_rects[i], px, py)) return false;
        }
    }
    return ui_pt_in_rect(r, px, py) && ui_pt_in_rect(ui->canvas.clip, px, py);
}

bool kbit_ui_hit_visible_layer(const kbit_ui_t *ui, kbit_rect_t r, int layer) {
    return (ui && ui->mouse_in) &&
           ui_point_hit_visible_layer(ui, r, layer, ui->mouse_x, ui->mouse_y);
}

bool kbit_ui_hit_visible(const kbit_ui_t *ui, kbit_rect_t r) {
    return (ui && ui->mouse_in) &&
           ui_point_hit_visible_layer(ui, r, ui->modal_depth + ui->overlay_depth,
                                      ui->mouse_x, ui->mouse_y);
}

kbit_ui_act_t kbit_ui_interact(kbit_ui_t *ui, const char *id, const char *label,
                               kbit_widget_kind_t kind, kbit_rect_t r,
                               bool enabled, bool key_activate, bool set_cursor) {
    kbit_ui_act_t a = { -1, false, false, false, false };
    if (!ui) return a;
    uint32_t h = 0;
    int idx = ui_add_node_hashed(ui, id, label, kind, r, enabled, &h);
    a.node_idx = idx;
    if (!enabled) return a;

    const char *nid = (idx >= 0) ? ui->nodes[idx].id : "";
    bool hov = kbit_ui_hit_visible(ui, r);
    bool focused = (idx >= 0) && ui_is_focused_hashed(ui, nid, h);
    bool clicked = false, activated = false;

    if (hov) {
        if (set_cursor) ui->cursor = KBIT_CURSOR_POINTER;
        if (ui->mouse_pressed) {
            clicked = activated = true;
            if (nid[0]) { kbit_ui_set_focus_id(ui, nid); focused = true; }
        }
    }
    if (key_activate && focused && ui->has_key &&
        (kbit_ui_is_enter_key(ui->key_sym) || ui->key_sym == KBIT_KEY_SPACE)) {
        activated = true;
        ui->has_key = false;
        ui->key_consumed = true;
    }

    if (idx >= 0) {
        ui->nodes[idx].hovered = hov;
        ui->nodes[idx].focused = focused;
        ui->nodes[idx].active = activated;
    }
    a.hovered = hov;
    a.focused = focused;
    a.clicked = clicked;
    a.activated = activated;
    return a;
}

void kbit_ui_draw_shadow_box(kbit_canvas_t *c, kbit_rect_t r, uint32_t bg, uint32_t bdr) {
    if (!c) return;
    int sc = c->scale > 0 ? c->scale : 1;
    if (r.h - sc > 0) kbit_draw_rect(c, (kbit_rect_t){ r.x + r.w, r.y + 2 * sc, 2 * sc, r.h - sc }, 0x050505u);
    if (r.w > 0)      kbit_draw_rect(c, (kbit_rect_t){ r.x + 2 * sc, r.y + r.h, r.w, 2 * sc }, 0x050505u);
    kbit_draw_rect(c, r, bg);
    kbit_draw_rect_outline(c, r, bdr, sc);
}

void kbit_ui_init(kbit_ui_t *ui) {
    if (!ui) return;
    memset(ui, 0, sizeof(*ui));
    if (++g_ui_gen_seq == 0u) g_ui_gen_seq = 1u;
    ui->ui_gen = g_ui_gen_seq;
    ui->theme = kbit_theme_default();
    ui->cursor = KBIT_CURSOR_DEFAULT;
    ui->next_timer_ms = -1;
    if (g_node_ht.owner == ui) g_node_ht.owner = NULL;
    if (g_focus_cache.owner == ui) g_focus_cache.owner = NULL;
    if (g_hit.owner == ui) g_hit.owner = NULL;
    if (g_hit.hov_owner == ui) g_hit.hov_owner = NULL;
    kbit_overlay_reset(ui);
    kbit_ui_text_reset(ui);
}

void kbit_ui_set_theme(kbit_ui_t *ui, const kbit_theme_t *theme) { if (ui && theme) ui->theme = *theme; }
void kbit_ui_set_time(kbit_ui_t *ui, int64_t now_ms) { if (ui) ui->now_ms = now_ms; }

void kbit_ui_set_clipboard(kbit_ui_t *ui, kbit_clip_read_cb r, kbit_clip_write_cb w, void *u) {
    if (!ui) return;
    ui->clip_read_cb = r; ui->clip_write_cb = w; ui->clip_user = u;
}

void kbit_ui_set_primary_cb(kbit_ui_t *ui, kbit_clip_read_cb r, kbit_clip_write_cb w, void *u) {
    if (!ui) return;
    ui->primary_read_cb = r; ui->primary_write_cb = w; ui->primary_user = u;
}

void kbit_ui_begin(kbit_ui_t *ui, kbit_canvas_t canvas, int64_t now_ms) {
    if (!ui) return;
    ui->canvas = canvas;
    ui->now_ms = now_ms;
    ui->cursor = KBIT_CURSOR_DEFAULT;
    ui->wants_redraw = ui->ime_want_active = ui->dnd_dropped = false;
    ui->modal_active = ui->modal_input_stashed = ui->overlay_hit_block = false;
    ui->stack_depth = ui->stack_overflow_depth = ui->node_count = 0;
    ui->node_overflow_count = ui->auto_id_seq = ui->modal_depth = ui->overlay_depth = 0;
    ui->next_timer_ms = -1;
    ui->ime_rect = (kbit_rect_t){ 0, 0, 0, 0 };
    ui->overlay_id[0] = '\0';
    ui->overlay_x = ui->overlay_y = ui->overlay_w = ui->overlay_h = 0;

    if (++g_node_ht.frame_seq == 0u) {
        memset(g_node_ht.slot_seq, 0, sizeof(g_node_ht.slot_seq));
        g_node_ht.frame_seq = 1u;
    }
    g_node_ht.owner = ui;
    g_node_ht.owner_gen = ui->ui_gen;
    g_node_ht.node_count = 0;
    ui_sync_focus_cache(ui);
    kbit_overlay_begin_frame(ui);

    if (ui->prev_modal_active) {
        ui->stash_mouse_pressed = ui->mouse_pressed;
        ui->stash_mouse_pressed_mask = ui->mouse_pressed_mask;
        ui->stash_mouse_released_mask = ui->mouse_released_mask;
        ui->stash_has_key = ui->has_key;
        ui->stash_scroll_delta = ui->scroll_delta;
        ui->stash_scroll_delta_x = ui->scroll_delta_x;
        ui->mouse_pressed = ui->has_key = false;
        ui->mouse_pressed_mask = ui->mouse_released_mask = 0;
        ui->scroll_delta = ui->scroll_delta_x = 0.0;
        ui->modal_input_stashed = true;
    }

    kbit_draw_clear(&ui->canvas, ui->theme.bg);
    ui->stack[ui->stack_depth++] = (kbit_layout_t){
        .bounds = { 0, 0, canvas.w, canvas.h },
        .clip = canvas.clip, .prev_clip = canvas.clip, .node_idx = -1
    };
}

void kbit_ui_cycle_focus(kbit_ui_t *ui, bool reverse) {
    if (!ui) return;
    int indices[KBIT_UI_MAX_NODES], top_layer = 0, n = 0, cur = -1;
    for (int i = 0; i < ui->node_count; i++) {
        const kbit_node_t *nd = &ui->nodes[i];
        if (nd->interactive && !nd->disabled && nd->kind != KBIT_W_LIST_ITEM &&
            nd->layer > top_layer) top_layer = nd->layer;
    }
    for (int i = 0; i < ui->node_count; i++) {
        const kbit_node_t *nd = &ui->nodes[i];
        if (nd->interactive && !nd->disabled && nd->kind != KBIT_W_LIST_ITEM &&
            nd->layer == top_layer) {
            if (kbit_ui_is_focused(ui, nd->id)) cur = n;
            indices[n++] = i;
        }
    }
    if (n == 0) return;
    int next = (cur < 0) ? (reverse ? n - 1 : 0)
                         : (reverse ? (cur - 1 + n) % n : (cur + 1) % n);
    kbit_ui_set_focus_id(ui, ui->nodes[indices[next]].id);
    ui->caret_pos = INT_MAX;
    ui->wants_redraw = true;
}

static void ui_build_hit_cache(const kbit_ui_t *ui, uint32_t fseq) {
    g_hit.owner = ui;
    g_hit.owner_gen = ui->ui_gen;
    g_hit.frame_seq = fseq;
    g_hit.node_count = ui->node_count;
    int count = 0;
    int32_t min_x = INT_MAX, min_y = INT_MAX, max_x = INT_MIN, max_y = INT_MIN;

    for (int i = 0; i < ui->node_count; i++) {
        const kbit_node_t *n = &ui->nodes[i];
        if (!n->interactive || n->disabled ||
            n->rect.w <= 0 || n->rect.h <= 0 || n->clip.w <= 0 || n->clip.h <= 0) continue;
        int64_t x0 = n->rect.x > n->clip.x ? n->rect.x : n->clip.x;
        int64_t y0 = n->rect.y > n->clip.y ? n->rect.y : n->clip.y;
        int64_t rx1 = (int64_t)n->rect.x + n->rect.w, cx1 = (int64_t)n->clip.x + n->clip.w;
        int64_t ry1 = (int64_t)n->rect.y + n->rect.h, cy1 = (int64_t)n->clip.y + n->clip.h;
        int64_t x1 = rx1 < cx1 ? rx1 : cx1, y1 = ry1 < cy1 ? ry1 : cy1;
        if (x1 <= x0 || y1 <= y0) continue;
        int32_t ix0 = ui_clamp_i32(x0), iy0 = ui_clamp_i32(y0);
        int32_t ix1 = ui_clamp_i32(x1), iy1 = ui_clamp_i32(y1);
        g_hit.items[count++] = (ui_hit_entry_t){ ix0, iy0, ix1, iy1, (int16_t)i, (int16_t)n->layer };
        if (ix0 < min_x) min_x = ix0;
        if (iy0 < min_y) min_y = iy0;
        if (ix1 > max_x) max_x = ix1;
        if (iy1 > max_y) max_y = iy1;
    }
    g_hit.count = count;
    g_hit.min_x = min_x; g_hit.min_y = min_y; g_hit.max_x = max_x; g_hit.max_y = max_y;
}

static int ui_hit_cached_at(int x, int y, int min_layer) {
    if (!g_hit.count || x < g_hit.min_x || x >= g_hit.max_x ||
        y < g_hit.min_y || y >= g_hit.max_y) return -1;
    for (int i = g_hit.count - 1; i >= 0; i--) {
        const ui_hit_entry_t *e = &g_hit.items[i];
        if (x >= e->x0 && x < e->x1 && y >= e->y0 && y < e->y1 && e->layer >= min_layer) {
            return e->idx;
        }
    }
    return -1;
}

static uint32_t ui_ascii_lower(uint32_t sym) {
    return (sym >= 'A' && sym <= 'Z') ? (sym + ('a' - 'A')) : sym;
}

static bool ui_is_text_edit_ctrl_key(uint32_t sym) {
    uint32_t s = ui_ascii_lower(sym);
    return s == 'a' || s == 'c' || s == 'x' || s == 'v' ||
           s == 'u' || s == 'w' || s == 'z' || s == 'y' ||
           sym == KBIT_KEY_LEFT || sym == KBIT_KEY_RIGHT ||
           sym == KBIT_KEY_HOME || sym == KBIT_KEY_END ||
           sym == KBIT_KEY_BACKSPACE || sym == KBIT_KEY_DELETE;
}

static void ui_mouse_button_i64(kbit_ui_t *ui, int x, int y, uint32_t btn,
                                bool pressed, int64_t t_ms) {
    if (!ui) return;
    ui->mouse_prev_x = ui->mouse_x; ui->mouse_prev_y = ui->mouse_y;
    ui->mouse_x = x; ui->mouse_y = y;
    ui->mouse_in = true;

    uint32_t bit = kbit_ui_btn_bit(btn);
    int64_t tol = (int64_t)4 * (ui->canvas.scale >= 1 ? ui->canvas.scale : 1);

    if (pressed) {
        if (bit) {
            if (!ui->mouse_down_mask || !ui->drag_button ||
                !(ui->mouse_down_mask & kbit_ui_btn_bit(ui->drag_button))) {
                ui->drag_start_x = x; ui->drag_start_y = y; ui->drag_button = btn;
            }
            ui->mouse_down_mask |= bit;
            ui->mouse_pressed_mask |= bit;
        }
        if (btn == KBIT_BTN_LEFT) ui->mouse_down = ui->mouse_pressed = true;

        uint32_t dt = (uint32_t)t_ms - (uint32_t)ui->last_click_ms;
        int64_t dx = (int64_t)x - ui->last_click_x, dy = (int64_t)y - ui->last_click_y;
        if (dx < 0) dx = -dx;
        if (dy < 0) dy = -dy;
        ui->click_count = (ui->last_click_btn == btn && dt <= 400u && dx <= tol && dy <= tol)
                              ? (ui->click_count >= 3 ? 1 : ui->click_count + 1) : 1;
        ui->last_click_ms = t_ms;
        ui->last_click_x = x; ui->last_click_y = y; ui->last_click_btn = btn;
    } else {
        if (bit) { ui->mouse_down_mask &= ~bit; ui->mouse_released_mask |= bit; }
        if (btn == KBIT_BTN_LEFT) { ui->mouse_down = false; ui->mouse_released = true; }
    }
    ui->dirty_hint = ui->wants_redraw = true;
}

void kbit_ui_end(kbit_ui_t *ui) {
    if (!ui) return;
    if (ui->has_key && !ui->key_consumed &&
        (ui->key_sym == KBIT_KEY_TAB || ui->key_sym == KBIT_KEY_ISO_LEFT_TAB)) {
        kbit_ui_cycle_focus(ui, ui->key_sym == KBIT_KEY_ISO_LEFT_TAB ||
                                (ui->key_mods & KBIT_MOD_SHIFT) != 0);
        ui->key_consumed = true;
    }

    kbit_overlay_draw_deferred(ui);
    if (ui->dnd_active && !ui->dnd_dropped) kbit_dnd_draw_ghost(ui);
    kbit_toast_draw(ui);

    if (ui->modal_input_stashed) ui->mouse_released_mask |= ui->stash_mouse_released_mask;
    ui->prev_modal_active = ui->modal_active;
    ui->prev_overlay_active = ui->overlay_hit_block;
    ui->modal_input_stashed = ui->overlay_hit_block = false;
    ui->modal_depth = ui->overlay_depth = 0;

    bool left_rel = kbit_ui_mouse_released(ui, KBIT_BTN_LEFT) || ui->mouse_released;
    bool left_down = kbit_ui_mouse_down(ui, KBIT_BTN_LEFT);
    if (ui->dnd_active && (left_rel || !left_down)) ui_clear_dnd(ui);

    bool owner_rel = ui->drag_button
                         ? ((ui->mouse_released_mask & kbit_ui_btn_bit(ui->drag_button)) != 0)
                         : ui->mouse_released;
    if (left_rel || !left_down) {
        ui->text_dragging = false;
        ui->scroll_drag_id[0] = ui->resize_id[0] = '\0';
        if (left_rel) ui->active_id[0] = '\0';
    }
    if (owner_rel || ui->mouse_down_mask == 0) {
        ui_clear_drags(ui);
        if (ui->mouse_down_mask == 0) ui->drag_button = 0;
    }

    ui->has_drop_files = ui->mouse_pressed = ui->mouse_released = false;
    ui->has_key = ui->key_consumed = ui->dirty_hint = false;
    ui->drop_files[0] = ui->key_utf8[0] = '\0';
    ui->mouse_pressed_mask = ui->mouse_released_mask = ui->key_sym = ui->key_mods = 0;
    ui->scroll_delta = ui->scroll_delta_x = 0.0;
    ui->stack_depth = ui->stack_overflow_depth = 0;
}

bool kbit_ui_mouse_move(kbit_ui_t *ui, int x, int y) {
    if (!ui) return false;
    bool was_in = ui->mouse_in;
    int px = ui->mouse_x, py = ui->mouse_y;
    ui->mouse_prev_x = px; ui->mouse_prev_y = py;
    ui->mouse_x = x; ui->mouse_y = y;
    ui->mouse_in = true;

    bool meaningful = !was_in || ui->dirty_hint || ui->mouse_down_mask || ui->mouse_down ||
                      ui->active_id[0] || ui->text_dragging || ui->dnd_active ||
                      ui->scroll_drag_id[0] || ui->resize_id[0] || ui->tooltip_id[0];

    if (!meaningful && (px != x || py != y)) {
        uint32_t fseq = (g_node_ht.owner == ui && g_node_ht.owner_gen == ui->ui_gen)
                            ? g_node_ht.frame_seq : 0u;
        if (g_hit.owner != ui || g_hit.owner_gen != ui->ui_gen ||
            g_hit.frame_seq != fseq || g_hit.node_count != ui->node_count) {
            ui_build_hit_cache(ui, fseq);
        }
        int min_l = ui->prev_modal_active ? 1 : 0;
        int old_hit = (g_hit.hov_owner == ui && g_hit.hov_gen == ui->ui_gen &&
                       g_hit.hov_seq == fseq && g_hit.last_x == px && g_hit.last_y == py)
                          ? g_hit.last_idx : ui_hit_cached_at(px, py, min_l);
        int new_hit = ui_hit_cached_at(x, y, min_l);
        g_hit.hov_owner = ui; g_hit.hov_gen = ui->ui_gen; g_hit.hov_seq = fseq;
        g_hit.last_idx = new_hit; g_hit.last_x = x; g_hit.last_y = y;
        if (old_hit != new_hit || (new_hit >= 0 && ui->nodes[new_hit].kind == KBIT_W_CANVAS)) {
            meaningful = true;
        }
    }
    if (meaningful) ui->wants_redraw = true;
    return meaningful;
}

void kbit_ui_mouse_button_time(kbit_ui_t *ui, int x, int y, uint32_t btn, bool p, uint32_t ms) {
    ui_mouse_button_i64(ui, x, y, btn, p, (int64_t)ms);
}

void kbit_ui_mouse_button(kbit_ui_t *ui, int x, int y, uint32_t btn, bool p) {
    if (ui) ui_mouse_button_i64(ui, x, y, btn, p, ui->now_ms);
}

void kbit_ui_mouse_leave(kbit_ui_t *ui) {
    if (!ui) return;
    bool was_in = ui->mouse_in;
    ui->mouse_in = false;
    ui->tooltip_id[0] = '\0';
    ui_clear_dnd(ui);
    if (!ui->mouse_down_mask && !ui->mouse_down) { ui_clear_drags(ui); ui->drag_button = 0; }
    if (was_in) ui->dirty_hint = ui->wants_redraw = true;
}

void kbit_ui_scroll_xy(kbit_ui_t *ui, double dx, double dy) {
    if (!ui) return;
    ui->scroll_delta_x += dx; ui->scroll_delta += dy;
    ui->dirty_hint = ui->wants_redraw = true;
}
void kbit_ui_scroll(kbit_ui_t *ui, double dy) { kbit_ui_scroll_xy(ui, 0.0, dy); }

void kbit_ui_key(kbit_ui_t *ui, uint32_t keysym, uint32_t mods, const char *utf8) {
    if (!ui) return;
    ui->has_key = true; ui->key_consumed = false;
    ui->key_sym = keysym; ui->key_mods = mods;
    kbit_ui_copy_str(ui->key_utf8, sizeof(ui->key_utf8), utf8 ? utf8 : "");
    ui->dirty_hint = ui->wants_redraw = true;
}

bool kbit_ui_shortcut(kbit_ui_t *ui, uint32_t keysym, uint32_t mods) {
    if (!ui || !ui->has_key || ui->key_consumed) return false;
    if (ui->prev_modal_active && ui->modal_depth == 0) return false;

    const uint32_t mm = KBIT_MOD_SHIFT | KBIT_MOD_CTRL | KBIT_MOD_ALT | KBIT_MOD_LOGO;
    uint32_t cm = ui->key_mods & mm;
    if (cm != (mods & mm)) return false;
    if (ui->key_sym != keysym && ui_ascii_lower(ui->key_sym) != ui_ascii_lower(keysym)) return false;

    if (ui->focus_id[0]) {
        const kbit_node_t *fn = kbit_ui_find_node(ui, ui->focus_id);
        if (fn && (fn->kind == KBIT_W_TEXT_INPUT || fn->kind == KBIT_W_TEXT_AREA)) {
            bool has_cmd = (cm & (KBIT_MOD_CTRL | KBIT_MOD_ALT | KBIT_MOD_LOGO)) != 0;
            bool is_fkey = (keysym >= 0xFFBEu && keysym <= 0xFFC9u);
            if (!has_cmd && keysym != KBIT_KEY_ESCAPE && !is_fkey) return false;
            if ((cm & KBIT_MOD_CTRL) && !(cm & (KBIT_MOD_ALT | KBIT_MOD_LOGO)) &&
                ui_is_text_edit_ctrl_key(keysym)) return false;
        }
    }
    ui->key_consumed = ui->dirty_hint = ui->wants_redraw = true;
    return true;
}

bool kbit_ui_mouse_down(const kbit_ui_t *ui, uint32_t b) { return ui && (ui->mouse_down_mask & kbit_ui_btn_bit(b)); }
bool kbit_ui_mouse_pressed(const kbit_ui_t *ui, uint32_t b) { return ui && (ui->mouse_pressed_mask & kbit_ui_btn_bit(b)); }
bool kbit_ui_mouse_released(const kbit_ui_t *ui, uint32_t b) { return ui && (ui->mouse_released_mask & kbit_ui_btn_bit(b)); }
int  kbit_ui_click_count(const kbit_ui_t *ui) { return ui ? ui->click_count : 0; }
int  kbit_ui_drag_dx(const kbit_ui_t *ui) { return ui ? (ui->mouse_x - ui->drag_start_x) : 0; }
int  kbit_ui_drag_dy(const kbit_ui_t *ui) { return ui ? (ui->mouse_y - ui->drag_start_y) : 0; }
const char *kbit_ui_focused_id(const kbit_ui_t *ui) { return ui ? ui->focus_id : ""; }
kbit_cursor_t kbit_ui_cursor(const kbit_ui_t *ui) { return ui ? ui->cursor : KBIT_CURSOR_DEFAULT; }
bool kbit_ui_wants_redraw(const kbit_ui_t *ui) { return ui && ui->wants_redraw; }
bool kbit_ui_overflowed(const kbit_ui_t *ui) { return ui && ui->node_overflow_count > 0; }
int  kbit_ui_overflow_count(const kbit_ui_t *ui) { return ui ? ui->node_overflow_count : 0; }

void kbit_ui_set_focus(kbit_ui_t *ui, const char *id) {
    if (!ui) return;
    kbit_ui_set_focus_id(ui, id ? id : "");
    ui->caret_pos = INT_MAX;
    ui->wants_redraw = true;
}

void kbit_ui_clear_focus(kbit_ui_t *ui) {
    if (!ui) return;
    ui->focus_id[0] = '\0';
    ui->text_select_all = false;
    ui_sync_focus_cache(ui);
    ui->wants_redraw = true;
}

int64_t kbit_ui_next_timer_ms(const kbit_ui_t *ui) {
    if (!ui) return -1;
    int64_t best = (ui->next_timer_ms > 0) ? (int64_t)ui->next_timer_ms : -1;
    if (ui->toast_msg[0] && ui->toast_until_ms > 0) {
        int64_t rem = ui->toast_until_ms - ui->now_ms;
        int64_t t = rem > 0 ? rem : 1;
        if (best < 0 || t < best) best = t;
    }
    return best;
}

static void ui_copy_utf8_safe(char *dst, size_t cap, const char *src) {
    if (!dst || cap == 0) return;
    if (!src) { dst[0] = '\0'; return; }
    size_t max_len = cap - 1, n = 0;
    while (src[n] && n < max_len) {
        unsigned char c = (unsigned char)src[n];
        size_t seq = ((c & 0xE0u) == 0xC0u) ? 2 : ((c & 0xF0u) == 0xE0u) ? 3
                   : ((c & 0xF8u) == 0xF0u) ? 4 : 1;
        if (n + seq > max_len) break;
        size_t j = 1;
        while (j < seq && src[n + j] && ((unsigned char)src[n + j] & 0xC0u) == 0x80u) j++;
        n += (j == seq) ? seq : 1;
    }
    memcpy(dst, src, n);
    dst[n] = '\0';
}

void kbit_ui_ime_preedit(kbit_ui_t *ui, const char *utf8, int c0, int c1) {
    if (!ui) return;
    ui_copy_utf8_safe(ui->ime_preedit, sizeof(ui->ime_preedit), utf8 ? utf8 : "");
    ui->ime_preedit_c0 = c0; ui->ime_preedit_c1 = c1;
    ui->dirty_hint = ui->wants_redraw = true;
}

void kbit_ui_ime_commit(kbit_ui_t *ui, const char *utf8) {
    if (!ui) return;
    ui->ime_preedit[0] = '\0';
    ui->ime_preedit_c0 = ui->ime_preedit_c1 = 0;
    if (!utf8 || !utf8[0]) { ui->wants_redraw = true; return; }
    ui_copy_utf8_safe(ui->key_utf8, sizeof(ui->key_utf8), utf8);
    ui->key_sym = ui->key_mods = 0;
    ui->has_key = ui->dirty_hint = ui->wants_redraw = true;
    ui->key_consumed = false;
}

void kbit_anim_set(kbit_anim_t *a, float val) {
    if (a) *a = (kbit_anim_t){ .val = val, .from = val, .to = val };
}

float kbit_anim_step(kbit_ui_t *ui, kbit_anim_t *a, float target,
                     int duration_ms, kbit_ease_t ease) {
    if (!a) return target;
    if (!ui || duration_ms <= 0) { kbit_anim_set(a, target); return target; }
    if (!a->active && fabsf(a->val - target) <= 0.0005f) {
        a->val = a->from = a->to = target;
        return target;
    }
    if (!a->active || fabsf(a->to - target) > 0.0005f) {
        a->from = a->val; a->to = target;
        a->start_ms = ui->now_ms; a->duration_ms = duration_ms; a->active = true;
    }
    int64_t elapsed = ui->now_ms - a->start_ms;
    if (elapsed < 0) elapsed = 0;
    if (a->duration_ms <= 0 || elapsed >= (int64_t)a->duration_ms) {
        a->val = a->from = a->to; a->active = false;
        return a->val;
    }
    float t = (float)elapsed / (float)a->duration_ms, u = 1.0f - t;
    float e = (ease == KBIT_EASE_OUT_QUAD) ? (1.0f - u * u)
            : (ease == KBIT_EASE_IN_OUT_QUAD) ? (t < 0.5f ? 2.0f * t * t : 1.0f - 2.0f * u * u)
            : (ease == KBIT_EASE_OUT_CUBIC) ? (1.0f - u * u * u) : t;
    a->val = a->from + (a->to - a->from) * e;
    int64_t rem = (int64_t)a->duration_ms - elapsed;
    int hint = (rem < 16) ? (int)(rem > 0 ? rem : 1) : 16;
    if (ui->next_timer_ms <= 0 || hint < ui->next_timer_ms) ui->next_timer_ms = hint;
    ui->wants_redraw = true;
    return a->val;
}

bool kbit_dnd_source(kbit_ui_t *ui, const char *id, kbit_rect_t r,
                     const char *type, const void *data, size_t size, const char *label) {
    if (!ui) return false;
    char nid[KBIT_UI_ID_MAX];
    kbit_ui_make_id(ui, id, nid, sizeof(nid));
    if (kbit_ui_hit_visible(ui, r) && kbit_ui_mouse_pressed(ui, KBIT_BTN_LEFT) && !ui->active_id[0]) {
        kbit_ui_copy_str(ui->active_id, sizeof(ui->active_id), nid);
    }
    if (ui->active_id[0] && kbit_ui_mouse_down(ui, KBIT_BTN_LEFT) && !ui->dnd_active &&
        strcmp(ui->active_id, nid) == 0) {
        int64_t th = (int64_t)4 * (ui->canvas.scale >= 1 ? ui->canvas.scale : 1);
        int64_t dx = (int64_t)ui->mouse_x - ui->drag_start_x;
        int64_t dy = (int64_t)ui->mouse_y - ui->drag_start_y;
        if (dx < 0) dx = -dx;
        if (dy < 0) dy = -dy;
        if (dx > th || dy > th) {
            ui->dnd_active = true; ui->dnd_dropped = false;
            kbit_ui_copy_str(ui->dnd_src_id, sizeof(ui->dnd_src_id), nid);
            kbit_ui_copy_str(ui->dnd_type, sizeof(ui->dnd_type), type ? type : "");
            kbit_ui_copy_str(ui->dnd_label, sizeof(ui->dnd_label), label ? label : "");
            ui->dnd_data = data; ui->dnd_size = size;
            ui->wants_redraw = true;
        }
    }
    if (ui->dnd_active && ui->dnd_src_id[0] && strcmp(ui->dnd_src_id, nid) == 0) {
        ui->dnd_data = data; ui->dnd_size = size;
        ui->cursor = KBIT_CURSOR_GRAB;
        return true;
    }
    return false;
}

bool kbit_dnd_target(kbit_ui_t *ui, const char *id, kbit_rect_t r,
                     const char *accept_type, const void **out_data,
                     size_t *out_size, bool *out_hovered) {
    if (out_data) *out_data = NULL;
    if (out_size) *out_size = 0;
    if (out_hovered) *out_hovered = false;
    if (!ui) return false;

    int nidx = kbit_ui_add_node(ui, id, accept_type ? accept_type : "", KBIT_W_DND_TARGET, r, true);
    bool ok = !accept_type || !accept_type[0] || strcmp(ui->dnd_type, accept_type) == 0;
    bool hov = ui->dnd_active && ok && kbit_ui_hit_visible(ui, r);
    if (nidx >= 0) { ui->nodes[nidx].hovered = hov; ui->nodes[nidx].active = hov && !ui->dnd_dropped; }
    if (out_hovered) *out_hovered = hov;
    if (!hov) return false;

    int sc = (ui->canvas.scale >= 1) ? ui->canvas.scale : 1;
    int t = 2 * sc, dash = 6 * sc, step = 10 * sc;
    for (int x = r.x; x < r.x + r.w; x += step) {
        int seg = (x + dash <= r.x + r.w) ? dash : (r.x + r.w - x);
        kbit_draw_hline(&ui->canvas, x, r.y, seg, ui->theme.accent, t);
        if (r.h > t) kbit_draw_hline(&ui->canvas, x, r.y + r.h - t, seg, ui->theme.accent, t);
    }
    for (int y = r.y; y < r.y + r.h; y += step) {
        int seg = (y + dash <= r.y + r.h) ? dash : (r.y + r.h - y);
        kbit_draw_vline(&ui->canvas, r.x, y, seg, ui->theme.accent, t);
        if (r.w > t) kbit_draw_vline(&ui->canvas, r.x + r.w - t, y, seg, ui->theme.accent, t);
    }
    if (!ui->dnd_dropped && kbit_ui_mouse_released(ui, KBIT_BTN_LEFT)) {
        if (out_data) *out_data = ui->dnd_data;
        if (out_size) *out_size = ui->dnd_size;
        ui->dnd_dropped = ui->wants_redraw = true;
        return true;
    }
    return false;
}

static void ui_draw_floating_pill(kbit_ui_t *ui, kbit_rect_t r, const char *txt,
                                  int pad_x, int pad_y, uint32_t bg, uint32_t bdr,
                                  uint32_t fg, bool shadow) {
    kbit_rect_t prev = ui->canvas.clip;
    ui->canvas.clip = (kbit_rect_t){ 0, 0, ui->canvas.w, ui->canvas.h };
    if (shadow) kbit_ui_draw_shadow_box(&ui->canvas, r, bg, bdr);
    else {
        kbit_draw_rect(&ui->canvas, r, bg);
        kbit_draw_rect_outline(&ui->canvas, r, bdr, ui->canvas.scale);
    }
    kbit_draw_text_clipped(&ui->canvas, r.x + pad_x, r.y + pad_y, r.w - pad_x * 2, txt, fg);
    ui->canvas.clip = prev;
}

void kbit_dnd_draw_ghost(kbit_ui_t *ui) {
    if (!ui || !ui->dnd_active) return;
    const char *txt = ui->dnd_label[0] ? ui->dnd_label : (ui->dnd_type[0] ? ui->dnd_type : "item");
    int sc = ui->canvas.scale >= 1 ? ui->canvas.scale : 1;
    int px = kbit_ui_sc_px(ui, 10), py = kbit_ui_sc_px(ui, 4);
    int w = kbit_font_text_width(txt, sc) + px * 2, max_w = ui->canvas.w - kbit_ui_sc_px(ui, 16);
    if (max_w > 0 && w > max_w) w = max_w;
    if (w <= 0) return;
    int h = KBIT_FONT_H * sc + py * 2;
    int x = ui->mouse_x + kbit_ui_sc_px(ui, 12), y = ui->mouse_y + kbit_ui_sc_px(ui, 12);
    if (x + w > ui->canvas.w - 2 * sc) x = ui->mouse_x - w - kbit_ui_sc_px(ui, 8);
    if (y + h > ui->canvas.h - 2 * sc) y = ui->mouse_y - h - kbit_ui_sc_px(ui, 8);
    ui_draw_floating_pill(ui, (kbit_rect_t){ x < 0 ? 0 : x, y < 0 ? 0 : y, w, h }, txt,
                          px, py, ui->theme.pill_act_bg, ui->theme.accent, ui->theme.pill_act_fg, true);
}

void kbit_ui_drop_files(kbit_ui_t *ui, int x, int y, const char *uri_or_paths) {
    if (!ui || !uri_or_paths || !uri_or_paths[0]) return;
    kbit_ui_copy_str(ui->drop_files, sizeof(ui->drop_files), uri_or_paths);
    ui->drop_x = x; ui->drop_y = y;
    ui->has_drop_files = ui->dirty_hint = ui->wants_redraw = true;
}

bool kbit_ui_take_drop(kbit_ui_t *ui, kbit_rect_t r, char *out, size_t cap) {
    if (!ui || !ui->has_drop_files ||
        !ui_point_hit_visible_layer(ui, r, ui->modal_depth + ui->overlay_depth,
                                    ui->drop_x, ui->drop_y)) return false;
    if (out && cap > 0) kbit_ui_copy_str(out, cap, ui->drop_files);
    ui->has_drop_files = false;
    ui->drop_files[0] = '\0';
    ui->wants_redraw = true;
    return true;
}

const kbit_node_t *kbit_ui_nodes(const kbit_ui_t *ui, int *out_count) {
    if (out_count) *out_count = ui ? ui->node_count : 0;
    return ui ? ui->nodes : NULL;
}

const kbit_node_t *kbit_ui_find_node(const kbit_ui_t *ui, const char *id) {
    if (!ui || !id || !*id) return NULL;
    if (g_node_ht.owner == ui && g_node_ht.owner_gen == ui->ui_gen &&
        g_node_ht.frame_seq && g_node_ht.node_count == ui->node_count) {
        uint32_t h = kbit_ui_fnv1a(id), seq = g_node_ht.frame_seq;
        for (uint32_t k = 0; k < UI_HT_SIZE; k++) {
            uint32_t s = (h + k) & UI_HT_MASK;
            if (g_node_ht.slot_seq[s] != seq) return NULL;
            if (g_node_ht.slot_hash[s] == h) {
                int idx = g_node_ht.slot_idx[s];
                if (idx >= 0 && idx < ui->node_count && strcmp(ui->nodes[idx].id, id) == 0) {
                    return &ui->nodes[idx];
                }
            }
        }
        return NULL;
    }
    for (int i = 0; i < ui->node_count; i++) {
        if (strcmp(ui->nodes[i].id, id) == 0) return &ui->nodes[i];
    }
    return NULL;
}

void kbit_toast_show(kbit_ui_t *ui, const char *msg, int64_t duration_ms, int64_t now_ms) {
    if (!ui) return;
    if (!msg || !*msg) { ui->toast_msg[0] = '\0'; ui->toast_until_ms = 0; return; }
    kbit_ui_copy_str(ui->toast_msg, sizeof(ui->toast_msg), msg);
    ui->toast_until_ms = now_ms + (duration_ms > 0 ? duration_ms : 3000);
    ui->wants_redraw = true;
}

void kbit_toast_draw(kbit_ui_t *ui) {
    if (!ui || !ui->toast_msg[0]) return;
    if (ui->toast_until_ms > 0 && ui->now_ms >= ui->toast_until_ms) {
        ui->toast_msg[0] = '\0'; ui->toast_until_ms = 0; return;
    }
    int sc = ui->canvas.scale, px = kbit_ui_sc_px(ui, 12), py = kbit_ui_sc_px(ui, 6);
    int w = kbit_font_text_width(ui->toast_msg, sc) + px * 2;
    int max_w = ui->canvas.w - kbit_ui_sc_px(ui, 24);
    if (w > max_w) w = max_w;
    if (w <= 0) return;
    int h = KBIT_FONT_H * sc + py * 2, y = ui->canvas.h - h - kbit_ui_sc_px(ui, 30);
    kbit_rect_t r = { (ui->canvas.w - w) / 2, y < 0 ? 0 : y, w, h };
    ui_draw_floating_pill(ui, r, ui->toast_msg, px, py,
                          ui->theme.bar_bg, ui->theme.pill_bdr, ui->theme.text_pri, false);
    kbit_rect_t prev = ui->canvas.clip;
    ui->canvas.clip = (kbit_rect_t){ 0, 0, ui->canvas.w, ui->canvas.h };
    int tidx = kbit_ui_add_node(ui, "_toast", ui->toast_msg, KBIT_W_TOAST, r, false);
    if (tidx >= 0) { ui->nodes[tidx].parent_idx = -1; ui->nodes[tidx].layer = ui->modal_active ? 2 : 1; }
    ui->canvas.clip = prev;
}
