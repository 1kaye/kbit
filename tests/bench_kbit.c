#include "kbit.h"

#include <math.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>

#define BENCH_SAMPLES 9

static volatile uint64_t g_sink = 0;

static uint64_t now_ns(void) {
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return (uint64_t)ts.tv_sec * 1000000000ull + (uint64_t)ts.tv_nsec;
}

static uint32_t rng_next(uint32_t *state) {
    uint32_t x = *state;
    x ^= x << 13;
    x ^= x >> 17;
    x ^= x << 5;
    *state = x;
    return x;
}

static int cmp_double(const void *a, const void *b) {
    double da = *(const double *)a;
    double db = *(const double *)b;
    return (da > db) - (da < db);
}

static double median_us(double samples[BENCH_SAMPLES]) {
    qsort(samples, BENCH_SAMPLES, sizeof(double), cmp_double);
    return samples[BENCH_SAMPLES / 2];
}

static void print_row(const char *name, double us, const char *metric) {
    printf("  %-44s %10.3f us   %s\n", name, us, metric);
}

/* ---- Deterministic data builders ---- */

static uint32_t *make_img_buf(int w, int h, kbit_img_fmt_t fmt, uint32_t seed) {
    size_t n = (size_t)w * (size_t)h;
    uint32_t *buf = malloc(n * sizeof(uint32_t));
    if (!buf) abort();
    uint32_t s = seed;
    for (size_t i = 0; i < n; i++) {
        uint32_t r = rng_next(&s) & 0xFFu;
        uint32_t g = rng_next(&s) & 0xFFu;
        uint32_t b = rng_next(&s) & 0xFFu;
        uint32_t a = (i % 7 == 0) ? 0u : (i % 5 == 0 ? 255u : (rng_next(&s) & 0xFFu));
        if (fmt == KBIT_IMG_XRGB8888) {
            buf[i] = 0xFF000000u | (r << 16) | (g << 8) | b;
        } else if (fmt == KBIT_IMG_ARGB8888) {
            buf[i] = (a << 24) | (r << 16) | (g << 8) | b;
        } else {
            buf[i] = (a << 24) | (b << 16) | (g << 8) | r;
        }
    }
    return buf;
}

static char *make_ascii_doc(size_t target_bytes, size_t *out_len) {
    static const char *words[] = {
        "kbit", "wayland", "surface", "canvas", "render", "widget", "scroll",
        "layout", "popover", "tooltip", "buffer", "damage", "pixel", "monospace",
        "software", "fast", "compact", "zero", "malloc", "frame", "table", "column"
    };
    size_t nwords = sizeof(words) / sizeof(words[0]);
    char *buf = malloc(target_bytes + 64);
    if (!buf) abort();
    size_t pos = 0;
    uint32_t s = 0x12345678u;
    int col = 0;
    while (pos < target_bytes) {
        const char *w = words[rng_next(&s) % nwords];
        size_t wl = strlen(w);
        if (pos + wl + 2 >= target_bytes) break;
        memcpy(buf + pos, w, wl);
        pos += wl;
        col += (int)wl;
        if (col >= 76) {
            buf[pos++] = '\n';
            col = 0;
        } else {
            buf[pos++] = ' ';
            col++;
        }
    }
    buf[pos] = '\0';
    *out_len = pos;
    return buf;
}

static char *make_utf8_doc(size_t target_bytes, size_t *out_len) {
    static const char *words[] = {
        "caf\xc3\xa9", "na\xc3\xafve", "r\xc3\xa9sum\xc3\xa9", "\xc3\xbc""ber",
        "alpha\xe2\x86\x92""beta", "100\xe2\x82\xac", "hello", "world",
        "\xce\xbb""calc", "box\xe2\x94\x80line", "pi\xcf\x80", "star\xe2\x98\x85"
    };
    size_t nwords = sizeof(words) / sizeof(words[0]);
    char *buf = malloc(target_bytes + 64);
    if (!buf) abort();
    size_t pos = 0;
    uint32_t s = 0x87654321u;
    int col = 0;
    while (pos < target_bytes) {
        const char *w = words[rng_next(&s) % nwords];
        size_t wl = strlen(w);
        if (pos + wl + 2 >= target_bytes) break;
        memcpy(buf + pos, w, wl);
        pos += wl;
        col += 6;
        if (col >= 72) {
            buf[pos++] = '\n';
            col = 0;
        } else {
            buf[pos++] = ' ';
            col++;
        }
    }
    buf[pos] = '\0';
    *out_len = pos;
    return buf;
}

/* ---- Complex & dense UI scenes ---- */

typedef struct {
    int               tab;
    int               pill;
    bool              tog[4];
    bool              chk[4];
    int               radio;
    float             slider_f;
    int               slider_i;
    int               stepper;
    int               sel_opt;
    bool              pop_open;
    char              input_buf[128];
    kbit_scroll_state_t list_st;
    kbit_table_col_t  cols[4];
    kbit_table_sort_t sort;
    int               table_scroll;
    int               tv_scroll;
    int               ta_scroll;
    const char       *tv_doc;
    char             *ta_buf;
    size_t            ta_cap;
} complex_ui_state_t;

