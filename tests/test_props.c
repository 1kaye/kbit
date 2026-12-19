#include "kbit.h"

#include <assert.h>
#include <limits.h>
#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

/* Deterministic xorshift64* PRNG for reproducible property & fuzz tests */
static uint64_t g_rng = 0x5EED1234CAFEBABEULL;

static uint64_t rng_next(void) {
    uint64_t x = g_rng;
    x ^= x >> 12;
    x ^= x << 25;
    x ^= x >> 27;
    g_rng = x;
    return x * 2685821657736338717ULL;
}

static int rng_range(int lo, int hi) {
    if (hi <= lo) return lo;
    return lo + (int)(rng_next() % (uint64_t)(hi - lo + 1));
}

/* 1. UTF-8 decoder never loops infinitely or reads past NUL on arbitrary byte noise */
static void prop_utf8_fuzz(void) {
    for (int tc = 0; tc < 2000; tc++) {
        char buf[65];
        int len = rng_range(0, 64);
        for (int i = 0; i < len; i++) {
            uint8_t b = (uint8_t)rng_range(1, 255);
            buf[i] = (char)b;
        }
        buf[len] = '\0';
        const char *p = buf;
        int steps = 0;
        while (*p) {
            const char *before = p;
            uint32_t cp = kbit_utf8_next(&p);
            assert(p > before);
            assert(p <= buf + len);
            assert(cp != 0);
            steps++;
            assert(steps <= len);
        }
        assert(kbit_utf8_next(&p) == 0);
        assert(kbit_font_char_count(buf) == steps);
    }
}

/* 2. kbit_font_draw_bar never writes out-of-bounds or violates alpha=0 no-op */
static void prop_font_bar_bounds(void) {
    for (int tc = 0; tc < 500; tc++) {
        int bw = rng_range(1, 96);
        int bh = rng_range(1, 64);
        uint32_t *buf = calloc((size_t)bw * (size_t)bh, sizeof(uint32_t));
        assert(buf != NULL);
        for (int i = 0; i < bw * bh; i++) buf[i] = 0xAA553311u;

        int y_top = rng_range(-20, bh + 10);
        int scale = rng_range(-4, 24);
        char txt[33];
        int tlen = rng_range(0, 32);
        for (int i = 0; i < tlen; i++) txt[i] = (char)rng_range(1, 255);
        txt[tlen] = '\0';

        int sc = kbit_font_clamp_scale(scale);
        int bar_h = KBIT_FONT_H * sc + 8 * sc;
        int cur = rng_range(-5, tlen + 5);
        uint8_t fa = (uint8_t)rng_range(0, 255);
        uint8_t ba = (uint8_t)rng_range(0, 255);

        kbit_font_draw_bar(buf, bw, bh, y_top, scale, txt, cur,
                           (uint32_t)rng_next(), fa, (uint32_t)rng_next(), ba);

        for (int y = 0; y < bh; y++) {
            bool in_bar = (y >= y_top && y < y_top + bar_h);
            if (!in_bar || (fa == 0 && ba == 0)) {
                for (int x = 0; x < bw; x++) {
                    assert(buf[y * bw + x] == 0xAA553311u);
                }
            }
        }
        free(buf);
    }
}

/* 3. Rect intersection commutativity, idempotence, and subset invariants */
static void prop_rect_algebra(void) {
    for (int tc = 0; tc < 3000; tc++) {
        kbit_rect_t a = { rng_range(-200, 200), rng_range(-200, 200),
                          rng_range(-20, 200), rng_range(-20, 200) };
        kbit_rect_t b = { rng_range(-200, 200), rng_range(-200, 200),
                          rng_range(-20, 200), rng_range(-20, 200) };
        kbit_rect_t ab = kbit_rect_intersect(a, b);
        kbit_rect_t ba = kbit_rect_intersect(b, a);
        assert((ab.w <= 0 || ab.h <= 0) == (ba.w <= 0 || ba.h <= 0));
        if (ab.w > 0 && ab.h > 0) {
            assert(ab.x == ba.x && ab.y == ba.y && ab.w == ba.w && ab.h == ba.h);
            assert(kbit_rect_contains(a, ab.x, ab.y));
            assert(kbit_rect_contains(b, ab.x, ab.y));
            assert(kbit_rect_contains(a, ab.x + ab.w - 1, ab.y + ab.h - 1));
            assert(kbit_rect_contains(b, ab.x + ab.w - 1, ab.y + ab.h - 1));
        }
    }
}

