#include "kbit.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

/* ---- Zero-Dep Pure-C Uncompressed PNG Writer (streaming stored blocks) ---- */

static uint32_t g_crc32_tab[16][256];
static bool     g_crc32_ready;

static inline uint32_t load_le32(const uint8_t *p) {
    return (uint32_t)p[0] | ((uint32_t)p[1] << 8) | ((uint32_t)p[2] << 16) | ((uint32_t)p[3] << 24);
}
static inline void put_be32(uint8_t *p, uint32_t v) {
    p[0] = (uint8_t)(v >> 24); p[1] = (uint8_t)(v >> 16); p[2] = (uint8_t)(v >> 8); p[3] = (uint8_t)v;
}

#define PNG_CRC4(t, w) (g_crc32_tab[(t) + 3][(w) & 255u] ^ g_crc32_tab[(t) + 2][((w) >> 8) & 255u] ^ \
                        g_crc32_tab[(t) + 1][((w) >> 16) & 255u] ^ g_crc32_tab[(t)][(w) >> 24])

static uint32_t png_crc32(uint32_t crc, const uint8_t *p, size_t len) {
    if (!g_crc32_ready) {
        for (uint32_t i = 0; i < 256u; i++) {
            uint32_t c = i;
            for (int b = 0; b < 8; b++) c = (c & 1u) ? (0xEDB88320u ^ (c >> 1)) : (c >> 1);
            g_crc32_tab[0][i] = c;
        }
        for (uint32_t i = 0; i < 256u; i++) {
            uint32_t c = g_crc32_tab[0][i];
            for (int t = 1; t < 16; t++) g_crc32_tab[t][i] = c = (c >> 8) ^ g_crc32_tab[0][c & 255u];
        }
        g_crc32_ready = true;
    }
    for (; len >= 16u; p += 16, len -= 16) {
        uint32_t w0 = crc ^ load_le32(p), w1 = load_le32(p + 4), w2 = load_le32(p + 8), w3 = load_le32(p + 12);
        crc = PNG_CRC4(12, w0) ^ PNG_CRC4(8, w1) ^ PNG_CRC4(4, w2) ^ PNG_CRC4(0, w3);
    }
    while (len--) crc = (crc >> 8) ^ g_crc32_tab[0][(crc ^ *p++) & 255u];
    return crc;
}

static void png_adler32(const uint8_t *p, size_t len, uint32_t *s1p, uint32_t *s2p) {
    uint32_t s1 = *s1p, s2 = *s2p;
    while (len > 0) {
        size_t n = len > 5552u ? 5552u : len;
        len -= n;
        for (; n >= 8u; p += 8, n -= 8) {
            s1 += p[0]; s2 += s1; s1 += p[1]; s2 += s1; s1 += p[2]; s2 += s1; s1 += p[3]; s2 += s1;
            s1 += p[4]; s2 += s1; s1 += p[5]; s2 += s1; s1 += p[6]; s2 += s1; s1 += p[7]; s2 += s1;
        }
        while (n--) { s1 += *p++; s2 += s1; }
        s1 %= 65521u; s2 %= 65521u;
    }
    *s1p = s1; *s2p = s2;
}

