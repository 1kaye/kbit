#include "kbit.h"

#include <limits.h>
#include <math.h>
#include <stddef.h>
#include <time.h>

int64_t kbit_now_ms(void) {
    struct timespec ts;
    if (clock_gettime(CLOCK_MONOTONIC, &ts) != 0) return 0;
    return (int64_t)ts.tv_sec * 1000LL + (int64_t)(ts.tv_nsec / 1000000L);
}

kbit_theme_t kbit_theme_default(void) {
    kbit_theme_t t;
    t.bg          = 0x000000u;
    t.bar_bg      = 0x0A0A0Au;
    t.sub_bg      = 0x050505u;
    t.panel_bg    = 0x080808u;
    t.hairline    = 0x1F1F1Fu;
    t.row_sep     = 0x121212u;
    t.row_sel     = 0x161616u;
    t.row_hover   = 0x0F0F0Fu;
    t.hover_bg    = 0x181818u;
    t.accent      = 0xFFFFFFu;
    t.pill_bg     = 0x111111u;
    t.pill_hover  = 0x1C1C1Cu;
    t.pill_bdr    = 0x282828u;
    t.pill_act_bg = 0xE6E6E6u;
    t.pill_act_fg = 0x000000u;
    t.btn_dis_bg  = 0x161616u;
    t.btn_dis_fg  = 0x555555u;
    t.text_pri    = 0xE6E6E6u;
    t.text_sec    = 0x787878u;
    t.text_dim    = 0x565656u;
    t.track_bg    = 0x1C1C1Cu;
    t.prog_run    = 0xDCDCDCu;
    t.prog_done   = 0x6EC87Au;
    t.prog_err    = 0xE06C6Cu;
    t.prog_queue  = 0x4A4A4Au;
    t.scroll_trk  = 0x0E0E0Eu;
    t.scroll_thm  = 0x2E2E2Eu;
    t.input_bg    = 0x141414u;
    t.input_bdr   = 0x383838u;
    t.input_focus = 0xCCCCCCu;
    t.green       = 0x6EC87Au;
    t.green_bg    = 0x0B1A0Du;
    t.green_bdr   = 0x234A28u;
    t.amber       = 0xE0B054u;
    t.amber_bg    = 0x1C1508u;
    t.amber_bdr   = 0x4F3B16u;
    t.red         = 0xE06C6Cu;
    t.red_bg      = 0x1D0C0Cu;
    t.red_bdr     = 0x542222u;
    return t;
}

kbit_canvas_t kbit_canvas_make(uint32_t *px, int w, int h, int stride, int scale) {
    kbit_canvas_t c;
    c.px     = px;
    c.w      = w > 0 ? w : 0;
    c.h      = h > 0 ? h : 0;
    c.stride = stride > 0 ? stride : c.w;
    c.scale  = kbit_font_clamp_scale(scale);
    c.clip   = (kbit_rect_t){ 0, 0, c.w, c.h };
    return c;
}

bool kbit_rect_contains(kbit_rect_t r, int x, int y) {
    return r.w > 0 && r.h > 0 && x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h;
}

kbit_rect_t kbit_rect_intersect(kbit_rect_t a, kbit_rect_t b) {
    int x0 = a.x > b.x ? a.x : b.x;
    int y0 = a.y > b.y ? a.y : b.y;
    int ax1 = (a.w > 0 && a.x <= INT_MAX - a.w) ? a.x + a.w : a.x;
    int ay1 = (a.h > 0 && a.y <= INT_MAX - a.h) ? a.y + a.h : a.y;
    int bx1 = (b.w > 0 && b.x <= INT_MAX - b.w) ? b.x + b.w : b.x;
    int by1 = (b.h > 0 && b.y <= INT_MAX - b.h) ? b.y + b.h : b.y;
    int x1 = ax1 < bx1 ? ax1 : bx1;
    int y1 = ay1 < by1 ? ay1 : by1;
    if (x1 <= x0 || y1 <= y0) return (kbit_rect_t){ x0, y0, 0, 0 };
    return (kbit_rect_t){ x0, y0, x1 - x0, y1 - y0 };
}

kbit_rect_t kbit_canvas_clip(kbit_canvas_t *c, kbit_rect_t r) {
    if (!c) return (kbit_rect_t){ 0, 0, 0, 0 };
    kbit_rect_t prev = c->clip;
    c->clip = kbit_rect_intersect(prev, r);
    return prev;
}

void kbit_canvas_unclip(kbit_canvas_t *c, kbit_rect_t prev) {
    if (!c) return;
    kbit_rect_t full = { 0, 0, c->w, c->h };
    c->clip = kbit_rect_intersect(full, prev);
}

