#include "kbit_ui_internal.h"

#include <math.h>
#include <stdio.h>
#include <string.h>

/* Standard immediate-mode UI widgets and CSD titlebar. */

static struct {
    const kbit_ui_t *owner;
    uint32_t         owner_gen;
    char             id[KBIT_UI_ID_MAX];
    int64_t          next_ms;
} g_stepper_rep;

static void ui_schedule_timer(kbit_ui_t *ui, int64_t rem_ms) {
    int hint = (rem_ms > 0) ? (rem_ms > 1000 ? 1000 : (int)rem_ms) : 1;
    if (ui->next_timer_ms <= 0 || hint < ui->next_timer_ms) ui->next_timer_ms = hint;
}

static void label_impl(kbit_ui_t *ui, const char *id, const char *text, uint32_t color, bool centered) {
    if (!ui) return;
    if (!text) text = "";
    int sc = ui->canvas.scale, tw = kbit_font_text_width(text, sc), th = KBIT_FONT_H * sc;
    kbit_layout_t *lay = kbit_ui_cur_layout(ui);
    int aw = lay ? (lay->bounds.x + lay->bounds.w - lay->pad - lay->cur_x) : tw;
    int rw = (lay && lay->dir == 0) ? aw : (tw < aw ? tw : aw);
    kbit_rect_t r = kbit_alloc_rect(ui, rw > 0 ? rw : 0, th);
    int dx = (centered && tw < r.w) ? (r.x + (r.w - tw) / 2) : r.x;
    kbit_draw_text_clipped(&ui->canvas, dx, r.y, r.w, text, color ? color : ui->theme.text_pri);
    int idx = kbit_ui_add_node(ui, id, text, KBIT_W_LABEL, r, false);
    if (idx >= 0) ui->nodes[idx].clipped_label = (tw > r.w && r.w > 0);
}

void kbit_label(kbit_ui_t *ui, const char *id, const char *text, uint32_t color) { label_impl(ui, id, text, color, false); }
void kbit_label_centered(kbit_ui_t *ui, const char *id, const char *text, uint32_t color) { label_impl(ui, id, text, color, true); }

bool kbit_badge(kbit_ui_t *ui, const char *id, const char *text,
                uint32_t fg, uint32_t bg, uint32_t bdr, bool clickable) {
    if (!ui) return false;
    if (!text) text = "";
    int sc = ui->canvas.scale, px = kbit_ui_sc_px(ui, 7), py = kbit_ui_sc_px(ui, 2);
    int tw = kbit_font_text_width(text, sc);
    kbit_rect_t r = kbit_alloc_rect(ui, tw + px * 2, KBIT_FONT_H * sc + py * 2);
    kbit_ui_act_t a = kbit_ui_interact(ui, id, text, KBIT_W_BADGE, r, clickable, true, true);
    kbit_draw_rect(&ui->canvas, r, a.hovered ? ui->theme.pill_hover : (bg ? bg : ui->theme.pill_bg));
    kbit_draw_rect_outline(&ui->canvas, r, a.focused ? ui->theme.accent : (bdr ? bdr : ui->theme.pill_bdr), sc);
    kbit_draw_text_clipped(&ui->canvas, r.x + px, r.y + py, r.w - px * 2, text, fg ? fg : ui->theme.text_pri);
    if (a.node_idx >= 0) ui->nodes[a.node_idx].clipped_label = (tw > r.w - px * 2);
    return a.activated;
}

bool kbit_button(kbit_ui_t *ui, const char *id, const char *label, kbit_btn_style_t style) {
    if (!ui) return false;
    if (!label) label = "";
    int sc = ui->canvas.scale, px = kbit_ui_sc_px(ui, 10), py = kbit_ui_sc_px(ui, 4);
    int tw = kbit_font_text_width(label, sc);
    kbit_rect_t r = kbit_alloc_rect(ui, tw + px * 2, KBIT_FONT_H * sc + py * 2);
    bool dis = (style == KBIT_BTN_DISABLED);
    kbit_ui_act_t a = kbit_ui_interact(ui, id, label, KBIT_W_BUTTON, r, !dis, true, true);

    uint32_t bg = ui->theme.pill_bg, fg = ui->theme.text_pri, bdr = ui->theme.pill_bdr;
    if (dis) { bg = ui->theme.btn_dis_bg; fg = ui->theme.btn_dis_fg; bdr = ui->theme.hairline; }
    else if (style == KBIT_BTN_PRIMARY || style == KBIT_BTN_ACTIVE) { bg = bdr = a.hovered ? 0xFFFFFFu : ui->theme.pill_act_bg; fg = ui->theme.pill_act_fg; }
    else if (style == KBIT_BTN_DANGER) { bg = a.hovered ? 0x2B1111u : ui->theme.red_bg; fg = ui->theme.red; bdr = ui->theme.red_bdr; }
    else if (style == KBIT_BTN_GHOST) { bg = a.hovered ? ui->theme.hover_bg : ui->theme.bg; bdr = a.hovered ? ui->theme.pill_bdr : bg; }
    else if (a.hovered) bg = ui->theme.pill_hover;
    if (a.focused) bdr = ui->theme.accent;

    kbit_draw_rect(&ui->canvas, r, bg);
    kbit_draw_rect_outline(&ui->canvas, r, bdr, sc);
    kbit_draw_text_clipped(&ui->canvas, r.x + px, r.y + py, r.w - px * 2, label, fg);
    if (a.node_idx >= 0) {
        ui->nodes[a.node_idx].disabled = dis;
        ui->nodes[a.node_idx].clipped_label = (tw > r.w - px * 2);
    }
    return a.activated;
}

