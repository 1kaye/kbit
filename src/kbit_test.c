#include "kbit.h"

#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

/* ============================================================================
 * Zero-Dependency Pure-C Uncompressed PNG Writer (valid zlib stored blocks)
 * ============================================================================ */

static uint32_t png_crc32_update(uint32_t crc, const uint8_t *buf, size_t len) {
    for (size_t i = 0; i < len; i++) {
        crc ^= buf[i];
        for (int b = 0; b < 8; b++) {
            crc = (crc & 1u) ? (0xEDB88320u ^ (crc >> 1)) : (crc >> 1);
        }
    }
    return crc;
}

static void put_be32(uint8_t *p, uint32_t v) {
    p[0] = (uint8_t)((v >> 24) & 0xFFu);
    p[1] = (uint8_t)((v >> 16) & 0xFFu);
    p[2] = (uint8_t)((v >> 8) & 0xFFu);
    p[3] = (uint8_t)(v & 0xFFu);
}

static bool write_png_chunk(FILE *fp, const char type[4], const uint8_t *data, uint32_t len) {
    uint8_t hdr[8];
    put_be32(hdr, len);
    memcpy(hdr + 4, type, 4);
    if (fwrite(hdr, 1, 8, fp) != 8) return false;
    if (len > 0 && fwrite(data, 1, len, fp) != len) return false;

    uint32_t crc = 0xFFFFFFFFu;
    crc = png_crc32_update(crc, (const uint8_t *)type, 4);
    if (len > 0) crc = png_crc32_update(crc, data, len);
    crc ^= 0xFFFFFFFFu;

    uint8_t cbuf[4];
    put_be32(cbuf, crc);
    return fwrite(cbuf, 1, 4, fp) == 4;
}

bool kbit_png_write(const char *path, const uint32_t *xrgb, int w, int h, int stride_px) {
    if (!path || !*path || !xrgb || w <= 0 || h <= 0 || stride_px < w) return false;
    if (w > 16384 || h > 16384) return false;

    size_t row_bytes = 1u + (size_t)w * 3u;
    size_t raw_bytes = row_bytes * (size_t)h;
    size_t num_blocks = (raw_bytes + 65534u) / 65535u;
    if (num_blocks == 0) num_blocks = 1;
    size_t zlib_bytes = 2u + raw_bytes + num_blocks * 5u + 4u;
    if (zlib_bytes > UINT32_MAX) return false;

    uint8_t *raw = malloc(raw_bytes);
    uint8_t *zbuf = malloc(zlib_bytes);
    if (!raw || !zbuf) {
        free(raw);
        free(zbuf);
        return false;
    }

    /* Pack scanlines (filter=0 + RGB24) and compute Adler-32 */
    uint32_t s1 = 1u, s2 = 0u;
    size_t ro = 0;
    for (int y = 0; y < h; y++) {
        raw[ro++] = 0u; /* Filter type 0: None */
        s1 = (s1 + 0u) % 65521u;
        s2 = (s2 + s1) % 65521u;
        const uint32_t *src = xrgb + (size_t)y * (size_t)stride_px;
        for (int x = 0; x < w; x++) {
            uint32_t px = src[x];
            uint8_t r = (uint8_t)((px >> 16) & 0xFFu);
            uint8_t g = (uint8_t)((px >> 8) & 0xFFu);
            uint8_t b = (uint8_t)(px & 0xFFu);
            raw[ro++] = r;
            raw[ro++] = g;
            raw[ro++] = b;
            s1 += r; if (s1 >= 65521u) s1 -= 65521u;
            s2 += s1; if (s2 >= 65521u) s2 -= 65521u;
            s1 += g; if (s1 >= 65521u) s1 -= 65521u;
            s2 += s1; if (s2 >= 65521u) s2 -= 65521u;
            s1 += b; if (s1 >= 65521u) s1 -= 65521u;
            s2 += s1; if (s2 >= 65521u) s2 -= 65521u;
        }
    }
    uint32_t adler = (s2 << 16) | s1;

    /* Zlib header (CMF=0x78, FLG=0x01: deflate 32K window, no dict, FCHECK ok) */
    size_t zo = 0;
    zbuf[zo++] = 0x78u;
    zbuf[zo++] = 0x01u;

    size_t off = 0;
    while (off < raw_bytes) {
        size_t chunk = raw_bytes - off;
        if (chunk > 65535u) chunk = 65535u;
        bool last = (off + chunk == raw_bytes);
        zbuf[zo++] = last ? 0x01u : 0x00u; /* BFINAL | BTYPE=00 (stored) */
        uint16_t len16 = (uint16_t)chunk;
        uint16_t nlen16 = (uint16_t)(~len16);
        zbuf[zo++] = (uint8_t)(len16 & 0xFFu);
        zbuf[zo++] = (uint8_t)((len16 >> 8) & 0xFFu);
        zbuf[zo++] = (uint8_t)(nlen16 & 0xFFu);
        zbuf[zo++] = (uint8_t)((nlen16 >> 8) & 0xFFu);
        memcpy(zbuf + zo, raw + off, chunk);
        zo += chunk;
        off += chunk;
    }
    put_be32(zbuf + zo, adler);
    zo += 4;
    free(raw);

    FILE *fp = fopen(path, "wb");
    if (!fp) {
        free(zbuf);
        return false;
    }

    static const uint8_t png_sig[8] = { 137, 80, 78, 71, 13, 10, 26, 10 };
    uint8_t ihdr[13];
    put_be32(ihdr + 0, (uint32_t)w);
    put_be32(ihdr + 4, (uint32_t)h);
    ihdr[8]  = 8; /* bit depth */
    ihdr[9]  = 2; /* truecolor RGB */
    ihdr[10] = 0; /* compression */
    ihdr[11] = 0; /* filter */
    ihdr[12] = 0; /* interlace */

    bool ok = (fwrite(png_sig, 1, 8, fp) == 8) &&
              write_png_chunk(fp, "IHDR", ihdr, 13) &&
              write_png_chunk(fp, "IDAT", zbuf, (uint32_t)zo) &&
              write_png_chunk(fp, "IEND", NULL, 0);

    if (fclose(fp) != 0) ok = false;
    free(zbuf);
    return ok;
}