void kbit_draw_clear(kbit_canvas_t *c, uint32_t rgb) {
    if (!c || !c->px || c->w <= 0 || c->h <= 0 || c->stride <= 0) return;
    uint32_t col = 0xFF000000u | (rgb & 0x00FFFFFFu);
    for (int y = 0; y < c->h; y++) {
        uint32_t *row = c->px + (size_t)y * (size_t)c->stride;
        for (int x = 0; x < c->w; x++) {
            row[x] = col;
        }
    }
}

void kbit_draw_rect(kbit_canvas_t *c, kbit_rect_t r, uint32_t rgb) {
    if (!c || !c->px || c->w <= 0 || c->h <= 0 || c->stride <= 0) return;
    kbit_rect_t full = { 0, 0, c->w, c->h };
    kbit_rect_t d = kbit_rect_intersect(kbit_rect_intersect(r, c->clip), full);
    if (d.w <= 0 || d.h <= 0) return;
    uint32_t col = 0xFF000000u | (rgb & 0x00FFFFFFu);
    for (int y = d.y; y < d.y + d.h; y++) {
        uint32_t *row = c->px + (size_t)y * (size_t)c->stride;
        for (int x = d.x; x < d.x + d.w; x++) {
            row[x] = col;
        }
    }
}

void kbit_draw_hline(kbit_canvas_t *c, int x, int y, int w, uint32_t rgb, int thick) {
    if (thick <= 0 || w <= 0) return;
    kbit_draw_rect(c, (kbit_rect_t){ x, y, w, thick }, rgb);
}

void kbit_draw_vline(kbit_canvas_t *c, int x, int y, int h, uint32_t rgb, int thick) {
    if (thick <= 0 || h <= 0) return;
    kbit_draw_rect(c, (kbit_rect_t){ x, y, thick, h }, rgb);
}

void kbit_draw_rect_outline(kbit_canvas_t *c, kbit_rect_t r, uint32_t rgb, int thick) {
    if (!c || r.w <= 0 || r.h <= 0 || thick <= 0) return;
    if (thick * 2 >= r.w || thick * 2 >= r.h) {
        kbit_draw_rect(c, r, rgb);
        return;
    }
    kbit_draw_rect(c, (kbit_rect_t){ r.x, r.y, r.w, thick }, rgb);
    kbit_draw_rect(c, (kbit_rect_t){ r.x, r.y + r.h - thick, r.w, thick }, rgb);
    kbit_draw_rect(c, (kbit_rect_t){ r.x, r.y + thick, thick, r.h - thick * 2 }, rgb);
    kbit_draw_rect(c, (kbit_rect_t){ r.x + r.w - thick, r.y + thick, thick, r.h - thick * 2 }, rgb);
}

void kbit_draw_circle(kbit_canvas_t *c, int cx, int cy, int radius, uint32_t rgb) {
    if (!c || !c->px || radius <= 0 || c->w <= 0 || c->h <= 0) return;
    kbit_rect_t full = { 0, 0, c->w, c->h };
    kbit_rect_t clip = kbit_rect_intersect(c->clip, full);
    if (clip.w <= 0 || clip.h <= 0) return;
    uint32_t col = 0xFF000000u | (rgb & 0x00FFFFFFu);
    int y0 = cy - radius < clip.y ? clip.y : cy - radius;
    int y1 = cy + radius > clip.y + clip.h - 1 ? clip.y + clip.h - 1 : cy + radius;
    int64_t r2 = (int64_t)radius * (int64_t)radius;
    for (int y = y0; y <= y1; y++) {
        int64_t dy = (int64_t)(y - cy);
        int x0 = cx - radius < clip.x ? clip.x : cx - radius;
        int x1 = cx + radius > clip.x + clip.w - 1 ? clip.x + clip.w - 1 : cx + radius;
        uint32_t *row = c->px + (size_t)y * (size_t)c->stride;
        for (int x = x0; x <= x1; x++) {
            int64_t dx = (int64_t)(x - cx);
            if (dx * dx + dy * dy <= r2) row[x] = col;
        }
    }
}