bool kbit_png_write(const char *path, const uint32_t *xrgb, int w, int h, int stride_px) {
    if (!path || !*path || !xrgb || w <= 0 || h <= 0 || stride_px < w || w > 16384 || h > 16384) return false;
    size_t row_bytes = 1u + (size_t)w * 3u;
    size_t rows_per_blk = 65535u / row_bytes;
    size_t num_blocks = ((size_t)h + rows_per_blk - 1u) / rows_per_blk;
    size_t zlib_bytes = 2u + row_bytes * (size_t)h + num_blocks * 5u + 4u;
    if (zlib_bytes > UINT32_MAX) return false;

    FILE *fp = fopen(path, "wb");
    if (!fp) return false;
    setvbuf(fp, NULL, _IONBF, 0);

    uint8_t hdr[43] = {
        137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 'I', 'H', 'D', 'R',
        0, 0, 0, 0, 0, 0, 0, 0, 8, 2, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 'I', 'D', 'A', 'T', 0x78u, 0x01u
    };
    put_be32(hdr + 16, (uint32_t)w); put_be32(hdr + 20, (uint32_t)h);
    put_be32(hdr + 29, png_crc32(0xFFFFFFFFu, hdr + 12, 17) ^ 0xFFFFFFFFu);
    put_be32(hdr + 33, (uint32_t)zlib_bytes);
    uint32_t idat_crc = png_crc32(0xFFFFFFFFu, hdr + 37, 6), s1 = 1u, s2 = 0u;
    bool ok = (fwrite(hdr, 1, sizeof(hdr), fp) == sizeof(hdr));

    uint8_t blk[65540];
    for (int y = 0; y < h && ok; ) {
        size_t nrows = (size_t)(h - y);
        if (nrows > rows_per_blk) nrows = rows_per_blk;
        size_t chunk = nrows * row_bytes;
        uint16_t l16 = (uint16_t)chunk, nl16 = (uint16_t)~l16;
        blk[0] = (y + (int)nrows == h) ? 0x01u : 0x00u;
        blk[1] = (uint8_t)(l16 & 255u);  blk[2] = (uint8_t)(l16 >> 8);
        blk[3] = (uint8_t)(nl16 & 255u); blk[4] = (uint8_t)(nl16 >> 8);

        uint8_t *d = blk + 5;
        for (size_t r = 0; r < nrows; r++, y++) {
            const uint32_t *sp = xrgb + (size_t)y * (size_t)stride_px;
            *d++ = 0u;
            int x = 0;
            for (; x + 4 <= w; x += 4, d += 12) {
                uint32_t p0 = sp[x], p1 = sp[x + 1], p2 = sp[x + 2], p3 = sp[x + 3];
                d[0] = (uint8_t)(p0 >> 16); d[1] = (uint8_t)(p0 >> 8); d[2] = (uint8_t)p0;
                d[3] = (uint8_t)(p1 >> 16); d[4] = (uint8_t)(p1 >> 8); d[5] = (uint8_t)p1;
                d[6] = (uint8_t)(p2 >> 16); d[7] = (uint8_t)(p2 >> 8); d[8] = (uint8_t)p2;
                d[9] = (uint8_t)(p3 >> 16); d[10] = (uint8_t)(p3 >> 8); d[11] = (uint8_t)p3;
            }
            for (; x < w; x++, d += 3) { uint32_t px = sp[x]; d[0] = (uint8_t)(px >> 16); d[1] = (uint8_t)(px >> 8); d[2] = (uint8_t)px; }
        }
        png_adler32(blk + 5, chunk, &s1, &s2);
        idat_crc = png_crc32(idat_crc, blk, 5u + chunk);
        if (fwrite(blk, 1, 5u + chunk, fp) != 5u + chunk) ok = false;
    }
    if (ok) {
        uint8_t tail[20] = { 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 'I', 'E', 'N', 'D', 0xAEu, 0x42u, 0x60u, 0x82u };
        put_be32(tail, (s2 << 16) | s1);
        put_be32(tail + 4, png_crc32(idat_crc, tail, 4) ^ 0xFFFFFFFFu);
        ok = (fwrite(tail, 1, sizeof(tail), fp) == sizeof(tail));
    }
    return (fclose(fp) == 0) && ok;
}

/* ---- Headless UI Test Harness, Capabilities & JSON Introspection Tree ---- */

static const char *const k_widget_names[] = {
    "container", "label", "badge", "button", "toggle", "checkbox", "radio", "tab", "pill",
    "slider", "progress", "text_input", "scroll_list", "list_item", "divider", "toast",
    "custom", "kv_row", "select", "modal", "popover", "menu", "dropdown", "tooltip",
    "text_view", "table", "canvas", "stepper", "chip", "accordion", "split_handle",
    "scroll_area", "text_area", "dnd_target"
};
_Static_assert(sizeof(k_widget_names) / sizeof(k_widget_names[0]) == KBIT_W_DND_TARGET + 1, "widget names mismatch");

