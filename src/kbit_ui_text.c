#include "kbit_ui_internal.h"

#include <ctype.h>
#include <limits.h>
#include <stdio.h>
#include <string.h>

/* UTF-8 navigation, text input (with range selection & locked suffix),
 * selectable labels, and word-wrapped multiline selectable text view.
 * Zero heap allocations per frame. */

/* ---- Internal UTF-8 helpers (declared in kbit_ui_internal.h) ---- */

int kbit_ui_utf8_prev_byte(const char *s, int pos) {
    if (!s || pos <= 0) return 0;
    pos--;
    while (pos > 0 && ((unsigned char)s[pos] & 0xC0u) == 0x80u) pos--;
    return pos;
}

int kbit_ui_utf8_next_byte(const char *s, int len, int pos) {
    if (!s || pos >= len) return len > 0 ? len : 0;
    if (pos < 0) pos = 0;
    pos++;
    while (pos < len && ((unsigned char)s[pos] & 0xC0u) == 0x80u) pos++;
    return pos;
}

int kbit_ui_utf8_prev_word(const char *s, int pos) {
    if (!s || pos <= 0) return 0;
    while (pos > 0 && isspace((unsigned char)s[pos - 1])) pos--;
    while (pos > 0 && !isspace((unsigned char)s[pos - 1])) {
        pos = kbit_ui_utf8_prev_byte(s, pos);
    }
    return pos;
}

int kbit_ui_utf8_next_word(const char *s, int len, int pos) {
    if (!s || len <= 0) return 0;
    if (pos < 0) pos = 0;
    while (pos < len && !isspace((unsigned char)s[pos])) {
        pos = kbit_ui_utf8_next_byte(s, len, pos);
    }
    while (pos < len && isspace((unsigned char)s[pos])) pos++;
    return pos;
}

/* ---- Local helpers (zero malloc) ---- */

static inline int ui_layer(const kbit_ui_t *ui) {
    return ui->modal_depth + ui->overlay_depth;
}

static inline int clamp_int(int v, int lo, int hi) {
    if (v < lo) return lo;
    if (v > hi) return hi;
    return v;
}

static int utf8_char_count_upto(const char *s, int byte_pos) {
    if (!s || byte_pos <= 0) return 0;
    int chars = 0;
    const char *p = s;
    const char *end = s + byte_pos;
    while (p < end) {
        uint32_t cp = kbit_utf8_next(&p);
        if (cp == 0) break;
        chars++;
    }
    return chars;
}

static int utf8_byte_for_char(const char *s, int len, int target_chars) {
    if (!s || len <= 0 || target_chars <= 0) return 0;
    int chars = 0;
    const char *p = s;
    const char *end = s + len;
    while (p < end && chars < target_chars) {
        uint32_t cp = kbit_utf8_next(&p);
        if (cp == 0) break;
        chars++;
    }
    return (int)(p - s);
}

static int text_x_for_byte(const char *buf, int len, int byte_pos, int sc, bool password) {
    int bp = clamp_int(byte_pos, 0, len);
    if (password) {
        return utf8_char_count_upto(buf, bp) * KBIT_FONT_W * sc;
    }
    return kbit_font_x_for_byte(buf, bp, sc);
}

static int text_byte_for_x(const char *buf, int len, int target_x, int sc, bool password) {
    if (!buf || len <= 0 || target_x <= 0) return 0;
    if (password) {
        int adv = KBIT_FONT_W * sc;
        if (adv <= 0) return 0;
        int nchars = utf8_char_count_upto(buf, len);
        int ch = (target_x + adv / 2) / adv;
        if (ch < 0) ch = 0;
        if (ch > nchars) ch = nchars;
        return utf8_byte_for_char(buf, len, ch);
    }
    return clamp_int(kbit_font_byte_for_x(buf, target_x, sc), 0, len);
}

static int text_total_w(const char *buf, int len, int sc, bool password) {
    if (!buf || len <= 0) return 0;
    if (password) {
        return utf8_char_count_upto(buf, len) * KBIT_FONT_W * sc;
    }
    return kbit_font_text_width(buf, sc);
}

static int word_char_class(unsigned char ch) {
    if (isspace(ch)) return 0;
    if (isalnum(ch) || ch == '_' || ch >= 0x80u) return 1;
    return 2;
}

static void word_bounds_at(const char *s, int len, int pos, int *out_lo, int *out_hi) {
    if (!s || len <= 0) {
        *out_lo = 0;
        *out_hi = 0;
        return;
    }
    int p = clamp_int(pos, 0, len);
    if (p == len) p = kbit_ui_utf8_prev_byte(s, len);
    int cls = word_char_class((unsigned char)s[p]);
    int lo = p;
    while (lo > 0) {
        int prev = kbit_ui_utf8_prev_byte(s, lo);
        if (word_char_class((unsigned char)s[prev]) != cls) break;
        lo = prev;
    }
    int hi = p;
    while (hi < len) {
        if (word_char_class((unsigned char)s[hi]) != cls) break;
        hi = kbit_ui_utf8_next_byte(s, len, hi);
    }
    *out_lo = lo;
    *out_hi = hi;
}

static bool sel_owns(const kbit_ui_t *ui, const char *nid) {
    return ui->sel_id[0] != '\0' && nid[0] != '\0' && strcmp(ui->sel_id, nid) == 0;
}

static bool sel_get_range(const kbit_ui_t *ui, const char *nid, int len,
                          int *out_lo, int *out_hi) {
    if (!sel_owns(ui, nid)) {
        *out_lo = 0;
        *out_hi = 0;
        return false;
    }
    int a = clamp_int(ui->sel_anchor, 0, len);
    int h = clamp_int(ui->sel_head, 0, len);
    if (a <= h) {
        *out_lo = a;
        *out_hi = h;
    } else {
        *out_lo = h;
        *out_hi = a;
    }
    return *out_lo < *out_hi;
}

static void sel_set(kbit_ui_t *ui, const char *nid, int anchor, int head) {
    kbit_ui_copy_str(ui->sel_id, sizeof(ui->sel_id), nid);
    ui->sel_anchor = anchor;
    ui->sel_head = head;
}

static void sel_clear_if_owner(kbit_ui_t *ui, const char *nid) {
    if (!nid || sel_owns(ui, nid)) {
        ui->sel_id[0] = '\0';
        ui->sel_anchor = 0;
        ui->sel_head = 0;
        ui->text_dragging = false;
        ui->text_select_all = false;
    }
}

static bool copy_slice_to_cb(kbit_clip_write_cb cb, void *user,
                             const char *src, int lo, int hi) {
    if (!cb || !src || hi <= lo) return false;
    char tmp[4096];
    size_t n = (size_t)(hi - lo);
    if (n >= sizeof(tmp)) {
        n = sizeof(tmp) - 1;
        while (n > 0 && (((unsigned char)src[lo + (int)n] & 0xC0u) == 0x80u)) {
            n--;
        }
    }
    memcpy(tmp, src + lo, n);
    tmp[n] = '\0';
    return cb(user, tmp);
}