/* 4. TOML parser fuzzing: arbitrary bytes never crash or leak */
static void noop_toml_cb(const char *sec, const char *k, const char *v, void *ud) {
    assert(sec != NULL && k != NULL && v != NULL);
    (*(int *)ud)++;
}

static void prop_toml_fuzz(void) {
    for (int tc = 0; tc < 1500; tc++) {
        char buf[256];
        int len = rng_range(0, 255);
        for (int i = 0; i < len; i++) {
            static const char alph[] = "abc012=[]#\"'\\\n\r\t -=<>~:/._";
            buf[i] = (rng_next() % 5 == 0)
                         ? (char)rng_range(1, 255)
                         : alph[rng_next() % (sizeof(alph) - 1)];
        }
        buf[len] = '\0';
        int calls = 0;
        assert(kbit_toml_parse_str(buf, (size_t)len, noop_toml_cb, &calls));
    }
}

/* 5. Picker URI decoder fuzzing: never crashes, never returns "-", never embeds NUL */
static void prop_picker_uri_fuzz(void) {
    for (int tc = 0; tc < 2000; tc++) {
        char in[128], out[128];
        int len = rng_range(0, 127);
        for (int i = 0; i < len; i++) {
            static const char alph[] = "file://localhost/%0123456789abcdefABCDEF- _.\n\t";
            in[i] = alph[rng_next() % (sizeof(alph) - 1)];
        }
        in[len] = '\0';
        if (kbit_picker_decode_uri(in, out, sizeof(out))) {
            assert(out[0] != '\0');
            assert(strcmp(out, "-") != 0);
            assert(strlen(out) < sizeof(out));
        }
    }
}

/* 6. UI slider, scroll list, and random pointer/key fuzzing never crash or trigger OOB */
typedef struct {
    float f;
    int   i;
    bool  b;
    char  txt[32];
    kbit_scroll_state_t list;
} fuzz_ui_t;

static void draw_fuzz_ui(kbit_ui_t *ui, void *ud) {
    fuzz_ui_t *s = ud;
    kbit_vbox_begin(ui, "root", 0, 0, 8, 6);
    kbit_button(ui, "b1", "Go", KBIT_BTN_NORMAL);
    kbit_toggle(ui, "t1", "Flag", &s->b);
    kbit_slider_f(ui, "sf", "F", &s->f, -10.0f, 10.0f, 160);
    kbit_slider_i(ui, "si", "I", &s->i, -50, 50, 160);
    kbit_text_input(ui, "ti", s->txt, sizeof(s->txt), "hint", 160, NULL);
    kbit_scroll_list_begin(ui, "sl", &s->list, 40, 20, 80);
    for (int k = s->list.visible_first; k < s->list.visible_last; k++) {
        char id[16];
        snprintf(id, sizeof(id), "i%d", k);
        kbit_scroll_list_item(ui, &s->list, k, id, id, NULL, NULL, NULL);
    }
    kbit_scroll_list_end(ui, &s->list);
    kbit_vbox_end(ui);
}