/* ============================================================================
 * Headless UI Test Harness & JSON Introspection Tree
 * ============================================================================ */

bool kbit_test_init(kbit_test_t *t, int w, int h, int scale) {
    if (!t || w <= 0 || h <= 0 || w > 16384 || h > 16384) return false;
    memset(t, 0, sizeof(*t));
    t->px = calloc((size_t)w * (size_t)h, sizeof(uint32_t));
    if (!t->px) return false;
    t->w = w;
    t->h = h;
    t->scale = kbit_font_clamp_scale(scale);
    t->now_ms = 1000;
    kbit_ui_init(&t->ui);
    return true;
}

bool kbit_test_resize(kbit_test_t *t, int w, int h, int scale) {
    if (!t || w <= 0 || h <= 0 || w > 16384 || h > 16384) return false;
    uint32_t *npx = calloc((size_t)w * (size_t)h, sizeof(uint32_t));
    if (!npx) return false;
    free(t->px);
    t->px = npx;
    t->w = w;
    t->h = h;
    t->scale = kbit_font_clamp_scale(scale);
    return true;
}

void kbit_test_free(kbit_test_t *t) {
    if (!t) return;
    free(t->px);
    t->px = NULL;
    t->w = t->h = 0;
}

void kbit_test_frame(kbit_test_t *t, kbit_draw_cb fn, void *user) {
    if (!t || !t->px || !fn) return;
    kbit_canvas_t c = kbit_canvas_make(t->px, t->w, t->h, t->w, t->scale);
    kbit_ui_begin(&t->ui, c, t->now_ms);
    fn(&t->ui, user);
    kbit_ui_end(&t->ui);
}

const kbit_node_t *kbit_test_find(const kbit_test_t *t, const char *id) {
    if (!t || !id) return NULL;
    return kbit_ui_find_node(&t->ui, id);
}

