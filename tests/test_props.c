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

int main(void) {
    printf("Running kbit property & fuzz suites (seed=0x5EED1234CAFEBABE):\n");
    prop_utf8_fuzz();      printf("  [PASS] prop_utf8_fuzz (2000 cases)\n");
    prop_font_bar_bounds();printf("  [PASS] prop_font_bar_bounds (500 cases)\n");
    prop_rect_algebra();   printf("  [PASS] prop_rect_algebra (3000 cases)\n");
    prop_toml_fuzz();      printf("  [PASS] prop_toml_fuzz (1500 cases)\n");
    prop_picker_uri_fuzz();printf("  [PASS] prop_picker_uri_fuzz (2000 cases)\n");
    prop_ui_fuzz();        printf("  [PASS] prop_ui_fuzz (600 steps)\n");
    prop_png_dimensions(); printf("  [PASS] prop_png_dimensions (4 sizes, multi-block)\n");
    printf("All 7 kbit property suites passed (0 [XFAIL]).\n");
    return 0;
}
