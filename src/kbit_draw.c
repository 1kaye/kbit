#include "kbit.h"

#include <limits.h>
#include <math.h>
#include <stddef.h>
#include <string.h>
#include <time.h>

#if defined(__BYTE_ORDER__) && __BYTE_ORDER__ == __ORDER_BIG_ENDIAN__
#define PX_B 3
#define PX_G 2
#define PX_R 1
#define PX_A 0
#else
#define PX_B 0
#define PX_G 1
#define PX_R 2
#define PX_A 3
#endif

const char *kbit_version_string(void) { return KBIT_VERSION_STR; }

int64_t kbit_now_ms(void) {
    struct timespec ts;
    return clock_gettime(CLOCK_MONOTONIC, &ts) == 0
        ? ((int64_t)ts.tv_sec * 1000LL + (int64_t)(ts.tv_nsec / 1000000L)) : 0;
}

kbit_theme_t kbit_theme_default(void) {
    return (kbit_theme_t){
        .bg          = 0x000000u, .bar_bg      = 0x0A0A0Au, .sub_bg      = 0x050505u,
        .panel_bg    = 0x080808u, .hairline    = 0x1F1F1Fu, .row_sep     = 0x121212u,
        .row_sel     = 0x161616u, .row_hover   = 0x0F0F0Fu, .hover_bg    = 0x181818u,
        .accent      = 0xFFFFFFu, .pill_bg     = 0x111111u, .pill_hover  = 0x1C1C1Cu,
        .pill_bdr    = 0x282828u, .pill_act_bg = 0xE6E6E6u, .pill_act_fg = 0x000000u,
        .btn_dis_bg  = 0x161616u, .btn_dis_fg  = 0x555555u, .text_pri    = 0xE6E6E6u,
        .text_sec    = 0x787878u, .text_dim    = 0x565656u, .track_bg    = 0x1C1C1Cu,
        .prog_run    = 0xDCDCDCu, .prog_done   = 0x6EC87Au, .prog_err    = 0xE06C6Cu,
        .prog_queue  = 0x4A4A4Au, .scroll_trk  = 0x0E0E0Eu, .scroll_thm  = 0x2E2E2Eu,
        .input_bg    = 0x141414u, .input_bdr   = 0x383838u, .input_focus = 0xCCCCCCu,
        .green       = 0x6EC87Au, .green_bg    = 0x0B1A0Du, .green_bdr   = 0x234A28u,
        .amber       = 0xE0B054u, .amber_bg    = 0x1C1508u, .amber_bdr   = 0x4F3B16u,
        .red         = 0xE06C6Cu, .red_bg      = 0x1D0C0Cu, .red_bdr     = 0x542222u,
    };
}

static inline int clamp_i32(int64_t v) {
    return v > INT_MAX ? INT_MAX : (v < INT_MIN ? INT_MIN : (int)v);
}

static inline bool canvas_ok(const kbit_canvas_t *c) {
    return c && c->px && c->w > 0 && c->h > 0 && c->stride >= c->w;
}

static inline kbit_rect_t rect_intersect_fast(kbit_rect_t a, kbit_rect_t b) {
    int x0 = a.x > b.x ? a.x : b.x, y0 = a.y > b.y ? a.y : b.y;
    if (a.w <= 0 || a.h <= 0 || b.w <= 0 || b.h <= 0) return (kbit_rect_t){ x0, y0, 0, 0 };
    int64_t ax1 = (int64_t)a.x + a.w, ay1 = (int64_t)a.y + a.h;
    int64_t bx1 = (int64_t)b.x + b.w, by1 = (int64_t)b.y + b.h;
    if (ax1 > INT_MAX) ax1 = INT_MAX;
    if (ay1 > INT_MAX) ay1 = INT_MAX;
    if (bx1 > INT_MAX) bx1 = INT_MAX;
    if (by1 > INT_MAX) by1 = INT_MAX;
    int64_t x1 = ax1 < bx1 ? ax1 : bx1, y1 = ay1 < by1 ? ay1 : by1;
    if (x1 <= x0 || y1 <= y0) return (kbit_rect_t){ x0, y0, 0, 0 };
    int64_t rw = x1 - x0, rh = y1 - y0;
    return (kbit_rect_t){ x0, y0, rw > INT_MAX ? INT_MAX : (int)rw, rh > INT_MAX ? INT_MAX : (int)rh };
}

static inline void fill_rect_raw(uint32_t * restrict px, int stride, kbit_rect_t d, uint32_t col) {
    if (d.w <= 0 || d.h <= 0) return;
    if (d.x == 0 && d.w == stride) {
        uint32_t * restrict dst = px + (size_t)d.y * (size_t)stride;
        size_t n = (size_t)d.w * (size_t)d.h;
        for (size_t i = 0; i < n; i++) dst[i] = col;
        return;
    }
    uint32_t * restrict row = px + (size_t)d.y * (size_t)stride + (size_t)d.x;
    for (int y = 0; y < d.h; y++, row += stride) {
        for (int x = 0; x < d.w; x++) row[x] = col;
    }
}