static bool choice_control(kbit_ui_t *ui, const char *id, const char *label,
                           kbit_widget_kind_t kind, int cw_log,
                           bool *on_io, int *radio_io, int radio_opt) {
    if (!ui || (kind == KBIT_W_RADIO ? !radio_io : !on_io)) return false;
    if (!label) label = "";
    int sc = ui->canvas.scale, cw = kbit_ui_sc_px(ui, cw_log), gap = kbit_ui_sc_px(ui, 8);
    int tw = kbit_font_text_width(label, sc);
    kbit_rect_t r = kbit_alloc_rect(ui, cw + (tw > 0 ? gap + tw : 0),
                                    KBIT_FONT_H * sc + kbit_ui_sc_px(ui, 4));
    kbit_ui_act_t a = kbit_ui_interact(ui, id, label, kind, r, true, true, true);
    bool on = (kind == KBIT_W_RADIO) ? (*radio_io == radio_opt) : *on_io, changed = false;
    if (a.activated) {
        if (kind == KBIT_W_RADIO) { if (!on) { *radio_io = radio_opt; on = changed = true; } }
        else { *on_io = on = !*on_io; changed = true; }
    }

    if (kind == KBIT_W_TOGGLE) {
        int sh = kbit_ui_sc_px(ui, 16);
        kbit_rect_t trk = { r.x, r.y + (r.h - sh) / 2, cw, sh };
        kbit_draw_rect(&ui->canvas, trk, on ? ui->theme.green_bg : ui->theme.pill_bg);
        kbit_draw_rect_outline(&ui->canvas, trk, a.focused ? ui->theme.accent : (on ? ui->theme.green : ui->theme.pill_bdr), sc);
        int kb = sh - sc * 4;
        if (kb < sc * 2) kb = sc * 2;
        kbit_draw_rect(&ui->canvas, (kbit_rect_t){ on ? trk.x + trk.w - kb - sc * 2 : trk.x + sc * 2, trk.y + sc * 2, kb, kb },
                       on ? ui->theme.green : ui->theme.text_sec);
    } else if (kind == KBIT_W_CHECKBOX) {
        kbit_rect_t b = { r.x, r.y + (r.h - cw) / 2, cw, cw };
        kbit_draw_rect(&ui->canvas, b, on ? ui->theme.pill_act_bg : ui->theme.input_bg);
        kbit_draw_rect_outline(&ui->canvas, b, a.focused ? ui->theme.accent : (on ? ui->theme.pill_act_bg : ui->theme.input_bdr), sc);
        if (on) kbit_draw_rect(&ui->canvas, (kbit_rect_t){ b.x + sc * 3, b.y + sc * 3, cw - sc * 6, cw - sc * 6 }, ui->theme.pill_act_fg);
    } else {
        int rad = cw / 2, cx = r.x + rad, cy = r.y + r.h / 2;
        kbit_draw_circle(&ui->canvas, cx, cy, rad, a.focused ? ui->theme.accent : (on ? ui->theme.pill_act_bg : ui->theme.input_bdr));
        kbit_draw_circle(&ui->canvas, cx, cy, rad - sc, ui->theme.input_bg);
        if (on) kbit_draw_circle(&ui->canvas, cx, cy, rad - sc * 3 > 1 ? rad - sc * 3 : 1, ui->theme.pill_act_bg);
    }

    if (tw > 0) kbit_draw_text(&ui->canvas, r.x + cw + gap, r.y + (r.h - KBIT_FONT_H * sc) / 2,
                               label, a.hovered ? ui->theme.accent : ui->theme.text_pri);
    if (a.node_idx >= 0) {
        ui->nodes[a.node_idx].active = on;
        if (kind == KBIT_W_RADIO) snprintf(ui->nodes[a.node_idx].value, sizeof(ui->nodes[a.node_idx].value), "%d", radio_opt);
        else kbit_ui_copy_str(ui->nodes[a.node_idx].value, sizeof(ui->nodes[a.node_idx].value), on ? "true" : "false");
    }
    return changed;
}

bool kbit_toggle(kbit_ui_t *ui, const char *id, const char *l, bool *v) { return choice_control(ui, id, l, KBIT_W_TOGGLE, 30, v, NULL, 0); }
bool kbit_checkbox(kbit_ui_t *ui, const char *id, const char *l, bool *v) { return choice_control(ui, id, l, KBIT_W_CHECKBOX, 14, v, NULL, 0); }
bool kbit_radio(kbit_ui_t *ui, const char *id, const char *l, int *v, int opt) { return choice_control(ui, id, l, KBIT_W_RADIO, 14, NULL, v, opt); }