static void init_complex_state(complex_ui_state_t *st, const char *tv_doc,
                               char *ta_buf, size_t ta_cap) {
    memset(st, 0, sizeof(*st));
    st->tog[0] = true;
    st->chk[1] = true;
    st->slider_f = 0.42f;
    st->slider_i = 50;
    st->stepper = 4;
    st->pop_open = true;
    snprintf(st->input_buf, sizeof(st->input_buf), "filter query");
    st->cols[0] = (kbit_table_col_t){ "ID", 70.0f, 50.0f, true, true };
    st->cols[1] = (kbit_table_col_t){ "Name", 0.40f, 120.0f, true, true };
    st->cols[2] = (kbit_table_col_t){ "Status", 110.0f, 80.0f, false, true };
    st->cols[3] = (kbit_table_col_t){ "Latency", 0.0f, 80.0f, false, true };
    st->sort.sort_col = 0;
    st->tv_doc = tv_doc;
    st->ta_buf = ta_buf;
    st->ta_cap = ta_cap;
}

static void draw_complex_ui(kbit_ui_t *ui, complex_ui_state_t *st) {
    static const char *tabs[] = { "Overview", "Metrics", "Logs", "Settings" };
    static const char *pills[] = { "All", "Active", "Errors" };
    static const char *opts[] = { "Fast", "Balanced", "Thorough" };

    kbit_topbar_begin(ui, "topbar", 36);
    kbit_label(ui, "title", "kbit benchmark scene", ui->theme.text_pri);
    kbit_tabs(ui, "tabs", tabs, 4, &st->tab);
    kbit_spacer_flex(ui, 180);
    kbit_text_input(ui, "search", st->input_buf, sizeof(st->input_buf),
                    "Search...", 120, NULL);
    kbit_rect_t pop_anchor = { 1260, 4, 90, 28 };
    kbit_button(ui, "btn_pop", "Menu", KBIT_BTN_PRIMARY);
    kbit_topbar_end(ui);

    kbit_body_begin(ui, "body", 26, 8, 8);
    kbit_split_begin(ui, "main_split", false, 0.32f, 8);

    /* Left pane: controls + scroll list */
    kbit_vbox_begin(ui, "left_col", 0, 0, 4, 6);
    kbit_pills(ui, "pills", pills, 3, &st->pill);
    for (int i = 0; i < 4; i++) {
        char id[32], lbl[32];
        snprintf(id, sizeof(id), "tog_%d", i);
        snprintf(lbl, sizeof(lbl), "Toggle %d", i);
        kbit_toggle(ui, id, lbl, &st->tog[i]);
    }
    for (int i = 0; i < 4; i++) {
        char id[32], lbl[32];
        snprintf(id, sizeof(id), "chk_%d", i);
        snprintf(lbl, sizeof(lbl), "Option %d", i);
        kbit_checkbox(ui, id, lbl, &st->chk[i]);
    }
    kbit_row_begin(ui, "rad_row", 24, 8);
    kbit_radio(ui, "rad_0", "A", &st->radio, 0);
    kbit_radio(ui, "rad_1", "B", &st->radio, 1);
    kbit_radio(ui, "rad_2", "C", &st->radio, 2);
    kbit_row_end(ui);
    kbit_slider_f(ui, "sld_f", "Gain", &st->slider_f, 0.0f, 1.0f, 160);
    kbit_slider_i(ui, "sld_i", "Limit", &st->slider_i, 0, 100, 160);
    kbit_stepper_i(ui, "stp_i", "Threads", &st->stepper, 1, 16, 1);
    kbit_select(ui, "sel_m", "Mode", opts, 3, &st->sel_opt);
    kbit_progress(ui, "prog", 0.68f, 14, ui->theme.prog_run, "68%");
    kbit_divider(ui);

    kbit_scroll_list_begin(ui, "list", &st->list_st, 80, 22, 0);
    for (int i = st->list_st.visible_first; i < st->list_st.visible_last; i++) {
        char id[32], lbl[48];
        snprintf(id, sizeof(id), "li_%d", i);
        snprintf(lbl, sizeof(lbl), "List item #%03d - status ok", i);
        kbit_rect_t r;
        bool clk = false, hov = false;
        if (kbit_scroll_list_item(ui, &st->list_st, i, id, lbl, &r, &clk, &hov)) {
            kbit_draw_text_clipped(&ui->canvas, r.x + 8, r.y + 3, r.w - 16, lbl,
                                   ui->theme.text_pri);
        }
    }
    kbit_scroll_list_end(ui, &st->list_st);
    kbit_vbox_end(ui);

    kbit_split_next(ui);

    /* Right pane: toolbar + kv grid + table + text_view + text_area */
    kbit_vbox_begin(ui, "right_col", 0, 0, 4, 6);
    kbit_row_begin(ui, "act_row", 26, 6);
    for (int i = 0; i < 8; i++) {
        char id[24], lbl[24];
        snprintf(id, sizeof(id), "act_%d", i);
        snprintf(lbl, sizeof(lbl), "Action %d", i);
        kbit_button(ui, id, lbl, i == 0 ? KBIT_BTN_PRIMARY : KBIT_BTN_NORMAL);
    }
    kbit_row_end(ui);
    kbit_row_begin(ui, "chip_row", 24, 6);
    for (int i = 0; i < 10; i++) {
        char id[24], lbl[24];
        snprintf(id, sizeof(id), "chp_%d", i);
        snprintf(lbl, sizeof(lbl), "tag-%02d", i);
        kbit_chip(ui, id, lbl, (i % 3) == 0, false, NULL);
    }
    kbit_row_end(ui);
    kbit_row_begin(ui, "kv_row_grp", 66, 8);
    for (int c = 0; c < 3; c++) {
        char cid[24];
        snprintf(cid, sizeof(cid), "kvc_%d", c);
        kbit_vbox_begin(ui, cid, 280, 0, 2, 2);
        for (int k = 0; k < 3; k++) {
            char kid[24], klbl[24], kval[24];
            snprintf(kid, sizeof(kid), "kv_%d_%d", c, k);
            snprintf(klbl, sizeof(klbl), "Metric %d.%d", c, k);
            snprintf(kval, sizeof(kval), "%d ms", (c + 1) * (k + 2));
            kbit_kv_row(ui, kid, klbl, kval, ui->theme.text_pri, true);
        }
        kbit_vbox_end(ui);
    }
    kbit_row_end(ui);
    kbit_table_t tbl;
    if (kbit_table_begin(ui, "tbl", &tbl, st->cols, 4, &st->table_scroll,
                         40 * 22, &st->sort, 210)) {
        for (int r = 0; r < 14; r++) {
            bool clk = false;
            if (kbit_table_row_begin(ui, &tbl, r, 22, r == 2, &clk)) {
                char c0[16], c1[32], c2[16], c3[16];
                snprintf(c0, sizeof(c0), "#%03d", r);
                snprintf(c1, sizeof(c1), "worker-node-%02d", r);
                snprintf(c2, sizeof(c2), r % 3 == 0 ? "OK" : "RUN");
                snprintf(c3, sizeof(c3), "%d.%dms", 1 + (r % 5), r % 10);
                kbit_rect_t rc;
                rc = kbit_table_cell(ui, &tbl, 0);
                kbit_draw_text_clipped(&ui->canvas, rc.x + 6, rc.y + 3, rc.w - 12, c0, ui->theme.text_sec);
                rc = kbit_table_cell(ui, &tbl, 1);
                kbit_draw_text_clipped(&ui->canvas, rc.x + 6, rc.y + 3, rc.w - 12, c1, ui->theme.text_pri);
                rc = kbit_table_cell(ui, &tbl, 2);
                kbit_draw_text_clipped(&ui->canvas, rc.x + 6, rc.y + 3, rc.w - 12, c2, ui->theme.green);
                rc = kbit_table_cell(ui, &tbl, 3);
                kbit_draw_text_clipped(&ui->canvas, rc.x + 6, rc.y + 3, rc.w - 12, c3, ui->theme.text_sec);
                kbit_table_row_end(ui, &tbl);
            }
        }
        kbit_table_end(ui, &tbl);
    }

    kbit_text_view(ui, "tv_doc", st->tv_doc, 180, &st->tv_scroll);
    kbit_text_area_opts_t ta_opts = { .placeholder = "Notes...", .word_wrap = true };
    kbit_text_area(ui, "ta_doc", st->ta_buf, st->ta_cap, 180, &st->ta_scroll, &ta_opts);
    kbit_vbox_end(ui);

    kbit_split_end(ui);
    kbit_body_end(ui);

    kbit_statusbar_begin(ui, "status", 26);
    kbit_badge(ui, "b_ok", "READY", ui->theme.green, ui->theme.green_bg, ui->theme.green_bdr, false);
    kbit_label(ui, "st_msg", "1440x900 headless benchmark", ui->theme.text_sec);
    kbit_statusbar_end(ui);

    if (kbit_popover_begin(ui, "pop_menu", pop_anchor, 180, 120, &st->pop_open)) {
        kbit_button(ui, "pop_b1", "Refresh", KBIT_BTN_NORMAL);
        kbit_button(ui, "pop_b2", "Export", KBIT_BTN_NORMAL);
        kbit_button(ui, "pop_b3", "Reset", KBIT_BTN_DANGER);
        kbit_popover_end(ui);
    }
}