static inline void fill_rect_i64(uint32_t * restrict px, int stride,
                                 int64_t cx0, int64_t cy0, int64_t cx1, int64_t cy1,
                                 int64_t x0, int64_t y0, int64_t x1, int64_t y1, uint32_t col) {
    if (x0 < cx0) x0 = cx0;
    if (y0 < cy0) y0 = cy0;
    if (x1 > cx1) x1 = cx1;
    if (y1 > cy1) y1 = cy1;
    if (x1 > x0 && y1 > y0)
        fill_rect_raw(px, stride, (kbit_rect_t){ (int)x0, (int)y0, (int)(x1 - x0), (int)(y1 - y0) }, col);
}

kbit_canvas_t kbit_canvas_make(uint32_t *px, int w, int h, int stride, int scale) {
    int cw = w > 0 ? w : 0, ch = h > 0 ? h : 0;
    return (kbit_canvas_t){ px, cw, ch, stride > 0 ? stride : cw,
                            kbit_font_clamp_scale(scale), { 0, 0, cw, ch } };
}

bool kbit_rect_contains(kbit_rect_t r, int x, int y) {
    return r.w > 0 && r.h > 0 &&
           (int64_t)x >= r.x && (int64_t)x < (int64_t)r.x + r.w &&
           (int64_t)y >= r.y && (int64_t)y < (int64_t)r.y + r.h;
}

kbit_rect_t kbit_rect_intersect(kbit_rect_t a, kbit_rect_t b) { return rect_intersect_fast(a, b); }

kbit_rect_t kbit_canvas_clip(kbit_canvas_t *c, kbit_rect_t r) {
    if (!c) return (kbit_rect_t){ 0, 0, 0, 0 };
    kbit_rect_t prev = c->clip;
    c->clip = rect_intersect_fast(prev, r);
    return prev;
}

void kbit_canvas_unclip(kbit_canvas_t *c, kbit_rect_t prev) {
    if (c) c->clip = rect_intersect_fast((kbit_rect_t){ 0, 0, c->w, c->h }, prev);
}

void kbit_draw_clear(kbit_canvas_t *c, uint32_t rgb) {
    if (!canvas_ok(c)) return;
    uint32_t * restrict px = c->px;
    int w = c->w, h = c->h, stride = c->stride;
    uint32_t col = 0xFF000000u | (rgb & 0x00FFFFFFu);
    if (stride == w) {
        size_t n = (size_t)w * (size_t)h;
        for (size_t i = 0; i < n; i++) px[i] = col;
        return;
    }
    for (int y = 0; y < h; y++, px += stride) {
        for (int x = 0; x < w; x++) px[x] = col;
    }
}

void kbit_draw_rect(kbit_canvas_t *c, kbit_rect_t r, uint32_t rgb) {
    if (!canvas_ok(c)) return;
    kbit_rect_t clip = rect_intersect_fast(c->clip, (kbit_rect_t){ 0, 0, c->w, c->h });
    fill_rect_raw(c->px, c->stride, rect_intersect_fast(r, clip), 0xFF000000u | (rgb & 0x00FFFFFFu));
}

void kbit_draw_hline(kbit_canvas_t *c, int x, int y, int w, uint32_t rgb, int thick) {
    if (thick > 0 && w > 0) kbit_draw_rect(c, (kbit_rect_t){ x, y, w, thick }, rgb);
}

void kbit_draw_vline(kbit_canvas_t *c, int x, int y, int h, uint32_t rgb, int thick) {
    if (thick > 0 && h > 0) kbit_draw_rect(c, (kbit_rect_t){ x, y, thick, h }, rgb);
}

void kbit_draw_rect_outline(kbit_canvas_t *c, kbit_rect_t r, uint32_t rgb, int thick) {
    if (!canvas_ok(c) || r.w <= 0 || r.h <= 0 || thick <= 0) return;
    kbit_rect_t clip = rect_intersect_fast(c->clip, (kbit_rect_t){ 0, 0, c->w, c->h });
    if (clip.w <= 0 || clip.h <= 0) return;
    uint32_t col = 0xFF000000u | (rgb & 0x00FFFFFFu);
    int64_t t = thick, x0 = r.x, y0 = r.y, x1 = x0 + r.w, y1 = y0 + r.h;
    int64_t cx0 = clip.x, cy0 = clip.y, cx1 = cx0 + clip.w, cy1 = cy0 + clip.h;
    if (t * 2 >= (int64_t)r.w || t * 2 >= (int64_t)r.h) {
        fill_rect_i64(c->px, c->stride, cx0, cy0, cx1, cy1, x0, y0, x1, y1, col);
        return;
    }
    fill_rect_i64(c->px, c->stride, cx0, cy0, cx1, cy1, x0, y0, x1, y0 + t, col);
    fill_rect_i64(c->px, c->stride, cx0, cy0, cx1, cy1, x0, y1 - t, x1, y1, col);
    fill_rect_i64(c->px, c->stride, cx0, cy0, cx1, cy1, x0, y0 + t, x0 + t, y1 - t, col);
    fill_rect_i64(c->px, c->stride, cx0, cy0, cx1, cy1, x1 - t, y0 + t, x1, y1 - t, col);
}