static void draw_glyph_clipped(kbit_canvas_t *c, int x, int y, uint32_t cp, uint32_t rgb) {
    if (!c || !c->px || c->w <= 0 || c->h <= 0 || c->stride <= 0) return;
    kbit_rect_t full = { 0, 0, c->w, c->h };
    kbit_rect_t clip = kbit_rect_intersect(c->clip, full);
    if (clip.w <= 0 || clip.h <= 0) return;

    int sc = kbit_font_clamp_scale(c->scale);
    const uint8_t *g = kbit_font_glyph(cp);
    uint32_t px = 0xFF000000u | (rgb & 0x00FFFFFFu);
    int clip_x1 = clip.x + clip.w;
    int clip_y1 = clip.y + clip.h;

    for (int row = 0; row < KBIT_FONT_H; row++) {
        uint8_t bits = g[row];
        if (!bits) continue;
        int py0 = y + row * sc;
        if (py0 + sc <= clip.y || py0 >= clip_y1) continue;
        int py_s = py0 < clip.y ? clip.y : py0;
        int py_e = py0 + sc > clip_y1 ? clip_y1 : py0 + sc;
        for (int col = 0; col < KBIT_FONT_W; col++) {
            if (!(bits & (0x80u >> col))) continue;
            int px0 = x + col * sc;
            if (px0 + sc <= clip.x || px0 >= clip_x1) continue;
            int px_s = px0 < clip.x ? clip.x : px0;
            int px_e = px0 + sc > clip_x1 ? clip_x1 : px0 + sc;
            for (int py = py_s; py < py_e; py++) {
                uint32_t *dst = c->px + (size_t)py * (size_t)c->stride;
                for (int px_i = px_s; px_i < px_e; px_i++) {
                    dst[px_i] = px;
                }
            }
        }
    }
}

int kbit_draw_text(kbit_canvas_t *c, int x, int y, const char *s, uint32_t rgb) {
    if (!c || !s) return x;
    int sc = kbit_font_clamp_scale(c->scale);
    int adv = KBIT_FONT_W * sc;
    int cx = x;
    const char *p = s;
    uint32_t cp;
    while ((cp = kbit_utf8_next(&p)) != 0) {
        if (cp == '\n' || cp == '\r') continue;
        if (cp == '\t') cp = ' ';
        draw_glyph_clipped(c, cx, y, cp, rgb);
        if (cx > INT_MAX - adv) break;
        cx += adv;
    }
    return cx;
}

int kbit_draw_text_clipped(kbit_canvas_t *c, int x, int y, int max_w,
                           const char *s, uint32_t rgb) {
    if (!c || !s || max_w <= 0) return x;
    int sc = kbit_font_clamp_scale(c->scale);
    int adv = KBIT_FONT_W * sc;
    int max_chars = max_w / adv;
    if (max_chars <= 0) return x;

    int total = kbit_font_char_count(s);
    if (total <= max_chars) {
        return kbit_draw_text(c, x, y, s, rgb);
    }

    int show = max_chars > 3 ? (max_chars - 3) : 0;
    int cx = x;
    const char *p = s;
    for (int i = 0; i < show; i++) {
        uint32_t cp = kbit_utf8_next(&p);
        if (!cp) break;
        if (cp == '\n' || cp == '\r' || cp == '\t') cp = ' ';
        draw_glyph_clipped(c, cx, y, cp, rgb);
        cx += adv;
    }
    int dots = max_chars > 3 ? 3 : max_chars;
    for (int i = 0; i < dots; i++) {
        draw_glyph_clipped(c, cx, y, '.', rgb);
        cx += adv;
    }
    return cx;
}

void kbit_draw_text_selected(kbit_canvas_t *c, int x, int y, const char *s,
                             int sel_start, int sel_end,
                             uint32_t fg, uint32_t sel_bg, uint32_t sel_fg) {
    if (!c || !s) return;
    int s0 = sel_start < sel_end ? sel_start : sel_end;
    int s1 = sel_start < sel_end ? sel_end : sel_start;
    if (s0 < 0) s0 = 0;
    if (s1 < 0) s1 = 0;
    bool has_sel = (s0 < s1);

    int sc = kbit_font_clamp_scale(c->scale);
    int adv = KBIT_FONT_W * sc;
    int line_h = KBIT_FONT_H * sc;
    int clip_x0 = c->clip.x;
    int clip_x1 = (c->clip.w > 0 && c->clip.x <= INT_MAX - c->clip.w)
        ? c->clip.x + c->clip.w : c->clip.x;

    int cx = x;
    const char *p = s;
    while (*p) {
        if (cx >= clip_x1) break;
        const char *cur = p;
        uint32_t cp = kbit_utf8_next(&p);
        if (cp == 0) break;
        if (cp == '\n' || cp == '\r') continue;
        if (cp == '\t') cp = ' ';
        int b0 = (int)(cur - s);
        int b1 = (int)(p - s);
        bool in_sel = has_sel && b0 < s1 && b1 > s0;
        if (cx + adv > clip_x0) {
            if (in_sel) {
                kbit_draw_rect(c, (kbit_rect_t){ cx, y, adv, line_h }, sel_bg);
                draw_glyph_clipped(c, cx, y, cp, sel_fg);
            } else {
                draw_glyph_clipped(c, cx, y, cp, fg);
            }
        }
        if (cx > INT_MAX - adv) break;
        cx += adv;
    }
}