static void prop_ui_fuzz(void) {
    kbit_test_t t;
    assert(kbit_test_init(&t, 320, 280, 1));
    fuzz_ui_t s;
    memset(&s, 0, sizeof(s));
    kbit_test_frame(&t, draw_fuzz_ui, &s);

    for (int step = 0; step < 600; step++) {
        int act = rng_range(0, 5);
        if (act == 0) {
            kbit_ui_mouse_move(&t.ui, rng_range(-10, 330), rng_range(-10, 290));
        } else if (act == 1) {
            kbit_ui_mouse_button(&t.ui, rng_range(0, 320), rng_range(0, 280),
                                 KBIT_BTN_LEFT, (rng_next() & 1u) != 0);
        } else if (act == 2) {
            kbit_ui_scroll(&t.ui, (double)rng_range(-5, 5));
        } else if (act == 3) {
            static const uint32_t keys[] = {
                KBIT_KEY_TAB, KBIT_KEY_RETURN, KBIT_KEY_SPACE, KBIT_KEY_BACKSPACE,
                KBIT_KEY_DELETE, KBIT_KEY_LEFT, KBIT_KEY_RIGHT, KBIT_KEY_UP,
                KBIT_KEY_DOWN, KBIT_KEY_HOME, KBIT_KEY_END, KBIT_KEY_ESCAPE
            };
            kbit_ui_key(&t.ui, keys[rng_next() % (sizeof(keys) / sizeof(keys[0]))],
                        (uint32_t)(rng_next() & 3u), "");
        } else if (act == 4) {
            char ch[2] = { (char)rng_range(0x20, 0x7E), '\0' };
            kbit_ui_key(&t.ui, (uint32_t)ch[0], 0, ch);
        } else {
            kbit_ui_mouse_leave(&t.ui);
        }
        kbit_test_frame(&t, draw_fuzz_ui, &s);
        assert(isfinite(s.f) && s.f >= -10.0f && s.f <= 10.0f);
        assert(s.i >= -50 && s.i <= 50);
        assert(strlen(s.txt) < sizeof(s.txt));
        assert(s.list.scroll_px >= 0);
    }

    kbit_lint_issue_t issues[8];
    assert(kbit_test_lint(&t.ui, issues, 8) == 0);
    kbit_test_free(&t);
}

/* 7. PNG writer properties across odd/large dimensions spanning multiple DEFLATE blocks */
static void prop_png_dimensions(void) {
    static const int dims[][2] = {
        { 1, 1 }, { 7, 3 }, { 64, 64 }, { 257, 131 } /* > 65535 raw bytes -> multi-block */
    };
    const char *path = "/tmp/kbit_prop_test.png";
    for (size_t i = 0; i < sizeof(dims) / sizeof(dims[0]); i++) {
        int w = dims[i][0], h = dims[i][1];
        uint32_t *px = calloc((size_t)w * (size_t)h, sizeof(uint32_t));
        assert(px != NULL);
        for (int k = 0; k < w * h; k++) px[k] = (uint32_t)rng_next();
        assert(kbit_png_write(path, px, w, h, w));
        FILE *fp = fopen(path, "rb");
        assert(fp != NULL);
        fseek(fp, 0, SEEK_END);
        long sz = ftell(fp);
        fclose(fp);
        unlink(path);
        assert(sz > (long)(w * h * 3 + 40));
        free(px);
    }
}

/* 8. Font wrap & x/byte inverse properties over arbitrary UTF-8 and widths */
static void prop_font_wrap_and_metrics(void) {
    for (int tc = 0; tc < 1500; tc++) {
        char buf[97];
        int len = rng_range(0, 96);
        for (int i = 0; i < len; i++) {
            int r = rng_range(0, 9);
            if (r == 0) buf[i] = '\n';
            else if (r == 1) buf[i] = '\r';
            else if (r == 2) buf[i] = ' ';
            else if (r == 3) buf[i] = '\t';
            else if (r < 7) buf[i] = (char)rng_range('a', 'z');
            else buf[i] = (char)rng_range(1, 255);
        }
        buf[len] = '\0';
        int scale = rng_range(0, 6);
        int max_w = rng_range(-4, 160);

        size_t off = 0;
        int iters = 0;
        while (off < (size_t)len) {
            size_t before = off;
            size_t llen = 0;
            bool ok = kbit_font_wrap_next(buf, (size_t)len, max_w, scale, &off, &llen);
            assert(ok);
            assert(off > before);
            assert(off <= (size_t)len);
            assert(before + llen <= off);
            iters++;
            assert(iters <= len + 2);
        }
        size_t dummy = 0;
        assert(!kbit_font_wrap_next(buf, (size_t)len, max_w, scale, &off, &dummy));

        int total_w = kbit_font_text_width(buf, scale);
        int b0 = kbit_font_byte_for_x(buf, -100, scale);
        int b1 = kbit_font_byte_for_x(buf, total_w + 100, scale);
        assert(b0 == 0 && b1 == len);
        int rx = rng_range(0, total_w + 20);
        int bp = kbit_font_byte_for_x(buf, rx, scale);
        assert(bp >= 0 && bp <= len);
        int x_rt = kbit_font_x_for_byte(buf, bp, scale);
        assert(x_rt >= 0 && x_rt <= total_w);
    }
}