void kbit_draw_circle(kbit_canvas_t *c, int cx, int cy, int radius, uint32_t rgb) {
    if (!canvas_ok(c) || radius <= 0) return;
    kbit_rect_t clip = rect_intersect_fast(c->clip, (kbit_rect_t){ 0, 0, c->w, c->h });
    if (clip.w <= 0 || clip.h <= 0) return;
    uint32_t col = 0xFF000000u | (rgb & 0x00FFFFFFu);
    int64_t cx64 = cx, cy64 = cy, r64 = radius, r2 = r64 * r64;
    int64_t cy_min = clip.y, cy_max = (int64_t)clip.y + clip.h - 1;
    int64_t cx_min = clip.x, cx_max = (int64_t)clip.x + clip.w - 1;
    int64_t y0 = cy64 - r64 < cy_min ? cy_min : cy64 - r64;
    int64_t y1 = cy64 + r64 > cy_max ? cy_max : cy64 + r64;
    uint32_t * restrict px = c->px;
    int stride = c->stride;
    for (int64_t y = y0; y <= y1; y++) {
        int64_t dy = y - cy64, rem = r2 - dy * dy;
        if (rem < 0) continue;
        int64_t span = (int64_t)sqrt((double)rem);
        while ((span + 1) * (span + 1) <= rem) span++;
        while (span * span > rem) span--;
        int64_t x0 = cx64 - span < cx_min ? cx_min : cx64 - span;
        int64_t x1 = cx64 + span > cx_max ? cx_max : cx64 + span;
        uint32_t * restrict row = px + (size_t)y * (size_t)stride;
        for (int64_t x = x0; x <= x1; x++) row[x] = col;
    }
}

void kbit_draw_progress(kbit_canvas_t *c, kbit_rect_t r, float frac,
                        uint32_t track_rgb, uint32_t fill_rgb) {
    if (!canvas_ok(c) || r.w <= 0 || r.h <= 0) return;
    kbit_draw_rect(c, r, track_rgb);
    if (!isfinite(frac) || frac <= 0.0f) return;
    if (frac > 1.0f) frac = 1.0f;
    int fw = (int)((float)r.w * frac + 0.5f);
    kbit_draw_rect(c, (kbit_rect_t){ r.x, r.y, fw < 1 ? 1 : (fw > r.w ? r.w : fw), r.h }, fill_rgb);
}

static void draw_scrollbar_axis(kbit_canvas_t *c, kbit_rect_t track, bool horiz,
                                int total_px, int view_px, int scroll_px,
                                uint32_t trk_rgb, uint32_t thm_rgb) {
    if (!canvas_ok(c) || track.w <= 0 || track.h <= 0 || total_px <= view_px || view_px <= 0) return;
    kbit_draw_rect(c, track, trk_rgb);
    int span = horiz ? track.w : track.h;
    int min_thm = 16 * kbit_font_clamp_scale(c->scale);
    if (min_thm > span) min_thm = span;
    int thm = (int)(((int64_t)span * view_px) / total_px);
    if (thm < min_thm) thm = min_thm;
    if (thm > span) thm = span;
    int max_s = total_px - view_px;
    scroll_px = scroll_px < 0 ? 0 : (scroll_px > max_s ? max_s : scroll_px);
    int off = max_s > 0 ? (int)(((int64_t)(span - thm) * scroll_px) / max_s) : 0;
    kbit_rect_t th = horiz ? (kbit_rect_t){ clamp_i32((int64_t)track.x + off), track.y, thm, track.h }
                           : (kbit_rect_t){ track.x, clamp_i32((int64_t)track.y + off), track.w, thm };
    kbit_draw_rect(c, th, thm_rgb);
}

void kbit_draw_scrollbar(kbit_canvas_t *c, kbit_rect_t track, int total_px, int view_px,
                         int scroll_px, uint32_t trk_rgb, uint32_t thm_rgb) {
    draw_scrollbar_axis(c, track, false, total_px, view_px, scroll_px, trk_rgb, thm_rgb);
}

void kbit_draw_scrollbar_h(kbit_canvas_t *c, kbit_rect_t track, int total_px, int view_px,
                           int scroll_px, uint32_t trk_rgb, uint32_t thm_rgb) {
    draw_scrollbar_axis(c, track, true, total_px, view_px, scroll_px, trk_rgb, thm_rgb);
}

void kbit_draw_focus_ring(kbit_canvas_t *c, kbit_rect_t r, uint32_t color) {
    if (c && r.w > 0 && r.h > 0) kbit_draw_rect_outline(c, r, color, kbit_font_clamp_scale(c->scale));
}

static inline bool canvas_sub(const kbit_canvas_t *c, kbit_rect_t *clip_out, uint32_t **sub_out) {
    if (!canvas_ok(c)) return false;
    kbit_rect_t clip = rect_intersect_fast(c->clip, (kbit_rect_t){ 0, 0, c->w, c->h });
    if (clip.w <= 0 || clip.h <= 0) return false;
    *clip_out = clip;
    *sub_out = c->px + (size_t)clip.y * (size_t)c->stride + (size_t)clip.x;
    return true;
}

