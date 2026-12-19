#include "kbit_ui_internal.h"

#include <math.h>
#include <stdio.h>
#include <string.h>

/* Standard immediate-mode UI widgets and CSD titlebar. */

static inline bool widget_hit_visible(const kbit_ui_t *ui, kbit_rect_t r) {
    if (!ui->mouse_in) return false;
    if (ui->prev_modal_active && ui->modal_depth == 0) return false;
    return kbit_ui_hit_visible_layer(ui, r, ui->modal_depth + ui->overlay_depth);
}

static struct {
    char    id[KBIT_UI_ID_MAX];
    int64_t next_ms;
} g_stepper_rep;

void kbit_label(kbit_ui_t *ui, const char *id, const char *text, uint32_t color) {
    if (!text) text = "";
    int sc = ui->canvas.scale;
    int tw = kbit_font_text_width(text, sc);
    int th = KBIT_FONT_H * sc;
    kbit_layout_t *lay = kbit_ui_cur_layout(ui);
    int avail_w = lay ? (lay->bounds.x + lay->bounds.w - lay->pad - lay->cur_x) : tw;
    int rw = (lay && lay->dir == 0) ? avail_w : (tw < avail_w ? tw : avail_w);
    if (rw < 0) rw = 0;

    kbit_rect_t r = kbit_alloc_rect(ui, rw, th);
    uint32_t col = color ? color : ui->theme.text_pri;
    kbit_draw_text_clipped(&ui->canvas, r.x, r.y, r.w, text, col);
    int idx = kbit_ui_add_node(ui, id, text, KBIT_W_LABEL, r, false);
    if (idx >= 0) {
        ui->nodes[idx].clipped_label = (tw > r.w && r.w > 0);
    }
}

void kbit_label_centered(kbit_ui_t *ui, const char *id, const char *text, uint32_t color) {
    if (!text) text = "";
    int sc = ui->canvas.scale;
    int tw = kbit_font_text_width(text, sc);
    int th = KBIT_FONT_H * sc;
    kbit_layout_t *lay = kbit_ui_cur_layout(ui);
    int avail_w = lay ? (lay->bounds.x + lay->bounds.w - lay->pad - lay->cur_x) : tw;
    int rw = (lay && lay->dir == 0) ? avail_w : (tw < avail_w ? tw : avail_w);
    if (rw < 0) rw = 0;

    kbit_rect_t r = kbit_alloc_rect(ui, rw, th);
    uint32_t col = color ? color : ui->theme.text_pri;
    int dx = (tw < r.w) ? (r.x + (r.w - tw) / 2) : r.x;
    kbit_draw_text_clipped(&ui->canvas, dx, r.y, r.w, text, col);
    int idx = kbit_ui_add_node(ui, id, text, KBIT_W_LABEL, r, false);
    if (idx >= 0) {
        ui->nodes[idx].clipped_label = (tw > r.w && r.w > 0);
    }
}

