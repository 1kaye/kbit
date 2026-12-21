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

/* 12. Extreme scroll_list bounds & no-scroll on non-nav keys (Historical Section A + #12) */
typedef struct {
    kbit_scroll_state_t list;
    int item_count;
    int item_h_log;
} prop_sl_t;

static void draw_prop_sl(kbit_ui_t *ui, void *ud) {
    prop_sl_t *s = ud;
    kbit_vbox_begin(ui, "sl_r", 0, 0, 4, 4);
    kbit_scroll_list_begin(ui, "sl_ext", &s->list, s->item_count, s->item_h_log, 120);
    int emitted = 0;
    for (int i = s->list.visible_first; i < s->list.visible_last && emitted < 16; i++, emitted++) {
        char id[24];
        snprintf(id, sizeof(id), "x_%d", i);
        kbit_scroll_list_item(ui, &s->list, i, id, id, NULL, NULL, NULL);
    }
    kbit_scroll_list_end(ui, &s->list);
    kbit_vbox_end(ui);
}

static void prop_scroll_list_extremes(void) {
    kbit_test_t t;
    assert(kbit_test_init(&t, 320, 200, 1));
    static const int counts[] = { 0, 1, 5, 1000, 100000000, INT_MAX / 2 };
    for (int tc = 0; tc < 120; tc++) {
        prop_sl_t s;
        memset(&s, 0, sizeof(s));
        s.item_count = counts[rng_next() % (sizeof(counts) / sizeof(counts[0]))];
        s.item_h_log = rng_range(-10, 200);
        s.list.selected_idx = (rng_next() & 1u) ? -1 : rng_range(-5, s.item_count > 10 ? 10 : s.item_count);
        s.list.scroll_px = (rng_next() % 3 == 0) ? INT_MAX : rng_range(-100, 500000);
        kbit_ui_set_focus(&t.ui, "sl_ext");
        kbit_test_frame(&t, draw_prop_sl, &s);
        assert(s.list.visible_first >= 0 && s.list.visible_first <= s.list.visible_last);
        assert(s.list.visible_last <= s.item_count);
        assert(s.list.scroll_px >= 0);

        /* Non-nav key must NOT change scroll_px */
        int before = s.list.scroll_px;
        kbit_test_key(&t, 'x', 0, draw_prop_sl, &s);
        assert(s.list.scroll_px == before);

        /* Nav keys must not UB-overflow */
        static const uint32_t navs[] = { KBIT_KEY_UP, KBIT_KEY_DOWN, KBIT_KEY_PAGE_UP,
                                         KBIT_KEY_PAGE_DOWN, KBIT_KEY_HOME, KBIT_KEY_END };
        kbit_test_key(&t, navs[rng_next() % 6], 0, draw_prop_sl, &s);
        assert(s.list.visible_first >= 0 && s.list.visible_first <= s.list.visible_last);
        assert(s.list.visible_last <= s.item_count);
        assert(s.list.scroll_px >= 0);
    }
    kbit_test_free(&t);
}

/* 13. kbit_scroll_area_begin/end preserves exact stack_depth & canvas.clip across [-10..40] (#2) */
typedef struct {
    int w_px, h_px, cw, ch;
    kbit_scroll_area_t sa;
} prop_sa_t;

static void draw_prop_sa(kbit_ui_t *ui, void *ud) {
    prop_sa_t *s = ud;
    int depth_before = ui->stack_depth;
    kbit_rect_t clip_before = ui->canvas.clip;
    if (kbit_scroll_area_begin(ui, "psa", &s->sa, s->w_px, s->h_px, s->cw, s->ch)) {
        kbit_label(ui, "psl", "x", ui->theme.text_pri);
        kbit_scroll_area_end(ui, &s->sa);
    }
    assert(ui->stack_depth == depth_before);
    assert(ui->canvas.clip.x == clip_before.x && ui->canvas.clip.y == clip_before.y &&
           ui->canvas.clip.w == clip_before.w && ui->canvas.clip.h == clip_before.h);
}

