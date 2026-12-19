#include "kbit_ui_internal.h"

#include <limits.h>
#include <math.h>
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
    if (ui->node_count >= KBIT_UI_MAX_NODES) {
        ui->node_overflow_count++;
        return -1;
    }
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
    n->layer = ui->modal_depth + ui->overlay_depth;
    return idx;
}

bool kbit_ui_hit_visible(const kbit_ui_t *ui, kbit_rect_t r) {
    if (!ui) return false;
    return kbit_ui_hit_visible_layer(ui, r, ui->modal_depth + ui->overlay_depth);
}

bool kbit_ui_hit_visible_layer(const kbit_ui_t *ui, kbit_rect_t r, int layer) {
    if (!ui || !ui->mouse_in) return false;
    if (ui->prev_modal_active && (ui->modal_depth == 0 || layer < ui->modal_depth)) {
        return false;
    }
    if (ui->overlay_depth > 0) {
        int top_layer = ui->modal_depth + ui->overlay_depth;
        if (layer < top_layer) return false;
        int top = ui->overlay_depth - 1;
        if (top >= KBIT_UI_OVERLAY_STACK_MAX) top = KBIT_UI_OVERLAY_STACK_MAX - 1;
        kbit_rect_t top_r = ui->overlay_stack[top];
        if (top_r.w > 0 && top_r.h > 0 &&
            !kbit_rect_contains(top_r, ui->mouse_x, ui->mouse_y)) {
            return false;
        }
    } else if ((ui->prev_overlay_active || ui->overlay_hit_block) &&
               layer <= ui->modal_depth &&
               !(ui->modal_active && !ui->prev_modal_active)) {
        return false;
    }
    kbit_rect_t vis = kbit_rect_intersect(r, ui->canvas.clip);
    return kbit_rect_contains(vis, ui->mouse_x, ui->mouse_y);
}