void kbit_draw_progress(kbit_canvas_t *c, kbit_rect_t r, float frac,
                        uint32_t track_rgb, uint32_t fill_rgb) {
    if (!c || r.w <= 0 || r.h <= 0) return;
    kbit_draw_rect(c, r, track_rgb);
    if (!isfinite(frac) || frac <= 0.0f) return;
    if (frac > 1.0f) frac = 1.0f;
    int fw = (int)((float)r.w * frac + 0.5f);
    if (fw < 1 && frac > 0.0f) fw = 1;
    if (fw > r.w) fw = r.w;
    kbit_draw_rect(c, (kbit_rect_t){ r.x, r.y, fw, r.h }, fill_rgb);
}

void kbit_draw_scrollbar(kbit_canvas_t *c, kbit_rect_t track,
                         int total_px, int view_px, int scroll_px,
                         uint32_t trk_rgb, uint32_t thm_rgb) {
    if (!c || track.w <= 0 || track.h <= 0) return;
    if (total_px <= view_px || view_px <= 0) return;
    kbit_draw_rect(c, track, trk_rgb);

    int min_thm = 16 * kbit_font_clamp_scale(c->scale);
    if (min_thm > track.h) min_thm = track.h;
    int64_t thm_h64 = ((int64_t)track.h * (int64_t)view_px) / (int64_t)total_px;
    int thm_h = (int)thm_h64;
    if (thm_h < min_thm) thm_h = min_thm;
    if (thm_h > track.h) thm_h = track.h;

    int max_scroll = total_px - view_px;
    if (scroll_px < 0) scroll_px = 0;
    if (scroll_px > max_scroll) scroll_px = max_scroll;
    int avail = track.h - thm_h;
    int thm_y = track.y + (max_scroll > 0 ? (int)(((int64_t)avail * (int64_t)scroll_px) / (int64_t)max_scroll) : 0);
    kbit_draw_rect(c, (kbit_rect_t){ track.x, thm_y, track.w, thm_h }, thm_rgb);
}

void kbit_draw_scrollbar_h(kbit_canvas_t *c, kbit_rect_t track,
                           int total_px, int view_px, int scroll_px,
                           uint32_t trk_rgb, uint32_t thm_rgb) {
    if (!c || track.w <= 0 || track.h <= 0) return;
    if (total_px <= view_px || view_px <= 0) return;
    kbit_draw_rect(c, track, trk_rgb);

    int min_thm = 16 * kbit_font_clamp_scale(c->scale);
    if (min_thm > track.w) min_thm = track.w;
    int64_t thm_w64 = ((int64_t)track.w * (int64_t)view_px) / (int64_t)total_px;
    int thm_w = (int)thm_w64;
    if (thm_w < min_thm) thm_w = min_thm;
    if (thm_w > track.w) thm_w = track.w;

    int max_scroll = total_px - view_px;
    if (scroll_px < 0) scroll_px = 0;
    if (scroll_px > max_scroll) scroll_px = max_scroll;
    int avail = track.w - thm_w;
    int thm_x = track.x + (max_scroll > 0 ? (int)(((int64_t)avail * (int64_t)scroll_px) / (int64_t)max_scroll) : 0);
    kbit_draw_rect(c, (kbit_rect_t){ thm_x, track.y, thm_w, track.h }, thm_rgb);
}

void kbit_draw_focus_ring(kbit_canvas_t *c, kbit_rect_t r, uint32_t color) {
    if (!c || r.w <= 0 || r.h <= 0) return;
    int sc = kbit_font_clamp_scale(c->scale);
    kbit_draw_rect_outline(c, r, color, sc);
}

int kbit_draw_text_styled(kbit_canvas_t *c, int x, int y, const char *s,
                          uint32_t rgb, uint32_t style) {
    if (!c || !s) return x;
    if (!c->px || c->w <= 0 || c->h <= 0 || c->stride <= 0) return x;
    kbit_rect_t full = { 0, 0, c->w, c->h };
    kbit_rect_t clip = kbit_rect_intersect(c->clip, full);
    if (clip.w <= 0 || clip.h <= 0) return x;

    uint32_t *sub = c->px + (size_t)clip.y * (size_t)c->stride + (size_t)clip.x;
    int64_t rx = (int64_t)x - (int64_t)clip.x;
    int64_t ry = (int64_t)y - (int64_t)clip.y;
    if (rx < INT_MIN) rx = INT_MIN;
    if (rx > INT_MAX) rx = INT_MAX;
    if (ry < INT_MIN) ry = INT_MIN;
    if (ry > INT_MAX) ry = INT_MAX;

    int end_x = kbit_font_draw_text_styled(sub, clip.w, clip.h, c->stride,
                                           (int)rx, (int)ry, s, rgb,
                                           c->scale, style);
    int64_t out_x = (int64_t)clip.x + (int64_t)end_x;
    if (out_x > INT_MAX) return INT_MAX;
    if (out_x < INT_MIN) return INT_MIN;
    return (int)out_x;
}