/* 9. Extended v0.3 interactive widget fuzz (split, text_view, table, stepper, chip, dropdown, canvas) */
typedef struct {
    float split_r;
    int   step_v;
    bool  chip_sel;
    bool  chip_rem;
    bool  acc_open;
    bool  dd_open;
    int   dd_idx;
    bool  pop_open;
    char  inp[48];
    int   tv_scroll;
    int   tbl_scroll;
    kbit_table_col_t cols[2];
    kbit_table_sort_t sort;
} fuzz_v3_t;

static void draw_fuzz_v3(kbit_ui_t *ui, void *ud) {
    fuzz_v3_t *s = ud;
    kbit_split_begin_drag(ui, "sp", false, &s->split_r, 0.2f, 0.8f, 6);
    kbit_vbox_begin(ui, "l", 0, 0, 4, 4);
    kbit_stepper_i(ui, "st", "N", &s->step_v, -10, 10, 2);
    kbit_chip(ui, "ch", "Tag", s->chip_sel, true, &s->chip_rem);
    if (kbit_accordion_begin(ui, "ac", "Acc", &s->acc_open)) {
        kbit_label_selectable(ui, "ls", "Selectable UTF-8", ui->theme.text_pri);
        kbit_accordion_end(ui);
    }
    kbit_text_input_opts_t opts = { .placeholder = "ph", .locked_suffix = ".md" };
    kbit_text_input_ex(ui, "tx", s->inp, sizeof(s->inp), 120, &opts);
    static const char *const dd_o[] = { "A", "B", "C" };
    kbit_dropdown(ui, "dd", "D", dd_o, 3, &s->dd_idx, &s->dd_open);
    if (kbit_button(ui, "bp", "P", KBIT_BTN_NORMAL)) s->pop_open = !s->pop_open;
    const kbit_node_t *bp = kbit_ui_find_node(ui, "bp");
    kbit_rect_t bpr = bp ? bp->rect : (kbit_rect_t){ 0, 0, 0, 0 };
    kbit_vbox_end(ui);

    kbit_split_next(ui);
    kbit_vbox_begin(ui, "r", 0, 0, 4, 4);
    kbit_text_view(ui, "tv", "One two three\nfour five six\nseven eight nine\n", 50, &s->tv_scroll);
    kbit_table_t tbl;
    if (kbit_table_begin(ui, "tb", &tbl, s->cols, 2, &s->tbl_scroll, 200, &s->sort, 80)) {
        for (int i = 0; i < 8; i++) {
            bool clk = false;
            if (kbit_table_row_begin(ui, &tbl, i, 20, false, &clk)) {
                kbit_table_row_end(ui, &tbl);
            }
        }
        kbit_table_end(ui, &tbl);
    }
    kbit_canvas_state_t cs;
    if (kbit_canvas_begin(ui, "cv", 0, 0, &cs)) {
        kbit_canvas_end(ui);
    }
    kbit_vbox_end(ui);
    kbit_split_end(ui);

    if (kbit_popover_begin(ui, "pp", bpr, 100, 50, &s->pop_open)) {
        kbit_label(ui, "pl", "Pop", ui->theme.text_pri);
        kbit_popover_end(ui);
    }
}