static void prop_scroll_area_stack_clip(void) {
    for (int sc = 1; sc <= 2; sc++) {
        kbit_test_t t;
        assert(kbit_test_init(&t, 120 * sc, 120 * sc, sc));
        for (int w = -10; w <= 40; w += 2) {
            for (int h = -10; h <= 40; h += 2) {
                prop_sa_t s;
                memset(&s, 0, sizeof(s));
                s.w_px = w; s.h_px = h; s.cw = 200; s.ch = 200;
                kbit_test_frame(&t, draw_prop_sa, &s);
            }
        }
        kbit_test_free(&t);
    }
}

/* 14. Invalid stride guard (#3) & signed int overflow / NaN / Inf property tests (#12) */
typedef struct {
    int   si;
    float sf;
    int   tbl_sy;
    int   tv_sy;
    kbit_table_col_t cols[3];
    kbit_table_sort_t sort;
    kbit_scroll_area_t sa;
} prop_ovf_t;

static void draw_prop_ovf(kbit_ui_t *ui, void *ud) {
    prop_ovf_t *s = ud;
    kbit_vbox_begin(ui, "ovf_r", 0, 0, 4, 4);
    kbit_slider_i(ui, "si_ext", "SI", &s->si, INT_MIN, INT_MAX, 160);
    kbit_slider_f(ui, "sf_nan", "SF", &s->sf, NAN, INFINITY, 160);
    kbit_spacer(ui, INT_MAX);
    kbit_table_t tbl;
    if (kbit_table_begin(ui, "t_ovf", &tbl, s->cols, 3, &s->tbl_sy, 200, &s->sort, 60)) {
        kbit_table_end(ui, &tbl);
    }
    kbit_text_view(ui, "tv_ovf", "a\nb\nc\nd\ne\nf\ng\n", 40, &s->tv_sy);
    if (kbit_scroll_area_begin(ui, "sa_ovf", &s->sa, 120, 40, 300, 300)) {
        kbit_scroll_area_end(ui, &s->sa);
    }
    kbit_vbox_end(ui);
}

static void draw_huge_oob_lint(kbit_ui_t *ui, void *ud) {
    (void)ud;
    kbit_register_custom(ui, "huge_oob", "H", (kbit_rect_t){ INT_MAX - 5, 0, 100, 20 }, true, NULL, NULL);
}