static size_t encode_utf8(uint32_t cp, char out[4]) {
    if (cp < 0x80u) {
        out[0] = (char)cp;
        return 1;
    }
    if (cp < 0x800u) {
        out[0] = (char)(0xC0u | (cp >> 6));
        out[1] = (char)(0x80u | (cp & 0x3Fu));
        return 2;
    }
    if (cp < 0x10000u) {
        out[0] = (char)(0xE0u | (cp >> 12));
        out[1] = (char)(0x80u | ((cp >> 6) & 0x3Fu));
        out[2] = (char)(0x80u | (cp & 0x3Fu));
        return 3;
    }
    out[0] = (char)(0xF0u | (cp >> 18));
    out[1] = (char)(0x80u | ((cp >> 12) & 0x3Fu));
    out[2] = (char)(0x80u | ((cp >> 6) & 0x3Fu));
    out[3] = (char)(0x80u | (cp & 0x3Fu));
    return 4;
}

int kbit_draw_text_styled_clipped(kbit_canvas_t *c, int x, int y, int max_w,
                                  const char *s, uint32_t rgb, uint32_t style) {
    if (!c || !s || max_w <= 0) return x;
    int sc = kbit_font_clamp_scale(c->scale);
    const kbit_font_backend_t *b = kbit_font_get_backend();
    int total_w = kbit_font_text_width(s, sc);
    if (total_w <= max_w) {
        return kbit_draw_text_styled(c, x, y, s, rgb, style);
    }

    int dot_w = (b && b->glyph_w) ? b->glyph_w(b->ud, '.', sc) : (KBIT_FONT_W * sc);
    if (dot_w < 0) dot_w = 0;
    int ell_w = (dot_w > INT_MAX / 3) ? INT_MAX : (dot_w * 3);

    if (ell_w > max_w) {
        int dots = (dot_w > 0) ? (max_w / dot_w) : 3;
        if (dots > 3) dots = 3;
        if (dots <= 0) return x;
        const char *dot_str = (dots == 1) ? "." : (dots == 2 ? ".." : "...");
        return kbit_draw_text_styled(c, x, y, dot_str, rgb, style);
    }

    int limit = max_w - ell_w;
    int used = 0;
    int cx = x;
    char chunk[256];
    size_t clen = 0;
    const char *p = s;
    uint32_t cp;

    while ((cp = kbit_utf8_next(&p)) != 0) {
        if (cp == '\n' || cp == '\r' || cp == '\t') cp = ' ';
        int gw = (b && b->glyph_w) ? b->glyph_w(b->ud, cp, sc) : (KBIT_FONT_W * sc);
        if (gw < 0) gw = 0;
        if (gw > limit - used) break;
        used += gw;

        char enc[4];
        size_t elen = encode_utf8(cp, enc);
        if (clen + elen >= sizeof(chunk)) {
            chunk[clen] = '\0';
            cx = kbit_draw_text_styled(c, cx, y, chunk, rgb, style);
            clen = 0;
        }
        for (size_t i = 0; i < elen; i++) {
            chunk[clen++] = enc[i];
        }
    }
    if (clen > 0) {
        chunk[clen] = '\0';
        cx = kbit_draw_text_styled(c, cx, y, chunk, rgb, style);
    }
    return kbit_draw_text_styled(c, cx, y, "...", rgb, style);
}

static inline uint32_t draw_div255(uint32_t v) {
    return (v + 1u + (v >> 8)) >> 8;
}

static inline uint32_t draw_blend_straight(uint32_t dst, uint32_t r, uint32_t g,
                                           uint32_t b, uint32_t a) {
    if (a == 255u) return 0xFF000000u | (r << 16) | (g << 8) | b;
    if (a == 0u)   return dst;
    uint32_t inv = 255u - a;
    uint32_t dr = (dst >> 16) & 0xFFu;
    uint32_t dg = (dst >> 8)  & 0xFFu;
    uint32_t db =  dst        & 0xFFu;
    uint32_t or_ = draw_div255(r * a + dr * inv);
    uint32_t og  = draw_div255(g * a + dg * inv);
    uint32_t ob  = draw_div255(b * a + db * inv);
    return 0xFF000000u | (or_ << 16) | (og << 8) | ob;
}