int kbit_draw_text_styled(kbit_canvas_t *c, int x, int y, const char *s,
                          uint32_t rgb, uint32_t style) {
    kbit_rect_t clip;
    uint32_t *sub;
    if (!s || !canvas_sub(c, &clip, &sub)) return x;
    int end_x = kbit_font_draw_text_styled(sub, clip.w, clip.h, c->stride,
                                           clamp_i32((int64_t)x - clip.x),
                                           clamp_i32((int64_t)y - clip.y),
                                           s, rgb, c->scale, style);
    return clamp_i32((int64_t)clip.x + end_x);
}

int kbit_draw_text(kbit_canvas_t *c, int x, int y, const char *s, uint32_t rgb) {
    return kbit_draw_text_styled(c, x, y, s, rgb, KBIT_TEXT_NORMAL);
}

int kbit_draw_text_clipped(kbit_canvas_t *c, int x, int y, int max_w,
                           const char *s, uint32_t rgb) {
    kbit_rect_t clip;
    uint32_t *sub;
    if (!s || max_w <= 0 || !canvas_sub(c, &clip, &sub)) return x;
    int end_x = kbit_font_draw_text_clipped(sub, clip.w, clip.h, c->stride,
                                            clamp_i32((int64_t)x - clip.x),
                                            clamp_i32((int64_t)y - clip.y),
                                            max_w, s, rgb, c->scale);
    return clamp_i32((int64_t)clip.x + end_x);
}

int kbit_draw_text_styled_clipped(kbit_canvas_t *c, int x, int y, int max_w,
                                  const char *s, uint32_t rgb, uint32_t style) {
    if (!canvas_ok(c) || !s || max_w <= 0) return x;
    if (style == KBIT_TEXT_NORMAL) return kbit_draw_text_clipped(c, x, y, max_w, s, rgb);
    int sc = kbit_font_clamp_scale(c->scale);
    if (kbit_font_text_width(s, sc) <= max_w) return kbit_draw_text_styled(c, x, y, s, rgb, style);
    const kbit_font_backend_t *b = kbit_font_get_backend();
    int dot_w = (b && b->glyph_w) ? b->glyph_w(b->ud, '.', sc) : (KBIT_FONT_W * sc);
    if (dot_w < 0) dot_w = 0;
    int ell_w = (dot_w > INT_MAX / 3) ? INT_MAX : (dot_w * 3);
    if (ell_w > max_w) {
        int dots = dot_w > 0 ? max_w / dot_w : 3;
        return dots <= 0 ? x : kbit_draw_text_styled(c, x, y, dots == 1 ? "." : (dots == 2 ? ".." : "..."), rgb, style);
    }
    int limit = max_w - ell_w, used = 0, cx = x;
    char chunk[256];
    size_t clen = 0;
    for (const char *p = s; *p; ) {
        const char *cur = p;
        uint32_t cp = kbit_utf8_next(&p);
        if (!cp) break;
        bool ctrl = (cp == '\n' || cp == '\r' || cp == '\t');
        int gw = (b && b->glyph_w) ? b->glyph_w(b->ud, ctrl ? ' ' : cp, sc) : (KBIT_FONT_W * sc);
        if (gw < 0) gw = 0;
        if (gw > limit - used) break;
        used += gw;
        size_t elen = ctrl ? 1u : (size_t)(p - cur);
        if (clen + elen >= sizeof(chunk)) {
            chunk[clen] = '\0';
            cx = kbit_draw_text_styled(c, cx, y, chunk, rgb, style);
            clen = 0;
        }
        if (ctrl) chunk[clen++] = ' ';
        else { memcpy(chunk + clen, cur, elen); clen += elen; }
    }
    if (clen > 0) { chunk[clen] = '\0'; cx = kbit_draw_text_styled(c, cx, y, chunk, rgb, style); }
    return kbit_draw_text_styled(c, cx, y, "...", rgb, style);
}

void kbit_draw_text_selected(kbit_canvas_t *c, int x, int y, const char *s,
                             int sel_start, int sel_end,
                             uint32_t fg, uint32_t sel_bg, uint32_t sel_fg) {
    if (!canvas_ok(c) || !s) return;
    int s0 = sel_start < sel_end ? sel_start : sel_end;
    int s1 = sel_start < sel_end ? sel_end : sel_start;
    if (s0 < 0) s0 = 0;
    if (s1 < 0) s1 = 0;
    if (s0 >= s1) { kbit_draw_text(c, x, y, s, fg); return; }
    kbit_rect_t clip;
    uint32_t *sub;
    if (!canvas_sub(c, &clip, &sub)) return;

    int sc = kbit_font_clamp_scale(c->scale);
    const kbit_font_backend_t *b = kbit_font_get_backend();
    int line_h = (b && b->line_h) ? b->line_h(b->ud, sc) : (KBIT_FONT_H * sc);
    if (line_h <= 0) line_h = KBIT_FONT_H * sc;
    uint32_t bg_col = 0xFF000000u | (sel_bg & 0x00FFFFFFu);
    int64_t cx0 = clip.x, cy0 = clip.y, cx1 = cx0 + clip.w, cy1 = cy0 + clip.h, cx = x;
    int ry = clamp_i32((int64_t)y - clip.y);

    for (const char *p = s; *p && cx < cx1; ) {
        const char *cur = p;
        uint32_t cp = kbit_utf8_next(&p);
        if (!cp) break;
        if (cp == '\n' || cp == '\r') continue;
        if (cp == '\t') cp = ' ';
        int adv = (b && b->glyph_w) ? b->glyph_w(b->ud, cp, sc) : (KBIT_FONT_W * sc);
        if (adv < 0) adv = 0;
        bool in_sel = ((int)(cur - s) < s1 && (int)(p - s) > s0);
        if (cx + adv > cx0) {
            if (in_sel && adv > 0)
                fill_rect_i64(c->px, c->stride, cx0, cy0, cx1, cy1, cx, y, cx + adv, (int64_t)y + line_h, bg_col);
            kbit_font_draw_glyph(sub, clip.w, clip.h, c->stride,
                                 clamp_i32(cx - cx0), ry, cp, in_sel ? sel_fg : fg, sc);
        }
        cx += adv;
    }
}