static const char *widget_kind_name(kbit_widget_kind_t k) {
    switch (k) {
        case KBIT_W_CONTAINER:   return "container";
        case KBIT_W_LABEL:       return "label";
        case KBIT_W_BADGE:       return "badge";
        case KBIT_W_BUTTON:      return "button";
        case KBIT_W_TOGGLE:      return "toggle";
        case KBIT_W_CHECKBOX:    return "checkbox";
        case KBIT_W_RADIO:       return "radio";
        case KBIT_W_TAB:         return "tab";
        case KBIT_W_PILL:        return "pill";
        case KBIT_W_SLIDER:      return "slider";
        case KBIT_W_PROGRESS:    return "progress";
        case KBIT_W_TEXT_INPUT:  return "text_input";
        case KBIT_W_SCROLL_LIST: return "scroll_list";
        case KBIT_W_LIST_ITEM:   return "list_item";
        case KBIT_W_DIVIDER:     return "divider";
        case KBIT_W_TOAST:       return "toast";
        case KBIT_W_CUSTOM:      return "custom";
        case KBIT_W_KV_ROW:       return "kv_row";
        case KBIT_W_SELECT:       return "select";
        case KBIT_W_MODAL:        return "modal";
        case KBIT_W_POPOVER:      return "popover";
        case KBIT_W_MENU:         return "menu";
        case KBIT_W_DROPDOWN:     return "dropdown";
        case KBIT_W_TOOLTIP:      return "tooltip";
        case KBIT_W_TEXT_VIEW:    return "text_view";
        case KBIT_W_TABLE:        return "table";
        case KBIT_W_CANVAS:       return "canvas";
        case KBIT_W_STEPPER:      return "stepper";
        case KBIT_W_CHIP:         return "chip";
        case KBIT_W_ACCORDION:    return "accordion";
        case KBIT_W_SPLIT_HANDLE: return "split_handle";
        case KBIT_W_SCROLL_AREA:  return "scroll_area";
        case KBIT_W_TEXT_AREA:    return "text_area";
        case KBIT_W_DND_TARGET:   return "dnd_target";
        default:                  return "unknown";
    }
}

static void json_append(char *buf, size_t cap, size_t *pos, const char *s) {
    size_t n = strlen(s);
    if (*pos + n >= cap) {
        if (*pos + 1 < cap) {
            memcpy(buf + *pos, s, cap - 1 - *pos);
            *pos = cap - 1;
        }
        return;
    }
    memcpy(buf + *pos, s, n);
    *pos += n;
}

static void json_append_escaped(char *buf, size_t cap, size_t *pos, const char *s) {
    json_append(buf, cap, pos, "\"");
    for (const unsigned char *p = (const unsigned char *)(s ? s : ""); *p; p++) {
        if (*p == '"') json_append(buf, cap, pos, "\\\"");
        else if (*p == '\\') json_append(buf, cap, pos, "\\\\");
        else if (*p == '\n') json_append(buf, cap, pos, "\\n");
        else if (*p == '\r') json_append(buf, cap, pos, "\\r");
        else if (*p == '\t') json_append(buf, cap, pos, "\\t");
        else if (*p >= 0x20u) {
            char ch[2] = { (char)*p, '\0' };
            json_append(buf, cap, pos, ch);
        }
    }
    json_append(buf, cap, pos, "\"");
}

size_t kbit_test_tree_json(const kbit_ui_t *ui, char *buf, size_t cap) {
    if (!ui || !buf || cap == 0) return 0;
    size_t pos = 0;
    char tmp[256];
    snprintf(tmp, sizeof(tmp), "{\"width\":%d,\"height\":%d,\"scale\":%d,\"nodes\":[",
             ui->canvas.w, ui->canvas.h, ui->canvas.scale);
    json_append(buf, cap, &pos, tmp);

    for (int i = 0; i < ui->node_count; i++) {
        const kbit_node_t *n = &ui->nodes[i];
        if (i > 0) json_append(buf, cap, &pos, ",");
        json_append(buf, cap, &pos, "{\"id\":");
        json_append_escaped(buf, cap, &pos, n->id);
        json_append(buf, cap, &pos, ",\"kind\":");
        json_append_escaped(buf, cap, &pos, widget_kind_name(n->kind));
        json_append(buf, cap, &pos, ",\"label\":");
        json_append_escaped(buf, cap, &pos, n->label);
        json_append(buf, cap, &pos, ",\"value\":");
        json_append_escaped(buf, cap, &pos, n->value);
        snprintf(tmp, sizeof(tmp),
                 ",\"x\":%d,\"y\":%d,\"w\":%d,\"h\":%d,\"layer\":%d,"
                 "\"interactive\":%s,\"hovered\":%s,\"focused\":%s,\"active\":%s}",
                 n->rect.x, n->rect.y, n->rect.w, n->rect.h, n->layer,
                 n->interactive ? "true" : "false",
                 n->hovered ? "true" : "false",
                 n->focused ? "true" : "false",
                 n->active ? "true" : "false");
        json_append(buf, cap, &pos, tmp);
    }
    json_append(buf, cap, &pos, "]}");
    buf[pos < cap ? pos : cap - 1] = '\0';
    return pos;
}