static inline void img_decode_px(uint32_t p, kbit_img_fmt_t fmt,
                                 uint32_t *r, uint32_t *g,
                                 uint32_t *b, uint32_t *a) {
    if (fmt == KBIT_IMG_RGBA8888) {
        *r =  p        & 0xFFu;
        *g = (p >> 8)  & 0xFFu;
        *b = (p >> 16) & 0xFFu;
        *a = (p >> 24) & 0xFFu;
    } else if (fmt == KBIT_IMG_ARGB8888) {
        *r = (p >> 16) & 0xFFu;
        *g = (p >> 8)  & 0xFFu;
        *b =  p        & 0xFFu;
        *a = (p >> 24) & 0xFFu;
    } else {
        *r = (p >> 16) & 0xFFu;
        *g = (p >> 8)  & 0xFFu;
        *b =  p        & 0xFFu;
        *a = 255u;
    }
}

static inline bool img_fmt_valid(kbit_img_fmt_t fmt) {
    return fmt == KBIT_IMG_XRGB8888 ||
           fmt == KBIT_IMG_ARGB8888 ||
           fmt == KBIT_IMG_RGBA8888;
}

void kbit_draw_image(kbit_canvas_t *c, int x, int y,
                     const kbit_image_t *img, uint8_t alpha) {
    if (!c || !c->px || !img || !img->px || alpha == 0u) return;
    if (c->w <= 0 || c->h <= 0 || c->stride < c->w) return;
    if (img->w <= 0 || img->h <= 0 || img->stride < img->w) return;
    if (!img_fmt_valid(img->fmt)) return;

    kbit_rect_t full = { 0, 0, c->w, c->h };
    kbit_rect_t clip = kbit_rect_intersect(c->clip, full);
    if (clip.w <= 0 || clip.h <= 0) return;

    int64_t dx0 = (int64_t)x;
    int64_t dy0 = (int64_t)y;
    int64_t dx1 = dx0 + (int64_t)img->w;
    int64_t dy1 = dy0 + (int64_t)img->h;
    int64_t cx1 = (int64_t)clip.x + (int64_t)clip.w;
    int64_t cy1 = (int64_t)clip.y + (int64_t)clip.h;

    if (dx0 < clip.x) dx0 = clip.x;
    if (dy0 < clip.y) dy0 = clip.y;
    if (dx1 > cx1) dx1 = cx1;
    if (dy1 > cy1) dy1 = cy1;
    if (dx1 <= dx0 || dy1 <= dy0) return;

    int sx0 = (int)(dx0 - (int64_t)x);
    int sy0 = (int)(dy0 - (int64_t)y);
    int cw  = (int)(dx1 - dx0);
    int ch  = (int)(dy1 - dy0);

    if (img->fmt == KBIT_IMG_XRGB8888 && alpha == 255u) {
        for (int row = 0; row < ch; row++) {
            const uint32_t *src = img->px + (size_t)(sy0 + row) * (size_t)img->stride + (size_t)sx0;
            uint32_t *dst = c->px + (size_t)((int)dy0 + row) * (size_t)c->stride + (size_t)(int)dx0;
            for (int col = 0; col < cw; col++) {
                dst[col] = src[col] | 0xFF000000u;
            }
        }
        return;
    }

    uint32_t ga = alpha;
    if (img->fmt == KBIT_IMG_XRGB8888) {
        for (int row = 0; row < ch; row++) {
            const uint32_t *src = img->px + (size_t)(sy0 + row) * (size_t)img->stride + (size_t)sx0;
            uint32_t *dst = c->px + (size_t)((int)dy0 + row) * (size_t)c->stride + (size_t)(int)dx0;
            for (int col = 0; col < cw; col++) {
                uint32_t p = src[col];
                dst[col] = draw_blend_straight(dst[col],
                                               (p >> 16) & 0xFFu,
                                               (p >> 8)  & 0xFFu,
                                                p        & 0xFFu, ga);
            }
        }
        return;
    }

    for (int row = 0; row < ch; row++) {
        const uint32_t *src = img->px + (size_t)(sy0 + row) * (size_t)img->stride + (size_t)sx0;
        uint32_t *dst = c->px + (size_t)((int)dy0 + row) * (size_t)c->stride + (size_t)(int)dx0;
        for (int col = 0; col < cw; col++) {
            uint32_t r, g, b, sa;
            img_decode_px(src[col], img->fmt, &r, &g, &b, &sa);
            uint32_t a = (ga == 255u) ? sa : draw_div255(sa * ga);
            if (a == 0u) continue;
            dst[col] = draw_blend_straight(dst[col], r, g, b, a);
        }
    }
}