/* ---- SSE2-friendly u16/byte Exact Blending & Image Blit / Scaling ---- */

static inline bool img_fmt_valid(kbit_img_fmt_t fmt) {
    return fmt == KBIT_IMG_XRGB8888 || fmt == KBIT_IMG_ARGB8888 || fmt == KBIT_IMG_RGBA8888;
}

static inline void blend_row(uint32_t * restrict dst, const uint32_t * restrict src,
                             int n, kbit_img_fmt_t fmt, uint32_t ga) {
    uint8_t * restrict d8 = (uint8_t *)dst;
    const uint8_t * restrict s8 = (const uint8_t *)src;
    if (fmt == KBIT_IMG_XRGB8888) {
        if (ga == 255u) {
            for (int i = 0; i < n; i++) dst[i] = src[i] | 0xFF000000u;
            return;
        }
        uint16_t a = (uint16_t)ga, inv = (uint16_t)(255u - ga);
        for (int i = 0; i < n; i++) {
            int k = i * 4;
            uint16_t b = (uint16_t)(s8[k + PX_B] * a + d8[k + PX_B] * inv);
            uint16_t g = (uint16_t)(s8[k + PX_G] * a + d8[k + PX_G] * inv);
            uint16_t r = (uint16_t)(s8[k + PX_R] * a + d8[k + PX_R] * inv);
            d8[k + PX_B] = (uint8_t)((b + 1u + (b >> 8)) >> 8);
            d8[k + PX_G] = (uint8_t)((g + 1u + (g >> 8)) >> 8);
            d8[k + PX_R] = (uint8_t)((r + 1u + (r >> 8)) >> 8);
            d8[k + PX_A] = 255u;
        }
        return;
    }
    int sb_off = (fmt == KBIT_IMG_RGBA8888) ? PX_R : PX_B;
    int sr_off = (fmt == KBIT_IMG_RGBA8888) ? PX_B : PX_R;
    uint16_t g16 = (uint16_t)ga;
    for (int i = 0; i < n; i++) {
        int k = i * 4;
        uint16_t a = s8[k + PX_A];
        if (ga != 255u) { uint16_t av = (uint16_t)(a * g16); a = (uint16_t)((av + 1u + (av >> 8)) >> 8); }
        uint16_t inv = (uint16_t)(255u - a);
        uint16_t b = (uint16_t)(s8[k + sb_off] * a + d8[k + PX_B] * inv);
        uint16_t g = (uint16_t)(s8[k + PX_G]   * a + d8[k + PX_G] * inv);
        uint16_t r = (uint16_t)(s8[k + sr_off] * a + d8[k + PX_R] * inv);
        d8[k + PX_B] = (uint8_t)((b + 1u + (b >> 8)) >> 8);
        d8[k + PX_G] = (uint8_t)((g + 1u + (g >> 8)) >> 8);
        d8[k + PX_R] = (uint8_t)((r + 1u + (r >> 8)) >> 8);
        d8[k + PX_A] = a ? 255u : d8[k + PX_A];
    }
}

void kbit_draw_image(kbit_canvas_t *c, int x, int y, const kbit_image_t *img, uint8_t alpha) {
    if (!canvas_ok(c) || !img || !img->px || alpha == 0u) return;
    if (img->w <= 0 || img->h <= 0 || img->stride < img->w || !img_fmt_valid(img->fmt)) return;
    kbit_rect_t clip = rect_intersect_fast(c->clip, (kbit_rect_t){ 0, 0, c->w, c->h });
    if (clip.w <= 0 || clip.h <= 0) return;

    int64_t dx0 = x, dy0 = y, dx1 = dx0 + img->w, dy1 = dy0 + img->h;
    int64_t cx1 = (int64_t)clip.x + clip.w, cy1 = (int64_t)clip.y + clip.h;
    if (dx0 < clip.x) dx0 = clip.x;
    if (dy0 < clip.y) dy0 = clip.y;
    if (dx1 > cx1) dx1 = cx1;
    if (dy1 > cy1) dy1 = cy1;
    if (dx1 <= dx0 || dy1 <= dy0) return;

    int cw = (int)(dx1 - dx0), ch = (int)(dy1 - dy0);
    const uint32_t *src = img->px + (size_t)(dy0 - y) * (size_t)img->stride + (size_t)(dx0 - x);
    uint32_t *dst = c->px + (size_t)dy0 * (size_t)c->stride + (size_t)dx0;
    for (int r = 0; r < ch; r++, src += img->stride, dst += c->stride) {
        blend_row(dst, src, cw, img->fmt, alpha);
    }
}