static void draw_dense_buttons(kbit_ui_t *ui, int count) {
    kbit_vbox_begin(ui, "root_dense", 0, 0, 4, 2);
    int per_row = 10;
    int rows = (count + per_row - 1) / per_row;
    int idx = 0;
    for (int r = 0; r < rows && idx < count; r++) {
        char rid[24];
        snprintf(rid, sizeof(rid), "r_%d", r);
        kbit_row_begin(ui, rid, 24, 4);
        for (int c = 0; c < per_row && idx < count; c++, idx++) {
            char bid[24], lbl[24];
            snprintf(bid, sizeof(bid), "btn_%03d", idx);
            snprintf(lbl, sizeof(lbl), "B%03d", idx);
            kbit_button(ui, bid, lbl, KBIT_BTN_NORMAL);
        }
        kbit_row_end(ui);
    }
    kbit_vbox_end(ui);
}

static void toml_bench_cb(const char *sec, const char *key, const char *val, void *user) {
    uint64_t *acc = (uint64_t *)user;
    *acc += (uint64_t)(sec ? sec[0] : 0) + (uint64_t)key[0] + (uint64_t)val[0];
}

static char *make_toml_doc(size_t *out_len, int *out_keys) {
    size_t cap = 160 * 1024;
    char *buf = malloc(cap);
    if (!buf) abort();
    size_t pos = 0;
    int keys = 0;
    for (int s = 0; s < 50; s++) {
        pos += (size_t)snprintf(buf + pos, cap - pos,
                                "# Section %02d configuration block for benchmark\n[section_%02d]\n", s, s);
        for (int k = 0; k < 25; k++) {
            if (k % 3 == 0) {
                pos += (size_t)snprintf(buf + pos, cap - pos,
                    "long_key_%02d = \"value string with \\\"quotes\\\" and path /usr/local/share/kbit/configs/entry_%04d.toml\" # inline comment\n",
                    k, s * 25 + k);
            } else if (k % 3 == 1) {
                pos += (size_t)snprintf(buf + pos, cap - pos,
                    "numeric_setting_%02d = %d # numeric setting comment for parser benchmark\n", k, (s + 1) * (k + 7) * 13);
            } else {
                pos += (size_t)snprintf(buf + pos, cap - pos,
                    "boolean_flag_%02d = %s # boolean toggle comment for parser benchmark\n", k, ((s + k) & 1) ? "true" : "false");
            }
            keys++;
        }
        buf[pos++] = '\n';
    }
    buf[pos] = '\0';
    *out_len = pos;
    *out_keys = keys;
    return buf;
}