static inline void bilinear_coord(int64_t i, int64_t src_n, int64_t dst_n,
                                  int *out0, int *out1, uint32_t *out_f) {
    if (src_n <= 1) {
        *out0 = 0;
        *out1 = 0;
        *out_f = 0;
        return;
    }
    int64_t prod = i * src_n;
    int64_t q = prod / dst_n;
    int64_t r = prod % dst_n;
    int64_t den = 2 * dst_n;
    int64_t num = 2 * r + src_n - dst_n;
    if (num < 0) {
        int64_t borrow = (-num + den - 1) / den;
        q -= borrow;
        num += borrow * den;
    } else if (num >= den) {
        int64_t carry = num / den;
        q += carry;
        num -= carry * den;
    }
    if (q < 0) {
        *out0 = 0;
        *out1 = 0;
        *out_f = 0;
        return;
    }
    if (q >= src_n - 1) {
        *out0 = (int)(src_n - 1);
        *out1 = (int)(src_n - 1);
        *out_f = 0;
        return;
    }
    *out0 = (int)q;
    *out1 = (int)(q + 1);
    *out_f = (uint32_t)((num * 256) / den);
}

static inline uint32_t sample_bilinear_px(uint32_t p00, uint32_t p10,
                                          uint32_t p01, uint32_t p11,
                                          uint32_t fx, uint32_t fy,
                                          kbit_img_fmt_t fmt, uint32_t ga,
                                          uint32_t dst_px) {
    uint32_t r00, g00, b00, a00;
    uint32_t r10, g10, b10, a10;
    uint32_t r01, g01, b01, a01;
    uint32_t r11, g11, b11, a11;
    img_decode_px(p00, fmt, &r00, &g00, &b00, &a00);
    img_decode_px(p10, fmt, &r10, &g10, &b10, &a10);
    img_decode_px(p01, fmt, &r01, &g01, &b01, &a01);
    img_decode_px(p11, fmt, &r11, &g11, &b11, &a11);

    uint32_t w00 = (256u - fx) * (256u - fy);
    uint32_t w10 = fx * (256u - fy);
    uint32_t w01 = (256u - fx) * fy;
    uint32_t w11 = fx * fy;

    uint32_t r, g, b, sa;
    if (a00 == a10 && a10 == a01 && a01 == a11) {
        sa = a00;
        if (sa == 0u) return dst_px;
        r = (r00 * w00 + r10 * w10 + r01 * w01 + r11 * w11 + 32768u) >> 16;
        g = (g00 * w00 + g10 * w10 + g01 * w01 + g11 * w11 + 32768u) >> 16;
        b = (b00 * w00 + b10 * w10 + b01 * w01 + b11 * w11 + 32768u) >> 16;
    } else {
        uint32_t a_sum = a00 * w00 + a10 * w10 + a01 * w01 + a11 * w11;
        if (a_sum == 0u) return dst_px;
        sa = (a_sum + 32768u) >> 16;
        uint32_t half_a = a_sum >> 1;
        r = (r00 * a00 * w00 + r10 * a10 * w10 + r01 * a01 * w01 + r11 * a11 * w11 + half_a) / a_sum;
        g = (g00 * a00 * w00 + g10 * a10 * w10 + g01 * a01 * w01 + g11 * a11 * w11 + half_a) / a_sum;
        b = (b00 * a00 * w00 + b10 * a10 * w10 + b01 * a01 * w01 + b11 * a11 * w11 + half_a) / a_sum;
        if (r > 255u) r = 255u;
        if (g > 255u) g = 255u;
        if (b > 255u) b = 255u;
    }
    uint32_t a = (ga == 255u) ? sa : draw_div255(sa * ga);
    return draw_blend_straight(dst_px, r, g, b, a);
}