static void prop_ui_v3_fuzz(void) {
    kbit_test_t t;
    assert(kbit_test_init(&t, 420, 300, 1));
    fuzz_v3_t s;
    memset(&s, 0, sizeof(s));
    s.split_r = 0.5f;
    s.cols[0] = (kbit_table_col_t){ "A", 60.0f, 30.0f, true, true };
    s.cols[1] = (kbit_table_col_t){ "B", 0.0f, 20.0f, false, true };
    kbit_test_frame(&t, draw_fuzz_v3, &s);

    for (int step = 0; step < 500; step++) {
        t.now_ms += rng_range(0, 120);
        int act = rng_range(0, 6);
        if (act == 0) {
            (void)kbit_ui_mouse_move(&t.ui, rng_range(-10, 430), rng_range(-10, 310));
        } else if (act == 1) {
            static const uint32_t btns[] = { KBIT_BTN_LEFT, KBIT_BTN_RIGHT, KBIT_BTN_MIDDLE };
            kbit_ui_mouse_button_time(&t.ui, rng_range(0, 420), rng_range(0, 300),
                                      btns[rng_next() % 3], (rng_next() & 1u) != 0,
                                      (uint32_t)t.now_ms);
        } else if (act == 2) {
            kbit_ui_scroll_xy(&t.ui, (double)rng_range(-3, 3), (double)rng_range(-3, 3));
        } else if (act == 3) {
            static const uint32_t keys[] = {
                KBIT_KEY_TAB, KBIT_KEY_RETURN, KBIT_KEY_SPACE, KBIT_KEY_BACKSPACE,
                KBIT_KEY_DELETE, KBIT_KEY_LEFT, KBIT_KEY_RIGHT, KBIT_KEY_UP,
                KBIT_KEY_DOWN, KBIT_KEY_HOME, KBIT_KEY_END, KBIT_KEY_ESCAPE
            };
            kbit_ui_key(&t.ui, keys[rng_next() % (sizeof(keys) / sizeof(keys[0]))],
                        (uint32_t)(rng_next() & 3u), "");
        } else if (act == 4) {
            char ch[2] = { (char)rng_range(0x20, 0x7E), '\0' };
            kbit_ui_key(&t.ui, (uint32_t)ch[0], (rng_next() & 3u) == 0 ? KBIT_MOD_CTRL : 0, ch);
        } else if (act == 5) {
            kbit_ui_mouse_leave(&t.ui);
        } else {
            (void)kbit_ui_shortcut(&t.ui, 's', KBIT_MOD_CTRL);
        }
        kbit_test_frame(&t, draw_fuzz_v3, &s);
        assert(isfinite(s.split_r) && s.split_r >= 0.2f && s.split_r <= 0.8f);
        assert(s.step_v >= -10 && s.step_v <= 10);
        assert(s.dd_idx >= 0 && s.dd_idx < 3);
        assert(s.tv_scroll >= 0 && s.tbl_scroll >= 0);
        assert(s.cols[0].width >= 30.0f);
        assert(strlen(s.inp) < sizeof(s.inp));
    }
    kbit_test_free(&t);
}

/* 10. Image blit & scaling bounds safety across formats, alphas, clips, and sizes */
static void prop_image_blit_bounds(void) {
    static const kbit_img_fmt_t fmts[3] = {
        KBIT_IMG_XRGB8888, KBIT_IMG_ARGB8888, KBIT_IMG_RGBA8888
    };
    for (int tc = 0; tc < 300; tc++) {
        int dw = rng_range(1, 48), dh = rng_range(1, 48);
        int sw = rng_range(1, 16), sh = rng_range(1, 16);
        uint32_t *dst = calloc((size_t)dw * (size_t)dh, sizeof(uint32_t));
        uint32_t *src = calloc((size_t)sw * (size_t)sh, sizeof(uint32_t));
        assert(dst && src);
        for (int i = 0; i < sw * sh; i++) src[i] = (uint32_t)rng_next();
        for (int i = 0; i < dw * dh; i++) dst[i] = 0xFF112233u;

        kbit_canvas_t c = kbit_canvas_make(dst, dw, dh, dw, 1);
        kbit_rect_t clip = { rng_range(-5, dw), rng_range(-5, dh),
                             rng_range(0, dw + 5), rng_range(0, dh + 5) };
        kbit_rect_t prev = kbit_canvas_clip(&c, clip);
        kbit_image_t img = { src, sw, sh, sw, fmts[rng_next() % 3] };
        uint8_t a = (uint8_t)rng_range(0, 255);
        kbit_rect_t dr = { rng_range(-10, dw), rng_range(-10, dh),
                           rng_range(-2, dw + 20), rng_range(-2, dh + 20) };
        kbit_draw_image(&c, dr.x, dr.y, &img, a);
        kbit_draw_image_scaled(&c, dr, &img, (rng_next() & 1u) != 0, a);
        kbit_canvas_unclip(&c, prev);

        /* Verify pixels strictly outside clip were never touched */
        kbit_rect_t eff = kbit_rect_intersect(clip, (kbit_rect_t){ 0, 0, dw, dh });
        for (int y = 0; y < dh; y++) {
            for (int x = 0; x < dw; x++) {
                if (!kbit_rect_contains(eff, x, y)) {
                    assert(dst[(size_t)y * (size_t)dw + (size_t)x] == 0xFF112233u);
                }
            }
        }
        free(src);
        free(dst);
    }
}