bool kbit_test_resize(kbit_test_t *t, int w, int h, int scale) {
    if (!t || w <= 0 || h <= 0 || w > 16384 || h > 16384) return false;
    uint32_t *npx = calloc((size_t)w * (size_t)h, sizeof(uint32_t));
    if (!npx) return false;
    free(t->px); t->px = npx; t->w = w; t->h = h; t->scale = kbit_font_clamp_scale(scale);
    return true;
}
bool kbit_test_init(kbit_test_t *t, int w, int h, int scale) {
    if (!t) return false;
    memset(t, 0, sizeof(*t));
    if (!kbit_test_resize(t, w, h, scale)) return false;
    t->now_ms = 1000; kbit_ui_init(&t->ui);
    return true;
}
void kbit_test_free(kbit_test_t *t) { if (t) { free(t->px); t->px = NULL; t->w = t->h = 0; } }
const kbit_node_t *kbit_test_find(const kbit_test_t *t, const char *id) { return (t && id) ? kbit_ui_find_node(&t->ui, id) : NULL; }
void kbit_test_frame(kbit_test_t *t, kbit_draw_cb fn, void *u) {
    if (!t || !t->px || !fn) return;
    kbit_ui_begin(&t->ui, kbit_canvas_make(t->px, t->w, t->h, t->w, t->scale), t->now_ms);
    fn(&t->ui, u); kbit_ui_end(&t->ui);
}

int kbit_test_capabilities_json(char *buf, size_t cap) {
    if (!buf || cap == 0) return -1;
    int n = snprintf(buf, cap,
        "{\"framework\":\"kbit\",\"version\":\"%s\",\"version_major\":%d,\"version_minor\":%d,"
        "\"version_patch\":%d,\"language\":\"C11\",\"threads\":1,\"malloc_per_frame\":false,"
        "\"limits\":{\"ui_max_nodes\":%d,\"ui_max_stack\":%d,\"overlay_stack_max\":%d,"
        "\"loop_max_fds\":%d,\"loop_max_timers\":%d,\"table_max_cols\":%d,\"ipc_max_clients\":%d},"
        "\"widget_count\":%zu,\"features\":[\"wayland\",\"fractional_scale\",\"csd\",\"ssd\","
        "\"clipboard\",\"primary_selection\",\"ime\",\"dnd\",\"popups\",\"subsurfaces\","
        "\"headless_test\",\"layout_linter\",\"png_snapshot\",\"toml\",\"ipc\",\"proc\","
        "\"portal_picker\",\"inspect_socket\"],\"inspect_commands\":[\"INFO\",\"TREE\",\"LINT\","
        "\"CLICK\",\"MOVE\",\"DRAG\",\"DBLCLICK\",\"RCLICK\",\"SCROLL\",\"HSCROLL\",\"KEY\","
        "\"TYPE\",\"SNAP\",\"QUIT\"]}",
        KBIT_VERSION_STR, KBIT_VERSION_MAJOR, KBIT_VERSION_MINOR, KBIT_VERSION_PATCH,
        KBIT_UI_MAX_NODES, KBIT_UI_MAX_STACK, KBIT_UI_OVERLAY_STACK_MAX, KBIT_LOOP_MAX_FDS,
        KBIT_LOOP_MAX_TIMERS, KBIT_TABLE_MAX_COLS, KBIT_IPC_MAX_CLIENTS,
        sizeof(k_widget_names) / sizeof(k_widget_names[0]));
    return n < 0 ? -1 : ((size_t)n >= cap ? (int)(cap - 1) : n);
}