static bool draw_choice_strip(kbit_ui_t *ui, const char *id, const char *const *labels,
                              int count, int *active_idx, bool is_tabs) {
    if (!ui || !labels || count <= 0 || !active_idx) return false;
    int sc = ui->canvas.scale, px = kbit_ui_sc_px(ui, 10), py = kbit_ui_sc_px(ui, 4);
    int gap = kbit_ui_sc_px(ui, is_tabs ? 2 : 6), h = KBIT_FONT_H * sc + py * 2, total_w = 0;
    for (int i = 0; i < count; i++) {
        total_w += kbit_font_text_width(labels[i] ? labels[i] : "", sc) + px * 2 + (i + 1 < count ? gap : 0);
    }
    kbit_rect_t strip = kbit_alloc_rect(ui, total_w, h);
    const char *base = (id && *id) ? id : (is_tabs ? "tab" : "pill");
    int cx = strip.x;
    bool changed = false;

    for (int i = 0; i < count; i++) {
        const char *lbl = labels[i] ? labels[i] : "";
        int bw = kbit_font_text_width(lbl, sc) + px * 2;
        kbit_rect_t r = { cx, strip.y, bw, h };
        cx += bw + gap;

        char iid[KBIT_UI_ID_MAX];
        snprintf(iid, sizeof(iid), "%s_%d", base, i);
        kbit_ui_act_t a = kbit_ui_interact(ui, iid, lbl, is_tabs ? KBIT_W_TAB : KBIT_W_PILL, r, true, true, true);
        if (a.activated && *active_idx != i) { *active_idx = i; changed = true; }
        if (a.focused && ui->has_key) {
            int dir = (ui->key_sym == KBIT_KEY_RIGHT && i + 1 < count) ? 1
                    : (ui->key_sym == KBIT_KEY_LEFT && i > 0) ? -1 : 0;
            if (dir) {
                *active_idx = i + dir; changed = true;
                char nid[KBIT_UI_ID_MAX];
                snprintf(nid, sizeof(nid), "%s_%d", base, i + dir);
                kbit_ui_set_focus_id(ui, nid);
                ui->has_key = false; ui->key_consumed = true;
            }
        }
        bool sel = (*active_idx == i);
        if (is_tabs) {
            kbit_draw_rect(&ui->canvas, r, sel ? ui->theme.row_sel : (a.hovered ? ui->theme.hover_bg : ui->theme.bar_bg));
            if (sel) kbit_draw_hline(&ui->canvas, r.x, r.y + r.h - sc * 2, r.w, ui->theme.accent, sc * 2);
            else if (a.focused) kbit_draw_rect_outline(&ui->canvas, r, ui->theme.accent, sc);
            kbit_draw_text(&ui->canvas, r.x + px, r.y + py, lbl, sel ? ui->theme.accent : (a.hovered ? ui->theme.text_pri : ui->theme.text_sec));
        } else {
            kbit_draw_rect(&ui->canvas, r, sel ? ui->theme.pill_act_bg : (a.hovered ? ui->theme.pill_hover : ui->theme.pill_bg));
            kbit_draw_rect_outline(&ui->canvas, r, a.focused ? ui->theme.accent : (sel ? ui->theme.pill_act_bg : ui->theme.pill_bdr), sc);
            kbit_draw_text(&ui->canvas, r.x + px, r.y + py, lbl, sel ? ui->theme.pill_act_fg : ui->theme.text_pri);
        }
        if (a.node_idx >= 0) ui->nodes[a.node_idx].active = sel;
    }
    return changed;
}

bool kbit_tabs(kbit_ui_t *ui, const char *id, const char *const *l, int n, int *a) { return draw_choice_strip(ui, id, l, n, a, true); }
bool kbit_pills(kbit_ui_t *ui, const char *id, const char *const *l, int n, int *a) { return draw_choice_strip(ui, id, l, n, a, false); }

bool kbit_select(kbit_ui_t *ui, const char *id, const char *label,
                 const char *const *options, int count, int *idx) {
    if (!ui || !options || count <= 0 || !idx) return false;
    if (*idx < 0) *idx = 0;
    if (*idx >= count) *idx = count - 1;
    int sc = ui->canvas.scale, px = kbit_ui_sc_px(ui, 10), py = kbit_ui_sc_px(ui, 4), max_ow = 0;
    for (int i = 0; i < count; i++) {
        int ow = kbit_font_text_width(options[i] ? options[i] : "", sc);
        if (ow > max_ow) max_ow = ow;
    }
    kbit_rect_t box;
    kbit_ui_alloc_labeled_ctrl(ui, label, max_ow + KBIT_FONT_W * sc * 4 + px * 2,
                               KBIT_FONT_H * sc + py * 2, NULL, &box);
    kbit_ui_act_t a = kbit_ui_interact(ui, id, label ? label : "", KBIT_W_SELECT, box, true, true, true);
    bool changed = false;
    if (a.activated) { *idx = (*idx + 1) % count; changed = true; }
    else if (a.focused && ui->has_key && (ui->key_sym == KBIT_KEY_RIGHT || ui->key_sym == KBIT_KEY_LEFT)) {
        *idx = (ui->key_sym == KBIT_KEY_RIGHT) ? ((*idx + 1) % count) : ((*idx - 1 + count) % count);
        changed = true; ui->has_key = false; ui->key_consumed = true;
    }

    const char *cur = options[*idx] ? options[*idx] : "";
    kbit_draw_rect(&ui->canvas, box, a.hovered ? ui->theme.pill_hover : ui->theme.pill_bg);
    kbit_draw_rect_outline(&ui->canvas, box, a.focused ? ui->theme.accent : ui->theme.pill_bdr, sc);
    int ty = box.y + (box.h - KBIT_FONT_H * sc) / 2, rx = box.x + box.w - px - KBIT_FONT_W * sc;
    kbit_draw_text(&ui->canvas, box.x + px, ty, "<", ui->theme.text_sec);
    kbit_draw_text(&ui->canvas, rx, ty, ">", ui->theme.text_sec);
    int ox0 = box.x + px + KBIT_FONT_W * sc * 2, ow = rx - ox0 - KBIT_FONT_W * sc;
    int tw = kbit_font_text_width(cur, sc);
    if (ow > 0) kbit_draw_text_clipped(&ui->canvas, tw < ow ? ox0 + (ow - tw) / 2 : ox0, ty, ow, cur, ui->theme.text_pri);
    if (a.node_idx >= 0) {
        ui->nodes[a.node_idx].active = changed;
        ui->nodes[a.node_idx].clipped_label = (ow > 0 && tw > ow);
        kbit_ui_copy_str(ui->nodes[a.node_idx].value, sizeof(ui->nodes[a.node_idx].value), cur);
    }
    return changed;
}