bool kbit_badge(kbit_ui_t *ui, const char *id, const char *text,
                uint32_t fg, uint32_t bg, uint32_t bdr, bool clickable) {
    if (!text) text = "";
    int sc = ui->canvas.scale;
    int pad_x = kbit_ui_sc_px(ui, 7);
    int pad_y = kbit_ui_sc_px(ui, 2);
    int tw = kbit_font_text_width(text, sc);
    int w = tw + pad_x * 2;
    int h = KBIT_FONT_H * sc + pad_y * 2;
    kbit_rect_t r = kbit_alloc_rect(ui, w, h);

    int idx = kbit_ui_add_node(ui, id, text, KBIT_W_BADGE, r, clickable);
    bool hov = clickable && widget_hit_visible(ui, r);
    bool focused = clickable && idx >= 0 && ui->focus_id[0] &&
                   strcmp(ui->focus_id, ui->nodes[idx].id) == 0;
    bool clicked = false;

    if (hov) {
        ui->cursor = KBIT_CURSOR_POINTER;
        if (ui->mouse_pressed) {
            clicked = true;
            if (idx >= 0) kbit_ui_set_focus_id(ui, ui->nodes[idx].id);
        }
    }
    if (focused && ui->has_key &&
        (kbit_ui_is_enter_key(ui->key_sym) || ui->key_sym == KBIT_KEY_SPACE)) {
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
    int pad_x = kbit_ui_sc_px(ui, 10);
    int pad_y = kbit_ui_sc_px(ui, 4);
    int tw = kbit_font_text_width(label, sc);
    int w = tw + pad_x * 2;
    int h = KBIT_FONT_H * sc + pad_y * 2;
    kbit_rect_t r = kbit_alloc_rect(ui, w, h);

    bool disabled = (style == KBIT_BTN_DISABLED);
    int idx = kbit_ui_add_node(ui, id, label, KBIT_W_BUTTON, r, !disabled);
    bool hov = !disabled && widget_hit_visible(ui, r);
    bool focused = !disabled && idx >= 0 && ui->focus_id[0] &&
                   strcmp(ui->focus_id, ui->nodes[idx].id) == 0;
    bool clicked = false;

    if (hov) {
        ui->cursor = KBIT_CURSOR_POINTER;
        if (ui->mouse_pressed) {
            clicked = true;
            if (idx >= 0) kbit_ui_set_focus_id(ui, ui->nodes[idx].id);
        }
    }
    if (focused && ui->has_key &&
        (kbit_ui_is_enter_key(ui->key_sym) || ui->key_sym == KBIT_KEY_SPACE)) {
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
    int sw_w = kbit_ui_sc_px(ui, 30);
    int sw_h = kbit_ui_sc_px(ui, 16);
    int gap = kbit_ui_sc_px(ui, 8);
    int tw = kbit_font_text_width(label, sc);
    int w = sw_w + (tw > 0 ? gap + tw : 0);
    int h = KBIT_FONT_H * sc + kbit_ui_sc_px(ui, 4);
    kbit_rect_t r = kbit_alloc_rect(ui, w, h);

    int idx = kbit_ui_add_node(ui, id, label, KBIT_W_TOGGLE, r, true);
    bool hov = widget_hit_visible(ui, r);
    bool focused = idx >= 0 && ui->focus_id[0] && strcmp(ui->focus_id, ui->nodes[idx].id) == 0;
    bool changed = false;

    if (hov) {
        ui->cursor = KBIT_CURSOR_POINTER;
        if (ui->mouse_pressed) {
            *val = !*val;
            changed = true;
            if (idx >= 0) kbit_ui_set_focus_id(ui, ui->nodes[idx].id);
        }
    }
    if (focused && ui->has_key &&
        (kbit_ui_is_enter_key(ui->key_sym) || ui->key_sym == KBIT_KEY_SPACE)) {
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
        kbit_ui_copy_str(ui->nodes[idx].value, sizeof(ui->nodes[idx].value), *val ? "true" : "false");
    }
    return changed;
}

bool kbit_checkbox(kbit_ui_t *ui, const char *id, const char *label, bool *val) {
    if (!val) return false;
    if (!label) label = "";
    int sc = ui->canvas.scale;
    int box = kbit_ui_sc_px(ui, 14);
    int gap = kbit_ui_sc_px(ui, 8);
    int tw = kbit_font_text_width(label, sc);
    int w = box + (tw > 0 ? gap + tw : 0);
    int h = KBIT_FONT_H * sc + kbit_ui_sc_px(ui, 4);
    kbit_rect_t r = kbit_alloc_rect(ui, w, h);

    int idx = kbit_ui_add_node(ui, id, label, KBIT_W_CHECKBOX, r, true);
    bool hov = widget_hit_visible(ui, r);
    bool focused = idx >= 0 && ui->focus_id[0] && strcmp(ui->focus_id, ui->nodes[idx].id) == 0;
    bool changed = false;

    if (hov) {
        ui->cursor = KBIT_CURSOR_POINTER;
        if (ui->mouse_pressed) {
            *val = !*val;
            changed = true;
            if (idx >= 0) kbit_ui_set_focus_id(ui, ui->nodes[idx].id);
        }
    }
    if (focused && ui->has_key &&
        (kbit_ui_is_enter_key(ui->key_sym) || ui->key_sym == KBIT_KEY_SPACE)) {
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
        kbit_ui_copy_str(ui->nodes[idx].value, sizeof(ui->nodes[idx].value), *val ? "true" : "false");
    }
    return changed;
}

bool kbit_radio(kbit_ui_t *ui, const char *id, const char *label, int *val, int option_val) {
    if (!val) return false;
    if (!label) label = "";
    int sc = ui->canvas.scale;
    int diam = kbit_ui_sc_px(ui, 14);
    int gap = kbit_ui_sc_px(ui, 8);
    int tw = kbit_font_text_width(label, sc);
    int w = diam + (tw > 0 ? gap + tw : 0);
    int h = KBIT_FONT_H * sc + kbit_ui_sc_px(ui, 4);
    kbit_rect_t r = kbit_alloc_rect(ui, w, h);

    int idx = kbit_ui_add_node(ui, id, label, KBIT_W_RADIO, r, true);
    bool hov = widget_hit_visible(ui, r);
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
            if (idx >= 0) kbit_ui_set_focus_id(ui, ui->nodes[idx].id);
        }
    }
    if (focused && ui->has_key &&
        (kbit_ui_is_enter_key(ui->key_sym) || ui->key_sym == KBIT_KEY_SPACE)) {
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
    int pad_x = kbit_ui_sc_px(ui, 10);
    int pad_y = kbit_ui_sc_px(ui, 4);
    int gap = kbit_ui_sc_px(ui, is_tabs ? 2 : 6);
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
        int idx = kbit_ui_add_node(ui, item_id, lbl, is_tabs ? KBIT_W_TAB : KBIT_W_PILL, r, true);
        bool sel = (*active_idx == i);
        bool hov = widget_hit_visible(ui, r);
        bool focused = idx >= 0 && ui->focus_id[0] && strcmp(ui->focus_id, ui->nodes[idx].id) == 0;

        if (hov) {
            ui->cursor = KBIT_CURSOR_POINTER;
            if (ui->mouse_pressed) {
                if (*active_idx != i) {
                    *active_idx = i;
                    sel = true;
                    changed = true;
                }
                if (idx >= 0) kbit_ui_set_focus_id(ui, ui->nodes[idx].id);
            }
        }
        if (focused && ui->has_key) {
            if (kbit_ui_is_enter_key(ui->key_sym) || ui->key_sym == KBIT_KEY_SPACE) {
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
                kbit_ui_set_focus_id(ui, next_id);
                ui->has_key = false;
            } else if (ui->key_sym == KBIT_KEY_LEFT && i > 0) {
                *active_idx = i - 1;
                changed = true;
                char prev_id[KBIT_UI_ID_MAX];
                snprintf(prev_id, sizeof(prev_id), "%s_%d",
                         (id && *id) ? id : (is_tabs ? "tab" : "pill"), i - 1);
                kbit_ui_set_focus_id(ui, prev_id);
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
    int pad_x = kbit_ui_sc_px(ui, 10);
    int pad_y = kbit_ui_sc_px(ui, 4);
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

    int nidx = kbit_ui_add_node(ui, id, lbl, KBIT_W_SELECT, box, true);
    const char *nid = (nidx >= 0) ? ui->nodes[nidx].id : "";
    bool hov = widget_hit_visible(ui, box);
    bool focused = (ui->focus_id[0] && nid[0] && strcmp(ui->focus_id, nid) == 0);
    bool changed = false;

    if (hov) {
        ui->cursor = KBIT_CURSOR_POINTER;
        if (ui->mouse_pressed) {
            *idx = (*idx + 1) % count;
            changed = true;
            kbit_ui_set_focus_id(ui, nid);
            focused = true;
        }
    }
    if (focused && ui->has_key) {
        if (kbit_ui_is_enter_key(ui->key_sym) || ui->key_sym == KBIT_KEY_SPACE ||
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

    if (lbl_w > 0 && box.x > r.x + kbit_ui_sc_px(ui, 4)) {
        int ty = r.y + (r.h - KBIT_FONT_H * sc) / 2;
        kbit_draw_text_clipped(&ui->canvas, r.x, ty, box.x - r.x - kbit_ui_sc_px(ui, 6),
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
        kbit_ui_copy_str(ui->nodes[nidx].value, sizeof(ui->nodes[nidx].value), cur_opt);
    }
    return changed;
}

bool kbit_kv_row(kbit_ui_t *ui, const char *id, const char *key,
                 const char *val, uint32_t val_color, bool clickable) {
    if (!ui) return false;
    if (!key) key = "";
    if (!val) val = "";
    int sc = ui->canvas.scale;
    int pad_x = kbit_ui_sc_px(ui, 8);
    int h = KBIT_FONT_H * sc + kbit_ui_sc_px(ui, 8);
    kbit_rect_t r = kbit_alloc_rect(ui, 0, h);

    int nidx = kbit_ui_add_node(ui, id, key, KBIT_W_KV_ROW, r, clickable);
    const char *nid = (nidx >= 0) ? ui->nodes[nidx].id : "";
    bool hov = clickable && widget_hit_visible(ui, r);
    bool focused = clickable && ui->focus_id[0] && nid[0] && strcmp(ui->focus_id, nid) == 0;
    bool clicked = false;

    if (hov) {
        ui->cursor = KBIT_CURSOR_POINTER;
        if (ui->mouse_pressed) {
            clicked = true;
            kbit_ui_set_focus_id(ui, nid);
            focused = true;
        }
    }
    if (focused && ui->has_key &&
        (kbit_ui_is_enter_key(ui->key_sym) || ui->key_sym == KBIT_KEY_SPACE)) {
        clicked = true;
        ui->has_key = false;
    }

    if (hov) kbit_draw_rect(&ui->canvas, r, ui->theme.row_hover);
    if (focused) kbit_draw_rect_outline(&ui->canvas, r, ui->theme.accent, sc);
    kbit_draw_hline(&ui->canvas, r.x, r.y + r.h - sc, r.w, ui->theme.row_sep, sc);

    int ty = r.y + (r.h - KBIT_FONT_H * sc) / 2;
    int inner_w = r.w - pad_x * 2;
    int gap = kbit_ui_sc_px(ui, 12);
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
        kbit_ui_copy_str(ui->nodes[nidx].value, sizeof(ui->nodes[nidx].value), val);
    }
    return clicked;
}

static bool slider_core(kbit_ui_t *ui, const char *id, const char *label,
                        float *norm, const char *val_text, int width_log, float step_norm) {
    int sc = ui->canvas.scale;
    int trk_w = kbit_ui_sc_px(ui, width_log > 0 ? width_log : 180);
    int trk_h = kbit_ui_sc_px(ui, 18);
    int lbl_h = (label && *label) ? (KBIT_FONT_H * sc + kbit_ui_sc_px(ui, 4)) : 0;
    kbit_rect_t r = kbit_alloc_rect(ui, trk_w, lbl_h + trk_h);
    kbit_rect_t trk_hit = { r.x, r.y + lbl_h, r.w, trk_h };

    int idx = kbit_ui_add_node(ui, id, label ? label : "", KBIT_W_SLIDER, trk_hit, true);
    const char *nid = (idx >= 0) ? ui->nodes[idx].id : "";
    bool hov = widget_hit_visible(ui, trk_hit);
    bool dragging = (ui->active_id[0] && nid[0] && strcmp(ui->active_id, nid) == 0 && ui->mouse_down);
    bool focused = (ui->focus_id[0] && nid[0] && strcmp(ui->focus_id, nid) == 0);
    bool changed = false;

    if (hov || dragging) {
        ui->cursor = KBIT_CURSOR_EW_RESIZE;
    }
    if (hov && ui->mouse_pressed) {
        kbit_ui_copy_str(ui->active_id, sizeof(ui->active_id), nid);
        kbit_ui_set_focus_id(ui, nid);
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
        kbit_draw_text_clipped(&ui->canvas, r.x, r.y, r.w - val_w - kbit_ui_sc_px(ui, 6),
                               label, ui->theme.text_pri);
        kbit_draw_text(&ui->canvas, r.x + r.w - val_w, r.y, val_text, ui->theme.text_sec);
    }

    int bar_h = kbit_ui_sc_px(ui, 6);
    int bar_y = trk_hit.y + (trk_hit.h - bar_h) / 2;
    kbit_rect_t bar = { trk_hit.x, bar_y, trk_hit.w, bar_h };
    kbit_draw_progress(&ui->canvas, bar, *norm, ui->theme.track_bg,
                       (hov || dragging) ? ui->theme.accent : ui->theme.prog_run);

    int thumb_w = kbit_ui_sc_px(ui, 8);
    int thumb_h = kbit_ui_sc_px(ui, 14);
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
        kbit_ui_copy_str(ui->nodes[idx].value, sizeof(ui->nodes[idx].value), val_text);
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
    int bh = kbit_ui_sc_px(ui, height_log > 0 ? height_log : 6);
    int lbl_h = (label && *label) ? (KBIT_FONT_H * sc + kbit_ui_sc_px(ui, 3)) : 0;
    kbit_rect_t r = kbit_alloc_rect(ui, 0, lbl_h + bh);
    if (lbl_h > 0) {
        kbit_draw_text_clipped(&ui->canvas, r.x, r.y, r.w, label, ui->theme.text_sec);
    }
    kbit_rect_t bar = { r.x, r.y + lbl_h, r.w, bh };
    kbit_draw_progress(&ui->canvas, bar, frac, ui->theme.track_bg,
                       fill_rgb ? fill_rgb : ui->theme.prog_run);
    int idx = kbit_ui_add_node(ui, id, label ? label : "", KBIT_W_PROGRESS, bar, false);
    if (idx >= 0) {
        float clamped = (!isfinite(frac) || frac < 0.0f) ? 0.0f : (frac > 1.0f ? 1.0f : frac);
        snprintf(ui->nodes[idx].value, sizeof(ui->nodes[idx].value), "%.0f%%", (double)(clamped * 100.0f));
    }
}

kbit_csd_action_t kbit_csd_titlebar(kbit_ui_t *ui, const char *title, bool maximized) {
    if (!ui) return KBIT_CSD_NONE;
    int sc = ui->canvas.scale;
    int h = kbit_ui_sc_px(ui, 28);
    kbit_rect_t bar = kbit_alloc_rect(ui, 0, h);
    kbit_draw_rect(&ui->canvas, bar, ui->theme.bar_bg);
    kbit_draw_hline(&ui->canvas, bar.x, bar.y + bar.h - sc, bar.w, ui->theme.hairline, sc);

    int btn_w = kbit_ui_sc_px(ui, 28);
    int btn_h = bar.h - sc;
    kbit_rect_t r_close = { bar.x + bar.w - btn_w, bar.y, btn_w, btn_h };
    kbit_rect_t r_max   = { r_close.x - btn_w, bar.y, btn_w, btn_h };
    kbit_rect_t r_min   = { r_max.x - btn_w, bar.y, btn_w, btn_h };
    kbit_rect_t r_drag  = { bar.x, bar.y, r_min.x - bar.x, btn_h };

    int ty = bar.y + (btn_h - KBIT_FONT_H * sc) / 2;
    kbit_draw_text_clipped(&ui->canvas, bar.x + kbit_ui_sc_px(ui, 10), ty,
                           r_drag.w - kbit_ui_sc_px(ui, 16), title ? title : "", ui->theme.text_pri);

    kbit_csd_action_t act = KBIT_CSD_NONE;
    bool hc = widget_hit_visible(ui, r_close);
    bool hx = widget_hit_visible(ui, r_max);
    bool hm = widget_hit_visible(ui, r_min);
    bool hd = widget_hit_visible(ui, r_drag);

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

    (void)kbit_ui_add_node(ui, "_csd_min", "-", KBIT_W_BUTTON, r_min, true);
    (void)kbit_ui_add_node(ui, "_csd_max", maximized ? "=" : "+", KBIT_W_BUTTON, r_max, true);
    (void)kbit_ui_add_node(ui, "_csd_close", "x", KBIT_W_BUTTON, r_close, true);
    return act;
}

bool kbit_stepper_i(kbit_ui_t *ui, const char *id, const char *label,
                    int *val, int min_v, int max_v, int step) {
    if (!ui || !val || max_v < min_v) return false;
    if (step <= 0) step = 1;
    if (*val < min_v) *val = min_v;
    if (*val > max_v) *val = max_v;
    int old_val = *val;

    int sc = ui->canvas.scale;
    int pad_x = kbit_ui_sc_px(ui, 8);
    int pad_y = kbit_ui_sc_px(ui, 4);
    int h = KBIT_FONT_H * sc + pad_y * 2;
    int btn_w = h;

    char min_s[32], max_s[32], cur_s[32];
    snprintf(min_s, sizeof(min_s), "%d", min_v);
    snprintf(max_s, sizeof(max_s), "%d", max_v);
    int w_min = kbit_font_text_width(min_s, sc);
    int w_max = kbit_font_text_width(max_s, sc);
    int w_floor = KBIT_FONT_W * sc * 4;
    int val_inner = w_min > w_max ? w_min : w_max;
    if (val_inner < w_floor) val_inner = w_floor;
    int val_w = val_inner + pad_x * 2;
    int ctrl_w = btn_w + val_w + btn_w;

    const char *lbl = label ? label : "";
    int lbl_w = lbl[0] ? kbit_font_text_width(lbl, sc) : 0;
    int gap = lbl_w > 0 ? kbit_ui_sc_px(ui, 10) : 0;

    kbit_layout_t *lay = kbit_ui_cur_layout(ui);
    int req_w = (lay && lay->dir == 0) ? 0 : (lbl_w + gap + ctrl_w);
    kbit_rect_t r = kbit_alloc_rect(ui, req_w, h);
    if (ctrl_w > r.w) {
        ctrl_w = r.w;
        int min_btn = KBIT_FONT_W * sc + kbit_ui_sc_px(ui, 4);
        btn_w = ctrl_w / 3;
        if (btn_w > h) btn_w = h;
        if (btn_w < min_btn) btn_w = ctrl_w / 3;
        val_w = ctrl_w - btn_w * 2;
        if (val_w < 0) val_w = 0;
    }

    kbit_rect_t ctrl = (lay && lay->dir == 0)
        ? (kbit_rect_t){ r.x + r.w - ctrl_w, r.y, ctrl_w, r.h }
        : (kbit_rect_t){ r.x + lbl_w + gap, r.y, ctrl_w, r.h };
    if (ctrl.x < r.x) {
        ctrl.x = r.x;
        ctrl.w = r.w;
    }

    kbit_rect_t r_dec = { ctrl.x, ctrl.y, btn_w, ctrl.h };
    kbit_rect_t r_val = { ctrl.x + btn_w, ctrl.y, val_w, ctrl.h };
    kbit_rect_t r_inc = { r_val.x + val_w, ctrl.y, ctrl.w - btn_w - val_w, ctrl.h };

    int nidx = kbit_ui_add_node(ui, id, lbl, KBIT_W_STEPPER, ctrl, true);
    const char *nid = (nidx >= 0) ? ui->nodes[nidx].id : "";
    bool focused = (ui->focus_id[0] && nid[0] && strcmp(ui->focus_id, nid) == 0);

    bool can_dec = (*val > min_v);
    bool can_inc = (*val < max_v);
    bool hov_ctrl = widget_hit_visible(ui, ctrl);
    bool hov_dec = can_dec && widget_hit_visible(ui, r_dec);
    bool hov_inc = can_inc && widget_hit_visible(ui, r_inc);
    bool hov_val = widget_hit_visible(ui, r_val);

    char dec_id[KBIT_UI_ID_MAX];
    char inc_id[KBIT_UI_ID_MAX];
    snprintf(dec_id, sizeof(dec_id), "%.58s:dec", nid);
    snprintf(inc_id, sizeof(inc_id), "%.58s:inc", nid);

    if (hov_dec || hov_inc) {
        ui->cursor = KBIT_CURSOR_POINTER;
    }

    int64_t next_val = *val;
    bool fire_dec = false;
    bool fire_inc = false;

    if (ui->mouse_pressed && (hov_dec || hov_inc || hov_val || hov_ctrl)) {
        kbit_ui_set_focus_id(ui, nid);
        focused = true;
        if (hov_dec) {
            fire_dec = true;
            kbit_ui_copy_str(ui->active_id, sizeof(ui->active_id), dec_id);
            kbit_ui_copy_str(g_stepper_rep.id, sizeof(g_stepper_rep.id), dec_id);
            g_stepper_rep.next_ms = ui->now_ms + 400;
        } else if (hov_inc) {
            fire_inc = true;
            kbit_ui_copy_str(ui->active_id, sizeof(ui->active_id), inc_id);
            kbit_ui_copy_str(g_stepper_rep.id, sizeof(g_stepper_rep.id), inc_id);
            g_stepper_rep.next_ms = ui->now_ms + 400;
        }
    } else if (ui->mouse_down && ui->active_id[0]) {
        if (can_dec && hov_dec && strcmp(ui->active_id, dec_id) == 0 &&
            strcmp(g_stepper_rep.id, dec_id) == 0 && ui->now_ms >= g_stepper_rep.next_ms) {
            fire_dec = true;
            g_stepper_rep.next_ms = ui->now_ms + 80;
            ui->wants_redraw = true;
        } else if (can_inc && hov_inc && strcmp(ui->active_id, inc_id) == 0 &&
                   strcmp(g_stepper_rep.id, inc_id) == 0 && ui->now_ms >= g_stepper_rep.next_ms) {
            fire_inc = true;
            g_stepper_rep.next_ms = ui->now_ms + 80;
            ui->wants_redraw = true;
        }
    } else if (ui->mouse_released && g_stepper_rep.id[0] &&
               (strcmp(g_stepper_rep.id, dec_id) == 0 ||
                strcmp(g_stepper_rep.id, inc_id) == 0)) {
        g_stepper_rep.id[0] = '\0';
        g_stepper_rep.next_ms = 0;
    }

    if (fire_dec) next_val -= (int64_t)step;
    if (fire_inc) next_val += (int64_t)step;

    if (focused && ui->has_key) {
        if (ui->key_sym == KBIT_KEY_LEFT || ui->key_sym == KBIT_KEY_DOWN ||
            ui->key_sym == (uint32_t)'-') {
            next_val -= (int64_t)step;
            ui->has_key = false;
            ui->key_consumed = true;
        } else if (ui->key_sym == KBIT_KEY_RIGHT || ui->key_sym == KBIT_KEY_UP ||
                   ui->key_sym == (uint32_t)'+') {
            next_val += (int64_t)step;
            ui->has_key = false;
            ui->key_consumed = true;
        } else if (ui->key_sym == KBIT_KEY_HOME) {
            next_val = min_v;
            ui->has_key = false;
            ui->key_consumed = true;
        } else if (ui->key_sym == KBIT_KEY_END) {
            next_val = max_v;
            ui->has_key = false;
            ui->key_consumed = true;
        }
    }

    if (next_val < min_v) next_val = min_v;
    if (next_val > max_v) next_val = max_v;
    *val = (int)next_val;
    bool changed = (*val != old_val);
    can_dec = (*val > min_v);
    can_inc = (*val < max_v);

    if (lbl_w > 0 && ctrl.x > r.x + kbit_ui_sc_px(ui, 4)) {
        int ty = r.y + (r.h - KBIT_FONT_H * sc) / 2;
        kbit_draw_text_clipped(&ui->canvas, r.x, ty, ctrl.x - r.x - kbit_ui_sc_px(ui, 6),
                               lbl, ui->theme.text_pri);
    }

    snprintf(cur_s, sizeof(cur_s), "%d", *val);
    int ty = ctrl.y + (ctrl.h - KBIT_FONT_H * sc) / 2;

    /* Value center box */
    kbit_draw_rect(&ui->canvas, r_val, ui->theme.input_bg);
    kbit_draw_hline(&ui->canvas, r_val.x, r_val.y, r_val.w, ui->theme.pill_bdr, sc);
    kbit_draw_hline(&ui->canvas, r_val.x, r_val.y + r_val.h - sc, r_val.w, ui->theme.pill_bdr, sc);
    int vtw = kbit_font_text_width(cur_s, sc);
    int vx = (vtw < r_val.w) ? (r_val.x + (r_val.w - vtw) / 2) : r_val.x;
    kbit_draw_text_clipped(&ui->canvas, vx, ty, r_val.w, cur_s, ui->theme.text_pri);

    /* Decrement button [ - ] */
    uint32_t dec_bg = !can_dec ? ui->theme.btn_dis_bg
                               : (hov_dec ? ui->theme.pill_hover : ui->theme.pill_bg);
    uint32_t dec_fg = !can_dec ? ui->theme.btn_dis_fg : ui->theme.text_pri;
    uint32_t dec_bdr = !can_dec ? ui->theme.hairline : ui->theme.pill_bdr;
    kbit_draw_rect(&ui->canvas, r_dec, dec_bg);
    kbit_draw_rect_outline(&ui->canvas, r_dec, dec_bdr, sc);
    kbit_draw_text(&ui->canvas, r_dec.x + (r_dec.w - KBIT_FONT_W * sc) / 2, ty, "-", dec_fg);

    /* Increment button [ + ] */
    uint32_t inc_bg = !can_inc ? ui->theme.btn_dis_bg
                               : (hov_inc ? ui->theme.pill_hover : ui->theme.pill_bg);
    uint32_t inc_fg = !can_inc ? ui->theme.btn_dis_fg : ui->theme.text_pri;
    uint32_t inc_bdr = !can_inc ? ui->theme.hairline : ui->theme.pill_bdr;
    kbit_draw_rect(&ui->canvas, r_inc, inc_bg);
    kbit_draw_rect_outline(&ui->canvas, r_inc, inc_bdr, sc);
    kbit_draw_text(&ui->canvas, r_inc.x + (r_inc.w - KBIT_FONT_W * sc) / 2, ty, "+", inc_fg);

    if (focused) {
        kbit_draw_focus_ring(&ui->canvas, ctrl, ui->theme.accent);
    }

    if (nidx >= 0) {
        ui->nodes[nidx].hovered = hov_ctrl;
        ui->nodes[nidx].focused = focused;
        ui->nodes[nidx].active = changed;
        kbit_ui_copy_str(ui->nodes[nidx].value, sizeof(ui->nodes[nidx].value), cur_s);
    }
    return changed;
}

bool kbit_chip(kbit_ui_t *ui, const char *id, const char *label,
               bool selected, bool removable, bool *removed_out) {
    if (removed_out) *removed_out = false;
    if (!ui) return false;
    if (!label) label = "";

    int sc = ui->canvas.scale;
    int pad_x = kbit_ui_sc_px(ui, 9);
    int pad_y = kbit_ui_sc_px(ui, 3);
    int tw = kbit_font_text_width(label, sc);
    int close_gap = removable ? kbit_ui_sc_px(ui, 6) : 0;
    int close_w = removable ? (KBIT_FONT_W * sc + kbit_ui_sc_px(ui, 4)) : 0;
    int w = pad_x + tw + close_gap + close_w + pad_x;
    int h = KBIT_FONT_H * sc + pad_y * 2;
    kbit_rect_t r = kbit_alloc_rect(ui, w, h);

    kbit_rect_t r_close = { 0, 0, 0, 0 };
    if (removable) {
        int cw = pad_x + close_w;
        if (cw > r.w) cw = r.w;
        r_close = (kbit_rect_t){ r.x + r.w - cw, r.y, cw, r.h };
    }

    int nidx = kbit_ui_add_node(ui, id, label, KBIT_W_CHIP, r, true);
    const char *nid = (nidx >= 0) ? ui->nodes[nidx].id : "";
    bool hov = widget_hit_visible(ui, r);
    bool hov_close = removable && widget_hit_visible(ui, r_close);
    bool focused = (ui->focus_id[0] && nid[0] && strcmp(ui->focus_id, nid) == 0);
    bool clicked = false;

    if (hov) {
        ui->cursor = KBIT_CURSOR_POINTER;
        if (ui->mouse_pressed) {
            if (hov_close) {
                if (removed_out) *removed_out = true;
            } else {
                clicked = true;
                kbit_ui_set_focus_id(ui, nid);
                focused = true;
            }
        }
    }
    if (focused && ui->has_key) {
        if (kbit_ui_is_enter_key(ui->key_sym) || ui->key_sym == KBIT_KEY_SPACE) {
            clicked = true;
            ui->has_key = false;
            ui->key_consumed = true;
        } else if (removable &&
                   (ui->key_sym == KBIT_KEY_DELETE || ui->key_sym == KBIT_KEY_BACKSPACE)) {
            if (removed_out) *removed_out = true;
            ui->has_key = false;
            ui->key_consumed = true;
        }
    }

    bool body_hov = hov && !hov_close;
    uint32_t bg = selected ? (body_hov ? 0xFFFFFFu : ui->theme.pill_act_bg)
                           : (body_hov ? ui->theme.pill_hover : ui->theme.pill_bg);
    uint32_t fg = selected ? ui->theme.pill_act_fg : ui->theme.text_pri;
    uint32_t bdr = selected ? ui->theme.pill_act_bg : ui->theme.pill_bdr;

    kbit_draw_rect(&ui->canvas, r, bg);
    kbit_draw_rect_outline(&ui->canvas, r, bdr, sc);

    int max_lbl_w = r.w - pad_x * 2 - close_gap - close_w;
    if (max_lbl_w < 0) max_lbl_w = 0;
    int ty = r.y + (r.h - KBIT_FONT_H * sc) / 2;
    kbit_draw_text_clipped(&ui->canvas, r.x + pad_x, ty, max_lbl_w, label, fg);

    if (removable && r_close.w > 0) {
        if (hov_close) {
            kbit_rect_t xbg = {
                r_close.x + sc, r_close.y + sc,
                r_close.w - sc * 2, r_close.h - sc * 2
            };
            kbit_draw_rect(&ui->canvas, xbg, selected ? ui->theme.pill_bdr : ui->theme.red_bg);
        }
        uint32_t xfg = hov_close ? ui->theme.red
                                 : (selected ? ui->theme.pill_act_fg : ui->theme.text_sec);
        int xx = r_close.x + (r_close.w - KBIT_FONT_W * sc) / 2;
        kbit_draw_text(&ui->canvas, xx, ty, "x", xfg);
    }

    if (focused) {
        kbit_draw_focus_ring(&ui->canvas, r, ui->theme.accent);
    }

    if (nidx >= 0) {
        ui->nodes[nidx].hovered = hov;
        ui->nodes[nidx].focused = focused;
        ui->nodes[nidx].active = selected || clicked;
        ui->nodes[nidx].clipped_label = (max_lbl_w > 0 && tw > max_lbl_w);
        kbit_ui_copy_str(ui->nodes[nidx].value, sizeof(ui->nodes[nidx].value),
                         selected ? "selected" : "");
    }
    return clicked;
}

bool kbit_accordion_begin(kbit_ui_t *ui, const char *id, const char *title, bool *open) {
    if (!ui || !open) return false;
    if (!title) title = "";

    int sc = ui->canvas.scale;
    int pad_x = kbit_ui_sc_px(ui, 10);
    int pad_y = kbit_ui_sc_px(ui, 5);
    int hdr_h = KBIT_FONT_H * sc + pad_y * 2;
    kbit_rect_t hdr = kbit_alloc_rect(ui, 0, hdr_h);

    int nidx = kbit_ui_add_node(ui, id, title, KBIT_W_ACCORDION, hdr, true);
    const char *nid = (nidx >= 0) ? ui->nodes[nidx].id : "";
    bool hov = widget_hit_visible(ui, hdr);
    bool focused = (ui->focus_id[0] && nid[0] && strcmp(ui->focus_id, nid) == 0);

    if (hov) {
        ui->cursor = KBIT_CURSOR_POINTER;
        if (ui->mouse_pressed) {
            *open = !*open;
            kbit_ui_set_focus_id(ui, nid);
            focused = true;
            ui->wants_redraw = true;
        }
    }
    if (focused && ui->has_key &&
        (kbit_ui_is_enter_key(ui->key_sym) || ui->key_sym == KBIT_KEY_SPACE)) {
        *open = !*open;
        ui->has_key = false;
        ui->key_consumed = true;
        ui->wants_redraw = true;
    }

    uint32_t bg = hov ? ui->theme.row_hover : (*open ? ui->theme.sub_bg : ui->theme.panel_bg);
    kbit_draw_rect(&ui->canvas, hdr, bg);
    kbit_draw_rect_outline(&ui->canvas, hdr, ui->theme.hairline, sc);
    if (focused) {
        kbit_draw_focus_ring(&ui->canvas, hdr, ui->theme.accent);
    }

    int ty = hdr.y + (hdr.h - KBIT_FONT_H * sc) / 2;
    const char *chev = *open ? "v" : ">";
    kbit_draw_text(&ui->canvas, hdr.x + pad_x, ty, chev,
                   *open ? ui->theme.accent : ui->theme.text_sec);
    int tx = hdr.x + pad_x + KBIT_FONT_W * sc + kbit_ui_sc_px(ui, 8);
    int avail_tw = (hdr.x + hdr.w - pad_x) - tx;
    int tw = kbit_font_text_width(title, sc);
    if (avail_tw > 0) {
        kbit_draw_text_clipped(&ui->canvas, tx, ty, avail_tw, title,
                               (hov || *open) ? ui->theme.text_pri : ui->theme.text_sec);
    }

    if (nidx >= 0) {
        ui->nodes[nidx].hovered = hov;
        ui->nodes[nidx].focused = focused;
        ui->nodes[nidx].active = *open;
        ui->nodes[nidx].clipped_label = (avail_tw > 0 && tw > avail_tw);
        kbit_ui_copy_str(ui->nodes[nidx].value, sizeof(ui->nodes[nidx].value),
                         *open ? "open" : "closed");
    }

    if (!*open) return false;
    if (ui->stack_depth >= KBIT_UI_MAX_STACK) return false;

    kbit_layout_t *parent = kbit_ui_cur_layout(ui);
    int indent = kbit_ui_sc_px(ui, 12);
    int body_pad = kbit_ui_sc_px(ui, 8);
    int body_gap = kbit_ui_sc_px(ui, 6);
    int body_x = hdr.x + indent;
    int body_w = hdr.w - indent;
    if (body_w < 0) body_w = 0;
    int body_y = hdr.y + hdr.h;
    int avail_h = parent ? ((parent->bounds.y + parent->bounds.h - parent->pad) - body_y) : 0;
    if (avail_h < 0) avail_h = 0;

    kbit_rect_t body = { body_x, body_y, body_w, avail_h };
    kbit_rect_t prev_clip = kbit_canvas_clip(&ui->canvas, body);

    kbit_layout_t *lay = &ui->stack[ui->stack_depth++];
    memset(lay, 0, sizeof(*lay));
    lay->bounds = body;
    lay->clip = ui->canvas.clip;
    lay->prev_clip = prev_clip;
    lay->pad = body_pad;
    lay->gap = body_gap;
    lay->cur_x = body.x + body_pad;
    lay->cur_y = body.y + body_pad;
    lay->dir = 0;
    /* Keep parent_idx pointing at the enclosing container so layout lint checks
     * expanded body children against the panel rather than the header bar rect. */
    lay->node_idx = parent ? parent->node_idx : -1;
    return true;
}

void kbit_accordion_end(kbit_ui_t *ui) {
    if (!ui || ui->stack_depth <= 1) return;
    int sc = ui->canvas.scale;
    kbit_layout_t lay = ui->stack[--ui->stack_depth];
    kbit_canvas_unclip(&ui->canvas, lay.prev_clip);

    int used_h = (lay.cur_y - lay.bounds.y) + lay.pad;
    if (lay.cur_y > lay.bounds.y + lay.pad) {
        used_h -= lay.gap;
    }
    if (used_h < lay.pad * 2) used_h = lay.pad * 2;
    if (lay.bounds.h > 0 && used_h > lay.bounds.h) {
        used_h = lay.bounds.h;
    }

    if (used_h > 0) {
        kbit_draw_vline(&ui->canvas, lay.bounds.x, lay.bounds.y, used_h,
                        ui->theme.hairline, sc);
        kbit_draw_hline(&ui->canvas, lay.bounds.x, lay.bounds.y + used_h - sc,
                        lay.bounds.w, ui->theme.hairline, sc);
    }

    kbit_layout_t *parent = kbit_ui_cur_layout(ui);
    if (parent && parent->dir == 0) {
        parent->cur_y = lay.bounds.y + used_h + parent->gap;
    }
}