void kbit_test_click_xy(kbit_test_t *t, int x, int y, kbit_draw_cb fn, void *user) {
    if (!t || !fn) return;
    kbit_ui_mouse_move(&t->ui, x, y);
    kbit_ui_mouse_button_time(&t->ui, x, y, KBIT_BTN_LEFT, true, (uint32_t)t->now_ms);
    kbit_test_frame(t, fn, user);
    kbit_ui_mouse_button_time(&t->ui, x, y, KBIT_BTN_LEFT, false, (uint32_t)t->now_ms);
    kbit_test_frame(t, fn, user);
}

bool kbit_test_click(kbit_test_t *t, const char *id, kbit_draw_cb fn, void *user) {
    if (!t || !id || !fn) return false;
    if (t->ui.node_count == 0) kbit_test_frame(t, fn, user);
    const kbit_node_t *n = kbit_test_find(t, id);
    if (!n || n->rect.w <= 0 || n->rect.h <= 0) return false;
    int cx = n->rect.x + n->rect.w / 2;
    int cy = n->rect.y + n->rect.h / 2;
    kbit_test_click_xy(t, cx, cy, fn, user);
    return true;
}

void kbit_test_move(kbit_test_t *t, int x, int y, kbit_draw_cb fn, void *user) {
    if (!t || !fn) return;
    kbit_ui_mouse_move(&t->ui, x, y);
    kbit_test_frame(t, fn, user);
}

void kbit_test_mouse_down(kbit_test_t *t, int x, int y, uint32_t btn,
                          kbit_draw_cb fn, void *user) {
    if (!t || !fn) return;
    kbit_ui_mouse_move(&t->ui, x, y);
    kbit_ui_mouse_button_time(&t->ui, x, y, btn, true, (uint32_t)t->now_ms);
    kbit_test_frame(t, fn, user);
}

void kbit_test_mouse_up(kbit_test_t *t, int x, int y, uint32_t btn,
                        kbit_draw_cb fn, void *user) {
    if (!t || !fn) return;
    kbit_ui_mouse_move(&t->ui, x, y);
    kbit_ui_mouse_button_time(&t->ui, x, y, btn, false, (uint32_t)t->now_ms);
    kbit_test_frame(t, fn, user);
}

void kbit_test_rclick_xy(kbit_test_t *t, int x, int y, kbit_draw_cb fn, void *user) {
    if (!t || !fn) return;
    kbit_ui_mouse_move(&t->ui, x, y);
    kbit_ui_mouse_button_time(&t->ui, x, y, KBIT_BTN_RIGHT, true, (uint32_t)t->now_ms);
    kbit_test_frame(t, fn, user);
    kbit_ui_mouse_button_time(&t->ui, x, y, KBIT_BTN_RIGHT, false, (uint32_t)t->now_ms);
    kbit_test_frame(t, fn, user);
}

bool kbit_test_rclick(kbit_test_t *t, const char *id, kbit_draw_cb fn, void *user) {
    if (!t || !id || !fn) return false;
    if (t->ui.node_count == 0) kbit_test_frame(t, fn, user);
    const kbit_node_t *n = kbit_test_find(t, id);
    if (!n || n->rect.w <= 0 || n->rect.h <= 0) return false;
    kbit_test_rclick_xy(t, n->rect.x + n->rect.w / 2, n->rect.y + n->rect.h / 2, fn, user);
    return true;
}