static void prop_stride_and_overflow_safety(void) {
    /* #3: All kbit_draw_* must be no-op when stride <= 0 or stride < w */
    uint32_t guard[64];
    for (int i = 0; i < 64; i++) guard[i] = 0xDEADBEEFu;
    uint32_t img_px[4] = { 0xFFFFFFFFu, 0xFFFFFFFFu, 0xFFFFFFFFu, 0xFFFFFFFFu };
    kbit_image_t img = { img_px, 2, 2, 2, KBIT_IMG_XRGB8888 };
    static const int bad_strides[] = { INT_MIN, -100, -1, 0, 1, 7 };
    for (size_t i = 0; i < sizeof(bad_strides) / sizeof(bad_strides[0]); i++) {
        kbit_canvas_t c = { guard, 8, 8, bad_strides[i], 1, { 0, 0, 8, 8 } };
        kbit_draw_clear(&c, 0x112233u);
        kbit_draw_rect(&c, (kbit_rect_t){ 0, 0, 8, 8 }, 0x112233u);
        kbit_draw_hline(&c, 0, 0, 8, 0x112233u, 2);
        kbit_draw_vline(&c, 0, 0, 8, 0x112233u, 2);
        kbit_draw_rect_outline(&c, (kbit_rect_t){ 0, 0, 8, 8 }, 0x112233u, 2);
        kbit_draw_circle(&c, 4, 4, 3, 0x112233u);
        kbit_draw_progress(&c, (kbit_rect_t){ 0, 0, 8, 4 }, 0.5f, 0x111111u, 0x222222u);
        kbit_draw_scrollbar(&c, (kbit_rect_t){ 0, 0, 4, 8 }, 100, 10, 5, 0x111111u, 0x222222u);
        kbit_draw_scrollbar_h(&c, (kbit_rect_t){ 0, 0, 8, 4 }, 100, 10, 5, 0x111111u, 0x222222u);
        kbit_draw_text(&c, 0, 0, "hi", 0xFFFFFFu);
        kbit_draw_text_clipped(&c, 0, 0, 8, "hi", 0xFFFFFFu);
        kbit_draw_text_selected(&c, 0, 0, "hi", 0, 1, 0xFFFFFFu, 0x111111u, 0x000000u);
        kbit_draw_image(&c, 0, 0, &img, 255);
        kbit_draw_image_scaled(&c, (kbit_rect_t){ 0, 0, 8, 8 }, &img, true, 255);
    }
    for (int i = 0; i < 64; i++) assert(guard[i] == 0xDEADBEEFu);

    /* #12: Geometry & raster signed int overflow safety */
    kbit_rect_t big = { INT_MAX - 5, 0, 10, 10 };
    assert(kbit_rect_contains(big, INT_MAX - 1, 5) == true);
    assert(kbit_rect_contains(big, INT_MAX - 6, 5) == false);
    kbit_rect_t inter = kbit_rect_intersect(big, (kbit_rect_t){ INT_MAX - 3, 0, 10, 10 });
    assert(inter.w == 3 && inter.h == 10 && inter.x == INT_MAX - 3);

    uint32_t px[32 * 32];
    memset(px, 0, sizeof(px));
    kbit_canvas_t c = kbit_canvas_make(px, 32, 32, 32, 2);
    kbit_draw_rect_outline(&c, (kbit_rect_t){ INT_MAX - 5, 0, 20, 20 }, 0xFFFFFFu, INT_MAX / 2 + 1);
    kbit_draw_circle(&c, INT_MAX, INT_MIN, INT_MAX, 0xFFFFFFu);
    kbit_draw_circle(&c, 16, 16, INT_MAX, 0xFFFFFFu);
    kbit_draw_text(&c, INT_MAX - 4, 0, "overflow", 0xFFFFFFu);
    kbit_draw_text_clipped(&c, INT_MAX - 4, 0, 100, "overflow", 0xFFFFFFu);
    kbit_draw_text_selected(&c, INT_MAX - 4, 0, "overflow", 0, 4, 0xFFFFFFu, 0x222222u, 0x000000u);
    kbit_font_draw_bar(px, 32, 32, INT_MAX, 1, "bar", 0, 0xFFFFFFu, 255, 0x000000u, 255);
    kbit_font_draw_bar(px, 32, 32, INT_MIN, 1, "bar", 0, 0xFFFFFFu, 255, 0x000000u, 255);

    /* #12: Widget/scroll/table/drag/lint extreme values */
    kbit_test_t t;
    assert(kbit_test_init(&t, 300, 260, 2));
    prop_ovf_t ov;
    memset(&ov, 0, sizeof(ov));
    ov.si = 0;
    ov.sf = NAN;
    ov.cols[0] = (kbit_table_col_t){ "A", 1e9f, 20.0f, true, true };
    ov.cols[1] = (kbit_table_col_t){ "B", NAN, NAN, true, true };
    ov.cols[2] = (kbit_table_col_t){ "C", INFINITY, -5.0f, false, false };
    kbit_test_frame(&t, draw_prop_ovf, &ov);
    assert(kbit_test_drag(&t, "si_ext", 0.9f, 0.5f, draw_prop_ovf, &ov));
    assert(kbit_test_drag(&t, "si_ext", 0.0f, 0.5f, draw_prop_ovf, &ov));
    assert(ov.si == INT_MIN);
    assert(kbit_test_hscroll(&t, "sa_ovf", NAN, INFINITY, draw_prop_ovf, &ov));
    assert(kbit_test_hscroll(&t, "sa_ovf", 1e20, -1e20, draw_prop_ovf, &ov));
    assert(kbit_test_scroll(&t, "tv_ovf", 1e20, draw_prop_ovf, &ov));
    kbit_test_drag_xy(&t, INT_MIN, INT_MIN, INT_MAX, INT_MAX, 4, draw_prop_ovf, &ov);

    kbit_test_frame(&t, draw_huge_oob_lint, NULL);
    kbit_lint_issue_t issues[8];
    int nl = kbit_test_lint(&t.ui, issues, 8);
    assert(nl >= 1 && issues[0].kind == KBIT_LINT_OOB);
    kbit_test_free(&t);
}