static void json_put_n(char *buf, size_t cap, size_t *pos, const char *s, size_t n) {
    size_t rem = (*pos + 1 < cap) ? (cap - 1 - *pos) : 0;
    if (n > rem) n = rem;
    if (n > 0) { memcpy(buf + *pos, s, n); *pos += n; }
}
static void json_put_esc(char *buf, size_t cap, size_t *pos, const char *s) {
    json_put_n(buf, cap, pos, "\"", 1);
    for (const unsigned char *p = (const unsigned char *)(s ? s : ""); *p; p++) {
        char esc = (*p == '"') ? '"' : (*p == '\\') ? '\\' :
                   (*p == '\n') ? 'n' : (*p == '\r') ? 'r' : (*p == '\t') ? 't' : '\0';
        if (esc) { char pair[2] = { '\\', esc }; json_put_n(buf, cap, pos, pair, 2); }
        else if (*p >= 0x20u) { char ch = (char)*p; json_put_n(buf, cap, pos, &ch, 1); }
    }
    json_put_n(buf, cap, pos, "\"", 1);
}

size_t kbit_test_tree_json(const kbit_ui_t *ui, char *buf, size_t cap) {
    if (!ui || !buf || cap == 0) return 0;
    size_t pos = 0;
    char tmp[256];
    int n = snprintf(tmp, sizeof(tmp), "{\"width\":%d,\"height\":%d,\"scale\":%d,\"nodes\":[",
                     ui->canvas.w, ui->canvas.h, ui->canvas.scale);
    if (n > 0) json_put_n(buf, cap, &pos, tmp, (size_t)n);
    for (int i = 0; i < ui->node_count; i++) {
        const kbit_node_t *nd = &ui->nodes[i];
        size_t kidx = (size_t)nd->kind;
        json_put_n(buf, cap, &pos, i > 0 ? ",{\"id\":" : "{\"id\":", i > 0 ? 7u : 6u); json_put_esc(buf, cap, &pos, nd->id);
        json_put_n(buf, cap, &pos, ",\"kind\":", 8);
        json_put_esc(buf, cap, &pos, kidx < sizeof(k_widget_names) / sizeof(k_widget_names[0]) ? k_widget_names[kidx] : "unknown");
        json_put_n(buf, cap, &pos, ",\"label\":", 9); json_put_esc(buf, cap, &pos, nd->label);
        json_put_n(buf, cap, &pos, ",\"value\":", 9); json_put_esc(buf, cap, &pos, nd->value);
        n = snprintf(tmp, sizeof(tmp), ",\"x\":%d,\"y\":%d,\"w\":%d,\"h\":%d,\"layer\":%d,"
                     "\"interactive\":%s,\"hovered\":%s,\"focused\":%s,\"active\":%s}",
                     nd->rect.x, nd->rect.y, nd->rect.w, nd->rect.h, nd->layer,
                     nd->interactive ? "true" : "false", nd->hovered ? "true" : "false",
                     nd->focused ? "true" : "false", nd->active ? "true" : "false");
        if (n > 0) json_put_n(buf, cap, &pos, tmp, (size_t)n);
    }
    json_put_n(buf, cap, &pos, "]}", 2);
    buf[pos < cap ? pos : cap - 1] = '\0';
    return pos;
}

static const kbit_node_t *test_resolve(kbit_test_t *t, const char *id, kbit_draw_cb fn, void *u) {
    if (!t || !id || !fn) return NULL;
    if (t->ui.node_count == 0) kbit_test_frame(t, fn, u);
    return kbit_test_find(t, id);
}
static void test_btn_xy(kbit_test_t *t, int x, int y, uint32_t btn, bool pressed, kbit_draw_cb fn, void *u) {
    if (!t || !fn) return;
    kbit_ui_mouse_move(&t->ui, x, y);
    kbit_ui_mouse_button_time(&t->ui, x, y, btn, pressed, (uint32_t)t->now_ms);
    kbit_test_frame(t, fn, u);
}
static void test_clicks_xy(kbit_test_t *t, int x, int y, uint32_t btn, int count, kbit_draw_cb fn, void *u) {
    if (!t || !fn) return;
    if (count > 1 && t->ui.last_click_btn == btn &&
        ((uint32_t)t->now_ms - (uint32_t)t->ui.last_click_ms) <= 400u) t->now_ms += 450;
    for (int i = 0; i < count; i++) {
        if (i > 0) t->now_ms += 50;
        test_btn_xy(t, x, y, btn, true, fn, u);
        test_btn_xy(t, x, y, btn, false, fn, u);
    }
}
static bool test_clicks_id(kbit_test_t *t, const char *id, uint32_t btn, int count, kbit_draw_cb fn, void *u) {
    const kbit_node_t *n = test_resolve(t, id, fn, u);
    if (!n || n->rect.w <= 0 || n->rect.h <= 0) return false;
    test_clicks_xy(t, n->rect.x + n->rect.w / 2, n->rect.y + n->rect.h / 2, btn, count, fn, u);
    return true;
}