void kbit_test_mclick_xy(kbit_test_t *t, int x, int y, kbit_draw_cb fn, void *user) {
    if (!t || !fn) return;
    kbit_ui_mouse_move(&t->ui, x, y);
    kbit_ui_mouse_button_time(&t->ui, x, y, KBIT_BTN_MIDDLE, true, (uint32_t)t->now_ms);
    kbit_test_frame(t, fn, user);
    kbit_ui_mouse_button_time(&t->ui, x, y, KBIT_BTN_MIDDLE, false, (uint32_t)t->now_ms);
    kbit_test_frame(t, fn, user);
}

void kbit_test_dblclick_xy(kbit_test_t *t, int x, int y, kbit_draw_cb fn, void *user) {
    if (!t || !fn) return;
    if (t->ui.last_click_btn == KBIT_BTN_LEFT &&
        (t->now_ms - t->ui.last_click_ms) >= 0 &&
        (t->now_ms - t->ui.last_click_ms) <= 400) {
        t->now_ms += 450;
    }
    kbit_test_click_xy(t, x, y, fn, user);
    t->now_ms += 50;
    kbit_test_click_xy(t, x, y, fn, user);
}

bool kbit_test_dblclick(kbit_test_t *t, const char *id, kbit_draw_cb fn, void *user) {
    if (!t || !id || !fn) return false;
    if (t->ui.node_count == 0) kbit_test_frame(t, fn, user);
    const kbit_node_t *n = kbit_test_find(t, id);
    if (!n || n->rect.w <= 0 || n->rect.h <= 0) return false;
    kbit_test_dblclick_xy(t, n->rect.x + n->rect.w / 2, n->rect.y + n->rect.h / 2, fn, user);
    return true;
}

void kbit_test_tripleclick_xy(kbit_test_t *t, int x, int y, kbit_draw_cb fn, void *user) {
    if (!t || !fn) return;
    if (t->ui.last_click_btn == KBIT_BTN_LEFT &&
        (t->now_ms - t->ui.last_click_ms) >= 0 &&
        (t->now_ms - t->ui.last_click_ms) <= 400) {
        t->now_ms += 450;
    }
    kbit_test_click_xy(t, x, y, fn, user);
    t->now_ms += 50;
    kbit_test_click_xy(t, x, y, fn, user);
    t->now_ms += 50;
    kbit_test_click_xy(t, x, y, fn, user);
}

void kbit_test_drag_xy(kbit_test_t *t, int x0, int y0, int x1, int y1,
                       int steps, kbit_draw_cb fn, void *user) {
    if (!t || !fn) return;
    if (steps < 1) steps = 1;
    kbit_ui_mouse_move(&t->ui, x0, y0);
    kbit_ui_mouse_button(&t->ui, x0, y0, KBIT_BTN_LEFT, true);
    kbit_test_frame(t, fn, user);
    for (int i = 1; i <= steps; i++) {
        int x = x0 + (int)((int64_t)(x1 - x0) * i / steps);
        int y = y0 + (int)((int64_t)(y1 - y0) * i / steps);
        kbit_ui_mouse_move(&t->ui, x, y);
        kbit_test_frame(t, fn, user);
    }
    kbit_ui_mouse_button(&t->ui, x1, y1, KBIT_BTN_LEFT, false);
    kbit_test_frame(t, fn, user);
}

bool kbit_test_drag(kbit_test_t *t, const char *id, float to_frac_x, float to_frac_y,
                    kbit_draw_cb fn, void *user) {
    if (!t || !id || !fn) return false;
    if (t->ui.node_count == 0) kbit_test_frame(t, fn, user);
    const kbit_node_t *n = kbit_test_find(t, id);
    if (!n || n->rect.w <= 0 || n->rect.h <= 0) return false;
    if (to_frac_x < 0.0f) to_frac_x = 0.0f;
    if (to_frac_x > 1.0f) to_frac_x = 1.0f;
    if (to_frac_y < 0.0f) to_frac_y = 0.0f;
    if (to_frac_y > 1.0f) to_frac_y = 1.0f;
    int x0 = n->rect.x + n->rect.w / 2;
    int y0 = n->rect.y + n->rect.h / 2;
    int x1 = n->rect.x + (int)((float)(n->rect.w - 1) * to_frac_x + 0.5f);
    int y1 = n->rect.y + (int)((float)(n->rect.h - 1) * to_frac_y + 0.5f);
    kbit_test_drag_xy(t, x0, y0, x1, y1, 4, fn, user);
    return true;
}