bool kbit_kv_row(kbit_ui_t *ui, const char *id, const char *key,
                 const char *val, uint32_t val_color, bool clickable) {
    if (!ui) return false;
    if (!key) key = "";
    if (!val) val = "";
    int sc = ui->canvas.scale, px = kbit_ui_sc_px(ui, 8);
    kbit_rect_t r = kbit_alloc_rect(ui, 0, KBIT_FONT_H * sc + kbit_ui_sc_px(ui, 8));
    kbit_ui_act_t a = kbit_ui_interact(ui, id, key, KBIT_W_KV_ROW, r, clickable, true, true);
    if (a.hovered) kbit_draw_rect(&ui->canvas, r, ui->theme.row_hover);
    if (a.focused) kbit_draw_rect_outline(&ui->canvas, r, ui->theme.accent, sc);
    kbit_draw_hline(&ui->canvas, r.x, r.y + r.h - sc, r.w, ui->theme.row_sep, sc);

    int ty = r.y + (r.h - KBIT_FONT_H * sc) / 2, iw = r.w - px * 2, gap = kbit_ui_sc_px(ui, 12);
    int kw = kbit_font_text_width(key, sc), vw = kbit_font_text_width(val, sc);
    int mvw = iw > gap ? iw - gap : iw, uvw = vw < mvw ? vw : mvw, mkw = iw - uvw - gap;
    if (mkw < iw / 3 && kw > 0) { mkw = iw / 3; uvw = iw - mkw - gap; if (uvw < 0) uvw = 0; }
    if (mkw > 0 && key[0]) kbit_draw_text_clipped(&ui->canvas, r.x + px, ty, mkw, key, a.hovered ? ui->theme.text_pri : ui->theme.text_sec);
    if (uvw > 0 && val[0]) kbit_draw_text_clipped(&ui->canvas, r.x + r.w - px - (vw < uvw ? vw : uvw), ty, uvw, val, val_color ? val_color : ui->theme.text_pri);
    if (a.node_idx >= 0) {
        ui->nodes[a.node_idx].clipped_label = (mkw > 0 && kw > mkw);
        kbit_ui_copy_str(ui->nodes[a.node_idx].value, sizeof(ui->nodes[a.node_idx].value), val);
    }
    return a.activated;
}

static bool slider_core(kbit_ui_t *ui, const char *id, const char *label,
                        float *norm, const char *val_text, int width_log,
                        float step_norm, int *out_idx) {
    int sc = ui->canvas.scale, trk_h = kbit_ui_sc_px(ui, 18);
    int lbl_h = (label && *label) ? (KBIT_FONT_H * sc + kbit_ui_sc_px(ui, 4)) : 0;
    kbit_rect_t r = kbit_alloc_rect(ui, kbit_ui_sc_px(ui, width_log > 0 ? width_log : 180), lbl_h + trk_h);
    kbit_rect_t thit = { r.x, r.y + lbl_h, r.w, trk_h };
    int idx = kbit_ui_add_node(ui, id, label ? label : "", KBIT_W_SLIDER, thit, true);
    if (out_idx) *out_idx = idx;
    const char *nid = (idx >= 0) ? ui->nodes[idx].id : "";
    bool hov = kbit_ui_hit_visible(ui, thit);
    bool drag = ui->active_id[0] && nid[0] && strcmp(ui->active_id, nid) == 0 && ui->mouse_down;
    bool foc = kbit_ui_is_focused(ui, nid), changed = false;

    if (hov || drag) ui->cursor = KBIT_CURSOR_EW_RESIZE;
    if (hov && ui->mouse_pressed) {
        kbit_ui_copy_str(ui->active_id, sizeof(ui->active_id), nid);
        kbit_ui_set_focus_id(ui, nid);
        drag = foc = true;
    }
    if (drag && thit.w > 1) {
        float nf = (float)(ui->mouse_x - thit.x) / (float)(thit.w - 1);
        nf = nf < 0.0f ? 0.0f : (nf > 1.0f ? 1.0f : nf);
        if (fabsf(nf - *norm) > 1e-6f) { *norm = nf; changed = true; }
    } else if (foc && ui->has_key) {
        float d = (ui->key_sym == KBIT_KEY_LEFT) ? -step_norm : (ui->key_sym == KBIT_KEY_RIGHT) ? step_norm
                : (ui->key_sym == KBIT_KEY_HOME) ? -(*norm) : (ui->key_sym == KBIT_KEY_END) ? 1.0f - (*norm) : 0.0f;
        if (d != 0.0f) {
            float nf = *norm + d;
            nf = nf < 0.0f ? 0.0f : (nf > 1.0f ? 1.0f : nf);
            if (fabsf(nf - *norm) > 1e-6f) { *norm = nf; changed = true; }
            ui->has_key = false; ui->key_consumed = true;
        }
    }

    if (lbl_h > 0) {
        int vw = kbit_font_text_width(val_text, sc);
        kbit_draw_text_clipped(&ui->canvas, r.x, r.y, r.w - vw - kbit_ui_sc_px(ui, 6), label, ui->theme.text_pri);
        kbit_draw_text(&ui->canvas, r.x + r.w - vw, r.y, val_text, ui->theme.text_sec);
    }
    int bh = kbit_ui_sc_px(ui, 6), tw = kbit_ui_sc_px(ui, 8), th = kbit_ui_sc_px(ui, 14);
    kbit_draw_progress(&ui->canvas, (kbit_rect_t){ thit.x, thit.y + (thit.h - bh) / 2, thit.w, bh },
                       *norm, ui->theme.track_bg, (hov || drag) ? ui->theme.accent : ui->theme.prog_run);
    kbit_draw_rect(&ui->canvas, (kbit_rect_t){ thit.x + (int)((float)(thit.w - tw) * (*norm) + 0.5f),
                                               thit.y + (thit.h - th) / 2, tw, th },
                   (drag || foc) ? ui->theme.accent : ui->theme.pill_act_bg);
    if (foc) kbit_draw_rect_outline(&ui->canvas, thit, ui->theme.input_focus, sc);
    if (idx >= 0) {
        ui->nodes[idx].hovered = hov; ui->nodes[idx].focused = foc; ui->nodes[idx].active = drag;
        kbit_ui_copy_str(ui->nodes[idx].value, sizeof(ui->nodes[idx].value), val_text);
    }
    return changed;
}