void kbit_test_move(kbit_test_t *t, int x, int y, kbit_draw_cb fn, void *u) { if (t && fn) { kbit_ui_mouse_move(&t->ui, x, y); kbit_test_frame(t, fn, u); } }
void kbit_test_mouse_down(kbit_test_t *t, int x, int y, uint32_t b, kbit_draw_cb fn, void *u) { test_btn_xy(t, x, y, b, true, fn, u); }
void kbit_test_mouse_up(kbit_test_t *t, int x, int y, uint32_t b, kbit_draw_cb fn, void *u) { test_btn_xy(t, x, y, b, false, fn, u); }
void kbit_test_click_xy(kbit_test_t *t, int x, int y, kbit_draw_cb fn, void *u) { test_clicks_xy(t, x, y, KBIT_BTN_LEFT, 1, fn, u); }
bool kbit_test_click(kbit_test_t *t, const char *id, kbit_draw_cb fn, void *u) { return test_clicks_id(t, id, KBIT_BTN_LEFT, 1, fn, u); }
void kbit_test_rclick_xy(kbit_test_t *t, int x, int y, kbit_draw_cb fn, void *u) { test_clicks_xy(t, x, y, KBIT_BTN_RIGHT, 1, fn, u); }
bool kbit_test_rclick(kbit_test_t *t, const char *id, kbit_draw_cb fn, void *u) { return test_clicks_id(t, id, KBIT_BTN_RIGHT, 1, fn, u); }
void kbit_test_mclick_xy(kbit_test_t *t, int x, int y, kbit_draw_cb fn, void *u) { test_clicks_xy(t, x, y, KBIT_BTN_MIDDLE, 1, fn, u); }
void kbit_test_dblclick_xy(kbit_test_t *t, int x, int y, kbit_draw_cb fn, void *u) { test_clicks_xy(t, x, y, KBIT_BTN_LEFT, 2, fn, u); }
bool kbit_test_dblclick(kbit_test_t *t, const char *id, kbit_draw_cb fn, void *u) { return test_clicks_id(t, id, KBIT_BTN_LEFT, 2, fn, u); }
void kbit_test_tripleclick_xy(kbit_test_t *t, int x, int y, kbit_draw_cb fn, void *u) { test_clicks_xy(t, x, y, KBIT_BTN_LEFT, 3, fn, u); }