void kbit_test_key(kbit_test_t *t, uint32_t keysym, uint32_t mods,
                   kbit_draw_cb fn, void *user) {
    if (!t || !fn) return;
    kbit_ui_key(&t->ui, keysym, mods, "");
    kbit_test_frame(t, fn, user);
}

void kbit_test_type(kbit_test_t *t, const char *utf8, kbit_draw_cb fn, void *user) {
    if (!t || !utf8 || !fn) return;
    const char *p = utf8;
    while (*p) {
        const char *start = p;
        uint32_t cp = kbit_utf8_next(&p);
        if (cp == 0) break;
        size_t clen = (size_t)(p - start);
        char ch[8];
        if (clen >= sizeof(ch)) continue;
        memcpy(ch, start, clen);
        ch[clen] = '\0';
        kbit_ui_key(&t->ui, cp, 0, ch);
        kbit_test_frame(t, fn, user);
    }
}

bool kbit_test_scroll(kbit_test_t *t, const char *id_or_null, double delta_y,
                      kbit_draw_cb fn, void *user) {
    return kbit_test_hscroll(t, id_or_null, 0.0, delta_y, fn, user);
}

bool kbit_test_hscroll(kbit_test_t *t, const char *id_or_null, double dx,
                       double dy, kbit_draw_cb fn, void *user) {
    if (!t || !fn) return false;
    if (t->ui.node_count == 0) kbit_test_frame(t, fn, user);
    if (id_or_null && *id_or_null) {
        const kbit_node_t *n = kbit_test_find(t, id_or_null);
        if (!n) return false;
        kbit_ui_mouse_move(&t->ui, n->rect.x + n->rect.w / 2, n->rect.y + n->rect.h / 2);
    }
    kbit_ui_scroll_xy(&t->ui, dx, dy);
    kbit_test_frame(t, fn, user);
    return true;
}

void kbit_test_advance_ms(kbit_test_t *t, int64_t delta_ms) {
    if (!t || delta_ms <= 0) return;
    t->now_ms += delta_ms;
    kbit_ui_set_time(&t->ui, t->now_ms);
}

void kbit_test_drop_files(kbit_ui_t *ui, int x, int y, const char *paths) {
    if (!ui) return;
    kbit_ui_drop_files(ui, x, y, paths);
}

void kbit_test_ime_preedit(kbit_ui_t *ui, const char *utf8, int c0, int c1) {
    if (!ui) return;
    kbit_ui_ime_preedit(ui, utf8, c0, c1);
}

void kbit_test_ime_commit(kbit_ui_t *ui, const char *utf8) {
    if (!ui) return;
    kbit_ui_ime_commit(ui, utf8);
}

/* ============================================================================
 * Automatic Layout Linter
 * ============================================================================ */

static bool is_ancestor(const kbit_ui_t *ui, int anc, int idx) {
    int cur = ui->nodes[idx].parent_idx;
    int guard = 0;
    while (cur >= 0 && cur < ui->node_count && guard++ < KBIT_UI_MAX_NODES) {
        if (cur == anc) return true;
        cur = ui->nodes[cur].parent_idx;
    }
    return false;
}

static bool has_scroll_area_ancestor(const kbit_ui_t *ui, int idx) {
    int cur = ui->nodes[idx].parent_idx;
    int guard = 0;
    while (cur >= 0 && cur < ui->node_count && guard++ < KBIT_UI_MAX_NODES) {
        if (ui->nodes[cur].kind == KBIT_W_SCROLL_AREA) return true;
        cur = ui->nodes[cur].parent_idx;
    }
    return false;
}

static void record_issue(kbit_lint_issue_t *out, int max_issues, int *count,
                         kbit_lint_kind_t kind, const char *a, const char *b,
                         const char *detail) {
    if (*count < max_issues && out) {
        kbit_lint_issue_t *is = &out[*count];
        memset(is, 0, sizeof(*is));
        is->kind = kind;
        if (a) snprintf(is->id_a, sizeof(is->id_a), "%s", a);
        if (b) snprintf(is->id_b, sizeof(is->id_b), "%s", b);
        if (detail) snprintf(is->detail, sizeof(is->detail), "%s", detail);
    }
    (*count)++;
}