/* ---- Benchmark macro ---- */
#define RUN_BENCH(WARMUP, REPS, CODE, OUT_US) do {          \
    double _samples[BENCH_SAMPLES];                         \
    for (int _w = 0; _w < (WARMUP); _w++) { CODE; }         \
    for (int _s = 0; _s < BENCH_SAMPLES; _s++) {            \
        uint64_t _t0 = now_ns();                            \
        for (int _r = 0; _r < (REPS); _r++) { CODE; }       \
        uint64_t _t1 = now_ns();                            \
        _samples[_s] = (double)(_t1 - _t0) / (1000.0 * (double)(REPS)); \
    }                                                       \
    (OUT_US) = median_us(_samples);                         \
} while (0)

int main(void) {
    printf("kbit v%s benchmark suite (sizeof(kbit_node_t)=%zu, sizeof(kbit_ui_t)=%zu)\n",
           KBIT_VERSION_STR, sizeof(kbit_node_t), sizeof(kbit_ui_t));
    printf("================================================================================\n");

    const int W = 1920, H = 1080;
    uint32_t *fb = malloc((size_t)W * (size_t)H * sizeof(uint32_t));
    if (!fb) abort();
    memset(fb, 0, (size_t)W * (size_t)H * sizeof(uint32_t));
    kbit_canvas_t canvas = kbit_canvas_make(fb, W, H, W, 1);

    char metric[128];
    double us = 0.0;

    /* ---- 1. Raster primitives ---- */
    printf("[1. Raster]\n");
    {
        RUN_BENCH(5, 20, { kbit_draw_clear(&canvas, 0x10141Au); }, us);
        g_sink ^= fb[0] ^ fb[(size_t)W * (size_t)H - 1];
        double mbps = ((double)W * (double)H * 4.0 / (1024.0 * 1024.0)) / (us * 1e-6);
        snprintf(metric, sizeof(metric), "%8.1f MiB/s | %7.0f fps", mbps, 1e6 / us);
        print_row("kbit_draw_clear (1920x1080)", us, metric);
    }

    kbit_rect_t rects[100];
    uint32_t rseed = 0xCAFEBABEu;
    uint64_t rect_pixels = 0;
    for (int i = 0; i < 100; i++) {
        int rw = 16 + (int)(rng_next(&rseed) % 480);
        int rh = 12 + (int)(rng_next(&rseed) % 360);
        int rx = (int)(rng_next(&rseed) % (uint32_t)(W + 60)) - 30;
        int ry = (int)(rng_next(&rseed) % (uint32_t)(H + 60)) - 30;
        rects[i] = (kbit_rect_t){ rx, ry, rw, rh };
        kbit_rect_t cl = kbit_rect_intersect(rects[i], canvas.clip);
        rect_pixels += (uint64_t)cl.w * (uint64_t)cl.h;
    }

    {
        RUN_BENCH(5, 15, {
            for (int i = 0; i < 100; i++)
                kbit_draw_rect(&canvas, rects[i], 0x204060u + (uint32_t)i * 0x010203u);
        }, us);
        g_sink ^= fb[1000];
        double mbps = ((double)rect_pixels * 4.0 / (1024.0 * 1024.0)) / (us * 1e-6);
        snprintf(metric, sizeof(metric), "%8.1f MiB/s | %7.0f fps", mbps, 1e6 / us);
        print_row("kbit_draw_rect (100 mixed)", us, metric);
    }

    {
        RUN_BENCH(5, 60, {
            for (int i = 0; i < 100; i++)
                kbit_draw_rect_outline(&canvas, rects[i], 0x80A0C0u, 2);
        }, us);
        g_sink ^= fb[2000];
        snprintf(metric, sizeof(metric), "%7.0f fps", 1e6 / us);
        print_row("kbit_draw_rect_outline (100 mixed, t=2)", us, metric);
    }

    const int IW = 640, IH = 480;
    uint32_t *img_xrgb_px = make_img_buf(IW, IH, KBIT_IMG_XRGB8888, 0x1111u);
    uint32_t *img_argb_px = make_img_buf(IW, IH, KBIT_IMG_ARGB8888, 0x2222u);
    uint32_t *img_rgba_px = make_img_buf(IW, IH, KBIT_IMG_RGBA8888, 0x3333u);
    kbit_image_t img_xrgb = { img_xrgb_px, IW, IH, IW, KBIT_IMG_XRGB8888 };
    kbit_image_t img_argb = { img_argb_px, IW, IH, IW, KBIT_IMG_ARGB8888 };
    kbit_image_t img_rgba = { img_rgba_px, IW, IH, IW, KBIT_IMG_RGBA8888 };
    double img_mib = (double)IW * (double)IH * 4.0 / (1024.0 * 1024.0);

    {
        struct { const char *name; const kbit_image_t *img; uint8_t alpha; int reps; } cases[] = {
            { "kbit_draw_image 640x480 XRGB a=255", &img_xrgb, 255, 80 },
            { "kbit_draw_image 640x480 XRGB a=180", &img_xrgb, 180, 20 },
            { "kbit_draw_image 640x480 ARGB a=255", &img_argb, 255, 15 },
            { "kbit_draw_image 640x480 ARGB a=180", &img_argb, 180, 15 },
            { "kbit_draw_image 640x480 RGBA a=255", &img_rgba, 255, 15 },
            { "kbit_draw_image 640x480 RGBA a=180", &img_rgba, 180, 15 },
        };
        for (size_t i = 0; i < sizeof(cases) / sizeof(cases[0]); i++) {
            RUN_BENCH(3, cases[i].reps, {
                kbit_draw_image(&canvas, 120, 80, cases[i].img, cases[i].alpha);
            }, us);
            g_sink ^= fb[80 * W + 120];
            snprintf(metric, sizeof(metric), "%8.1f MiB/s", img_mib / (us * 1e-6));
            print_row(cases[i].name, us, metric);
        }
    }

    {
        kbit_rect_t dst = { 80, 40, 1280, 960 };
        double dst_mib = (double)dst.w * (double)dst.h * 4.0 / (1024.0 * 1024.0);
        struct { const char *name; const kbit_image_t *img; bool bilin; int reps; } cases[] = {
            { "kbit_draw_image_scaled XRGB nearest",  &img_xrgb, false, 10 },
            { "kbit_draw_image_scaled XRGB bilinear", &img_xrgb, true,   3 },
            { "kbit_draw_image_scaled ARGB nearest",  &img_argb, false,  5 },
            { "kbit_draw_image_scaled ARGB bilinear", &img_argb, true,   2 },
        };
        for (size_t i = 0; i < sizeof(cases) / sizeof(cases[0]); i++) {
            RUN_BENCH(2, cases[i].reps, {
                kbit_draw_image_scaled(&canvas, dst, cases[i].img, cases[i].bilin, 255);
            }, us);
            g_sink ^= fb[40 * W + 80];
            snprintf(metric, sizeof(metric), "%8.1f MiB/s | %7.0f fps",
                     dst_mib / (us * 1e-6), 1e6 / us);
            print_row(cases[i].name, us, metric);
        }
    }

    /* ---- 2. Font rendering & metrics ---- */
    printf("[2. Font]\n");
    const char *line116 =
        "The quick brown fox jumps over the lazy dog 0123456789 []{}()<>!@#$%^&*_-+= | "
        "kbit pure C11 Wayland software canvas!";
    size_t line116_len = strlen(line116);

    {
        RUN_BENCH(20, 400, {
            g_sink += (uint64_t)kbit_font_draw_text(fb, W, H, W, 16, 16, line116, 0xEAEAEAu, 1);
        }, us);
        snprintf(metric, sizeof(metric), "%6.2f Mch/s", (double)line116_len / us);
        print_row("kbit_font_draw_text (116ch, 1x)", us, metric);

        RUN_BENCH(20, 300, {
            g_sink += (uint64_t)kbit_font_draw_text(fb, W, H, W, 16, 48, line116, 0xEAEAEAu, 2);
        }, us);
        snprintf(metric, sizeof(metric), "%6.2f Mch/s", (double)line116_len / us);
        print_row("kbit_font_draw_text (116ch, 2x)", us, metric);

        canvas.scale = 1;
        RUN_BENCH(20, 400, {
            g_sink += (uint64_t)kbit_draw_text(&canvas, 16, 16, line116, 0xEAEAEAu);
        }, us);
        snprintf(metric, sizeof(metric), "%6.2f Mch/s", (double)line116_len / us);
        print_row("kbit_draw_text canvas (116ch, 1x)", us, metric);

        canvas.scale = 2;
        RUN_BENCH(20, 300, {
            g_sink += (uint64_t)kbit_draw_text(&canvas, 16, 48, line116, 0xEAEAEAu);
        }, us);
        canvas.scale = 1;
        snprintf(metric, sizeof(metric), "%6.2f Mch/s", (double)line116_len / us);
        print_row("kbit_draw_text canvas (116ch, 2x)", us, metric);

        uint32_t st_bu = KBIT_TEXT_BOLD | KBIT_TEXT_UNDERLINE;
        RUN_BENCH(20, 400, {
            g_sink += (uint64_t)kbit_font_draw_text_styled(fb, W, H, W, 16, 16, line116, 0xEAEAEAu, 1, st_bu);
        }, us);
        snprintf(metric, sizeof(metric), "%6.2f Mch/s", (double)line116_len / us);
        print_row("kbit_font_draw_text_styled (116ch B+U, 1x)", us, metric);

        RUN_BENCH(20, 300, {
            g_sink += (uint64_t)kbit_font_draw_text_styled(fb, W, H, W, 16, 48, line116, 0xEAEAEAu, 2, st_bu);
        }, us);
        snprintf(metric, sizeof(metric), "%6.2f Mch/s", (double)line116_len / us);
        print_row("kbit_font_draw_text_styled (116ch B+U, 2x)", us, metric);

        RUN_BENCH(20, 200, {
            for (int g = 0; g < 128; g++)
                kbit_font_draw_glyph(fb, W, H, W, 16 + (g & 63) * 8, 16, (uint32_t)(33 + (g % 90)), 0xFFFFFFu, 1);
        }, us);
        double glyph_us = us / 128.0;
        snprintf(metric, sizeof(metric), "%6.2f Mgl/s", 1.0 / glyph_us);
        print_row("kbit_font_draw_glyph (1x)", glyph_us, metric);

        RUN_BENCH(20, 150, {
            for (int g = 0; g < 128; g++)
                kbit_font_draw_glyph(fb, W, H, W, 16 + (g & 31) * 16, 16, (uint32_t)(33 + (g % 90)), 0xFFFFFFu, 2);
        }, us);
        glyph_us = us / 128.0;
        snprintf(metric, sizeof(metric), "%6.2f Mgl/s", 1.0 / glyph_us);
        print_row("kbit_font_draw_glyph (2x)", glyph_us, metric);
    }

    size_t ascii32_len = 0, utf8_32_len = 0;
    char *ascii32 = make_ascii_doc(32768, &ascii32_len);
    char *utf8_32 = make_utf8_doc(32768, &utf8_32_len);
    {
        int lines = 0;
        RUN_BENCH(10, 100, {
            size_t off = 0;
            size_t ll = 0;
            int cnt = 0;
            while (kbit_font_wrap_next(ascii32, ascii32_len, 600, 1, &off, &ll)) cnt++;
            lines = cnt;
            g_sink += (uint64_t)cnt;
        }, us);
        double mbps = ((double)ascii32_len / (1024.0 * 1024.0)) / (us * 1e-6);
        snprintf(metric, sizeof(metric), "%7.1f MiB/s (%d lines)", mbps, lines);
        print_row("kbit_font_wrap_next (32KB ASCII)", us, metric);

        RUN_BENCH(10, 100, {
            size_t off = 0;
            size_t ll = 0;
            int cnt = 0;
            while (kbit_font_wrap_next(utf8_32, utf8_32_len, 600, 1, &off, &ll)) cnt++;
            lines = cnt;
            g_sink += (uint64_t)cnt;
        }, us);
        mbps = ((double)utf8_32_len / (1024.0 * 1024.0)) / (us * 1e-6);
        snprintf(metric, sizeof(metric), "%7.1f MiB/s (%d lines)", mbps, lines);
        print_row("kbit_font_wrap_next (32KB UTF-8)", us, metric);
    }

    size_t ascii4k_len = 0, utf8_4k_len = 0;
    char *ascii4k = make_ascii_doc(4096, &ascii4k_len);
    char *utf8_4k = make_utf8_doc(4096, &utf8_4k_len);
    {
        int target_byte = (int)(ascii4k_len - 16);
        RUN_BENCH(20, 2000, {
            g_sink += (uint64_t)kbit_font_x_for_byte(ascii4k, target_byte, 1);
        }, us);
        snprintf(metric, sizeof(metric), "%7.1f MiB/s", ((double)target_byte / (1024.0 * 1024.0)) / (us * 1e-6));
        print_row("kbit_font_x_for_byte (4KB ASCII)", us, metric);

        int target_x = (int)(ascii4k_len - 16) * 8;
        RUN_BENCH(20, 2000, {
            g_sink += (uint64_t)kbit_font_byte_for_x(ascii4k, target_x, 1);
        }, us);
        snprintf(metric, sizeof(metric), "%7.1f MiB/s", ((double)ascii4k_len / (1024.0 * 1024.0)) / (us * 1e-6));
        print_row("kbit_font_byte_for_x (4KB ASCII)", us, metric);

        int utf8_chars = kbit_font_char_count(utf8_4k);
        int utf8_tx = (utf8_chars - 8) * 8;
        RUN_BENCH(20, 2000, {
            g_sink += (uint64_t)kbit_font_byte_for_x(utf8_4k, utf8_tx, 1);
        }, us);
        snprintf(metric, sizeof(metric), "%d chars", utf8_chars);
        print_row("kbit_font_byte_for_x (UTF-8 ~2K ch)", us, metric);
    }

    /* ---- 3. UI & Lint ---- */
    printf("[3. UI & Lint]\n");
    size_t doc16_len = 0;
    char *doc16 = make_ascii_doc(16384, &doc16_len);
    size_t ta16_cap = 24576;
    char *ta16 = malloc(ta16_cap);
    if (!ta16) abort();
    memcpy(ta16, doc16, doc16_len + 1);

    kbit_ui_t *ui = calloc(1, sizeof(kbit_ui_t));
    if (!ui) abort();
    kbit_ui_init(ui);

    complex_ui_state_t cst;
    init_complex_state(&cst, doc16, ta16, ta16_cap);

    const int UW = 1440, UH = 900;
    uint32_t *ufb = malloc((size_t)UW * (size_t)UH * sizeof(uint32_t));
    if (!ufb) abort();
    kbit_canvas_t ucan = kbit_canvas_make(ufb, UW, UH, UW, 1);
    kbit_canvas_t null_can = kbit_canvas_make(NULL, UW, UH, UW, 1);

    int complex_nodes = 0;
    {
        RUN_BENCH(3, 15, {
            kbit_ui_begin(ui, ucan, 1000);
            draw_complex_ui(ui, &cst);
            kbit_ui_end(ui);
        }, us);
        complex_nodes = ui->node_count;
        g_sink ^= ufb[0] ^ (uint64_t)complex_nodes;
        snprintf(metric, sizeof(metric), "%7.0f fps (%d nodes)", 1e6 / us, complex_nodes);
        print_row("Complex UI frame (1440x900, draw)", us, metric);

        RUN_BENCH(5, 80, {
            kbit_ui_begin(ui, null_can, 1000);
            draw_complex_ui(ui, &cst);
            kbit_ui_end(ui);
        }, us);
        snprintf(metric, sizeof(metric), "%7.0f fps (%d nodes)", 1e6 / us, ui->node_count);
        print_row("Complex UI frame (1440x900, px=NULL)", us, metric);
    }

    {
        int tv_scr = 0;
        RUN_BENCH(5, 100, {
            kbit_ui_begin(ui, null_can, 1000);
            kbit_vbox_begin(ui, "tv_root", 0, 0, 8, 8);
            kbit_text_view(ui, "tv16", doc16, 400, &tv_scr);
            kbit_vbox_end(ui);
            kbit_ui_end(ui);
        }, us);
        snprintf(metric, sizeof(metric), "%7.0f fps", 1e6 / us);
        print_row("kbit_text_view (16KB doc, px=NULL)", us, metric);

        int ta_scr = 0;
        kbit_text_area_opts_t ta_opts = { .word_wrap = true };
        RUN_BENCH(5, 80, {
            kbit_ui_begin(ui, null_can, 1000);
            kbit_vbox_begin(ui, "ta_root", 0, 0, 8, 8);
            kbit_text_area(ui, "ta16", ta16, ta16_cap, 400, &ta_scr, &ta_opts);
            kbit_vbox_end(ui);
            kbit_ui_end(ui);
        }, us);
        snprintf(metric, sizeof(metric), "%7.0f fps", 1e6 / us);
        print_row("kbit_text_area (16KB doc, px=NULL)", us, metric);

        RUN_BENCH(5, 150, {
            kbit_ui_begin(ui, null_can, 1000);
            draw_dense_buttons(ui, 300);
            kbit_ui_end(ui);
        }, us);
        snprintf(metric, sizeof(metric), "%7.0f fps (%d nodes)", 1e6 / us, ui->node_count);
        print_row("300x kbit_button (px=NULL)", us, metric);
    }

    /* Rebuild complex UI once for mouse_move & lint */
    kbit_ui_begin(ui, null_can, 1000);
    draw_complex_ui(ui, &cst);
    kbit_ui_end(ui);
    complex_nodes = ui->node_count;

    {
        int mx = 100, my = 100;
        RUN_BENCH(50, 5000, {
            mx = (mx + 37) % UW;
            my = (my + 23) % UH;
            g_sink += (uint64_t)kbit_ui_mouse_move(ui, mx, my);
        }, us);
        snprintf(metric, sizeof(metric), "%d nodes", complex_nodes);
        print_row("kbit_ui_mouse_move (complex UI)", us, metric);

        kbit_lint_issue_t issues[32];
        RUN_BENCH(10, 100, {
            g_sink += (uint64_t)kbit_test_lint(ui, issues, 32);
        }, us);
        snprintf(metric, sizeof(metric), "%d nodes", complex_nodes);
        print_row("kbit_test_lint (complex UI)", us, metric);
    }

    /* Build dense ~331-337 node UI (300 buttons + 30 rows + 1 root = 331; use 306 buttons -> 338 nodes) */
    kbit_ui_begin(ui, null_can, 1000);
    draw_dense_buttons(ui, 305);
    kbit_ui_end(ui);
    int dense_nodes = ui->node_count;

    {
        int mx = 50, my = 50;
        RUN_BENCH(50, 2000, {
            mx = (mx + 37) % UW;
            my = (my + 23) % UH;
            g_sink += (uint64_t)kbit_ui_mouse_move(ui, mx, my);
        }, us);
        snprintf(metric, sizeof(metric), "%d nodes", dense_nodes);
        print_row("kbit_ui_mouse_move (dense UI)", us, metric);

        const char *last_id = ui->nodes[dense_nodes - 1].id;
        RUN_BENCH(50, 5000, {
            const kbit_node_t *n = kbit_ui_find_node(ui, last_id);
            g_sink += (uint64_t)(n != NULL);
        }, us);
        snprintf(metric, sizeof(metric), "%d nodes (worst-case)", dense_nodes);
        print_row("kbit_ui_find_node (dense UI)", us, metric);

        kbit_lint_issue_t issues[32];
        RUN_BENCH(3, 15, {
            g_sink += (uint64_t)kbit_test_lint(ui, issues, 32);
        }, us);
        snprintf(metric, sizeof(metric), "%d nodes", dense_nodes);
        print_row("kbit_test_lint (dense UI)", us, metric);
    }

    /* ---- 4. PNG & TOML ---- */
    printf("[4. PNG & TOML]\n");
    {
        const int PW = 800, PH = 600;
        uint32_t *png_px = make_img_buf(PW, PH, KBIT_IMG_XRGB8888, 0x9999u);
        char png_path[128];
        snprintf(png_path, sizeof(png_path), "/tmp/kbit_bench_%ld.png", (long)getpid());
        RUN_BENCH(1, 3, {
            g_sink += (uint64_t)kbit_png_write(png_path, png_px, PW, PH, PW);
        }, us);
        unlink(png_path);
        free(png_px);
        double raw_mib = (double)((1 + PW * 3) * PH) / (1024.0 * 1024.0);
        snprintf(metric, sizeof(metric), "%7.1f MiB/s | %6.1f fps",
                 raw_mib / (us * 1e-6), 1e6 / us);
        print_row("kbit_png_write (800x600)", us, metric);
    }

    {
        size_t toml_len = 0;
        int toml_keys = 0;
        char *toml_doc = make_toml_doc(&toml_len, &toml_keys);
        uint64_t acc = 0;
        RUN_BENCH(10, 50, {
            kbit_toml_parse_str(toml_doc, toml_len, toml_bench_cb, &acc);
        }, us);
        g_sink ^= acc;
        double mbps = ((double)toml_len / (1024.0 * 1024.0)) / (us * 1e-6);
        snprintf(metric, sizeof(metric), "%7.1f MiB/s (%.1fKB, %d keys)",
                 mbps, (double)toml_len / 1024.0, toml_keys);
        print_row("kbit_toml_parse_str", us, metric);
        free(toml_doc);
    }

    printf("================================================================================\n");
    printf("sink=0x%llx\n", (unsigned long long)g_sink);

    free(ufb);
    free(ui);
    free(ta16);
    free(doc16);
    free(utf8_4k);
    free(ascii4k);
    free(utf8_32);
    free(ascii32);
    free(img_rgba_px);
    free(img_argb_px);
    free(img_xrgb_px);
    free(fb);
    return 0;
}