/* 11. Extended v0.4 interactive fuzz (text_area, scroll_area, dnd, anim, deferred popover, table_nav/hscroll, IME) */
typedef struct {
    kbit_scroll_area_t sa;
    char               ta[128];
    int                ta_scroll;
    bool               pop_open;
    bool               dd_open;
    int                dd_idx;
    kbit_anim_t        anim;
    int                tbl_sy;
    int                tbl_sx;
    int                sel_row;
    kbit_table_col_t   cols[3];
    kbit_table_sort_t  sort;
    int                dnd_val;
} fuzz_v4_t;

static void draw_fuzz_v4(kbit_ui_t *ui, void *ud) {
    fuzz_v4_t *s = ud;
    float av = kbit_anim_step(ui, &s->anim, s->pop_open ? 1.0f : 0.0f, 150, KBIT_EASE_OUT_QUAD);
    assert(isfinite(av) && av >= -0.01f && av <= 1.01f);

    kbit_vbox_begin(ui, "root", 0, 0, 6, 6);
    if (kbit_scroll_area_begin(ui, "sa", &s->sa, 0, 70, 320, 0)) {
        kbit_button(ui, "sa_b0", "B0", KBIT_BTN_NORMAL);
        kbit_button(ui, "sa_b1", "B1", KBIT_BTN_NORMAL);
        kbit_button(ui, "sa_b2", "B2", KBIT_BTN_NORMAL);
        kbit_scroll_area_end(ui, &s->sa);
    }

    kbit_text_area_opts_t ao = { .placeholder = "note", .word_wrap = true };
    kbit_text_area(ui, "ta", s->ta, sizeof(s->ta), 64, &s->ta_scroll, &ao);

    kbit_rect_t src_r = { 10, 160, 60, 22 };
    kbit_rect_t dst_r = { 90, 160, 80, 22 };
    kbit_dnd_source(ui, "ds", src_r, "id", &s->dnd_val, sizeof(s->dnd_val), "item");
    const void *dd = NULL;
    size_t dsz = 0;
    bool dhov = false;
    (void)kbit_dnd_target(ui, "dt", dst_r, "id", &dd, &dsz, &dhov);

    kbit_table_t tbl;
    kbit_table_set_scroll_x(&tbl, &s->tbl_sx);
    if (kbit_table_begin(ui, "tb4", &tbl, s->cols, 3, &s->tbl_sy, 12 * 20, &s->sort, 70)) {
        for (int r = 0; r < 12; r++) {
            bool clk = false;
            if (kbit_table_row_begin(ui, &tbl, r, 20, r == s->sel_row, &clk)) {
                if (clk) s->sel_row = r;
                kbit_table_row_end(ui, &tbl);
            }
        }
        bool act = false;
        kbit_table_nav(ui, &tbl, 12, 20, &s->sel_row, &act);
        kbit_table_end(ui, &tbl);
    }
    kbit_vbox_end(ui);

    if (kbit_popover_begin(ui, "pp4", (kbit_rect_t){ 20, 20, 40, 20 }, 160, 80, &s->pop_open)) {
        static const char *const opts[] = { "X", "Y", "Z" };
        kbit_dropdown(ui, "pdd4", "Pick", opts, 3, &s->dd_idx, &s->dd_open);
        kbit_popover_end(ui);
    }
}