static void push_primary_slice(kbit_ui_t *ui, const char *src, int lo, int hi) {
    if (ui->primary_write_cb && hi > lo) {
        (void)copy_slice_to_cb(ui->primary_write_cb, ui->primary_user, src, lo, hi);
    }
}

static bool text_insert_utf8(char *buf, size_t cap, int *len, int *caret,
                             const char *src, size_t slen) {
    if (!src || slen == 0 || (size_t)(*len) + 1 >= cap) return false;
    size_t avail = cap - 1 - (size_t)(*len);
    size_t take = slen <= avail ? slen : avail;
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

static void text_delete_range(char *buf, int *len, int lo, int hi, int *caret) {
    int a = clamp_int(lo, 0, *len);
    int b = clamp_int(hi, 0, *len);
    if (b <= a) return;
    memmove(buf + a, buf + b, (size_t)(*len - b + 1));
    *len -= (b - a);
    if (caret) *caret = a;
}

static size_t sanitize_single_line(const char *src, size_t slen, char *dst, size_t cap) {
    if (!src || !dst || cap == 0) return 0;
    while (slen > 0 && (src[slen - 1] == '\n' || src[slen - 1] == '\r')) {
        slen--;
    }
    size_t o = 0;
    for (size_t i = 0; i < slen && o + 1 < cap; i++) {
        unsigned char ch = (unsigned char)src[i];
        if (ch == '\r' || ch == '\n' || ch == '\t') dst[o++] = ' ';
        else if (ch >= 0x20u && ch != 0x7Fu) dst[o++] = (char)ch;
    }
    dst[o] = '\0';
    return o;
}

static void build_password_mask(const char *src, int len, char *out, size_t cap) {
    if (!out || cap == 0) return;
    int n = utf8_char_count_upto(src, len);
    if ((size_t)n >= cap) n = (int)(cap - 1);
    if (n > 0) memset(out, '*', (size_t)n);
    out[n] = '\0';
}

static void draw_single_line_with_sel(kbit_canvas_t *c, int x, int y,
                                      const char *src, int len,
                                      int slo, int shi, bool password,
                                      uint32_t fg, uint32_t sel_bg, uint32_t sel_fg) {
    if (!src || len <= 0) return;
    if (password) {
        char mask[512];
        build_password_mask(src, len, mask, sizeof(mask));
        int m_slo = utf8_char_count_upto(src, clamp_int(slo, 0, len));
        int m_shi = utf8_char_count_upto(src, clamp_int(shi, 0, len));
        int mlen = (int)strlen(mask);
        m_slo = clamp_int(m_slo, 0, mlen);
        m_shi = clamp_int(m_shi, 0, mlen);
        if (m_shi > m_slo) {
            kbit_draw_text_selected(c, x, y, mask, m_slo, m_shi, fg, sel_bg, sel_fg);
        } else {
            kbit_draw_text(c, x, y, mask, fg);
        }
        return;
    }
    if (shi > slo) {
        kbit_draw_text_selected(c, x, y, src, slo, shi, fg, sel_bg, sel_fg);
    } else {
        kbit_draw_text(c, x, y, src, fg);
    }
}

/* ---- Interactive scrollbar helper for text_view ---- */

static void tv_scrollbar_geom(kbit_rect_t trk, int total_px, int view_px, int scroll_px,
                              int sc, kbit_rect_t *out_thumb) {
    int min_thm = 16 * sc;
    if (min_thm > trk.h) min_thm = trk.h;
    int64_t thm_h64 = total_px > 0 ? ((int64_t)trk.h * (int64_t)view_px) / (int64_t)total_px : trk.h;
    int thm_h = (int)thm_h64;
    if (thm_h < min_thm) thm_h = min_thm;
    if (thm_h > trk.h) thm_h = trk.h;

    int max_scroll = total_px > view_px ? total_px - view_px : 0;
    int sp = clamp_int(scroll_px, 0, max_scroll);
    int avail = trk.h - thm_h;
    int thm_y = trk.y + (max_scroll > 0 ? (int)(((int64_t)avail * (int64_t)sp) / (int64_t)max_scroll) : 0);
    *out_thumb = (kbit_rect_t){ trk.x, thm_y, trk.w, thm_h };
}

/* ---- kbit_text_input_ex & kbit_text_input ---- */

bool kbit_text_input_ex(kbit_ui_t *ui, const char *id, char *buf, size_t cap,
                        int width_log, const kbit_text_input_opts_t *opts) {
    bool *out_submitted = opts ? opts->out_submitted : NULL;
    if (out_submitted) *out_submitted = false;
    if (!ui || !buf || cap < 2) return false;

    const char *placeholder = opts ? opts->placeholder : NULL;
    const char *prefix = opts ? opts->prefix : NULL;
    const char *locked_suffix = opts ? opts->locked_suffix : NULL;
    bool select_all_on_focus = opts ? opts->select_all_on_focus : false;
    bool password = opts ? opts->password : false;
    bool read_only = opts ? opts->read_only : false;
    bool auto_focus = opts ? opts->auto_focus : false;

    int sc = ui->canvas.scale;
    int layer = ui_layer(ui);
    int pad_x = kbit_ui_sc_px(ui, 8);
    int pad_y = kbit_ui_sc_px(ui, 4);
    int w = (width_log > 0) ? kbit_ui_sc_px(ui, width_log) : 0;
    int h = KBIT_FONT_H * sc + pad_y * 2;
    kbit_rect_t r = kbit_alloc_rect(ui, w, h);

    int idx = kbit_ui_add_node(ui, id, placeholder ? placeholder : "", KBIT_W_TEXT_INPUT, r, true);
    const char *nid = (idx >= 0) ? ui->nodes[idx].id : "";
    bool hov = kbit_ui_hit_visible_layer(ui, r, layer);
    bool was_focused = (ui->focus_id[0] != '\0' && nid[0] != '\0' &&
                        strcmp(ui->focus_id, nid) == 0);
    bool focused = was_focused;
    bool edited = false;

    int len = (int)strnlen(buf, cap - 1);
    buf[len] = '\0';

    /* Auto-focus only when nothing else owns focus so Tab/clicking away works */
    if (auto_focus && !was_focused && ui->focus_id[0] == '\0' && nid[0] != '\0') {
        kbit_ui_set_focus_id(ui, nid);
        focused = true;
        ui->text_scroll_x = 0;
        ui->caret_pos = len;
        if (select_all_on_focus && len > 0) {
            sel_set(ui, nid, 0, len);
            ui->text_select_all = true;
        } else {
            sel_set(ui, nid, len, len);
            ui->text_select_all = false;
        }
    }

    if (focused && ui->text_focus_select_all) {
        ui->text_focus_select_all = false;
        ui->caret_pos = len;
        if (len > 0) {
            sel_set(ui, nid, 0, len);
            ui->text_select_all = true;
        } else {
            sel_set(ui, nid, 0, 0);
            ui->text_select_all = false;
        }
    }

    /* Prefix and locked suffix pill layout */
    int prefix_w = 0;
    if (prefix && *prefix) {
        prefix_w = kbit_font_text_width(prefix, sc) + kbit_ui_sc_px(ui, 6);
        int max_pre = r.w / 3;
        if (prefix_w > max_pre) prefix_w = max_pre;
    }
    int suf_pill_w = 0;
    if (locked_suffix && *locked_suffix) {
        suf_pill_w = kbit_font_text_width(locked_suffix, sc) + kbit_ui_sc_px(ui, 12);
        int max_suf = r.w / 2;
        if (suf_pill_w > max_suf) suf_pill_w = max_suf;
    }
    int inner_x = r.x + pad_x + prefix_w;
    int inner_w = r.w - pad_x * 2 - prefix_w - (suf_pill_w > 0 ? (suf_pill_w + sc) : 0);
    if (inner_w < 0) inner_w = 0;
    kbit_rect_t inner = { inner_x, r.y + pad_y, inner_w, r.h - pad_y * 2 };

    /* Compatibility: bridge legacy text_select_all if sel_id isn't set to this input */
    if (focused && ui->text_select_all && !sel_owns(ui, nid) && len > 0) {
        sel_set(ui, nid, 0, len);
    }

    /* Pointer interaction */
    if (hov) {
        ui->cursor = KBIT_CURSOR_TEXT;
        if (ui->mouse_pressed) {
            int prev_scroll = was_focused ? ui->text_scroll_x : 0;
            if (!was_focused) {
                kbit_ui_set_focus_id(ui, nid);
                focused = true;
                ui->text_scroll_x = 0;
            }
            int click_byte = text_byte_for_x(buf, len, (ui->mouse_x - inner.x) + prev_scroll,
                                             sc, password);
            if (ui->click_count >= 3) {
                sel_set(ui, nid, 0, len);
                ui->caret_pos = len;
                ui->text_select_all = (len > 0);
                ui->text_dragging = false;
            } else if (ui->click_count == 2) {
                int wlo = 0, whi = 0;
                word_bounds_at(buf, len, click_byte, &wlo, &whi);
                sel_set(ui, nid, wlo, whi);
                ui->caret_pos = whi;
                ui->text_select_all = (wlo == 0 && whi == len && len > 0);
                ui->text_dragging = false;
                if (!password) push_primary_slice(ui, buf, wlo, whi);
            } else if (!was_focused && select_all_on_focus && len > 0) {
                sel_set(ui, nid, 0, len);
                ui->caret_pos = len;
                ui->text_select_all = true;
                ui->text_dragging = false;
                if (!password) push_primary_slice(ui, buf, 0, len);
            } else if (was_focused && (ui->key_mods & KBIT_MOD_SHIFT) != 0) {
                int anchor = sel_owns(ui, nid) ? clamp_int(ui->sel_anchor, 0, len)
                                               : clamp_int(ui->caret_pos, 0, len);
                sel_set(ui, nid, anchor, click_byte);
                ui->caret_pos = click_byte;
                int lo = anchor < click_byte ? anchor : click_byte;
                int hi = anchor < click_byte ? click_byte : anchor;
                ui->text_select_all = (lo == 0 && hi == len && len > 0);
                ui->text_dragging = true;
            } else {
                sel_set(ui, nid, click_byte, click_byte);
                ui->caret_pos = click_byte;
                ui->text_select_all = false;
                ui->text_dragging = true;
            }
            ui->wants_redraw = true;
        } else if ((ui->mouse_pressed_mask & kbit_ui_btn_bit(KBIT_BTN_MIDDLE)) != 0u) {
            if (!read_only && ui->primary_read_cb) {
                int prev_scroll = was_focused ? ui->text_scroll_x : 0;
                if (!was_focused) {
                    kbit_ui_set_focus_id(ui, nid);
                    focused = true;
                    ui->text_scroll_x = 0;
                }
                int click_byte = text_byte_for_x(buf, len, (ui->mouse_x - inner.x) + prev_scroll,
                                                 sc, password);
                char pbuf[2048];
                size_t plen = 0;
                if (ui->primary_read_cb(ui->primary_user, pbuf, sizeof(pbuf), &plen) && plen > 0) {
                    char clean[2048];
                    size_t clen = sanitize_single_line(pbuf, plen, clean, sizeof(clean));
                    if (clen > 0) {
                        int slo = 0, shi = 0;
                        if (sel_get_range(ui, nid, len, &slo, &shi) &&
                            click_byte >= slo && click_byte <= shi) {
                            text_delete_range(buf, &len, slo, shi, &ui->caret_pos);
                            edited = true;
                        } else {
                            ui->caret_pos = click_byte;
                        }
                        if (text_insert_utf8(buf, cap, &len, &ui->caret_pos, clean, clen)) {
                            edited = true;
                        }
                        sel_set(ui, nid, ui->caret_pos, ui->caret_pos);
                        ui->text_select_all = false;
                        ui->wants_redraw = true;
                    }
                }
            }
        }
    }

    /* Active mouse drag-to-select */
    bool is_dragging = focused && ui->text_dragging && sel_owns(ui, nid);
    if (is_dragging) {
        if (ui->mouse_down && !ui->mouse_released) {
            int full_w = text_total_w(buf, len, sc, password);
            int margin = sc * 4;
            int max_scroll = (inner.w > margin && full_w > inner.w - margin)
                                 ? (full_w - (inner.w - margin))
                                 : 0;
            if (ui->mouse_x < inner.x) {
                int step = (inner.x - ui->mouse_x) / 2;
                if (step < sc * 4) step = sc * 4;
                ui->text_scroll_x = clamp_int(ui->text_scroll_x - step, 0, max_scroll);
            } else if (ui->mouse_x > inner.x + inner.w) {
                int step = (ui->mouse_x - (inner.x + inner.w)) / 2;
                if (step < sc * 4) step = sc * 4;
                ui->text_scroll_x = clamp_int(ui->text_scroll_x + step, 0, max_scroll);
            }
            int drag_byte = text_byte_for_x(buf, len, (ui->mouse_x - inner.x) + ui->text_scroll_x,
                                            sc, password);
            ui->sel_head = drag_byte;
            ui->caret_pos = drag_byte;
            int slo = 0, shi = 0;
            (void)sel_get_range(ui, nid, len, &slo, &shi);
            ui->text_select_all = (slo == 0 && shi == len && len > 0);
            ui->cursor = KBIT_CURSOR_TEXT;
            ui->wants_redraw = true;
        } else {
            ui->text_dragging = false;
            int slo = 0, shi = 0;
            if (!password && sel_get_range(ui, nid, len, &slo, &shi)) {
                push_primary_slice(ui, buf, slo, shi);
            }
        }
    }

    /* Keyboard editing & selection */
    if (focused) {
        ui->caret_pos = clamp_int(ui->caret_pos, 0, len);

        if (ui->has_key) {
            uint32_t sym = ui->key_sym;
            bool ctrl = (ui->key_mods & KBIT_MOD_CTRL) != 0;
            bool alt = (ui->key_mods & KBIT_MOD_ALT) != 0;
            bool shift = (ui->key_mods & KBIT_MOD_SHIFT) != 0;

            int slo = 0, shi = 0;
            bool has_sel = sel_get_range(ui, nid, len, &slo, &shi);

            if (kbit_ui_is_enter_key(sym)) {
                if (out_submitted) *out_submitted = true;
                ui->has_key = false;
                ui->key_consumed = true;
            } else if (sym == KBIT_KEY_ESCAPE) {
                ui->focus_id[0] = '\0';
                sel_clear_if_owner(ui, nid);
                focused = false;
                ui->has_key = false;
                ui->key_consumed = true;
            } else if (ctrl && (sym == 'a' || sym == 'A')) {
                sel_set(ui, nid, 0, len);
                ui->caret_pos = len;
                ui->text_select_all = (len > 0);
                if (!password && len > 0) push_primary_slice(ui, buf, 0, len);
                ui->has_key = false;
                ui->key_consumed = true;
            } else if (ctrl && (sym == 'c' || sym == 'C')) {
                if (!password && ui->clip_write_cb && len > 0) {
                    if (has_sel) {
                        (void)copy_slice_to_cb(ui->clip_write_cb, ui->clip_user, buf, slo, shi);
                        push_primary_slice(ui, buf, slo, shi);
                    } else {
                        /* Compat rule: Ctrl+C with empty selection copies full buffer */
                        (void)ui->clip_write_cb(ui->clip_user, buf);
                    }
                }
                ui->has_key = false;
                ui->key_consumed = true;
            } else if (ctrl && (sym == 'x' || sym == 'X')) {
                if (!read_only && !password && has_sel) {
                    if (ui->clip_write_cb) {
                        (void)copy_slice_to_cb(ui->clip_write_cb, ui->clip_user, buf, slo, shi);
                    }
                    text_delete_range(buf, &len, slo, shi, &ui->caret_pos);
                    sel_set(ui, nid, ui->caret_pos, ui->caret_pos);
                    ui->text_select_all = false;
                    edited = true;
                }
                ui->has_key = false;
                ui->key_consumed = true;
            } else if (ctrl && (sym == 'v' || sym == 'V')) {
                if (!read_only && ui->clip_read_cb) {
                    char clip[2048];
                    size_t clen = 0;
                    if (ui->clip_read_cb(ui->clip_user, clip, sizeof(clip), &clen) && clen > 0) {
                        char clean[2048];
                        size_t o = sanitize_single_line(clip, clen, clean, sizeof(clean));
                        if (has_sel) {
                            text_delete_range(buf, &len, slo, shi, &ui->caret_pos);
                            edited = true;
                        }
                        if (text_insert_utf8(buf, cap, &len, &ui->caret_pos, clean, o)) {
                            edited = true;
                        }
                        sel_set(ui, nid, ui->caret_pos, ui->caret_pos);
                        ui->text_select_all = false;
                    }
                }
                ui->has_key = false;
                ui->key_consumed = true;
            } else if (ctrl && (sym == 'u' || sym == 'U')) {
                if (!read_only) {
                    if (has_sel) {
                        text_delete_range(buf, &len, slo, shi, &ui->caret_pos);
                        edited = true;
                    } else if (ui->caret_pos > 0) {
                        text_delete_range(buf, &len, 0, ui->caret_pos, &ui->caret_pos);
                        edited = true;
                    }
                    sel_set(ui, nid, ui->caret_pos, ui->caret_pos);
                    ui->text_select_all = false;
                }
                ui->has_key = false;
                ui->key_consumed = true;
            } else if (ctrl && (sym == 'w' || sym == 'W')) {
                if (!read_only) {
                    if (has_sel) {
                        text_delete_range(buf, &len, slo, shi, &ui->caret_pos);
                        edited = true;
                    } else if (ui->caret_pos > 0) {
                        int prev = kbit_ui_utf8_prev_word(buf, ui->caret_pos);
                        text_delete_range(buf, &len, prev, ui->caret_pos, &ui->caret_pos);
                        edited = true;
                    }
                    sel_set(ui, nid, ui->caret_pos, ui->caret_pos);
                    ui->text_select_all = false;
                }
                ui->has_key = false;
                ui->key_consumed = true;
            } else if (sym == KBIT_KEY_LEFT || sym == KBIT_KEY_RIGHT ||
                       sym == KBIT_KEY_HOME || sym == KBIT_KEY_END) {
                int old_caret = ui->caret_pos;
                int new_pos = old_caret;
                if (sym == KBIT_KEY_LEFT) {
                    if (!shift && !ctrl && has_sel) new_pos = slo;
                    else new_pos = ctrl ? kbit_ui_utf8_prev_word(buf, old_caret)
                                        : kbit_ui_utf8_prev_byte(buf, old_caret);
                } else if (sym == KBIT_KEY_RIGHT) {
                    if (!shift && !ctrl && has_sel) new_pos = shi;
                    else new_pos = ctrl ? kbit_ui_utf8_next_word(buf, len, old_caret)
                                        : kbit_ui_utf8_next_byte(buf, len, old_caret);
                } else if (sym == KBIT_KEY_HOME) {
                    new_pos = 0;
                } else {
                    new_pos = len;
                }
                if (shift) {
                    int anchor = sel_owns(ui, nid) ? clamp_int(ui->sel_anchor, 0, len) : old_caret;
                    sel_set(ui, nid, anchor, new_pos);
                    int nlo = 0, nhi = 0;
                    if (!password && sel_get_range(ui, nid, len, &nlo, &nhi)) {
                        push_primary_slice(ui, buf, nlo, nhi);
                    }
                    ui->text_select_all = (nlo == 0 && nhi == len && len > 0);
                } else {
                    sel_set(ui, nid, new_pos, new_pos);
                    ui->text_select_all = false;
                }
                ui->caret_pos = new_pos;
                ui->has_key = false;
                ui->key_consumed = true;
            } else if (sym == KBIT_KEY_BACKSPACE) {
                if (!read_only) {
                    if (has_sel) {
                        text_delete_range(buf, &len, slo, shi, &ui->caret_pos);
                        edited = true;
                    } else if (ui->caret_pos > 0) {
                        int prev = kbit_ui_utf8_prev_byte(buf, ui->caret_pos);
                        text_delete_range(buf, &len, prev, ui->caret_pos, &ui->caret_pos);
                        edited = true;
                    }
                    sel_set(ui, nid, ui->caret_pos, ui->caret_pos);
                    ui->text_select_all = false;
                }
                ui->has_key = false;
                ui->key_consumed = true;
            } else if (sym == KBIT_KEY_DELETE) {
                if (!read_only) {
                    if (has_sel) {
                        text_delete_range(buf, &len, slo, shi, &ui->caret_pos);
                        edited = true;
                    } else if (ui->caret_pos < len) {
                        int next = kbit_ui_utf8_next_byte(buf, len, ui->caret_pos);
                        text_delete_range(buf, &len, ui->caret_pos, next, &ui->caret_pos);
                        edited = true;
                    }
                    sel_set(ui, nid, ui->caret_pos, ui->caret_pos);
                    ui->text_select_all = false;
                }
                ui->has_key = false;
                ui->key_consumed = true;
            } else if (ui->key_utf8[0] && !ctrl && !alt) {
                unsigned char c0 = (unsigned char)ui->key_utf8[0];
                if (c0 >= 0x20u && c0 != 0x7Fu) {
                    if (!read_only) {
                        if (has_sel) {
                            text_delete_range(buf, &len, slo, shi, &ui->caret_pos);
                            edited = true;
                        }
                        if (text_insert_utf8(buf, cap, &len, &ui->caret_pos,
                                             ui->key_utf8, strlen(ui->key_utf8))) {
                            edited = true;
                        }
                        sel_set(ui, nid, ui->caret_pos, ui->caret_pos);
                        ui->text_select_all = false;
                    }
                    ui->has_key = false;
                    ui->key_consumed = true;
                }
            }
        }
    }

    /* Persist and clamp horizontal scroll to keep caret visible */
    int scroll_x = 0;
    int caret_px = 0;
    if (focused) {
        ui->caret_pos = clamp_int(ui->caret_pos, 0, len);
        caret_px = text_x_for_byte(buf, len, ui->caret_pos, sc, password);
        int full_w = text_total_w(buf, len, sc, password);
        int margin = sc * 4;
        int max_scroll = (inner.w > margin && full_w > inner.w - margin)
                             ? (full_w - (inner.w - margin))
                             : 0;
        scroll_x = clamp_int(ui->text_scroll_x, 0, max_scroll);
        if (!is_dragging && inner.w > margin) {
            if (caret_px - scroll_x > inner.w - margin) {
                scroll_x = caret_px - (inner.w - margin);
            } else if (caret_px < scroll_x) {
                scroll_x = caret_px;
            }
        }
        scroll_x = clamp_int(scroll_x, 0, max_scroll);
        ui->text_scroll_x = scroll_x;
    }

    /* Draw background, border, and focus ring */
    kbit_draw_rect(&ui->canvas, r, ui->theme.input_bg);
    kbit_draw_rect_outline(&ui->canvas, r,
                           focused ? ui->theme.input_focus : ui->theme.input_bdr, sc);
    if (focused) {
        kbit_draw_focus_ring(&ui->canvas, r, ui->theme.input_focus);
    }

    /* Draw prefix label */
    if (prefix && *prefix && prefix_w > 0) {
        kbit_draw_text_clipped(&ui->canvas, r.x + pad_x, inner.y, prefix_w,
                               prefix, ui->theme.text_sec);
    }

    /* Draw locked suffix pill on the right outside editable area */
    if (locked_suffix && *locked_suffix && suf_pill_w > 0) {
        kbit_rect_t pill = {
            r.x + r.w - suf_pill_w - sc,
            r.y + sc,
            suf_pill_w,
            r.h - sc * 2
        };
        kbit_draw_rect(&ui->canvas, pill, ui->theme.pill_bg);
        kbit_draw_vline(&ui->canvas, pill.x, pill.y, pill.h, ui->theme.hairline, sc);
        int spx = pill.x + kbit_ui_sc_px(ui, 6);
        int spw = pill.w - kbit_ui_sc_px(ui, 12);
        if (spw > 0) {
            kbit_draw_text_clipped(&ui->canvas, spx, inner.y, spw,
                                   locked_suffix, ui->theme.text_dim);
        }
    }

    /* Draw editable text + selection highlight + caret */
    kbit_rect_t prev_clip = kbit_canvas_clip(&ui->canvas, inner);
    if (len == 0 && placeholder && *placeholder && !focused) {
        kbit_draw_text_clipped(&ui->canvas, inner.x, inner.y, inner.w,
                               placeholder, ui->theme.text_dim);
    } else {
        int slo = 0, shi = 0;
        bool has_sel = focused && sel_get_range(ui, nid, len, &slo, &shi);
        draw_single_line_with_sel(&ui->canvas, inner.x - scroll_x, inner.y,
                                  buf, len, has_sel ? slo : 0, has_sel ? shi : 0,
                                  password, ui->theme.text_pri,
                                  ui->theme.pill_act_bg, ui->theme.pill_act_fg);
        if (focused) {
            int cx = inner.x + caret_px - scroll_x;
            int cw = read_only ? sc : sc * 2;
            uint32_t cc = read_only ? ui->theme.text_sec : ui->theme.accent;
            kbit_draw_rect(&ui->canvas, (kbit_rect_t){ cx, inner.y, cw, KBIT_FONT_H * sc }, cc);
        }
    }
    kbit_canvas_unclip(&ui->canvas, prev_clip);

    if (idx >= 0) {
        ui->nodes[idx].hovered = hov;
        ui->nodes[idx].focused = focused;
        ui->nodes[idx].disabled = read_only;
        if (password) {
            ui->nodes[idx].value[0] = '\0';
        } else {
            kbit_ui_copy_str(ui->nodes[idx].value, sizeof(ui->nodes[idx].value), buf);
        }
    }
    return edited;
}

bool kbit_text_input(kbit_ui_t *ui, const char *id, char *buf, size_t cap,
                     const char *placeholder, int width_log, bool *out_submitted) {
    kbit_text_input_opts_t opts;
    memset(&opts, 0, sizeof(opts));
    opts.placeholder = placeholder;
    opts.out_submitted = out_submitted;
    return kbit_text_input_ex(ui, id, buf, cap, width_log, &opts);
}

/* ---- kbit_label_selectable ---- */

bool kbit_label_selectable(kbit_ui_t *ui, const char *id, const char *text, uint32_t color) {
    if (!ui) return false;
    const char *s = text ? text : "";
    int len = (int)strlen(s);
    int sc = ui->canvas.scale;
    int layer = ui_layer(ui);

    kbit_layout_t *lay = kbit_ui_cur_layout(ui);
    int w = 0;
    if (lay && lay->dir == 1) {
        w = kbit_font_text_width(s, sc);
        if (w < sc * 4) w = sc * 4;
    }
    kbit_rect_t r = kbit_alloc_rect(ui, w, KBIT_FONT_H * sc);
    int idx = kbit_ui_add_node(ui, id, s, KBIT_W_LABEL, r, true);
    const char *nid = (idx >= 0) ? ui->nodes[idx].id : "";

    bool hov = kbit_ui_hit_visible_layer(ui, r, layer);
    bool focused = (ui->focus_id[0] != '\0' && nid[0] != '\0' &&
                    strcmp(ui->focus_id, nid) == 0);
    bool changed = false;

    if (hov) {
        ui->cursor = KBIT_CURSOR_TEXT;
        if (ui->mouse_pressed) {
            kbit_ui_set_focus_id(ui, nid);
            focused = true;
            int click_byte = clamp_int(kbit_font_byte_for_x(s, ui->mouse_x - r.x, sc), 0, len);
            if (ui->click_count >= 3) {
                sel_set(ui, nid, 0, len);
                ui->caret_pos = len;
                ui->text_dragging = false;
                push_primary_slice(ui, s, 0, len);
            } else if (ui->click_count == 2) {
                int wlo = 0, whi = 0;
                word_bounds_at(s, len, click_byte, &wlo, &whi);
                sel_set(ui, nid, wlo, whi);
                ui->caret_pos = whi;
                ui->text_dragging = false;
                push_primary_slice(ui, s, wlo, whi);
            } else if ((ui->key_mods & KBIT_MOD_SHIFT) != 0 && sel_owns(ui, nid)) {
                int anchor = clamp_int(ui->sel_anchor, 0, len);
                sel_set(ui, nid, anchor, click_byte);
                ui->caret_pos = click_byte;
                ui->text_dragging = true;
            } else {
                sel_set(ui, nid, click_byte, click_byte);
                ui->caret_pos = click_byte;
                ui->text_dragging = true;
            }
            changed = true;
            ui->wants_redraw = true;
        }
    }

    if (focused && ui->text_dragging && sel_owns(ui, nid)) {
        if (ui->mouse_down && !ui->mouse_released) {
            int drag_byte = clamp_int(kbit_font_byte_for_x(s, ui->mouse_x - r.x, sc), 0, len);
            if (drag_byte != ui->sel_head) {
                ui->sel_head = drag_byte;
                ui->caret_pos = drag_byte;
                changed = true;
            }
            ui->cursor = KBIT_CURSOR_TEXT;
            ui->wants_redraw = true;
        } else {
            ui->text_dragging = false;
            int slo = 0, shi = 0;
            if (sel_get_range(ui, nid, len, &slo, &shi)) {
                push_primary_slice(ui, s, slo, shi);
            }
        }
    }

    if (focused && ui->has_key) {
        uint32_t sym = ui->key_sym;
        bool ctrl = (ui->key_mods & KBIT_MOD_CTRL) != 0;
        bool shift = (ui->key_mods & KBIT_MOD_SHIFT) != 0;
        int slo = 0, shi = 0;
        bool has_sel = sel_get_range(ui, nid, len, &slo, &shi);

        if (ctrl && (sym == 'a' || sym == 'A')) {
            sel_set(ui, nid, 0, len);
            ui->caret_pos = len;
            push_primary_slice(ui, s, 0, len);
            changed = true;
            ui->has_key = false;
            ui->key_consumed = true;
        } else if (ctrl && (sym == 'c' || sym == 'C')) {
            if (ui->clip_write_cb && len > 0) {
                if (has_sel) {
                    (void)copy_slice_to_cb(ui->clip_write_cb, ui->clip_user, s, slo, shi);
                    push_primary_slice(ui, s, slo, shi);
                } else {
                    (void)ui->clip_write_cb(ui->clip_user, s);
                }
                changed = true;
            }
            ui->has_key = false;
            ui->key_consumed = true;
        } else if (sym == KBIT_KEY_ESCAPE) {
            ui->focus_id[0] = '\0';
            sel_clear_if_owner(ui, nid);
            focused = false;
            changed = true;
            ui->has_key = false;
            ui->key_consumed = true;
        } else if (shift && (sym == KBIT_KEY_LEFT || sym == KBIT_KEY_RIGHT ||
                             sym == KBIT_KEY_HOME || sym == KBIT_KEY_END)) {
            int old_pos = clamp_int(ui->caret_pos, 0, len);
            int new_pos = old_pos;
            if (sym == KBIT_KEY_LEFT) new_pos = kbit_ui_utf8_prev_byte(s, old_pos);
            else if (sym == KBIT_KEY_RIGHT) new_pos = kbit_ui_utf8_next_byte(s, len, old_pos);
            else if (sym == KBIT_KEY_HOME) new_pos = 0;
            else new_pos = len;
            int anchor = sel_owns(ui, nid) ? clamp_int(ui->sel_anchor, 0, len) : old_pos;
            sel_set(ui, nid, anchor, new_pos);
            ui->caret_pos = new_pos;
            int nlo = 0, nhi = 0;
            if (sel_get_range(ui, nid, len, &nlo, &nhi)) {
                push_primary_slice(ui, s, nlo, nhi);
            }
            changed = true;
            ui->has_key = false;
            ui->key_consumed = true;
        }
    }

    int slo = 0, shi = 0;
    bool has_sel = sel_get_range(ui, nid, len, &slo, &shi);
    uint32_t fg = color ? color : ui->theme.text_pri;

    kbit_rect_t prev_clip = kbit_canvas_clip(&ui->canvas, r);
    if (has_sel) {
        kbit_draw_text_selected(&ui->canvas, r.x, r.y, s, slo, shi,
                                fg, ui->theme.pill_act_bg, ui->theme.pill_act_fg);
    } else {
        kbit_draw_text_clipped(&ui->canvas, r.x, r.y, r.w, s, fg);
    }
    kbit_canvas_unclip(&ui->canvas, prev_clip);

    if (idx >= 0) {
        ui->nodes[idx].hovered = hov;
        ui->nodes[idx].focused = focused;
    }
    return changed;
}

/* ---- kbit_text_view (wrapped, scrollable, selectable, zero-malloc) ---- */

static int tv_count_lines(const char *s, size_t len, int max_w, int sc) {
    if (!s || len == 0 || max_w < KBIT_FONT_W * sc) return (s && len > 0) ? 1 : 0;
    size_t off = 0;
    int lines = 0;
    while (off < len) {
        size_t prev_off = off;
        size_t line_len = 0;
        if (!kbit_font_wrap_next(s, len, max_w, sc, &off, &line_len)) break;
        lines++;
        if (off <= prev_off) break;
        if (lines > 1000000) break;
    }
    return lines;
}

static size_t tv_trim_eol(const char *s, size_t start, size_t line_len) {
    while (line_len > 0 && (s[start + line_len - 1] == '\n' || s[start + line_len - 1] == '\r')) {
        line_len--;
    }
    return line_len;
}

static int tv_byte_at_xy(const char *s, size_t len, int max_w, int sc,
                         int line_h, int rel_x, int doc_y) {
    if (!s || len == 0) return 0;
    if (doc_y < 0) return 0;
    if (max_w < KBIT_FONT_W * sc) return 0;

    int target_line = doc_y / (line_h > 0 ? line_h : 1);
    size_t off = 0;
    int cur = 0;
    size_t last_start = 0, last_vis = 0;
    while (off < len) {
        size_t prev_off = off;
        size_t line_len = 0;
        if (!kbit_font_wrap_next(s, len, max_w, sc, &off, &line_len)) break;
        size_t vis_len = tv_trim_eol(s, prev_off, line_len);
        last_start = prev_off;
        last_vis = vis_len;
        if (cur == target_line) {
            char lbuf[512];
            size_t take = vis_len < sizeof(lbuf) - 1 ? vis_len : sizeof(lbuf) - 1;
            memcpy(lbuf, s + prev_off, take);
            lbuf[take] = '\0';
            int b = kbit_font_byte_for_x(lbuf, rel_x, sc);
            b = clamp_int(b, 0, (int)take);
            return (int)prev_off + b;
        }
        cur++;
        if (off <= prev_off) break;
    }
    return (int)(last_start + last_vis);
}

static void tv_logical_line_bounds(const char *s, int len, int pos, int *out_lo, int *out_hi) {
    if (!s || len <= 0) {
        *out_lo = 0;
        *out_hi = 0;
        return;
    }
    int p = clamp_int(pos, 0, len);
    int lo = p;
    while (lo > 0 && s[lo - 1] != '\n') lo--;
    int hi = p;
    while (hi < len && s[hi] != '\n') hi++;
    *out_lo = lo;
    *out_hi = hi;
}

bool kbit_text_view(kbit_ui_t *ui, const char *id, const char *text,
                    int h_px, int *scroll_px) {
    if (!ui) return false;
    const char *s = text ? text : "";
    size_t slen = strlen(s);
    int len = slen > (size_t)INT_MAX ? INT_MAX : (int)slen;
    int sc = ui->canvas.scale;
    int layer = ui_layer(ui);
    int pad_x = kbit_ui_sc_px(ui, 8);
    int pad_y = kbit_ui_sc_px(ui, 6);
    int line_h = KBIT_FONT_H * sc + kbit_ui_sc_px(ui, 2);

    kbit_rect_t r = kbit_alloc_rect(ui, 0, h_px);
    int idx = kbit_ui_add_node(ui, id, "", KBIT_W_TEXT_VIEW, r, true);
    const char *nid = (idx >= 0) ? ui->nodes[idx].id : "";

    char sb_id[KBIT_UI_ID_MAX];
    snprintf(sb_id, sizeof(sb_id), "%.59s#sb", nid);

    int view_h = r.h - pad_y * 2;
    if (view_h < 0) view_h = 0;
    int full_inner_w = r.w - pad_x * 2;
    if (full_inner_w < 0) full_inner_w = 0;

    /* At most 2 zero-malloc passes to decide if scrollbar reserves width */
    int sb_reserve = 0;
    int total_lines = tv_count_lines(s, (size_t)len, full_inner_w, sc);
    int total_h = total_lines * line_h;
    if (total_h > view_h && view_h > 0) {
        sb_reserve = kbit_ui_sc_px(ui, 8);
        int narrow_w = full_inner_w - sb_reserve;
        if (narrow_w < 0) narrow_w = 0;
        total_lines = tv_count_lines(s, (size_t)len, narrow_w, sc);
        total_h = total_lines * line_h;
    }

    int inner_w = full_inner_w - sb_reserve;
    if (inner_w < 0) inner_w = 0;
    kbit_rect_t text_rect = { r.x + pad_x, r.y + pad_y, inner_w, view_h };
    bool has_sb = (total_h > view_h && view_h > 0 && sb_reserve > 0);
    int max_scroll = has_sb ? (total_h - view_h) : 0;

    int local_scroll = 0;
    int *sp_ptr = scroll_px ? scroll_px : &local_scroll;
    *sp_ptr = clamp_int(*sp_ptr, 0, max_scroll);

    bool hov = kbit_ui_hit_visible_layer(ui, r, layer);
    bool focused = (ui->focus_id[0] != '\0' && nid[0] != '\0' &&
                    strcmp(ui->focus_id, nid) == 0);
    bool changed = false;

    /* Scrollbar hit/drag */
    kbit_rect_t sb_draw = { r.x + r.w - kbit_ui_sc_px(ui, 4), r.y + sc * 2,
                            kbit_ui_sc_px(ui, 3), r.h - sc * 4 };
    kbit_rect_t sb_hit = { r.x + r.w - sb_reserve, r.y, sb_reserve, r.h };
    bool sb_hov = false;
    bool sb_drag = (ui->scroll_drag_id[0] != '\0' && strcmp(ui->scroll_drag_id, sb_id) == 0);

    if (has_sb && sb_drag) {
        if (ui->mouse_down && !ui->mouse_released) {
            kbit_rect_t thumb;
            tv_scrollbar_geom(sb_draw, total_h, view_h, *sp_ptr, sc, &thumb);
            int avail = sb_draw.h - thumb.h;
            if (avail > 0) {
                int rel = clamp_int((ui->mouse_y - ui->scroll_drag_offset) - sb_draw.y, 0, avail);
                *sp_ptr = (int)(((int64_t)rel * (int64_t)max_scroll + avail / 2) / (int64_t)avail);
                *sp_ptr = clamp_int(*sp_ptr, 0, max_scroll);
            }
            ui->cursor = KBIT_CURSOR_GRABBING;
            ui->wants_redraw = true;
        } else {
            ui->scroll_drag_id[0] = '\0';
            sb_drag = false;
        }
    } else if (has_sb && kbit_ui_hit_visible_layer(ui, sb_hit, layer)) {
        sb_hov = true;
        if (ui->mouse_pressed) {
            kbit_rect_t thumb;
            tv_scrollbar_geom(sb_draw, total_h, view_h, *sp_ptr, sc, &thumb);
            if (ui->mouse_y >= thumb.y && ui->mouse_y < thumb.y + thumb.h) {
                kbit_ui_copy_str(ui->scroll_drag_id, sizeof(ui->scroll_drag_id), sb_id);
                ui->scroll_drag_offset = ui->mouse_y - thumb.y;
                ui->scroll_drag_start_off = *sp_ptr;
                sb_drag = true;
                ui->cursor = KBIT_CURSOR_GRABBING;
            } else {
                int page = view_h > line_h ? (view_h - line_h) : line_h;
                if (ui->mouse_y < thumb.y) *sp_ptr = clamp_int(*sp_ptr - page, 0, max_scroll);
                else *sp_ptr = clamp_int(*sp_ptr + page, 0, max_scroll);
            }
            ui->wants_redraw = true;
        }
    }

    /* Wheel scroll */
    if (hov && has_sb && ui->scroll_delta != 0.0) {
        int step = (int)(ui->scroll_delta * (double)line_h * 2.0);
        if (step == 0) step = ui->scroll_delta > 0.0 ? 1 : -1;
        *sp_ptr = clamp_int(*sp_ptr + step, 0, max_scroll);
        ui->wants_redraw = true;
    }

    /* Text click / drag-select (include interior padding so edge clicks never dead-zone) */
    kbit_rect_t text_hit = { r.x, r.y, r.w > sb_reserve ? (r.w - sb_reserve) : 0, r.h };
    bool text_hov = !sb_hov && !sb_drag && kbit_ui_hit_visible_layer(ui, text_hit, layer);
    if (text_hov) {
        ui->cursor = KBIT_CURSOR_TEXT;
        if (ui->mouse_pressed) {
            kbit_ui_set_focus_id(ui, nid);
            focused = true;
            int b = tv_byte_at_xy(s, (size_t)len, inner_w, sc, line_h,
                                  ui->mouse_x - text_rect.x,
                                  (ui->mouse_y - text_rect.y) + *sp_ptr);
            if (ui->click_count >= 3) {
                int llo = 0, lhi = 0;
                tv_logical_line_bounds(s, len, b, &llo, &lhi);
                sel_set(ui, nid, llo, lhi);
                ui->caret_pos = lhi;
                ui->text_dragging = false;
                push_primary_slice(ui, s, llo, lhi);
            } else if (ui->click_count == 2) {
                int wlo = 0, whi = 0;
                word_bounds_at(s, len, b, &wlo, &whi);
                sel_set(ui, nid, wlo, whi);
                ui->caret_pos = whi;
                ui->text_dragging = false;
                push_primary_slice(ui, s, wlo, whi);
            } else if ((ui->key_mods & KBIT_MOD_SHIFT) != 0 && sel_owns(ui, nid)) {
                int anchor = clamp_int(ui->sel_anchor, 0, len);
                sel_set(ui, nid, anchor, b);
                ui->caret_pos = b;
                ui->text_dragging = true;
            } else {
                sel_set(ui, nid, b, b);
                ui->caret_pos = b;
                ui->text_dragging = true;
            }
            changed = true;
            ui->wants_redraw = true;
        }
    }

    if (focused && !sb_drag && ui->text_dragging && sel_owns(ui, nid)) {
        if (ui->mouse_down && !ui->mouse_released) {
            if (has_sb) {
                if (ui->mouse_y < text_rect.y) {
                    *sp_ptr = clamp_int(*sp_ptr - line_h, 0, max_scroll);
                } else if (ui->mouse_y > text_rect.y + text_rect.h) {
                    *sp_ptr = clamp_int(*sp_ptr + line_h, 0, max_scroll);
                }
            }
            int b = tv_byte_at_xy(s, (size_t)len, inner_w, sc, line_h,
                                  ui->mouse_x - text_rect.x,
                                  (ui->mouse_y - text_rect.y) + *sp_ptr);
            if (b != ui->sel_head) {
                ui->sel_head = b;
                ui->caret_pos = b;
                changed = true;
            }
            ui->cursor = KBIT_CURSOR_TEXT;
            ui->wants_redraw = true;
        } else {
            ui->text_dragging = false;
            int slo = 0, shi = 0;
            if (sel_get_range(ui, nid, len, &slo, &shi)) {
                push_primary_slice(ui, s, slo, shi);
            }
        }
    }

    /* Keyboard shortcuts */
    if (focused && ui->has_key) {
        uint32_t sym = ui->key_sym;
        bool ctrl = (ui->key_mods & KBIT_MOD_CTRL) != 0;
        int slo = 0, shi = 0;
        bool has_sel = sel_get_range(ui, nid, len, &slo, &shi);

        if (ctrl && (sym == 'a' || sym == 'A')) {
            sel_set(ui, nid, 0, len);
            ui->caret_pos = len;
            push_primary_slice(ui, s, 0, len);
            changed = true;
            ui->has_key = false;
            ui->key_consumed = true;
        } else if (ctrl && (sym == 'c' || sym == 'C')) {
            if (ui->clip_write_cb && len > 0) {
                if (has_sel) {
                    (void)copy_slice_to_cb(ui->clip_write_cb, ui->clip_user, s, slo, shi);
                    push_primary_slice(ui, s, slo, shi);
                } else {
                    (void)copy_slice_to_cb(ui->clip_write_cb, ui->clip_user, s, 0, len);
                }
                changed = true;
            }
            ui->has_key = false;
            ui->key_consumed = true;
        } else if (sym == KBIT_KEY_ESCAPE) {
            ui->focus_id[0] = '\0';
            sel_clear_if_owner(ui, nid);
            focused = false;
            changed = true;
            ui->has_key = false;
            ui->key_consumed = true;
        } else if (has_sb && (sym == KBIT_KEY_UP || sym == KBIT_KEY_DOWN ||
                              sym == KBIT_KEY_PAGE_UP || sym == KBIT_KEY_PAGE_DOWN ||
                              sym == KBIT_KEY_HOME || sym == KBIT_KEY_END)) {
            int page = view_h > line_h ? (view_h - line_h) : line_h;
            if (sym == KBIT_KEY_UP) *sp_ptr = clamp_int(*sp_ptr - line_h, 0, max_scroll);
            else if (sym == KBIT_KEY_DOWN) *sp_ptr = clamp_int(*sp_ptr + line_h, 0, max_scroll);
            else if (sym == KBIT_KEY_PAGE_UP) *sp_ptr = clamp_int(*sp_ptr - page, 0, max_scroll);
            else if (sym == KBIT_KEY_PAGE_DOWN) *sp_ptr = clamp_int(*sp_ptr + page, 0, max_scroll);
            else if (sym == KBIT_KEY_HOME) *sp_ptr = 0;
            else *sp_ptr = max_scroll;
            ui->has_key = false;
            ui->key_consumed = true;
        }
    }

    /* Draw frame */
    kbit_draw_rect(&ui->canvas, r, ui->theme.panel_bg);
    kbit_draw_rect_outline(&ui->canvas, r,
                           focused ? ui->theme.input_focus : ui->theme.hairline, sc);
    if (focused) {
        kbit_draw_focus_ring(&ui->canvas, r, ui->theme.input_focus);
    }

    /* Draw wrapped visible lines with selection highlight */
    kbit_rect_t prev_clip = kbit_canvas_clip(&ui->canvas, text_rect);
    if (len > 0 && inner_w >= KBIT_FONT_W * sc) {
        int slo = 0, shi = 0;
        bool has_sel = sel_get_range(ui, nid, len, &slo, &shi);
        size_t off = 0;
        int doc_y = 0;
        while (off < (size_t)len) {
            size_t prev_off = off;
            size_t line_len = 0;
            if (!kbit_font_wrap_next(s, (size_t)len, inner_w, sc, &off, &line_len)) break;
            int y = text_rect.y + doc_y - *sp_ptr;
            if (y >= text_rect.y + text_rect.h) break;
            if (y + line_h > text_rect.y) {
                size_t vis_len = tv_trim_eol(s, prev_off, line_len);
                char lbuf[512];
                size_t take = vis_len < sizeof(lbuf) - 1 ? vis_len : sizeof(lbuf) - 1;
                memcpy(lbuf, s + prev_off, take);
                lbuf[take] = '\0';

                int ls = (int)prev_off;
                int le = ls + (int)take;
                if (has_sel && slo < le && shi > ls) {
                    int lsel0 = (slo > ls ? slo : ls) - ls;
                    int lsel1 = (shi < le ? shi : le) - ls;
                    kbit_draw_text_selected(&ui->canvas, text_rect.x, y, lbuf,
                                            lsel0, lsel1, ui->theme.text_pri,
                                            ui->theme.pill_act_bg, ui->theme.pill_act_fg);
                } else {
                    kbit_draw_text(&ui->canvas, text_rect.x, y, lbuf, ui->theme.text_pri);
                }
            }
            doc_y += line_h;
            if (off <= prev_off) break;
        }
    }
    kbit_canvas_unclip(&ui->canvas, prev_clip);

    /* Draw interactive scrollbar */
    if (has_sb) {
        uint32_t thm_col = sb_drag ? ui->theme.text_sec
                                   : (sb_hov ? ui->theme.text_dim : ui->theme.scroll_thm);
        kbit_draw_scrollbar(&ui->canvas, sb_draw, total_h, view_h, *sp_ptr,
                            ui->theme.scroll_trk, thm_col);
    }

    if (idx >= 0) {
        ui->nodes[idx].hovered = hov;
        ui->nodes[idx].focused = focused;
    }
    return changed;
}