void kbit_ui_init(kbit_ui_t *ui) {
    if (!ui) return;
    memset(ui, 0, sizeof(*ui));
    ui->theme = kbit_theme_default();
    ui->cursor = KBIT_CURSOR_DEFAULT;
    ui->next_timer_ms = -1;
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

void kbit_ui_set_primary_cb(kbit_ui_t *ui, kbit_clip_read_cb read_cb,
                            kbit_clip_write_cb write_cb, void *user) {
    if (!ui) return;
    ui->primary_read_cb = read_cb;
    ui->primary_write_cb = write_cb;
    ui->primary_user = user;
}

void kbit_ui_set_time(kbit_ui_t *ui, int64_t now_ms) {
    if (!ui) return;
    ui->now_ms = now_ms;
}

void kbit_ui_begin(kbit_ui_t *ui, kbit_canvas_t canvas, int64_t now_ms) {
    if (!ui) return;
    ui->canvas = canvas;
    ui->now_ms = now_ms;
    ui->cursor = KBIT_CURSOR_DEFAULT;
    ui->wants_redraw = false;
    ui->stack_depth = 0;
    ui->node_count = 0;
    ui->node_overflow_count = 0;
    ui->auto_id_seq = 0;
    ui->next_timer_ms = -1;
    ui->ime_want_active = false;
    ui->ime_rect = (kbit_rect_t){ 0, 0, 0, 0 };
    ui->dnd_dropped = false;
    ui->modal_depth = 0;
    ui->modal_active = false;
    ui->modal_input_stashed = false;
    ui->overlay_depth = 0;
    ui->overlay_hit_block = false;
    ui->overlay_id[0] = '\0';
    ui->overlay_x = 0;
    ui->overlay_y = 0;
    ui->overlay_w = 0;
    ui->overlay_h = 0;
    kbit_overlay_begin_frame(ui);

    if (ui->prev_modal_active) {
        ui->stash_mouse_pressed = ui->mouse_pressed;
        ui->stash_has_key = ui->has_key;
        ui->stash_scroll_delta = ui->scroll_delta;
        ui->stash_scroll_delta_x = ui->scroll_delta_x;
        ui->mouse_pressed = false;
        ui->has_key = false;
        ui->scroll_delta = 0.0;
        ui->scroll_delta_x = 0.0;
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

static int ui_hit_node_at(const kbit_ui_t *ui, int x, int y) {
    if (!ui) return -1;
    int min_layer = ui->prev_modal_active ? 1 : 0;
    for (int i = ui->node_count - 1; i >= 0; i--) {
        const kbit_node_t *n = &ui->nodes[i];
        if (!n->interactive || n->disabled) continue;
        if (n->layer < min_layer) continue;
        kbit_rect_t vis = kbit_rect_intersect(n->rect, n->clip);
        if (kbit_rect_contains(vis, x, y)) return i;
    }
    return -1;
}

static uint32_t ui_ascii_lower(uint32_t sym) {
    if (sym >= 'A' && sym <= 'Z') return sym + ('a' - 'A');
    return sym;
}

static bool ui_is_text_edit_ctrl_key(uint32_t sym) {
    uint32_t s = ui_ascii_lower(sym);
    return s == 'a' || s == 'c' || s == 'x' || s == 'v' ||
           s == 'u' || s == 'w' ||
           sym == KBIT_KEY_LEFT || sym == KBIT_KEY_RIGHT ||
           sym == KBIT_KEY_HOME || sym == KBIT_KEY_END ||
           sym == KBIT_KEY_BACKSPACE || sym == KBIT_KEY_DELETE;
}

static void ui_mouse_button_i64(kbit_ui_t *ui, int x, int y, uint32_t btn,
                                bool pressed, int64_t t_ms) {
    if (!ui) return;
    ui->mouse_prev_x = ui->mouse_x;
    ui->mouse_prev_y = ui->mouse_y;
    ui->mouse_x = x;
    ui->mouse_y = y;
    ui->mouse_in = true;

    uint32_t bit = kbit_ui_btn_bit(btn);
    int sc = (ui->canvas.scale >= 1) ? ui->canvas.scale : 1;
    int tol = 4 * sc;

    if (pressed) {
        if (bit != 0) {
            if (ui->mouse_down_mask == 0 || ui->drag_button == 0 ||
                (ui->mouse_down_mask & kbit_ui_btn_bit(ui->drag_button)) == 0) {
                ui->drag_start_x = x;
                ui->drag_start_y = y;
                ui->drag_button = btn;
            }
            ui->mouse_down_mask |= bit;
            ui->mouse_pressed_mask |= bit;
        }
        if (btn == KBIT_BTN_LEFT) {
            ui->mouse_down = true;
            ui->mouse_pressed = true;
        }

        int64_t dt = t_ms - ui->last_click_ms;
        int dx = x - ui->last_click_x;
        int dy = y - ui->last_click_y;
        if (dx < 0) dx = -dx;
        if (dy < 0) dy = -dy;
        if (ui->last_click_btn == btn && dt >= 0 && dt <= 400 &&
            dx <= tol && dy <= tol) {
            ui->click_count = (ui->click_count >= 3) ? 1 : (ui->click_count + 1);
        } else {
            ui->click_count = 1;
        }
        ui->last_click_ms = t_ms;
        ui->last_click_x = x;
        ui->last_click_y = y;
        ui->last_click_btn = btn;
    } else {
        if (bit != 0) {
            ui->mouse_down_mask &= ~bit;
            ui->mouse_released_mask |= bit;
        }
        if (btn == KBIT_BTN_LEFT) {
            ui->mouse_down = false;
            ui->mouse_released = true;
        }
    }

    ui->dirty_hint = true;
    ui->wants_redraw = true;
}

void kbit_ui_end(kbit_ui_t *ui) {
    if (!ui) return;

    /* Handle Tab / Shift+Tab focus cycling if key wasn't consumed */
    if (ui->has_key && !ui->key_consumed) {
        if (ui->key_sym == KBIT_KEY_TAB || ui->key_sym == KBIT_KEY_ISO_LEFT_TAB) {
            bool rev = (ui->key_sym == KBIT_KEY_ISO_LEFT_TAB) ||
                       ((ui->key_mods & KBIT_MOD_SHIFT) != 0);
            kbit_ui_cycle_focus(ui, rev);
            ui->key_consumed = true;
        }
    }

    /* Draw deferred overlays (popovers, context menu, dropdowns, tooltip) above widgets */
    kbit_overlay_draw_deferred(ui);

    /* Draw internal drag-and-drop ghost pill above overlays */
    if (ui->dnd_active && !ui->dnd_dropped) {
        kbit_dnd_draw_ghost(ui);
    }

    /* Draw toast on top if active */
    kbit_toast_draw(ui);

    ui->prev_modal_active = ui->modal_active;
    ui->modal_input_stashed = false;
    ui->modal_depth = 0;

    ui->prev_overlay_active = ui->overlay_hit_block;
    ui->overlay_hit_block = false;
    ui->overlay_depth = 0;

    bool left_released = kbit_ui_mouse_released(ui, KBIT_BTN_LEFT);
    bool left_down = kbit_ui_mouse_down(ui, KBIT_BTN_LEFT);
    if (ui->dnd_active && (left_released || !left_down)) {
        ui->dnd_active = false;
        ui->dnd_src_id[0] = '\0';
        ui->dnd_type[0] = '\0';
        ui->dnd_label[0] = '\0';
        ui->dnd_data = NULL;
        ui->dnd_size = 0;
    }

    bool owner_released = (ui->drag_button != 0)
                              ? ((ui->mouse_released_mask & kbit_ui_btn_bit(ui->drag_button)) != 0)
                              : ui->mouse_released;
    if (owner_released || ui->mouse_down_mask == 0) {
        ui->active_id[0] = '\0';
        ui->text_dragging = false;
        ui->scroll_drag_id[0] = '\0';
        ui->resize_id[0] = '\0';
        if (ui->mouse_down_mask == 0) ui->drag_button = 0;
    }

    ui->mouse_pressed = false;
    ui->mouse_released = false;
    ui->mouse_pressed_mask = 0;
    ui->mouse_released_mask = 0;
    ui->scroll_delta = 0.0;
    ui->scroll_delta_x = 0.0;
    ui->has_key = false;
    ui->key_consumed = false;
    ui->key_sym = 0;
    ui->key_mods = 0;
    ui->key_utf8[0] = '\0';
    ui->dirty_hint = false;
    ui->stack_depth = 0;
}

bool kbit_ui_mouse_move(kbit_ui_t *ui, int x, int y) {
    if (!ui) return false;
    bool was_in = ui->mouse_in;
    int prev_x = ui->mouse_x;
    int prev_y = ui->mouse_y;

    ui->mouse_prev_x = prev_x;
    ui->mouse_prev_y = prev_y;
    ui->mouse_x = x;
    ui->mouse_y = y;
    ui->mouse_in = true;

    bool active_drag = (ui->active_id[0] != '\0') ||
                       ui->text_dragging ||
                       ui->dnd_active ||
                       (ui->scroll_drag_id[0] != '\0') ||
                       (ui->resize_id[0] != '\0');
    bool meaningful = !was_in ||
                      ui->dirty_hint ||
                      (ui->mouse_down_mask != 0) ||
                      ui->mouse_down ||
                      active_drag ||
                      (ui->tooltip_id[0] != '\0');

    if (!meaningful && (prev_x != x || prev_y != y)) {
        int old_hit = ui_hit_node_at(ui, prev_x, prev_y);
        int new_hit = ui_hit_node_at(ui, x, y);
        if (old_hit != new_hit) {
            meaningful = true;
        } else if (new_hit >= 0 && ui->nodes[new_hit].kind == KBIT_W_CANVAS) {
            meaningful = true;
        }
    }

    if (meaningful) {
        ui->wants_redraw = true;
    }
    return meaningful;
}

void kbit_ui_mouse_button_time(kbit_ui_t *ui, int x, int y, uint32_t btn,
                               bool pressed, uint32_t time_ms) {
    ui_mouse_button_i64(ui, x, y, btn, pressed, (int64_t)time_ms);
}

void kbit_ui_mouse_button(kbit_ui_t *ui, int x, int y, uint32_t btn, bool pressed) {
    if (!ui) return;
    ui_mouse_button_i64(ui, x, y, btn, pressed, ui->now_ms);
}

void kbit_ui_mouse_leave(kbit_ui_t *ui) {
    if (!ui) return;
    bool was_in = ui->mouse_in;
    ui->mouse_in = false;
    ui->tooltip_id[0] = '\0';
    if (ui->mouse_down_mask == 0 && !ui->mouse_down) {
        ui->active_id[0] = '\0';
        ui->text_dragging = false;
        ui->dnd_active = false;
        ui->dnd_src_id[0] = '\0';
        ui->dnd_type[0] = '\0';
        ui->dnd_label[0] = '\0';
        ui->dnd_data = NULL;
        ui->dnd_size = 0;
        ui->scroll_drag_id[0] = '\0';
        ui->resize_id[0] = '\0';
        ui->drag_button = 0;
    }
    if (was_in) {
        ui->dirty_hint = true;
        ui->wants_redraw = true;
    }
}

void kbit_ui_scroll_xy(kbit_ui_t *ui, double delta_x, double delta_y) {
    if (!ui) return;
    ui->scroll_delta_x += delta_x;
    ui->scroll_delta += delta_y;
    ui->dirty_hint = true;
    ui->wants_redraw = true;
}

void kbit_ui_scroll(kbit_ui_t *ui, double delta_y) {
    kbit_ui_scroll_xy(ui, 0.0, delta_y);
}

void kbit_ui_key(kbit_ui_t *ui, uint32_t keysym, uint32_t mods, const char *utf8) {
    if (!ui) return;
    ui->has_key = true;
    ui->key_consumed = false;
    ui->key_sym = keysym;
    ui->key_mods = mods;
    kbit_ui_copy_str(ui->key_utf8, sizeof(ui->key_utf8), utf8 ? utf8 : "");
    ui->dirty_hint = true;
    ui->wants_redraw = true;
}

bool kbit_ui_shortcut(kbit_ui_t *ui, uint32_t keysym, uint32_t mods) {
    if (!ui || !ui->has_key || ui->key_consumed) return false;
    if (ui->prev_modal_active && ui->modal_depth == 0) return false;

    const uint32_t mod_mask = KBIT_MOD_SHIFT | KBIT_MOD_CTRL | KBIT_MOD_ALT | KBIT_MOD_LOGO;
    uint32_t want_mods = mods & mod_mask;
    uint32_t cur_mods = ui->key_mods & mod_mask;
    if (cur_mods != want_mods) return false;

    if (ui->key_sym != keysym && ui_ascii_lower(ui->key_sym) != ui_ascii_lower(keysym)) {
        return false;
    }

    if (ui->focus_id[0]) {
        const kbit_node_t *fn = kbit_ui_find_node(ui, ui->focus_id);
        if (fn && fn->kind == KBIT_W_TEXT_INPUT) {
            bool has_cmd = (cur_mods & (KBIT_MOD_CTRL | KBIT_MOD_ALT | KBIT_MOD_LOGO)) != 0;
            bool is_fkey = (keysym >= 0xFFBEu && keysym <= 0xFFC9u);
            if (!has_cmd && keysym != KBIT_KEY_ESCAPE && !is_fkey) {
                return false;
            }
            if ((cur_mods & KBIT_MOD_CTRL) != 0 &&
                (cur_mods & (KBIT_MOD_ALT | KBIT_MOD_LOGO)) == 0 &&
                ui_is_text_edit_ctrl_key(keysym)) {
                return false;
            }
        }
    }

    ui->key_consumed = true;
    ui->dirty_hint = true;
    ui->wants_redraw = true;
    return true;
}

bool kbit_ui_mouse_down(const kbit_ui_t *ui, uint32_t btn) {
    if (!ui) return false;
    uint32_t bit = kbit_ui_btn_bit(btn);
    return bit ? ((ui->mouse_down_mask & bit) != 0) : false;
}

bool kbit_ui_mouse_pressed(const kbit_ui_t *ui, uint32_t btn) {
    if (!ui) return false;
    uint32_t bit = kbit_ui_btn_bit(btn);
    return bit ? ((ui->mouse_pressed_mask & bit) != 0) : false;
}

bool kbit_ui_mouse_released(const kbit_ui_t *ui, uint32_t btn) {
    if (!ui) return false;
    uint32_t bit = kbit_ui_btn_bit(btn);
    return bit ? ((ui->mouse_released_mask & bit) != 0) : false;
}

int kbit_ui_click_count(const kbit_ui_t *ui) {
    return ui ? ui->click_count : 0;
}

int kbit_ui_drag_dx(const kbit_ui_t *ui) {
    return ui ? (ui->mouse_x - ui->drag_start_x) : 0;
}

int kbit_ui_drag_dy(const kbit_ui_t *ui) {
    return ui ? (ui->mouse_y - ui->drag_start_y) : 0;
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
    int64_t best = -1;
    if (ui->next_timer_ms > 0) {
        best = (int64_t)ui->next_timer_ms;
    }
    if (ui->toast_msg[0] && ui->toast_until_ms > 0) {
        int64_t rem = ui->toast_until_ms - ui->now_ms;
        int64_t t = rem > 0 ? rem : 1;
        if (best < 0 || t < best) best = t;
    }
    return best;
}

bool kbit_ui_overflowed(const kbit_ui_t *ui) {
    return ui && ui->node_overflow_count > 0;
}

int kbit_ui_overflow_count(const kbit_ui_t *ui) {
    return ui ? ui->node_overflow_count : 0;
}

/* ---- IME preedit / commit bridge (kbit_ui_set_ime_rect lives in kbit_ui_text.c) ---- */

static void ui_copy_utf8_safe(char *dst, size_t cap, const char *src) {
    if (!dst || cap == 0) return;
    if (!src) {
        dst[0] = '\0';
        return;
    }
    size_t max_len = cap - 1;
    size_t n = 0;
    while (src[n] != '\0' && n < max_len) {
        unsigned char c = (unsigned char)src[n];
        size_t seq = 1;
        if ((c & 0xE0u) == 0xC0u) seq = 2;
        else if ((c & 0xF0u) == 0xE0u) seq = 3;
        else if ((c & 0xF8u) == 0xF0u) seq = 4;
        if (n + seq > max_len) break;
        size_t j = 1;
        while (j < seq && src[n + j] != '\0' &&
               ((unsigned char)src[n + j] & 0xC0u) == 0x80u) {
            j++;
        }
        n += (j == seq) ? seq : 1;
    }
    memcpy(dst, src, n);
    dst[n] = '\0';
}

void kbit_ui_ime_preedit(kbit_ui_t *ui, const char *utf8, int c0, int c1) {
    if (!ui) return;
    ui_copy_utf8_safe(ui->ime_preedit, sizeof(ui->ime_preedit), utf8 ? utf8 : "");
    ui->ime_preedit_c0 = c0;
    ui->ime_preedit_c1 = c1;
    ui->dirty_hint = true;
    ui->wants_redraw = true;
}

void kbit_ui_ime_commit(kbit_ui_t *ui, const char *utf8) {
    if (!ui) return;
    ui->ime_preedit[0] = '\0';
    ui->ime_preedit_c0 = 0;
    ui->ime_preedit_c1 = 0;
    if (!utf8 || !utf8[0]) {
        ui->wants_redraw = true;
        return;
    }
    ui_copy_utf8_safe(ui->key_utf8, sizeof(ui->key_utf8), utf8);
    ui->key_sym = 0;
    ui->key_mods = 0;
    ui->has_key = true;
    ui->key_consumed = false;
    ui->dirty_hint = true;
    ui->wants_redraw = true;
}

/* ---- Animation helpers ---- */

void kbit_anim_set(kbit_anim_t *a, float val) {
    if (!a) return;
    a->val = val;
    a->from = val;
    a->to = val;
    a->start_ms = 0;
    a->duration_ms = 0;
    a->active = false;
}

static float anim_apply_ease(float t, kbit_ease_t ease) {
    if (t <= 0.0f) return 0.0f;
    if (t >= 1.0f) return 1.0f;
    switch (ease) {
    case KBIT_EASE_OUT_QUAD:
        return 1.0f - (1.0f - t) * (1.0f - t);
    case KBIT_EASE_IN_OUT_QUAD:
        if (t < 0.5f) return 2.0f * t * t;
        {
            float u = -2.0f * t + 2.0f;
            return 1.0f - (u * u) * 0.5f;
        }
    case KBIT_EASE_OUT_CUBIC: {
        float u = 1.0f - t;
        return 1.0f - u * u * u;
    }
    case KBIT_EASE_LINEAR:
    default:
        return t;
    }
}

float kbit_anim_step(kbit_ui_t *ui, kbit_anim_t *a, float target,
                     int duration_ms, kbit_ease_t ease) {
    if (!a) return target;
    if (!ui || duration_ms <= 0) {
        kbit_anim_set(a, target);
        return target;
    }

    if (!a->active) {
        if (fabsf(a->val - target) <= 0.0005f) {
            a->val = target;
            a->from = target;
            a->to = target;
            return target;
        }
        a->from = a->val;
        a->to = target;
        a->start_ms = ui->now_ms;
        a->duration_ms = duration_ms;
        a->active = true;
    } else if (fabsf(a->to - target) > 0.0005f) {
        a->from = a->val;
        a->to = target;
        a->start_ms = ui->now_ms;
        a->duration_ms = duration_ms;
    }

    int64_t elapsed = ui->now_ms - a->start_ms;
    if (elapsed < 0) elapsed = 0;

    if (a->duration_ms <= 0 || elapsed >= (int64_t)a->duration_ms) {
        a->val = a->to;
        a->from = a->to;
        a->active = false;
        return a->val;
    }

    float t = (float)elapsed / (float)a->duration_ms;
    float e = anim_apply_ease(t, ease);
    a->val = a->from + (a->to - a->from) * e;

    int64_t rem = (int64_t)a->duration_ms - elapsed;
    int hint = (rem < 16) ? (int)(rem > 0 ? rem : 1) : 16;
    if (ui->next_timer_ms <= 0 || hint < ui->next_timer_ms) {
        ui->next_timer_ms = hint;
    }
    ui->wants_redraw = true;
    return a->val;
}

/* ---- Internal UI Drag & Drop and External File Drop ---- */

bool kbit_dnd_source(kbit_ui_t *ui, const char *id, kbit_rect_t r,
                     const char *type, const void *data, size_t size,
                     const char *label) {
    if (!ui) return false;
    char nid[KBIT_UI_ID_MAX];
    kbit_ui_make_id(ui, id, nid, sizeof(nid));

    bool hov = kbit_ui_hit_visible(ui, r);
    bool left_down = kbit_ui_mouse_down(ui, KBIT_BTN_LEFT);
    bool left_pressed = kbit_ui_mouse_pressed(ui, KBIT_BTN_LEFT);

    if (hov && left_pressed && ui->active_id[0] == '\0') {
        kbit_ui_copy_str(ui->active_id, sizeof(ui->active_id), nid);
    }

    bool is_owner = (ui->active_id[0] != '\0' && strcmp(ui->active_id, nid) == 0);
    if (is_owner && left_down && !ui->dnd_active) {
        int sc = (ui->canvas.scale >= 1) ? ui->canvas.scale : 1;
        int thresh = 4 * sc;
        int dx = ui->mouse_x - ui->drag_start_x;
        int dy = ui->mouse_y - ui->drag_start_y;
        if (dx < 0) dx = -dx;
        if (dy < 0) dy = -dy;
        if (dx > thresh || dy > thresh) {
            ui->dnd_active = true;
            ui->dnd_dropped = false;
            kbit_ui_copy_str(ui->dnd_src_id, sizeof(ui->dnd_src_id), nid);
            kbit_ui_copy_str(ui->dnd_type, sizeof(ui->dnd_type), type ? type : "");
            kbit_ui_copy_str(ui->dnd_label, sizeof(ui->dnd_label), label ? label : "");
            ui->dnd_data = data;
            ui->dnd_size = size;
            ui->wants_redraw = true;
        }
    }

    if (ui->dnd_active && ui->dnd_src_id[0] != '\0' &&
        strcmp(ui->dnd_src_id, nid) == 0) {
        ui->dnd_data = data;
        ui->dnd_size = size;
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

    int nidx = kbit_ui_add_node(ui, id, accept_type ? accept_type : "",
                                KBIT_W_DND_TARGET, r, true);
    bool type_ok = (!accept_type || accept_type[0] == '\0' ||
                    strcmp(ui->dnd_type, accept_type) == 0);
    bool hov = ui->dnd_active && type_ok && kbit_ui_hit_visible(ui, r);

    if (nidx >= 0) {
        ui->nodes[nidx].hovered = hov;
        ui->nodes[nidx].active = hov && !ui->dnd_dropped;
    }
    if (out_hovered) *out_hovered = hov;

    if (hov) {
        int sc = (ui->canvas.scale >= 1) ? ui->canvas.scale : 1;
        int thick = 2 * sc;
        int dash = 6 * sc;
        int gap = 4 * sc;
        int step = dash + gap;
        uint32_t col = ui->theme.accent;
        for (int x = r.x; x < r.x + r.w; x += step) {
            int seg = (x + dash <= r.x + r.w) ? dash : (r.x + r.w - x);
            kbit_draw_hline(&ui->canvas, x, r.y, seg, col, thick);
            if (r.h > thick) {
                kbit_draw_hline(&ui->canvas, x, r.y + r.h - thick, seg, col, thick);
            }
        }
        for (int y = r.y; y < r.y + r.h; y += step) {
            int seg = (y + dash <= r.y + r.h) ? dash : (r.y + r.h - y);
            kbit_draw_vline(&ui->canvas, r.x, y, seg, col, thick);
            if (r.w > thick) {
                kbit_draw_vline(&ui->canvas, r.x + r.w - thick, y, seg, col, thick);
            }
        }

        if (!ui->dnd_dropped && kbit_ui_mouse_released(ui, KBIT_BTN_LEFT)) {
            if (out_data) *out_data = ui->dnd_data;
            if (out_size) *out_size = ui->dnd_size;
            ui->dnd_dropped = true;
            ui->wants_redraw = true;
            return true;
        }
    }
    return false;
}

void kbit_dnd_draw_ghost(kbit_ui_t *ui) {
    if (!ui || !ui->dnd_active) return;
    const char *txt = ui->dnd_label[0] ? ui->dnd_label
                                       : (ui->dnd_type[0] ? ui->dnd_type : "item");
    int sc = (ui->canvas.scale >= 1) ? ui->canvas.scale : 1;
    int pad_x = kbit_ui_sc_px(ui, 10);
    int pad_y = kbit_ui_sc_px(ui, 4);
    int tw = kbit_font_text_width(txt, sc);
    int w = tw + pad_x * 2;
    int max_w = ui->canvas.w - kbit_ui_sc_px(ui, 16);
    if (max_w > 0 && w > max_w) w = max_w;
    if (w <= 0) return;
    int h = KBIT_FONT_H * sc + pad_y * 2;

    int x = ui->mouse_x + kbit_ui_sc_px(ui, 12);
    int y = ui->mouse_y + kbit_ui_sc_px(ui, 12);
    if (x + w > ui->canvas.w - 2 * sc) x = ui->mouse_x - w - kbit_ui_sc_px(ui, 8);
    if (y + h > ui->canvas.h - 2 * sc) y = ui->mouse_y - h - kbit_ui_sc_px(ui, 8);
    if (x < 0) x = 0;
    if (y < 0) y = 0;

    kbit_rect_t r = { x, y, w, h };
    kbit_rect_t prev = ui->canvas.clip;
    ui->canvas.clip = (kbit_rect_t){ 0, 0, ui->canvas.w, ui->canvas.h };

    kbit_rect_t sh_r = { r.x + r.w, r.y + 2 * sc, 2 * sc, r.h - sc };
    kbit_rect_t sh_b = { r.x + 2 * sc, r.y + r.h, r.w, 2 * sc };
    if (sh_r.h > 0) kbit_draw_rect(&ui->canvas, sh_r, 0x050505u);
    if (sh_b.w > 0) kbit_draw_rect(&ui->canvas, sh_b, 0x050505u);

    kbit_draw_rect(&ui->canvas, r, ui->theme.pill_act_bg);
    kbit_draw_rect_outline(&ui->canvas, r, ui->theme.accent, sc);
    kbit_draw_text_clipped(&ui->canvas, r.x + pad_x, r.y + pad_y,
                           r.w - pad_x * 2, txt, ui->theme.pill_act_fg);
    ui->canvas.clip = prev;
}

void kbit_ui_drop_files(kbit_ui_t *ui, int x, int y, const char *uri_or_paths) {
    if (!ui || !uri_or_paths || !uri_or_paths[0]) return;
    kbit_ui_copy_str(ui->drop_files, sizeof(ui->drop_files), uri_or_paths);
    ui->drop_x = x;
    ui->drop_y = y;
    ui->has_drop_files = true;
    ui->dirty_hint = true;
    ui->wants_redraw = true;
}

bool kbit_ui_take_drop(kbit_ui_t *ui, kbit_rect_t r, char *out, size_t cap) {
    if (!ui || !ui->has_drop_files) return false;
    if (!kbit_rect_contains(r, ui->drop_x, ui->drop_y)) return false;
    if (out && cap > 0) {
        kbit_ui_copy_str(out, cap, ui->drop_files);
    }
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