static void prop_ui_v4_fuzz(void) {
    kbit_test_t t;
    assert(kbit_test_init(&t, 360, 280, 1));
    fuzz_v4_t s;
    memset(&s, 0, sizeof(s));
    s.sel_row = -1;
    s.cols[0] = (kbit_table_col_t){ "A", 140.0f, 40.0f, true, true };
    s.cols[1] = (kbit_table_col_t){ "B", 140.0f, 40.0f, true, true };
    s.cols[2] = (kbit_table_col_t){ "C", 140.0f, 40.0f, false, false };
    kbit_anim_set(&s.anim, 0.0f);
    kbit_test_frame(&t, draw_fuzz_v4, &s);

    for (int step = 0; step < 500; step++) {
        t.now_ms += rng_range(0, 80);
        int act = rng_range(0, 7);
        if (act == 0) {
            (void)kbit_ui_mouse_move(&t.ui, rng_range(-5, 365), rng_range(-5, 285));
        } else if (act == 1) {
            kbit_ui_mouse_button_time(&t.ui, rng_range(0, 360), rng_range(0, 280),
                                      KBIT_BTN_LEFT, (rng_next() & 1u) != 0,
                                      (uint32_t)t.now_ms);
        } else if (act == 2) {
            kbit_ui_scroll_xy(&t.ui, (double)rng_range(-3, 3), (double)rng_range(-3, 3));
        } else if (act == 3) {
            static const uint32_t keys[] = {
                KBIT_KEY_TAB, KBIT_KEY_RETURN, KBIT_KEY_BACKSPACE, KBIT_KEY_DELETE,
                KBIT_KEY_LEFT, KBIT_KEY_RIGHT, KBIT_KEY_UP, KBIT_KEY_DOWN,
                KBIT_KEY_PAGE_UP, KBIT_KEY_PAGE_DOWN, KBIT_KEY_HOME, KBIT_KEY_END,
                KBIT_KEY_ESCAPE
            };
            kbit_ui_key(&t.ui, keys[rng_next() % (sizeof(keys) / sizeof(keys[0]))],
                        (uint32_t)(rng_next() & 3u), "");
        } else if (act == 4) {
            char ch[2] = { (char)rng_range('a', 'z'), '\0' };
            kbit_ui_key(&t.ui, (uint32_t)ch[0], (rng_next() & 3u) == 0 ? KBIT_MOD_CTRL : 0, ch);
        } else if (act == 5) {
            kbit_test_ime_preedit(&t.ui, (rng_next() & 1u) ? "pre" : "", 0, 2);
        } else if (act == 6) {
            kbit_test_ime_commit(&t.ui, "ok");
        } else {
            s.pop_open = !s.pop_open;
        }
        kbit_test_frame(&t, draw_fuzz_v4, &s);
        assert(strlen(s.ta) < sizeof(s.ta));
        assert(s.ta_scroll >= 0 && s.tbl_sy >= 0 && s.tbl_sx >= 0);
        assert(s.sa.scroll_x >= 0 && s.sa.scroll_y >= 0);
        assert(s.sel_row >= -1 && s.sel_row < 12);
        assert(s.dd_idx >= 0 && s.dd_idx < 3);
    }
    kbit_test_free(&t);
}

int main(void) {
    printf("Running kbit property & fuzz suites (seed=0x5EED1234CAFEBABE):\n");
    prop_utf8_fuzz();      printf("  [PASS] prop_utf8_fuzz (2000 cases)\n");
    prop_font_bar_bounds();printf("  [PASS] prop_font_bar_bounds (500 cases)\n");
    prop_rect_algebra();   printf("  [PASS] prop_rect_algebra (3000 cases)\n");
    prop_toml_fuzz();      printf("  [PASS] prop_toml_fuzz (1500 cases)\n");
    prop_picker_uri_fuzz();printf("  [PASS] prop_picker_uri_fuzz (2000 cases)\n");
    prop_ui_fuzz();        printf("  [PASS] prop_ui_fuzz (600 steps)\n");
    prop_png_dimensions(); printf("  [PASS] prop_png_dimensions (4 sizes, multi-block)\n");
    prop_font_wrap_and_metrics(); printf("  [PASS] prop_font_wrap_and_metrics (1500 cases)\n");
    prop_ui_v3_fuzz();     printf("  [PASS] prop_ui_v3_fuzz (500 steps)\n");
    prop_image_blit_bounds(); printf("  [PASS] prop_image_blit_bounds (300 cases)\n");
    prop_ui_v4_fuzz();     printf("  [PASS] prop_ui_v4_fuzz (500 steps)\n");
    printf("All 11 kbit property suites passed (0 [XFAIL]).\n");
    return 0;
}