bool kbit_slider_f(kbit_ui_t *ui, const char *id, const char *label,
                   float *val, float min_v, float max_v, int width_log) {
    if (!ui || !val || !isfinite(min_v) || !isfinite(max_v) || max_v <= min_v) return false;
    if (!isfinite(*val) || *val < min_v) *val = min_v;
    if (*val > max_v) *val = max_v;
    double span = (double)max_v - (double)min_v;
    float norm = (float)(((double)*val - (double)min_v) / span);
    char vbuf[32];
    snprintf(vbuf, sizeof(vbuf), "%.2f", (double)*val);
    int nidx = -1;
    if (!slider_core(ui, id, label, &norm, vbuf, width_log, 0.05f, &nidx)) return false;
    double nv = (double)min_v + (double)norm * span;
    *val = (float)(nv < (double)min_v ? (double)min_v : (nv > (double)max_v ? (double)max_v : nv));
    if (nidx >= 0) snprintf(ui->nodes[nidx].value, sizeof(ui->nodes[nidx].value), "%.2f", (double)*val);
    return true;
}

bool kbit_slider_i(kbit_ui_t *ui, const char *id, const char *label,
                   int *val, int min_v, int max_v, int width_log) {
    if (!ui || !val || max_v <= min_v) return false;
    if (*val < min_v) *val = min_v;
    if (*val > max_v) *val = max_v;
    double span = (double)((int64_t)max_v - (int64_t)min_v);
    float norm = (float)((double)((int64_t)*val - (int64_t)min_v) / span);
    char vbuf[32];
    snprintf(vbuf, sizeof(vbuf), "%d", *val);
    int nidx = -1;
    if (!slider_core(ui, id, label, &norm, vbuf, width_log, (float)(1.0 / span), &nidx)) return false;
    int64_t nv = (int64_t)min_v + (int64_t)((double)norm * span + 0.5);
    if (nv < min_v) nv = min_v;
    if (nv > max_v) nv = max_v;
    bool actually = ((int)nv != *val);
    *val = (int)nv;
    if (nidx >= 0) snprintf(ui->nodes[nidx].value, sizeof(ui->nodes[nidx].value), "%d", *val);
    return actually;
}

void kbit_progress(kbit_ui_t *ui, const char *id, float frac, int height_log,
                   uint32_t fill_rgb, const char *label) {
    if (!ui) return;
    int sc = ui->canvas.scale, bh = kbit_ui_sc_px(ui, height_log > 0 ? height_log : 6);
    int lh = (label && *label) ? (KBIT_FONT_H * sc + kbit_ui_sc_px(ui, 3)) : 0;
    kbit_rect_t r = kbit_alloc_rect(ui, 0, lh + bh);
    if (lh > 0) kbit_draw_text_clipped(&ui->canvas, r.x, r.y, r.w, label, ui->theme.text_sec);
    kbit_rect_t bar = { r.x, r.y + lh, r.w, bh };
    kbit_draw_progress(&ui->canvas, bar, frac, ui->theme.track_bg, fill_rgb ? fill_rgb : ui->theme.prog_run);
    int idx = kbit_ui_add_node(ui, id, label ? label : "", KBIT_W_PROGRESS, bar, false);
    if (idx >= 0) {
        float cl = (!isfinite(frac) || frac < 0.0f) ? 0.0f : (frac > 1.0f ? 1.0f : frac);
        snprintf(ui->nodes[idx].value, sizeof(ui->nodes[idx].value), "%.0f%%", (double)(cl * 100.0f));
    }
}

kbit_csd_action_t kbit_csd_titlebar(kbit_ui_t *ui, const char *title, bool maximized) {
    if (!ui) return KBIT_CSD_NONE;
    int sc = ui->canvas.scale;
    kbit_rect_t bar = kbit_alloc_rect(ui, 0, kbit_ui_sc_px(ui, 28));
    kbit_draw_rect(&ui->canvas, bar, ui->theme.bar_bg);
    kbit_draw_hline(&ui->canvas, bar.x, bar.y + bar.h - sc, bar.w, ui->theme.hairline, sc);

    int bw = kbit_ui_sc_px(ui, 28), bh = bar.h - sc, ty = bar.y + (bh - KBIT_FONT_H * sc) / 2;
    kbit_rect_t rc = { bar.x + bar.w - bw, bar.y, bw, bh };
    kbit_rect_t rx = { rc.x - bw, bar.y, bw, bh }, rm = { rx.x - bw, bar.y, bw, bh };
    kbit_rect_t rd = { bar.x, bar.y, rm.x - bar.x, bh };
    kbit_draw_text_clipped(&ui->canvas, bar.x + kbit_ui_sc_px(ui, 10), ty,
                           rd.w - kbit_ui_sc_px(ui, 16), title ? title : "", ui->theme.text_pri);

    bool hc = kbit_ui_hit_visible(ui, rc), hx = kbit_ui_hit_visible(ui, rx);
    bool hm = kbit_ui_hit_visible(ui, rm), hd = kbit_ui_hit_visible(ui, rd);
    const char *ml = maximized ? "=" : "+";
    kbit_draw_rect(&ui->canvas, rm, hm ? ui->theme.hover_bg : ui->theme.bar_bg);
    kbit_draw_text(&ui->canvas, rm.x + (bw - KBIT_FONT_W * sc) / 2, ty, "-", ui->theme.text_pri);
    kbit_draw_rect(&ui->canvas, rx, hx ? ui->theme.hover_bg : ui->theme.bar_bg);
    kbit_draw_text(&ui->canvas, rx.x + (bw - KBIT_FONT_W * sc) / 2, ty, ml, ui->theme.text_pri);
    kbit_draw_rect(&ui->canvas, rc, hc ? ui->theme.red_bg : ui->theme.bar_bg);
    kbit_draw_text(&ui->canvas, rc.x + (bw - KBIT_FONT_W * sc) / 2, ty, "x", hc ? ui->theme.red : ui->theme.text_pri);

    if (hc || hx || hm) ui->cursor = KBIT_CURSOR_POINTER;
    (void)kbit_ui_add_node(ui, "_csd_min", "-", KBIT_W_BUTTON, rm, true);
    (void)kbit_ui_add_node(ui, "_csd_max", ml, KBIT_W_BUTTON, rx, true);
    (void)kbit_ui_add_node(ui, "_csd_close", "x", KBIT_W_BUTTON, rc, true);
    if (!ui->mouse_pressed) return KBIT_CSD_NONE;
    return hc ? KBIT_CSD_CLOSE : hx ? KBIT_CSD_MAXIMIZE : hm ? KBIT_CSD_MINIMIZE : hd ? KBIT_CSD_MOVE : KBIT_CSD_NONE;
}