int kbit_test_lint(const kbit_ui_t *ui, kbit_lint_issue_t *out, int max_issues) {
    if (!ui) return 0;
    int issues = 0;
    int vw = ui->canvas.w;
    int vh = ui->canvas.h;

    if (kbit_ui_overflowed(ui)) {
        char msg[128];
        snprintf(msg, sizeof(msg),
                 "node_overflow: %d node(s) exceeded KBIT_UI_MAX_NODES (%d)",
                 kbit_ui_overflow_count(ui), KBIT_UI_MAX_NODES);
        record_issue(out, max_issues, &issues, KBIT_LINT_OOB,
                     "node_overflow", NULL, msg);
    }

    for (int i = 0; i < ui->node_count; i++) {
        const kbit_node_t *a = &ui->nodes[i];
        if (a->rect.w <= 0 || a->rect.h <= 0) {
            record_issue(out, max_issues, &issues, KBIT_LINT_ZERO_SIZE,
                         a->id, NULL, "widget has zero or negative dimensions");
            continue;
        }
        /* Out-of-bounds vs viewport (skip children intentionally clipped in scroll_area) */
        if (has_scroll_area_ancestor(ui, i)) {
            /* Intentionally scrollable content may exceed scroll_area/viewport bounds */
        } else if (a->rect.x < 0 || a->rect.y < 0 ||
                   a->rect.x + a->rect.w > vw || a->rect.y + a->rect.h > vh) {
            char msg[128];
            snprintf(msg, sizeof(msg), "rect (%d,%d %dx%d) exceeds viewport %dx%d",
                     a->rect.x, a->rect.y, a->rect.w, a->rect.h, vw, vh);
            record_issue(out, max_issues, &issues, KBIT_LINT_OOB, a->id, NULL, msg);
        } else if (a->parent_idx >= 0 && a->parent_idx < ui->node_count &&
                   a->kind != KBIT_W_TOAST && a->kind != KBIT_W_MODAL) {
            const kbit_node_t *p = &ui->nodes[a->parent_idx];
            if (a->rect.x < p->rect.x || a->rect.y < p->rect.y ||
                a->rect.x + a->rect.w > p->rect.x + p->rect.w ||
                a->rect.y + a->rect.h > p->rect.y + p->rect.h) {
                char msg[128];
                snprintf(msg, sizeof(msg), "rect overflows parent %s", p->id);
                record_issue(out, max_issues, &issues, KBIT_LINT_OOB, a->id, p->id, msg);
            }
        }
        if (a->interactive && a->clipped_label) {
            record_issue(out, max_issues, &issues, KBIT_LINT_CLIPPED_LABEL,
                         a->id, NULL, "interactive widget label is truncated");
        }
    }

    /* Pairwise overlap & duplicate ID checks on interactive widgets */
    for (int i = 0; i < ui->node_count; i++) {
        const kbit_node_t *a = &ui->nodes[i];
        if (!a->interactive || a->rect.w <= 0 || a->rect.h <= 0) continue;
        for (int j = i + 1; j < ui->node_count; j++) {
            const kbit_node_t *b = &ui->nodes[j];
            if (!b->interactive || b->rect.w <= 0 || b->rect.h <= 0) continue;

            if (a->id[0] && strcmp(a->id, b->id) == 0) {
                record_issue(out, max_issues, &issues, KBIT_LINT_DUP_ID,
                             a->id, b->id, "duplicate interactive widget id");
            }
            if (a->layer != b->layer) continue;
            if (is_ancestor(ui, i, j) || is_ancestor(ui, j, i)) continue;
            kbit_rect_t inter = kbit_rect_intersect(a->rect, b->rect);
            if (inter.w > 0 && inter.h > 0) {
                char msg[128];
                snprintf(msg, sizeof(msg), "overlaps by %dx%d at (%d,%d)",
                         inter.w, inter.h, inter.x, inter.y);
                record_issue(out, max_issues, &issues, KBIT_LINT_OVERLAP,
                             a->id, b->id, msg);
            }
        }
    }
    return issues;
}