void kbit_test_drag_xy(kbit_test_t *t, int x0, int y0, int x1, int y1, int steps, kbit_draw_cb fn, void *u) {
    if (!t || !fn) return;
    if (steps < 1) steps = 1;
    test_btn_xy(t, x0, y0, KBIT_BTN_LEFT, true, fn, u);
    for (int i = 1; i <= steps; i++)
        kbit_test_move(t, (int)((int64_t)x0 + ((int64_t)x1 - (int64_t)x0) * i / steps),
                       (int)((int64_t)y0 + ((int64_t)y1 - (int64_t)y0) * i / steps), fn, u);
    test_btn_xy(t, x1, y1, KBIT_BTN_LEFT, false, fn, u);
}
bool kbit_test_drag(kbit_test_t *t, const char *id, float fx, float fy, kbit_draw_cb fn, void *u) {
    const kbit_node_t *n = test_resolve(t, id, fn, u);
    if (!n || n->rect.w <= 0 || n->rect.h <= 0) return false;
    fx = fx < 0.0f ? 0.0f : fx > 1.0f ? 1.0f : fx; fy = fy < 0.0f ? 0.0f : fy > 1.0f ? 1.0f : fy;
    kbit_test_drag_xy(t, n->rect.x + n->rect.w / 2, n->rect.y + n->rect.h / 2,
                      n->rect.x + (int)((float)(n->rect.w - 1) * fx + 0.5f),
                      n->rect.y + (int)((float)(n->rect.h - 1) * fy + 0.5f), 4, fn, u);
    return true;
}
void kbit_test_key(kbit_test_t *t, uint32_t sym, uint32_t mods, kbit_draw_cb fn, void *u) { if (t && fn) { kbit_ui_key(&t->ui, sym, mods, ""); kbit_test_frame(t, fn, u); } }
void kbit_test_type(kbit_test_t *t, const char *utf8, kbit_draw_cb fn, void *u) {
    if (!t || !utf8 || !fn) return;
    for (const char *p = utf8; *p; ) {
        const char *start = p;
        uint32_t cp = kbit_utf8_next(&p);
        size_t clen = (size_t)(p - start);
        char ch[8];
        if (cp == 0) break;
        if (clen < sizeof(ch)) { memcpy(ch, start, clen); ch[clen] = '\0'; kbit_ui_key(&t->ui, cp, 0, ch); kbit_test_frame(t, fn, u); }
    }
}
bool kbit_test_scroll(kbit_test_t *t, const char *id, double dy, kbit_draw_cb fn, void *u) { return kbit_test_hscroll(t, id, 0.0, dy, fn, u); }
bool kbit_test_hscroll(kbit_test_t *t, const char *id, double dx, double dy, kbit_draw_cb fn, void *u) {
    if (!t || !fn) return false;
    if (t->ui.node_count == 0) kbit_test_frame(t, fn, u);
    if (id && *id) {
        const kbit_node_t *n = kbit_test_find(t, id);
        if (!n) return false;
        kbit_ui_mouse_move(&t->ui, n->rect.x + n->rect.w / 2, n->rect.y + n->rect.h / 2);
    }
    kbit_ui_scroll_xy(&t->ui, dx, dy); kbit_test_frame(t, fn, u);
    return true;
}
void kbit_test_advance_ms(kbit_test_t *t, int64_t ms) { if (t && ms > 0) { t->now_ms += ms; kbit_ui_set_time(&t->ui, t->now_ms); } }
void kbit_test_drop_files(kbit_ui_t *ui, int x, int y, const char *p) { if (ui) kbit_ui_drop_files(ui, x, y, p); }
void kbit_test_ime_preedit(kbit_ui_t *ui, const char *s, int c0, int c1) { if (ui) kbit_ui_ime_preedit(ui, s, c0, c1); }
void kbit_test_ime_commit(kbit_ui_t *ui, const char *s) { if (ui) kbit_ui_ime_commit(ui, s); }

/* ---- Automatic Layout Linter (O(N) dup-ID hash + O(N) scroll + sweep) ---- */

typedef struct { int idx, layer; int64_t a0, a1, b0, b1; } lint_box_t;
static bool is_ancestor(const kbit_ui_t *ui, int ncount, int anc, int idx) {
    for (int cur = ui->nodes[idx].parent_idx, g = 0; cur >= 0 && cur < ncount && g++ < ncount; cur = ui->nodes[cur].parent_idx)
        if (cur == anc) return true;
    return false;
}
static void record_issue(kbit_lint_issue_t *out, int max_issues, int *count,
                         kbit_lint_kind_t kind, const char *a, const char *b, const char *detail) {
    if (*count < max_issues && out) {
        kbit_lint_issue_t *is = &out[*count];
        memset(is, 0, sizeof(*is)); is->kind = kind;
        if (a) snprintf(is->id_a, sizeof(is->id_a), "%s", a);
        if (b) snprintf(is->id_b, sizeof(is->id_b), "%s", b);
        if (detail) snprintf(is->detail, sizeof(is->detail), "%s", detail);
    }
    (*count)++;
}

