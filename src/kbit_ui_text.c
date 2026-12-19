#include "kbit_ui_internal.h"

#include <ctype.h>
#include <string.h>

/* UTF-8 navigation, text input, selectable labels, and multiline text view. */

int kbit_ui_utf8_prev_byte(const char *s, int pos) {
    if (pos <= 0) return 0;
    pos--;
    while (pos > 0 && ((unsigned char)s[pos] & 0xC0u) == 0x80u) pos--;
    return pos;
}

int kbit_ui_utf8_next_byte(const char *s, int len, int pos) {
    if (pos >= len) return len;
    pos++;
    while (pos < len && ((unsigned char)s[pos] & 0xC0u) == 0x80u) pos++;
    return pos;
}

int kbit_ui_utf8_prev_word(const char *s, int pos) {
    while (pos > 0 && isspace((unsigned char)s[pos - 1])) pos--;
    while (pos > 0 && !isspace((unsigned char)s[pos - 1])) pos = kbit_ui_utf8_prev_byte(s, pos);
    return pos;
}

int kbit_ui_utf8_next_word(const char *s, int len, int pos) {
    while (pos < len && !isspace((unsigned char)s[pos])) pos = kbit_ui_utf8_next_byte(s, len, pos);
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
    int pad_x = kbit_ui_sc_px(ui, 8);
    int pad_y = kbit_ui_sc_px(ui, 4);
    int w = (width_log > 0) ? kbit_ui_sc_px(ui, width_log) : 0;
    int h = KBIT_FONT_H * sc + pad_y * 2;
    kbit_rect_t r = kbit_alloc_rect(ui, w, h);

    int idx = kbit_ui_add_node(ui, id, placeholder ? placeholder : "", KBIT_W_TEXT_INPUT, r, true);
    const char *nid = (idx >= 0) ? ui->nodes[idx].id : "";
    bool hov = kbit_ui_hit_visible(ui, r);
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
            kbit_ui_set_focus_id(ui, nid);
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

            if (kbit_ui_is_enter_key(sym)) {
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
                    int prev = kbit_ui_utf8_prev_word(buf, ui->caret_pos);
                    memmove(buf + prev, buf + ui->caret_pos, (size_t)(len - ui->caret_pos + 1));
                    len -= (ui->caret_pos - prev);
                    ui->caret_pos = prev;
                    edited = true;
                }
                ui->has_key = false;
            } else if (sym == KBIT_KEY_LEFT) {
                ui->text_select_all = false;
                ui->caret_pos = ctrl ? kbit_ui_utf8_prev_word(buf, ui->caret_pos)
                                     : kbit_ui_utf8_prev_byte(buf, ui->caret_pos);
                ui->has_key = false;
            } else if (sym == KBIT_KEY_RIGHT) {
                ui->text_select_all = false;
                ui->caret_pos = ctrl ? kbit_ui_utf8_next_word(buf, len, ui->caret_pos)
                                     : kbit_ui_utf8_next_byte(buf, len, ui->caret_pos);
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
                    int prev = kbit_ui_utf8_prev_byte(buf, ui->caret_pos);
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
                    int next = kbit_ui_utf8_next_byte(buf, len, ui->caret_pos);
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
        kbit_ui_copy_str(ui->nodes[idx].value, sizeof(ui->nodes[idx].value), buf);
    }
    return edited;
}