static inline void bilinear_coord(int64_t i, int64_t src_n, int64_t dst_n,
                                  int *out0, int *out1, uint32_t *out_f) {
    if (src_n <= 1) { *out0 = 0; *out1 = 0; *out_f = 0; return; }
    int64_t prod = i * src_n, q = prod / dst_n, r = prod % dst_n;
    int64_t den = 2 * dst_n, num = 2 * r + src_n - dst_n;
    if (num < 0) { int64_t b = (-num + den - 1) / den; q -= b; num += b * den; }
    else if (num >= den) { int64_t c = num / den; q += c; num -= c * den; }
    if (q < 0) { *out0 = 0; *out1 = 0; *out_f = 0; return; }
    if (q >= src_n - 1) { *out0 = (int)(src_n - 1); *out1 = (int)(src_n - 1); *out_f = 0; return; }
    *out0 = (int)q; *out1 = (int)(q + 1); *out_f = (uint32_t)((num * 256) / den);
}

#define IMG_TILE_W 512

static inline uint32_t premul_px(uint32_t p, bool is_rgba) {
    uint32_t a = p >> 24;
    if (is_rgba) p = (p & 0xFF00FF00u) | ((p & 0xFFu) << 16) | ((p >> 16) & 0xFFu);
    uint32_t rb = (p & 0x00FF00FFu) * a;
    rb = ((rb + 0x00010001u + ((rb >> 8) & 0x00FF00FFu)) >> 8) & 0x00FF00FFu;
    uint32_t g = ((p >> 8) & 0xFFu) * a;
    g = (g + 1u + (g >> 8)) & 0xFF00u;
    return (a << 24) | rb | g;
}

static void horiz_filter_row(const uint32_t * restrict srow, uint32_t * restrict out,
                             int src_w, int tw, int left_n, int right_start,
                             int s_min, int s_span,
                             const int32_t * restrict hx0, const uint8_t * restrict hfx,
                             kbit_img_fmt_t fmt) {
    if (fmt == KBIT_IMG_XRGB8888) {
        uint32_t c0 = srow[0] | 0xFF000000u, c1 = srow[src_w - 1] | 0xFF000000u;
        for (int i = 0; i < left_n; i++) out[i] = c0;
        for (int i = left_n; i < right_start; i++) {
            int x0 = hx0[i]; uint32_t fx = hfx[i], ifx = 256u - fx;
            uint32_t p0 = srow[x0], p1 = srow[x0 + 1];
            uint32_t rb = (((p0 & 0x00FF00FFu) * ifx + (p1 & 0x00FF00FFu) * fx + 0x00800080u) >> 8) & 0x00FF00FFu;
            uint32_t g  = ((((p0 >> 8) & 0xFFu) * ifx + ((p1 >> 8) & 0xFFu) * fx + 128u)) & 0xFF00u;
            out[i] = 0xFF000000u | rb | g;
        }
        for (int i = right_start; i < tw; i++) out[i] = c1;
        return;
    }

    bool is_rgba = (fmt == KBIT_IMG_RGBA8888);
    uint32_t pbuf[1024];
    bool use_pbuf = (s_span > 0 && s_span <= 1024);
    if (use_pbuf) {
        const uint8_t * restrict s8 = (const uint8_t *)(srow + s_min);
        uint8_t * restrict p8 = (uint8_t *)pbuf;
        int sb = is_rgba ? PX_R : PX_B, sr = is_rgba ? PX_B : PX_R;
        for (int i = 0; i < s_span; i++) {
            int k = i * 4;
            uint16_t a = s8[k + PX_A];
            uint16_t b = (uint16_t)(s8[k + sb] * a), g = (uint16_t)(s8[k + PX_G] * a), r = (uint16_t)(s8[k + sr] * a);
            p8[k + PX_B] = (uint8_t)((b + 1u + (b >> 8)) >> 8);
            p8[k + PX_G] = (uint8_t)((g + 1u + (g >> 8)) >> 8);
            p8[k + PX_R] = (uint8_t)((r + 1u + (r >> 8)) >> 8);
            p8[k + PX_A] = (uint8_t)a;
        }
    }

    if (left_n > 0) {
        uint32_t c0 = premul_px(srow[0], is_rgba);
        for (int i = 0; i < left_n; i++) out[i] = c0;
    }
    if (use_pbuf) {
        for (int i = left_n; i < right_start; i++) {
            int idx = hx0[i] - s_min;
            uint32_t fx = hfx[i], ifx = 256u - fx;
            uint32_t p0 = pbuf[idx], p1 = pbuf[idx + 1];
            uint32_t rb = (((p0 & 0x00FF00FFu) * ifx + (p1 & 0x00FF00FFu) * fx + 0x00800080u) >> 8) & 0x00FF00FFu;
            uint32_t ag = ((((p0 >> 8) & 0x00FF00FFu) * ifx + ((p1 >> 8) & 0x00FF00FFu) * fx + 0x00800080u) >> 8) & 0x00FF00FFu;
            out[i] = rb | (ag << 8);
        }
    } else {
        for (int i = left_n; i < right_start; i++) {
            int x0 = hx0[i];
            uint32_t fx = hfx[i], ifx = 256u - fx;
            uint32_t p0 = premul_px(srow[x0], is_rgba), p1 = premul_px(srow[x0 + 1], is_rgba);
            uint32_t rb = (((p0 & 0x00FF00FFu) * ifx + (p1 & 0x00FF00FFu) * fx + 0x00800080u) >> 8) & 0x00FF00FFu;
            uint32_t ag = ((((p0 >> 8) & 0x00FF00FFu) * ifx + ((p1 >> 8) & 0x00FF00FFu) * fx + 0x00800080u) >> 8) & 0x00FF00FFu;
            out[i] = rb | (ag << 8);
        }
    }
    if (right_start < tw) {
        uint32_t c1 = premul_px(srow[src_w - 1], is_rgba);
        for (int i = right_start; i < tw; i++) out[i] = c1;
    }
}