static void draw_stepper_btn(kbit_ui_t *ui, kbit_rect_t r, const char *sym,
                             bool en, bool hov, int ty) {
    int sc = ui->canvas.scale;
    kbit_draw_rect(&ui->canvas, r, !en ? ui->theme.btn_dis_bg : (hov ? ui->theme.pill_hover : ui->theme.pill_bg));
    kbit_draw_rect_outline(&ui->canvas, r, en ? ui->theme.pill_bdr : ui->theme.hairline, sc);
    kbit_draw_text(&ui->canvas, r.x + (r.w - KBIT_FONT_W * sc) / 2, ty, sym,
                   en ? ui->theme.text_pri : ui->theme.btn_dis_fg);
}

bool kbit_stepper_i(kbit_ui_t *ui, const char *id, const char *label,
                    int *val, int min_v, int max_v, int step) {
    if (!ui || !val || max_v < min_v) return false;
    if (step <= 0) step = 1;
    if (*val < min_v) *val = min_v;
    if (*val > max_v) *val = max_v;
    int old_val = *val, sc = ui->canvas.scale;
    int px = kbit_ui_sc_px(ui, 8), h = KBIT_FONT_H * sc + kbit_ui_sc_px(ui, 8), btn_w = h;

    char min_s[32], max_s[32], cur_s[32];
    snprintf(min_s, sizeof(min_s), "%d", min_v);
    snprintf(max_s, sizeof(max_s), "%d", max_v);
    int w1 = kbit_font_text_width(min_s, sc), w2 = kbit_font_text_width(max_s, sc);
    int vi = w1 > w2 ? w1 : w2;
    if (vi < KBIT_FONT_W * sc * 4) vi = KBIT_FONT_W * sc * 4;
    int val_w = vi + px * 2, ctrl_w = btn_w * 2 + val_w;
    kbit_rect_t ctrl;
    kbit_ui_alloc_labeled_ctrl(ui, label, ctrl_w, h, NULL, &ctrl);
    if (ctrl.w < ctrl_w) {
        btn_w = ctrl.w / 3;
        if (btn_w > h) btn_w = h;
        val_w = ctrl.w > btn_w * 2 ? ctrl.w - btn_w * 2 : 0;
    }

    kbit_rect_t r_dec = { ctrl.x, ctrl.y, btn_w, ctrl.h };
    kbit_rect_t r_val = { ctrl.x + btn_w, ctrl.y, val_w, ctrl.h };
    kbit_rect_t r_inc = { r_val.x + val_w, ctrl.y, ctrl.w - btn_w - val_w, ctrl.h };

    int nidx = kbit_ui_add_node(ui, id, label ? label : "", KBIT_W_STEPPER, ctrl, true);
    const char *nid = (nidx >= 0) ? ui->nodes[nidx].id : "";
    bool foc = kbit_ui_is_focused(ui, nid), can_dec = (*val > min_v), can_inc = (*val < max_v);
    bool hov_ctrl = kbit_ui_hit_visible(ui, ctrl);
    bool hov_dec = can_dec && kbit_ui_hit_visible(ui, r_dec);
    bool hov_inc = can_inc && kbit_ui_hit_visible(ui, r_inc);
    if (hov_dec || hov_inc) ui->cursor = KBIT_CURSOR_POINTER;

    char dec_id[KBIT_UI_ID_MAX], inc_id[KBIT_UI_ID_MAX];
    snprintf(dec_id, sizeof(dec_id), "%.58s:dec", nid);
    snprintf(inc_id, sizeof(inc_id), "%.58s:inc", nid);

    int64_t next_v = *val;
    bool owned = (g_stepper_rep.owner == ui && g_stepper_rep.owner_gen == ui->ui_gen);
    if (ui->mouse_pressed && hov_ctrl) {
        kbit_ui_set_focus_id(ui, nid); foc = true;
        if (hov_dec || hov_inc) {
            const char *aid = hov_dec ? dec_id : inc_id;
            next_v += hov_dec ? -(int64_t)step : (int64_t)step;
            kbit_ui_copy_str(ui->active_id, sizeof(ui->active_id), aid);
            g_stepper_rep.owner = ui; g_stepper_rep.owner_gen = ui->ui_gen;
            kbit_ui_copy_str(g_stepper_rep.id, sizeof(g_stepper_rep.id), aid);
            g_stepper_rep.next_ms = ui->now_ms + 400;
            ui_schedule_timer(ui, 400);
        }
    } else if (ui->mouse_down && ui->active_id[0] && owned) {
        int dir = (can_dec && hov_dec && !strcmp(ui->active_id, dec_id) && !strcmp(g_stepper_rep.id, dec_id)) ? -1
                : (can_inc && hov_inc && !strcmp(ui->active_id, inc_id) && !strcmp(g_stepper_rep.id, inc_id)) ? 1 : 0;
        if (dir) {
            if (ui->now_ms >= g_stepper_rep.next_ms) {
                next_v += (int64_t)dir * step;
                g_stepper_rep.next_ms = ui->now_ms + 80;
                ui->wants_redraw = true;
            }
            ui_schedule_timer(ui, g_stepper_rep.next_ms - ui->now_ms);
        }
    } else if (ui->mouse_released && owned && (!strcmp(g_stepper_rep.id, dec_id) || !strcmp(g_stepper_rep.id, inc_id))) {
        g_stepper_rep.id[0] = '\0'; g_stepper_rep.next_ms = 0;
    }

    if (foc && ui->has_key) {
        uint32_t k = ui->key_sym;
        bool ok = true;
        if (k == KBIT_KEY_LEFT || k == KBIT_KEY_DOWN || k == '-') next_v -= step;
        else if (k == KBIT_KEY_RIGHT || k == KBIT_KEY_UP || k == '+') next_v += step;
        else if (k == KBIT_KEY_HOME) next_v = min_v;
        else if (k == KBIT_KEY_END) next_v = max_v;
        else ok = false;
        if (ok) { ui->has_key = false; ui->key_consumed = true; }
    }

    *val = (int)(next_v < min_v ? min_v : (next_v > max_v ? max_v : next_v));
    bool changed = (*val != old_val);
    snprintf(cur_s, sizeof(cur_s), "%d", *val);
    int ty = ctrl.y + (ctrl.h - KBIT_FONT_H * sc) / 2;

    kbit_draw_rect(&ui->canvas, r_val, ui->theme.input_bg);
    kbit_draw_hline(&ui->canvas, r_val.x, r_val.y, r_val.w, ui->theme.pill_bdr, sc);
    kbit_draw_hline(&ui->canvas, r_val.x, r_val.y + r_val.h - sc, r_val.w, ui->theme.pill_bdr, sc);
    int vtw = kbit_font_text_width(cur_s, sc);
    kbit_draw_text_clipped(&ui->canvas, vtw < r_val.w ? r_val.x + (r_val.w - vtw) / 2 : r_val.x,
                           ty, r_val.w, cur_s, ui->theme.text_pri);
    draw_stepper_btn(ui, r_dec, "-", *val > min_v, hov_dec, ty);
    draw_stepper_btn(ui, r_inc, "+", *val < max_v, hov_inc, ty);
    if (foc) kbit_draw_focus_ring(&ui->canvas, ctrl, ui->theme.accent);
    if (nidx >= 0) {
        ui->nodes[nidx].hovered = hov_ctrl; ui->nodes[nidx].focused = foc; ui->nodes[nidx].active = changed;
        kbit_ui_copy_str(ui->nodes[nidx].value, sizeof(ui->nodes[nidx].value), cur_s);
    }
    return changed;
}

