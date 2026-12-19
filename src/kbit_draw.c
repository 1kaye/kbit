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