static void vert_blend_tile(uint32_t * restrict drow,
                            const uint32_t * restrict h0, const uint32_t * restrict h1,
                            int tw, uint32_t fy, bool is_xrgb, uint32_t ga) {
    const uint8_t * restrict b0 = (const uint8_t *)h0, * restrict b1 = (const uint8_t *)h1;
    uint8_t * restrict bd = (uint8_t *)drow;
    uint16_t w0 = (uint16_t)(256u - fy), w1 = (uint16_t)fy;
    int nb = tw * 4;

    if (is_xrgb) {
        if (ga == 255u) {
            if (fy == 0u) { memcpy(drow, h0, (size_t)nb); return; }
            for (int i = 0; i < nb; i++) bd[i] = (uint8_t)((b0[i] * w0 + b1[i] * w1 + 128u) >> 8);
            return;
        }
        uint32_t vtmp[IMG_TILE_W];
        uint8_t * restrict vt = (uint8_t *)vtmp;
        if (fy != 0u) {
            for (int i = 0; i < nb; i++) vt[i] = (uint8_t)((b0[i] * w0 + b1[i] * w1 + 128u) >> 8);
            blend_row(drow, vtmp, tw, KBIT_IMG_XRGB8888, ga);
        } else {
            blend_row(drow, h0, tw, KBIT_IMG_XRGB8888, ga);
        }
        return;
    }

    uint8_t vbuf[IMG_TILE_W * 4];
    const uint8_t * restrict vp = b0;
    if (fy != 0u) {
        for (int i = 0; i < nb; i++) vbuf[i] = (uint8_t)((b0[i] * w0 + b1[i] * w1 + 128u) >> 8);
        vp = vbuf;
    }
    if (ga != 255u) {
        uint16_t g16 = (uint16_t)ga;
        for (int i = 0; i < nb; i++) {
            uint16_t v = (uint16_t)(vp[i] * g16);
            vbuf[i] = (uint8_t)((v + 1u + (v >> 8)) >> 8);
        }
        vp = vbuf;
    }
    for (int i = 0; i < tw; i++) {
        int k = i * 4;
        uint16_t sa = vp[k + PX_A], inv = (uint16_t)(255u - sa);
        uint16_t db = (uint16_t)(bd[k + PX_B] * inv);
        uint16_t dg = (uint16_t)(bd[k + PX_G] * inv);
        uint16_t dr = (uint16_t)(bd[k + PX_R] * inv);
        bd[k + PX_B] = (uint8_t)(vp[k + PX_B] + ((db + 1u + (db >> 8)) >> 8));
        bd[k + PX_G] = (uint8_t)(vp[k + PX_G] + ((dg + 1u + (dg >> 8)) >> 8));
        bd[k + PX_R] = (uint8_t)(vp[k + PX_R] + ((dr + 1u + (dr >> 8)) >> 8));
        bd[k + PX_A] = sa ? 255u : bd[k + PX_A];
    }
}