bool kbit_chip(kbit_ui_t *ui, const char *id, const char *label,
               bool selected, bool removable, bool *removed_out) {
    if (removed_out) *removed_out = false;
    if (!ui) return false;
    if (!label) label = "";
    int sc = ui->canvas.scale, px = kbit_ui_sc_px(ui, 9), py = kbit_ui_sc_px(ui, 3);
    int tw = kbit_font_text_width(label, sc);
    int cg = removable ? kbit_ui_sc_px(ui, 6) : 0, cw = removable ? (KBIT_FONT_W * sc + kbit_ui_sc_px(ui, 4)) : 0;
    kbit_rect_t r = kbit_alloc_rect(ui, px * 2 + tw + cg + cw, KBIT_FONT_H * sc + py * 2);
    kbit_rect_t rc = { 0, 0, 0, 0 };
    if (removable) {
        int xw = (px + cw > r.w) ? r.w : (px + cw);
        rc = (kbit_rect_t){ r.x + r.w - xw, r.y, xw, r.h };
    }

    int nidx = kbit_ui_add_node(ui, id, label, KBIT_W_CHIP, r, true);
    const char *nid = (nidx >= 0) ? ui->nodes[nidx].id : "";
    bool hov = kbit_ui_hit_visible(ui, r), hc = removable && kbit_ui_hit_visible(ui, rc);
    bool foc = kbit_ui_is_focused(ui, nid), clicked = false;
    if (hov) {
        ui->cursor = KBIT_CURSOR_POINTER;
        if (ui->mouse_pressed) {
            if (hc) { if (removed_out) *removed_out = true; }
            else { clicked = true; kbit_ui_set_focus_id(ui, nid); foc = true; }
        }
    }
    if (foc && ui->has_key) {
        if (kbit_ui_is_enter_key(ui->key_sym) || ui->key_sym == KBIT_KEY_SPACE) {
            clicked = true; ui->has_key = false; ui->key_consumed = true;
        } else if (removable && (ui->key_sym == KBIT_KEY_DELETE || ui->key_sym == KBIT_KEY_BACKSPACE)) {
            if (removed_out) *removed_out = true;
            ui->has_key = false; ui->key_consumed = true;
        }
    }

    bool bh = hov && !hc;
    kbit_draw_rect(&ui->canvas, r, selected ? (bh ? 0xFFFFFFu : ui->theme.pill_act_bg)
                                            : (bh ? ui->theme.pill_hover : ui->theme.pill_bg));
    kbit_draw_rect_outline(&ui->canvas, r, selected ? ui->theme.pill_act_bg : ui->theme.pill_bdr, sc);
    int mlw = r.w - px * 2 - cg - cw, ty = r.y + (r.h - KBIT_FONT_H * sc) / 2;
    if (mlw > 0) kbit_draw_text_clipped(&ui->canvas, r.x + px, ty, mlw, label, selected ? ui->theme.pill_act_fg : ui->theme.text_pri);
    if (removable && rc.w > 0) {
        if (hc) kbit_draw_rect(&ui->canvas, (kbit_rect_t){ rc.x + sc, rc.y + sc, rc.w - sc * 2, rc.h - sc * 2 },
                               selected ? ui->theme.pill_bdr : ui->theme.red_bg);
        kbit_draw_text(&ui->canvas, rc.x + (rc.w - KBIT_FONT_W * sc) / 2, ty, "x",
                       hc ? ui->theme.red : (selected ? ui->theme.pill_act_fg : ui->theme.text_sec));
    }
    if (foc) kbit_draw_focus_ring(&ui->canvas, r, ui->theme.accent);
    if (nidx >= 0) {
        ui->nodes[nidx].hovered = hov; ui->nodes[nidx].focused = foc; ui->nodes[nidx].active = selected || clicked;
        ui->nodes[nidx].clipped_label = (mlw > 0 && tw > mlw);
        kbit_ui_copy_str(ui->nodes[nidx].value, sizeof(ui->nodes[nidx].value), selected ? "selected" : "");
    }
    return clicked;
}