int kbit_test_lint(const kbit_ui_t *ui, kbit_lint_issue_t *out, int max_issues) {
    if (!ui) return 0;
    int issues = 0, vw = ui->canvas.w, vh = ui->canvas.h, nb = 0;
    int ncount = ui->node_count < 0 ? 0 : ui->node_count > KBIT_UI_MAX_NODES ? KBIT_UI_MAX_NODES : ui->node_count;
    char msg[128];
    if (kbit_ui_overflowed(ui)) {
        snprintf(msg, sizeof(msg), "node_overflow: %d node(s) exceeded KBIT_UI_MAX_NODES (%d)", kbit_ui_overflow_count(ui), KBIT_UI_MAX_NODES);
        record_issue(out, max_issues, &issues, KBIT_LINT_OOB, "node_overflow", NULL, msg);
    }
    bool in_scroll[KBIT_UI_MAX_NODES], sorted_x = true, sorted_y = true;
    int ht_head[512], ht_next[KBIT_UI_MAX_NODES];
    uint32_t id_hash[KBIT_UI_MAX_NODES];
    lint_box_t boxes[KBIT_UI_MAX_NODES];
    int64_t sum_w = 0, sum_h = 0, min_x = 0, max_x = 0, min_y = 0, max_y = 0;
    memset(ht_head, -1, sizeof(ht_head));

    for (int i = 0; i < ncount; i++) {
        const kbit_node_t *a = &ui->nodes[i];
        int p = a->parent_idx;
        if (p < 0 || p >= ncount) in_scroll[i] = false;
        else if (p < i) in_scroll[i] = (ui->nodes[p].kind == KBIT_W_SCROLL_AREA) || in_scroll[p];
        else {
            in_scroll[i] = false;
            for (int cur = p, g = 0; cur >= 0 && cur < ncount && g++ < ncount; cur = ui->nodes[cur].parent_idx) {
                if (ui->nodes[cur].kind == KBIT_W_SCROLL_AREA) { in_scroll[i] = true; break; }
                if (cur < i) { in_scroll[i] = in_scroll[cur]; break; }
            }
        }
        if (a->rect.w <= 0 || a->rect.h <= 0) {
            record_issue(out, max_issues, &issues, KBIT_LINT_ZERO_SIZE, a->id, NULL, "widget has zero or negative dimensions");
            continue;
        }
        int64_t ax0 = a->rect.x, ay0 = a->rect.y, ax1 = ax0 + a->rect.w, ay1 = ay0 + a->rect.h;
        if (!in_scroll[i]) {
            if (ax0 < 0 || ay0 < 0 || ax1 > (int64_t)vw || ay1 > (int64_t)vh) {
                snprintf(msg, sizeof(msg), "rect (%d,%d %dx%d) exceeds viewport %dx%d", a->rect.x, a->rect.y, a->rect.w, a->rect.h, vw, vh);
                record_issue(out, max_issues, &issues, KBIT_LINT_OOB, a->id, NULL, msg);
            } else if (p >= 0 && p < ncount && a->kind != KBIT_W_TOAST && a->kind != KBIT_W_MODAL) {
                const kbit_node_t *pn = &ui->nodes[p];
                int64_t px0 = pn->rect.x, py0 = pn->rect.y;
                if (ax0 < px0 || ay0 < py0 || ax1 > px0 + pn->rect.w || ay1 > py0 + pn->rect.h) {
                    snprintf(msg, sizeof(msg), "rect overflows parent %s", pn->id);
                    record_issue(out, max_issues, &issues, KBIT_LINT_OOB, a->id, pn->id, msg);
                }
            }
        }
        if (!a->interactive) continue;
        if (a->clipped_label) record_issue(out, max_issues, &issues, KBIT_LINT_CLIPPED_LABEL, a->id, NULL, "interactive widget label is truncated");
        if (a->id[0]) {
            uint32_t h = 2166136261u;
            for (const unsigned char *s = (const unsigned char *)a->id; *s; s++) h = (h ^ *s) * 16777619u;
            id_hash[i] = h;
            uint32_t slot = h & 511u;
            for (int cur = ht_head[slot]; cur >= 0; cur = ht_next[cur])
                if (id_hash[cur] == h && strcmp(ui->nodes[cur].id, a->id) == 0)
                    record_issue(out, max_issues, &issues, KBIT_LINT_DUP_ID, ui->nodes[cur].id, a->id, "duplicate interactive widget id");
            ht_next[i] = ht_head[slot]; ht_head[slot] = i;
        }
        if (nb == 0) { min_x = max_x = ax0; min_y = max_y = ay0; }
        else {
            const lint_box_t *prev = &boxes[nb - 1];
            if (prev->layer > a->layer || (prev->layer == a->layer && prev->a0 > ax0)) sorted_x = false;
            if (prev->layer > a->layer || (prev->layer == a->layer && prev->b0 > ay0)) sorted_y = false;
            if (ax0 < min_x) min_x = ax0; else if (ax0 > max_x) max_x = ax0;
            if (ay0 < min_y) min_y = ay0; else if (ay0 > max_y) max_y = ay0;
        }
        sum_w += a->rect.w; sum_h += a->rect.h;
        boxes[nb++] = (lint_box_t){ i, a->layer, ax0, ax1, ay0, ay1 };
    }

    bool sweep_y = (nb > 1) && (sum_h * (max_x - min_x + 1) < sum_w * (max_y - min_y + 1));
    if (sweep_y) for (int i = 0; i < nb; i++) { int64_t t0 = boxes[i].a0, t1 = boxes[i].a1; boxes[i].a0 = boxes[i].b0; boxes[i].a1 = boxes[i].b1; boxes[i].b0 = t0; boxes[i].b1 = t1; }
    if (nb > 1 && !(sweep_y ? sorted_y : sorted_x)) {
        static const int gaps[4] = { 23, 10, 4, 1 };
        for (int g = 0; g < 4; g++)
            for (int i = gaps[g]; i < nb; i++) {
                lint_box_t tmp = boxes[i]; int j = i;
                for (; j >= gaps[g] && (boxes[j - gaps[g]].layer > tmp.layer ||
                                        (boxes[j - gaps[g]].layer == tmp.layer && boxes[j - gaps[g]].a0 > tmp.a0)); j -= gaps[g])
                    boxes[j] = boxes[j - gaps[g]];
                boxes[j] = tmp;
            }
    }
    for (int i = 0; i < nb; i++) {
        const lint_box_t *a = &boxes[i];
        for (int j = i + 1; j < nb; j++) {
            const lint_box_t *b = &boxes[j];
            if (b->layer != a->layer || b->a0 >= a->a1) break;
            if (b->b0 >= a->b1 || a->b0 >= b->b1) continue;
            if (is_ancestor(ui, ncount, a->idx, b->idx) || is_ancestor(ui, ncount, b->idx, a->idx)) continue;
            if (in_scroll[a->idx] || in_scroll[b->idx]) {
                kbit_rect_t ra = kbit_rect_intersect(ui->nodes[a->idx].rect, ui->nodes[a->idx].clip);
                kbit_rect_t rb = kbit_rect_intersect(ui->nodes[b->idx].rect, ui->nodes[b->idx].clip);
                kbit_rect_t ci = kbit_rect_intersect(ra, rb);
                if (ci.w <= 0 || ci.h <= 0) continue;
            }
            int64_t p0 = b->a0, p1 = a->a1 < b->a1 ? a->a1 : b->a1;
            int64_t q0 = a->b0 > b->b0 ? a->b0 : b->b0, q1 = a->b1 < b->b1 ? a->b1 : b->b1;
            int64_t ix0 = sweep_y ? q0 : p0, ix1 = sweep_y ? q1 : p1, iy0 = sweep_y ? p0 : q0, iy1 = sweep_y ? p1 : q1;
            int f = a->idx < b->idx ? a->idx : b->idx, s = a->idx < b->idx ? b->idx : a->idx;
            snprintf(msg, sizeof(msg), "overlaps by %lldx%lld at (%lld,%lld)",
                     (long long)(ix1 - ix0), (long long)(iy1 - iy0), (long long)ix0, (long long)iy0);
            record_issue(out, max_issues, &issues, KBIT_LINT_OVERLAP, ui->nodes[f].id, ui->nodes[s].id, msg);
        }
    }
    return issues;
}