void kbit_draw_image_scaled(kbit_canvas_t *c, kbit_rect_t dst,
                            const kbit_image_t *img, bool bilinear, uint8_t alpha) {
    if (!c || !c->px || !img || !img->px || alpha == 0u) return;
    if (c->w <= 0 || c->h <= 0 || c->stride < c->w) return;
    if (img->w <= 0 || img->h <= 0 || img->stride < img->w) return;
    if (dst.w <= 0 || dst.h <= 0) return;
    if (!img_fmt_valid(img->fmt)) return;

    if (dst.w == img->w && dst.h == img->h) {
        kbit_draw_image(c, dst.x, dst.y, img, alpha);
        return;
    }

    kbit_rect_t full = { 0, 0, c->w, c->h };
    kbit_rect_t clip = kbit_rect_intersect(c->clip, full);
    if (clip.w <= 0 || clip.h <= 0) return;

    int64_t dx0 = (int64_t)dst.x;
    int64_t dy0 = (int64_t)dst.y;
    int64_t dx1 = dx0 + (int64_t)dst.w;
    int64_t dy1 = dy0 + (int64_t)dst.h;
    int64_t cx1 = (int64_t)clip.x + (int64_t)clip.w;
    int64_t cy1 = (int64_t)clip.y + (int64_t)clip.h;

    if (dx0 < clip.x) dx0 = clip.x;
    if (dy0 < clip.y) dy0 = clip.y;
    if (dx1 > cx1) dx1 = cx1;
    if (dy1 > cy1) dy1 = cy1;
    if (dx1 <= dx0 || dy1 <= dy0) return;

    uint32_t ga = alpha;
    kbit_img_fmt_t fmt = img->fmt;
    int64_t src_w = img->w;
    int64_t src_h = img->h;
    int64_t dst_w = dst.w;
    int64_t dst_h = dst.h;
    int64_t start_x = dx0 - (int64_t)dst.x;

    if (!bilinear) {
        int64_t num_x0 = start_x * src_w;
        int64_t sx_init = num_x0 / dst_w;
        int64_t rx_init = num_x0 % dst_w;
        int64_t step_q = src_w / dst_w;
        int64_t step_r = src_w % dst_w;

        for (int64_t dy = dy0; dy < dy1; dy++) {
            int64_t sy = ((dy - (int64_t)dst.y) * src_h) / dst_h;
            const uint32_t *srow = img->px + (size_t)sy * (size_t)img->stride;
            uint32_t *drow = c->px + (size_t)dy * (size_t)c->stride;
            int64_t sx = sx_init;
            int64_t rx = rx_init;

            if (fmt == KBIT_IMG_XRGB8888 && ga == 255u) {
                for (int64_t dx = dx0; dx < dx1; dx++) {
                    drow[dx] = srow[sx] | 0xFF000000u;
                    sx += step_q;
                    rx += step_r;
                    if (rx >= dst_w) {
                        rx -= dst_w;
                        sx++;
                    }
                }
            } else {
                for (int64_t dx = dx0; dx < dx1; dx++) {
                    uint32_t r, g, b, sa;
                    img_decode_px(srow[sx], fmt, &r, &g, &b, &sa);
                    uint32_t a = (ga == 255u) ? sa : draw_div255(sa * ga);
                    if (a != 0u) {
                        drow[dx] = draw_blend_straight(drow[dx], r, g, b, a);
                    }
                    sx += step_q;
                    rx += step_r;
                    if (rx >= dst_w) {
                        rx -= dst_w;
                        sx++;
                    }
                }
            }
        }
        return;
    }

    bool fast_x = (src_w <= 32768 && dst_w <= 32768);
    int64_t fp_x0 = 0;
    int64_t fp_step = 0;
    int64_t max_fp_x = (src_w - 1) << 24;
    int w_m1 = (int)(src_w - 1);
    if (fast_x && src_w > 1) {
        fp_x0 = (((2 * start_x + 1) * src_w - dst_w) * (1LL << 23)) / dst_w;
        fp_step = (src_w * (1LL << 24)) / dst_w;
    }

    for (int64_t dy = dy0; dy < dy1; dy++) {
        int y0, y1;
        uint32_t fy;
        bilinear_coord(dy - (int64_t)dst.y, src_h, dst_h, &y0, &y1, &fy);
        const uint32_t *srow0 = img->px + (size_t)y0 * (size_t)img->stride;
        const uint32_t *srow1 = img->px + (size_t)y1 * (size_t)img->stride;
        uint32_t *drow = c->px + (size_t)dy * (size_t)c->stride;

        if (fast_x && src_w > 1) {
            int64_t fp = fp_x0;
            for (int64_t dx = dx0; dx < dx1; dx++) {
                int x0, x1;
                uint32_t fx;
                if (fp <= 0) {
                    x0 = 0;
                    x1 = 0;
                    fx = 0;
                } else if (fp >= max_fp_x) {
                    x0 = w_m1;
                    x1 = w_m1;
                    fx = 0;
                } else {
                    x0 = (int)(fp >> 24);
                    x1 = x0 + 1;
                    fx = (uint32_t)((fp >> 16) & 255);
                }
                drow[dx] = sample_bilinear_px(srow0[x0], srow0[x1],
                                              srow1[x0], srow1[x1],
                                              fx, fy, fmt, ga, drow[dx]);
                fp += fp_step;
            }
        } else {
            for (int64_t dx = dx0; dx < dx1; dx++) {
                int x0, x1;
                uint32_t fx;
                bilinear_coord(dx - (int64_t)dst.x, src_w, dst_w, &x0, &x1, &fx);
                drow[dx] = sample_bilinear_px(srow0[x0], srow0[x1],
                                              srow1[x0], srow1[x1],
                                              fx, fy, fmt, ga, drow[dx]);
            }
        }
    }
}