void kbit_draw_image_scaled(kbit_canvas_t *c, kbit_rect_t dst,
                            const kbit_image_t *img, bool bilinear, uint8_t alpha) {
    if (!canvas_ok(c) || !img || !img->px || alpha == 0u) return;
    if (img->w <= 0 || img->h <= 0 || img->stride < img->w) return;
    if (dst.w <= 0 || dst.h <= 0 || !img_fmt_valid(img->fmt)) return;
    if (dst.w == img->w && dst.h == img->h) { kbit_draw_image(c, dst.x, dst.y, img, alpha); return; }

    kbit_rect_t clip = rect_intersect_fast(c->clip, (kbit_rect_t){ 0, 0, c->w, c->h });
    if (clip.w <= 0 || clip.h <= 0) return;
    int64_t dx0 = dst.x, dy0 = dst.y, dx1 = dx0 + dst.w, dy1 = dy0 + dst.h;
    int64_t cx1 = (int64_t)clip.x + clip.w, cy1 = (int64_t)clip.y + clip.h;
    if (dx0 < clip.x) dx0 = clip.x;
    if (dy0 < clip.y) dy0 = clip.y;
    if (dx1 > cx1) dx1 = cx1;
    if (dy1 > cy1) dy1 = cy1;
    if (dx1 <= dx0 || dy1 <= dy0) return;

    uint32_t ga = alpha;
    kbit_img_fmt_t fmt = img->fmt;
    int64_t src_w = img->w, src_h = img->h, dst_w = dst.w, dst_h = dst.h, start_x = dx0 - dst.x;
    int cw = (int)(dx1 - dx0);

    if (!bilinear) {
        uint64_t prod0 = (uint64_t)start_x * (uint64_t)src_w;
        uint64_t fp0 = ((prod0 / (uint64_t)dst_w) << 32) | (((prod0 % (uint64_t)dst_w) << 32) / (uint64_t)dst_w);
        uint64_t step = (((uint64_t)src_w / (uint64_t)dst_w) << 32) | ((((uint64_t)src_w % (uint64_t)dst_w) << 32) / (uint64_t)dst_w);
        int64_t prev_sy = -1;
        const uint32_t *prev_drow = NULL;
        uint32_t tmp[IMG_TILE_W];
        for (int64_t dy = dy0; dy < dy1; dy++) {
            int64_t sy = ((dy - dst.y) * src_h) / dst_h;
            uint32_t * restrict drow = c->px + (size_t)dy * (size_t)c->stride + (size_t)dx0;
            if (fmt == KBIT_IMG_XRGB8888 && ga == 255u && sy == prev_sy && prev_drow) {
                memcpy(drow, prev_drow, (size_t)cw * 4u);
                continue;
            }
            const uint32_t * restrict srow = img->px + (size_t)sy * (size_t)img->stride;
            uint64_t fp = fp0;
            if (fmt == KBIT_IMG_XRGB8888 && ga == 255u) {
                for (int i = 0; i < cw; i++, fp += step) drow[i] = srow[fp >> 32] | 0xFF000000u;
                prev_sy = sy; prev_drow = drow;
            } else {
                for (int tx = 0; tx < cw; tx += IMG_TILE_W) {
                    int tw = cw - tx > IMG_TILE_W ? IMG_TILE_W : cw - tx;
                    for (int i = 0; i < tw; i++, fp += step) tmp[i] = srow[fp >> 32];
                    blend_row(drow + tx, tmp, tw, fmt, ga);
                }
            }
        }
        return;
    }

    bool is_xrgb = (fmt == KBIT_IMG_XRGB8888);
    int32_t hx0[IMG_TILE_W];
    uint8_t hfx[IMG_TILE_W];
    uint32_t hbuf[2][IMG_TILE_W];
    for (int tx = 0; tx < cw; tx += IMG_TILE_W) {
        int tw = cw - tx > IMG_TILE_W ? IMG_TILE_W : cw - tx;
        int left_n = 0, right_start = tw, s_min = (int)src_w, s_max = -1;
        for (int i = 0; i < tw; i++) {
            int x0, x1; uint32_t fx;
            bilinear_coord(start_x + tx + i, src_w, dst_w, &x0, &x1, &fx);
            hx0[i] = x0; hfx[i] = (uint8_t)fx;
            if (x0 < s_min) s_min = x0;
            if (x1 > s_max) s_max = x1;
            if (x0 == 0 && x1 == 0) left_n = i + 1;
            else if (x0 == src_w - 1 && x1 == src_w - 1 && right_start == tw) right_start = i;
        }
        if (right_start < left_n) right_start = left_n;
        int s_span = (s_max >= s_min) ? (s_max - s_min + 1) : 0;
        int cached_y[2] = { -1, -1 }, next_slot = 0;

        for (int64_t dy = dy0; dy < dy1; dy++) {
            int y0, y1; uint32_t fy;
            bilinear_coord(dy - dst.y, src_h, dst_h, &y0, &y1, &fy);
            int s0 = (cached_y[0] == y0) ? 0 : (cached_y[1] == y0 ? 1 : -1);
            if (s0 < 0) {
                s0 = (cached_y[0] == y1) ? 1 : (cached_y[1] == y1 ? 0 : next_slot);
                next_slot = s0 ^ 1; cached_y[s0] = y0;
                horiz_filter_row(img->px + (size_t)y0 * (size_t)img->stride, hbuf[s0],
                                 (int)src_w, tw, left_n, right_start, s_min, s_span, hx0, hfx, fmt);
            }
            int s1 = s0;
            if (y1 != y0 && fy != 0u) {
                s1 = (cached_y[0] == y1) ? 0 : (cached_y[1] == y1 ? 1 : -1);
                if (s1 < 0) {
                    s1 = s0 ^ 1; next_slot = s0; cached_y[s1] = y1;
                    horiz_filter_row(img->px + (size_t)y1 * (size_t)img->stride, hbuf[s1],
                                     (int)src_w, tw, left_n, right_start, s_min, s_span, hx0, hfx, fmt);
                }
            }
            vert_blend_tile(c->px + (size_t)dy * (size_t)c->stride + (size_t)(dx0 + tx),
                            hbuf[s0], hbuf[s1], tw, (y1 == y0) ? 0u : fy, is_xrgb, ga);
        }
    }
}