/* 15. UTF-8 text editing invariant fuzz across external mutations, IME, and single/multiline (#11) */
typedef struct {
    char sl[32];
    char ml[128];
    int  ml_sy;
} prop_utf8_t;

static void draw_prop_utf8_ui(kbit_ui_t *ui, void *ud) {
    prop_utf8_t *s = ud;
    kbit_vbox_begin(ui, "ufr", 0, 0, 4, 4);
    kbit_text_input(ui, "uf_sl", s->sl, sizeof(s->sl), "sl", 180, NULL);
    kbit_text_area_opts_t ao = { .word_wrap = true };
    kbit_text_area(ui, "uf_ml", s->ml, sizeof(s->ml), 60, &s->ml_sy, &ao);
    kbit_vbox_end(ui);
}

static bool is_valid_utf8(const char *s) {
    const unsigned char *p = (const unsigned char *)s;
    while (*p) {
        if (*p < 0x80u) { p++; continue; }
        if ((*p & 0xE0u) == 0xC0u) { if ((p[1] & 0xC0u) != 0x80u) return false; p += 2; continue; }
        if ((*p & 0xF0u) == 0xE0u) { if ((p[1] & 0xC0u) != 0x80u || (p[2] & 0xC0u) != 0x80u) return false; p += 3; continue; }
        if ((*p & 0xF8u) == 0xF0u) { if ((p[1] & 0xC0u) != 0x80u || (p[2] & 0xC0u) != 0x80u || (p[3] & 0xC0u) != 0x80u) return false; p += 4; continue; }
        return false;
    }
    return true;
}

static void prop_utf8_text_invariants(void) {
    kbit_test_t t;
    assert(kbit_test_init(&t, 260, 160, 1));
    prop_utf8_t s;
    memset(&s, 0, sizeof(s));
    kbit_test_frame(&t, draw_prop_utf8_ui, &s);
    static const char *const snippets[] = {
        "a", " ", "\xC3\xA9", "\xE2\x82\xAC", "\xF0\x9F\x98\x80", "x\ny", "r\r\ns"
    };
    for (int step = 0; step < 300; step++) {
        if (step % 25 == 0) {
            kbit_ui_set_focus(&t.ui, (step & 1) ? "uf_ml" : "uf_sl");
        }
        int act = rng_range(0, 4);
        if (act == 0) {
            kbit_test_ime_commit(&t.ui, snippets[rng_next() % 7]);
        } else if (act == 1) {
            static const uint32_t ks[] = { KBIT_KEY_LEFT, KBIT_KEY_RIGHT, KBIT_KEY_BACKSPACE,
                                           KBIT_KEY_DELETE, KBIT_KEY_HOME, KBIT_KEY_END };
            kbit_ui_key(&t.ui, ks[rng_next() % 6], (rng_next() & 1u) ? KBIT_MOD_CTRL : 0, "");
        } else if (act == 2) {
            /* External buffer mutation to multi-byte UTF-8 */
            snprintf(s.sl, sizeof(s.sl), "\xE2\x82\xAC\xC3\xA9");
        } else if (act == 3) {
            kbit_ui_key(&t.ui, 'z', KBIT_MOD_CTRL, "");
        } else {
            kbit_ui_key(&t.ui, 'a', KBIT_MOD_CTRL, "");
        }
        kbit_test_frame(&t, draw_prop_utf8_ui, &s);
        assert(strlen(s.sl) < sizeof(s.sl));
        assert(strlen(s.ml) < sizeof(s.ml));
        assert(is_valid_utf8(s.sl));
        assert(is_valid_utf8(s.ml));
        assert(strchr(s.sl, '\n') == NULL && strchr(s.sl, '\r') == NULL);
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
    prop_scroll_list_extremes(); printf("  [PASS] prop_scroll_list_extremes (120 cases)\n");
    prop_scroll_area_stack_clip(); printf("  [PASS] prop_scroll_area_stack_clip (1352 cases)\n");
    prop_stride_and_overflow_safety(); printf("  [PASS] prop_stride_and_overflow_safety\n");
    prop_utf8_text_invariants(); printf("  [PASS] prop_utf8_text_invariants (300 steps)\n");
    printf("All 15 kbit property suites passed (0 [XFAIL]).\n");
    return 0;
}