bool kbit_accordion_begin(kbit_ui_t *ui, const char *id, const char *title, bool *open) {
    if (!ui || !open) return false;
    if (!title) title = "";
    int sc = ui->canvas.scale, px = kbit_ui_sc_px(ui, 10);
    kbit_rect_t hdr = kbit_alloc_rect(ui, 0, KBIT_FONT_H * sc + kbit_ui_sc_px(ui, 10));
    kbit_ui_act_t a = kbit_ui_interact(ui, id, title, KBIT_W_ACCORDION, hdr, true, true, true);
    if (a.activated) { *open = !*open; ui->wants_redraw = true; }

    kbit_draw_rect(&ui->canvas, hdr, a.hovered ? ui->theme.row_hover : (*open ? ui->theme.sub_bg : ui->theme.panel_bg));
    kbit_draw_rect_outline(&ui->canvas, hdr, ui->theme.hairline, sc);
    if (a.focused) kbit_draw_focus_ring(&ui->canvas, hdr, ui->theme.accent);

    int ty = hdr.y + (hdr.h - KBIT_FONT_H * sc) / 2, tx = hdr.x + px + KBIT_FONT_W * sc + kbit_ui_sc_px(ui, 8);
    int atw = (hdr.x + hdr.w - px) - tx, tw = kbit_font_text_width(title, sc);
    kbit_draw_text(&ui->canvas, hdr.x + px, ty, *open ? "v" : ">", *open ? ui->theme.accent : ui->theme.text_sec);
    if (atw > 0) kbit_draw_text_clipped(&ui->canvas, tx, ty, atw, title, (a.hovered || *open) ? ui->theme.text_pri : ui->theme.text_sec);
    if (a.node_idx >= 0) {
        ui->nodes[a.node_idx].active = *open;
        ui->nodes[a.node_idx].clipped_label = (atw > 0 && tw > atw);
        kbit_ui_copy_str(ui->nodes[a.node_idx].value, sizeof(ui->nodes[a.node_idx].value), *open ? "open" : "closed");
    }
    if (!*open || ui->stack_depth >= KBIT_UI_MAX_STACK) return false;

    kbit_layout_t *p = kbit_ui_cur_layout(ui);
    int ind = kbit_ui_sc_px(ui, 12), by = hdr.y + hdr.h;
    int bw = hdr.w - ind, ah = p ? ((p->bounds.y + p->bounds.h - p->pad) - by) : 0;
    return kbit_ui_push_layout(ui, (kbit_rect_t){ hdr.x + ind, by, bw > 0 ? bw : 0, ah > 0 ? ah : 0 },
                               kbit_ui_sc_px(ui, 8), kbit_ui_sc_px(ui, 6), 0, p ? p->node_idx : -1) != NULL;
}

void kbit_accordion_end(kbit_ui_t *ui) {
    if (!ui || ui->stack_overflow_depth > 0 || ui->stack_depth <= 1) return;
    int sc = ui->canvas.scale;
    kbit_layout_t lay = ui->stack[ui->stack_depth - 1];
    kbit_ui_pop_layout(ui);
    int uh = (lay.cur_y - lay.bounds.y) + lay.pad - (lay.cur_y > lay.bounds.y + lay.pad ? lay.gap : 0);
    if (uh < lay.pad * 2) uh = lay.pad * 2;
    if (lay.bounds.h > 0 && uh > lay.bounds.h) uh = lay.bounds.h;
    if (uh > 0) {
        kbit_draw_vline(&ui->canvas, lay.bounds.x, lay.bounds.y, uh, ui->theme.hairline, sc);
        kbit_draw_hline(&ui->canvas, lay.bounds.x, lay.bounds.y + uh - sc, lay.bounds.w, ui->theme.hairline, sc);
    }
    kbit_layout_t *p = kbit_ui_cur_layout(ui);
    if (p && p->dir == 0) p->cur_y = lay.bounds.y + uh + p->gap;
}
