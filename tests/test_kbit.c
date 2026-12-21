#include "kbit.h"

#include <assert.h>
#include <fcntl.h>
#include <limits.h>
#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <sys/wait.h>
#include <unistd.h>

static int g_tests_run = 0;

#define RUN_TEST(fn) do { \
    fn(); \
    g_tests_run++; \
    printf("  [PASS] %s\n", #fn); \
} while (0)

/* ---- 1. Font & Draw ---- */

static void test_font_utf8_and_bar(void) {
    assert(kbit_font_clamp_scale(-5) == KBIT_FONT_SCALE_MIN);
    assert(kbit_font_clamp_scale(0) == KBIT_FONT_SCALE_MIN);
    assert(kbit_font_clamp_scale(999) == KBIT_FONT_SCALE_MAX);
    assert(kbit_font_clamp_scale(2) == 2);

    const char *s = "A\xC2\xB7\xE2\x9C\x93Z"; /* A · ✓ Z */
    assert(kbit_font_char_count(s) == 4);
    assert(kbit_font_text_width(s, 1) == 4 * KBIT_FONT_W);
    assert(kbit_font_text_width(s, 2) == 4 * KBIT_FONT_W * 2);

    const char *p = s;
    assert(kbit_utf8_next(&p) == 'A');
    assert(kbit_utf8_next(&p) == 0x00B7u);
    assert(kbit_utf8_next(&p) == 0x2713u);
    assert(kbit_utf8_next(&p) == 'Z');
    assert(kbit_utf8_next(&p) == 0);

    /* Test kbit_font_draw_bar alpha=0 no-op and bounds invariant */
    int bw = 128, bh = 64;
    uint32_t *buf = calloc((size_t)bw * (size_t)bh, sizeof(uint32_t));
    assert(buf != NULL);
    for (int i = 0; i < bw * bh; i++) buf[i] = 0x11223344u;
    kbit_font_draw_bar(buf, bw, bh, 10, 1, "hello", 2, 0xFFFFFFu, 0, 0x000000u, 0);
    for (int i = 0; i < bw * bh; i++) assert(buf[i] == 0x11223344u);

    kbit_font_draw_bar(buf, bw, bh, 10, 1, "hello", 2, 0xFFFFFFu, 255, 0x000000u, 200);
    /* Rows above 10 and below 10 + 24 must remain untouched */
    for (int y = 0; y < 10; y++)
        for (int x = 0; x < bw; x++)
            assert(buf[y * bw + x] == 0x11223344u);
    for (int y = 34; y < bh; y++)
        for (int x = 0; x < bw; x++)
            assert(buf[y * bw + x] == 0x11223344u);
    free(buf);
}

static void test_canvas_clipping(void) {
    uint32_t px[32 * 32];
    kbit_canvas_t c = kbit_canvas_make(px, 32, 32, 32, 1);
    kbit_draw_clear(&c, 0x000000u);

    kbit_rect_t prev = kbit_canvas_clip(&c, (kbit_rect_t){ 8, 8, 8, 8 });
    kbit_draw_rect(&c, (kbit_rect_t){ 0, 0, 32, 32 }, 0xFF0000u);
    kbit_canvas_unclip(&c, prev);

    for (int y = 0; y < 32; y++) {
        for (int x = 0; x < 32; x++) {
            bool inside = (x >= 8 && x < 16 && y >= 8 && y < 16);
            assert((px[y * 32 + x] & 0xFFFFFFu) == (inside ? 0xFF0000u : 0x000000u));
        }
    }
}

/* ---- 2. Headless UI Widgets, Drag, Keyboard, Linter & PNG ---- */

typedef struct {
    int                 clicks;
    bool                tog;
    bool                chk;
    int                 rad;
    int                 tab;
    int                 pill;
    float               fval;
    int                 ival;
    char                text[64];
    bool                submitted;
    kbit_scroll_state_t list;
} widget_state_t;

static void draw_widget_scene(kbit_ui_t *ui, void *ud) {
    widget_state_t *st = ud;
    int sc = ui->canvas.scale;

    kbit_topbar_begin(ui, "top", 32);
    kbit_label(ui, "title", "Test App", ui->theme.accent);
    kbit_spacer(ui, 8);
    static const char *const tabs[] = { "One", "Two" };
    kbit_tabs(ui, "tabs", tabs, 2, &st->tab);
    kbit_topbar_end(ui);

    kbit_vbox_begin(ui, "main", 0, ui->canvas.h - 32 * sc, 12, 8);
    kbit_hbox_begin(ui, "row1", 0, 28 * sc, 0, 8);
    if (kbit_button(ui, "btn_ok", "Click Me", KBIT_BTN_PRIMARY)) st->clicks++;
    kbit_toggle(ui, "tog_a", "Toggle A", &st->tog);
    kbit_checkbox(ui, "chk_b", "Check B", &st->chk);
    kbit_hbox_end(ui);

    kbit_hbox_begin(ui, "row2", 0, 24 * sc, 0, 10);
    kbit_radio(ui, "rad_0", "Opt 0", &st->rad, 0);
    kbit_radio(ui, "rad_1", "Opt 1", &st->rad, 1);
    static const char *const pills[] = { "Best", "720p", "Audio" };
    kbit_pills(ui, "pills", pills, 3, &st->pill);
    kbit_hbox_end(ui);

    kbit_slider_f(ui, "sld_f", "Float", &st->fval, 0.0f, 10.0f, 200);
    kbit_slider_i(ui, "sld_i", "Int", &st->ival, 0, 100, 200);
    kbit_progress(ui, "prog", st->fval / 10.0f, 6, ui->theme.prog_done, "Progress");
    bool sub = false;
    kbit_text_input(ui, "txt_in", st->text, sizeof(st->text), "Enter text", 240, &sub);
    if (sub) st->submitted = true;

    kbit_scroll_list_begin(ui, "slist", &st->list, 50, 24, 120 * sc);
    for (int i = st->list.visible_first; i < st->list.visible_last; i++) {
        char id[32], lbl[32];
        snprintf(id, sizeof(id), "row_%d", i);
        snprintf(lbl, sizeof(lbl), "Row %d", i);
        kbit_rect_t rr;
        bool clk = false, hov = false;
        if (kbit_scroll_list_item(ui, &st->list, i, id, lbl, &rr, &clk, &hov)) {
            kbit_draw_text(&ui->canvas, rr.x + 8 * sc, rr.y + 4 * sc, lbl, ui->theme.text_pri);
        }
    }
    kbit_scroll_list_end(ui, &st->list);
    kbit_vbox_end(ui);
}

static void test_ui_widgets_and_png(void) {
    kbit_test_t t;
    assert(kbit_test_init(&t, 640, 480, 1));
    widget_state_t st;
    memset(&st, 0, sizeof(st));
    st.fval = 2.0f;
    st.ival = 20;

    kbit_test_frame(&t, draw_widget_scene, &st);

    /* Layout linter must report 0 issues on clean scene */
    kbit_lint_issue_t issues[16];
    int n_issues = kbit_test_lint(&t.ui, issues, 16);
    if (n_issues != 0) {
        for (int i = 0; i < n_issues && i < 16; i++) {
            fprintf(stderr, "Unexpected lint issue: kind=%d a=%s b=%s (%s)\n",
                    issues[i].kind, issues[i].id_a, issues[i].id_b, issues[i].detail);
        }
    }
    assert(n_issues == 0);

    /* Click button, toggle, checkbox, radio, tab, pill */
    assert(kbit_test_click(&t, "btn_ok", draw_widget_scene, &st));
    assert(st.clicks == 1);
    assert(kbit_test_click(&t, "tog_a", draw_widget_scene, &st));
    assert(st.tog == true);
    assert(kbit_test_click(&t, "chk_b", draw_widget_scene, &st));
    assert(st.chk == true);
    assert(kbit_test_click(&t, "rad_1", draw_widget_scene, &st));
    assert(st.rad == 1);
    assert(kbit_test_click(&t, "tabs_1", draw_widget_scene, &st));
    assert(st.tab == 1);
    assert(kbit_test_click(&t, "pills_2", draw_widget_scene, &st));
    assert(st.pill == 2);

    /* Drag float & int sliders */
    assert(kbit_test_drag(&t, "sld_f", 0.75f, 0.5f, draw_widget_scene, &st));
    assert(st.fval > 7.0f && st.fval < 8.0f);
    assert(kbit_test_drag(&t, "sld_i", 1.0f, 0.5f, draw_widget_scene, &st));
    assert(st.ival == 100);

    /* Text input focus, typing, backspace, enter */
    assert(kbit_test_click(&t, "txt_in", draw_widget_scene, &st));
    kbit_test_type(&t, "hello!", draw_widget_scene, &st);
    assert(strcmp(st.text, "hello!") == 0);
    kbit_test_key(&t, KBIT_KEY_BACKSPACE, 0, draw_widget_scene, &st);
    assert(strcmp(st.text, "hello") == 0);
    kbit_test_key(&t, KBIT_KEY_RETURN, 0, draw_widget_scene, &st);
    assert(st.submitted == true);

    /* Scroll list wheel scroll */
    assert(st.list.scroll_px == 0);
    assert(kbit_test_scroll(&t, "slist", 3.0, draw_widget_scene, &st));
    assert(st.list.scroll_px > 0);

    /* Introspection JSON */
    char json[16384];
    size_t jlen = kbit_test_tree_json(&t.ui, json, sizeof(json));
    assert(jlen > 50);
    assert(strstr(json, "\"id\":\"btn_ok\"") != NULL);
    assert(strstr(json, "\"id\":\"sld_f\"") != NULL);

    /* Zero-dep PNG snapshot writer */
    const char *png_path = "/tmp/kbit_unit_test_snap.png";
    assert(kbit_png_write(png_path, t.px, t.w, t.h, t.w));
    FILE *fp = fopen(png_path, "rb");
    assert(fp != NULL);
    uint8_t hdr[32];
    assert(fread(hdr, 1, 24, fp) == 24);
    fclose(fp);
    unlink(png_path);
    static const uint8_t png_sig[8] = { 137, 80, 78, 71, 13, 10, 26, 10 };
    assert(memcmp(hdr, png_sig, 8) == 0);
    assert(memcmp(hdr + 12, "IHDR", 4) == 0);

    kbit_test_free(&t);
}

static void draw_broken_scene(kbit_ui_t *ui, void *ud) {
    (void)ud;
    /* Intentionally overlapping, OOB, zero-size, and duplicate ID widgets */
    kbit_register_custom(ui, "dup", "A", (kbit_rect_t){ 10, 10, 80, 30 }, true, NULL, NULL);
    kbit_register_custom(ui, "dup", "B", (kbit_rect_t){ 40, 20, 80, 30 }, true, NULL, NULL);
    kbit_register_custom(ui, "oob", "C", (kbit_rect_t){ 280, 10, 80, 30 }, true, NULL, NULL);
    kbit_register_custom(ui, "zero", "D", (kbit_rect_t){ 10, 80, 0, 20 }, true, NULL, NULL);
}

static void test_layout_linter_catches_bugs(void) {
    kbit_test_t t;
    assert(kbit_test_init(&t, 300, 200, 1));
    kbit_test_frame(&t, draw_broken_scene, NULL);

    kbit_lint_issue_t issues[16];
    int n = kbit_test_lint(&t.ui, issues, 16);
    bool got_oob = false, got_ov = false, got_zero = false, got_dup = false;
    for (int i = 0; i < n && i < 16; i++) {
        if (issues[i].kind == KBIT_LINT_OOB) got_oob = true;
        if (issues[i].kind == KBIT_LINT_OVERLAP) got_ov = true;
        if (issues[i].kind == KBIT_LINT_ZERO_SIZE) got_zero = true;
        if (issues[i].kind == KBIT_LINT_DUP_ID) got_dup = true;
    }
    assert(got_oob && got_ov && got_zero && got_dup);
    kbit_test_free(&t);
}

/* ---- 3. TOML & Config ---- */

typedef struct {
    int count;
    char last_sec[64];
    char last_key[64];
    char last_val[128];
} toml_acc_t;

static void on_toml_kv(const char *sec, const char *key, const char *val, void *ud) {
    toml_acc_t *a = ud;
    a->count++;
    snprintf(a->last_sec, sizeof(a->last_sec), "%s", sec ? sec : "");
    snprintf(a->last_key, sizeof(a->last_key), "%s", key ? key : "");
    snprintf(a->last_val, sizeof(a->last_val), "%s", val ? val : "");
}

static void test_toml_and_helpers(void) {
    const char *doc =
        "# comment\n"
        "width = 1280 # inline\n"
        "[binds]\n"
        "\"<Ctrl+o>\" = \"open_dialog\"\n"
        "j = \"pan 0 -50\"\n"
        "[privacy]\n"
        "mode = \"tor\"\n";
    toml_acc_t acc;
    memset(&acc, 0, sizeof(acc));
    assert(kbit_toml_parse_str(doc, strlen(doc), on_toml_kv, &acc));
    assert(acc.count == 4);
    assert(strcmp(acc.last_sec, "privacy") == 0);
    assert(strcmp(acc.last_key, "mode") == 0);
    assert(strcmp(acc.last_val, "tor") == 0);

    bool bv = false;
    assert(kbit_parse_bool("true", &bv) && bv);
    assert(kbit_parse_bool("false", &bv) && !bv);
    assert(!kbit_parse_bool("maybe", &bv));

    int iv = 0;
    assert(kbit_parse_int("999", &iv, 1, 100) && iv == 100);
    assert(!kbit_parse_int("12abc", &iv, 0, 100));

    double dv = 0.0;
    assert(kbit_parse_double("0.5", &dv, 0.0, 1.0) && fabs(dv - 0.5) < 1e-9);
    assert(!kbit_parse_double("nan", &dv, 0.0, 1.0));
    assert(!kbit_parse_double("inf", &dv, 0.0, 1.0));

    uint32_t rgb = 0;
    assert(kbit_parse_hex_rgb("#6EC87A", &rgb) && rgb == 0x6EC87Au);
    assert(!kbit_parse_hex_rgb("#ZZZZZZ", &rgb));
    uint8_t byte = 0;
    assert(kbit_parse_hex_byte("C3", &byte) && byte == 0xC3u);

    char esc[64];
    assert(kbit_toml_escape("a\"b\\c\nd", esc, sizeof(esc)));
    assert(strcmp(esc, "a\\\"b\\\\c\\nd") == 0);

    const char *boot_path = "/tmp/kbit_test_boot_dir/cfg.toml";
    unlink(boot_path);
    rmdir("/tmp/kbit_test_boot_dir");
    assert(kbit_toml_bootstrap(boot_path, NULL, "k = \"v\"\n"));
    /* Second call with wx must preserve original without overwriting */
    assert(kbit_toml_bootstrap(boot_path, NULL, "k = \"other\"\n"));
    memset(&acc, 0, sizeof(acc));
    assert(kbit_toml_parse_file(boot_path, on_toml_kv, &acc));
    assert(acc.count == 1 && strcmp(acc.last_val, "v") == 0);
    unlink(boot_path);
    rmdir("/tmp/kbit_test_boot_dir");

    char cfg_path[256];
    assert(kbit_config_path("mykbitapp", "config.toml", cfg_path, sizeof(cfg_path)));
    assert(strstr(cfg_path, "/mykbitapp/config.toml") != NULL);
    assert(!kbit_config_path("", "config.toml", cfg_path, sizeof(cfg_path)));
    assert(!kbit_config_path("app", "config.toml", cfg_path, 4));
}

/* ---- 2b. Text Input Editing, Clipboard, Scroll Overflow, New Widgets, Modal & Resize ---- */

typedef struct {
    char clip[256];
} mock_clip_t;

static bool mock_clip_read(void *ud, char *buf, size_t cap, size_t *out_len) {
    mock_clip_t *c = ud;
    size_t n = strlen(c->clip);
    if (n >= cap) n = cap - 1;
    memcpy(buf, c->clip, n);
    buf[n] = '\0';
    if (out_len) *out_len = n;
    return n > 0;
}

static bool mock_clip_write(void *ud, const char *utf8) {
    mock_clip_t *c = ud;
    snprintf(c->clip, sizeof(c->clip), "%s", utf8 ? utf8 : "");
    return true;
}

typedef struct {
    char text[128];
    bool submitted;
} text_scene_t;

static void draw_text_scene(kbit_ui_t *ui, void *ud) {
    text_scene_t *s = ud;
    kbit_vbox_begin(ui, "root", 0, 0, 12, 8);
    bool sub = false;
    kbit_text_input(ui, "inp", s->text, sizeof(s->text), "hint", 260, &sub);
    if (sub) s->submitted = true;
    kbit_vbox_end(ui);
}

static void test_text_input_editing_and_clipboard(void) {
    kbit_test_t t;
    assert(kbit_test_init(&t, 400, 120, 1));
    mock_clip_t clip;
    memset(&clip, 0, sizeof(clip));
    kbit_ui_set_clipboard(&t.ui, mock_clip_read, mock_clip_write, &clip);

    text_scene_t s;
    memset(&s, 0, sizeof(s));
    kbit_test_frame(&t, draw_text_scene, &s);

    assert(kbit_test_click(&t, "inp", draw_text_scene, &s));
    kbit_test_type(&t, "alpha beta gamma", draw_text_scene, &s);
    assert(strcmp(s.text, "alpha beta gamma") == 0);

    /* Ctrl+W deletes previous word */
    kbit_test_key(&t, 'w', KBIT_MOD_CTRL, draw_text_scene, &s);
    assert(strcmp(s.text, "alpha beta ") == 0);

    /* Ctrl+C copies buffer to clipboard */
    kbit_test_key(&t, 'c', KBIT_MOD_CTRL, draw_text_scene, &s);
    assert(strcmp(clip.clip, "alpha beta ") == 0);

    /* Ctrl+U clears buffer */
    kbit_test_key(&t, 'u', KBIT_MOD_CTRL, draw_text_scene, &s);
    assert(strcmp(s.text, "") == 0);

    /* Ctrl+V pastes and trims trailing newline */
    snprintf(clip.clip, sizeof(clip.clip), "hello\nworld\n");
    kbit_test_key(&t, 'v', KBIT_MOD_CTRL, draw_text_scene, &s);
    assert(strcmp(s.text, "hello world") == 0);

    /* Click near character index 5 (between "hello" and " world") and insert "!" */
    const kbit_node_t *inp = kbit_test_find(&t, "inp");
    assert(inp != NULL);
    int click_x = inp->rect.x + 8 + 5 * KBIT_FONT_W;
    int click_y = inp->rect.y + inp->rect.h / 2;
    kbit_test_click_xy(&t, click_x, click_y, draw_text_scene, &s);
    kbit_test_type(&t, "!", draw_text_scene, &s);
    assert(strcmp(s.text, "hello! world") == 0);

    /* Ctrl+A selects all, typing replaces entire string */
    kbit_test_key(&t, 'a', KBIT_MOD_CTRL, draw_text_scene, &s);
    kbit_test_type(&t, "Z", draw_text_scene, &s);
    assert(strcmp(s.text, "Z") == 0);

    /* KP_ENTER submits */
    kbit_test_key(&t, KBIT_KEY_KP_ENTER, 0, draw_text_scene, &s);
    assert(s.submitted == true);

    kbit_test_free(&t);
}

typedef struct {
    kbit_scroll_state_t list;
    int item_count;
} scroll_scene_t;

static void draw_scroll_scene(kbit_ui_t *ui, void *ud) {
    scroll_scene_t *s = ud;
    kbit_vbox_begin(ui, "root", 0, 0, 10, 8);
    kbit_button(ui, "btn_before", "Before", KBIT_BTN_NORMAL);
    kbit_scroll_list_begin(ui, "big_list", &s->list, s->item_count, 24, 140);
    for (int i = s->list.visible_first; i < s->list.visible_last; i++) {
        char id[32], lbl[32];
        snprintf(id, sizeof(id), "r_%d", i);
        snprintf(lbl, sizeof(lbl), "Item %d", i);
        kbit_scroll_list_item(ui, &s->list, i, id, lbl, NULL, NULL, NULL);
    }
    kbit_scroll_list_end(ui, &s->list);
    kbit_button(ui, "btn_after", "After", KBIT_BTN_NORMAL);
    kbit_vbox_end(ui);
}

static void test_scroll_list_overflow_and_tab_focus(void) {
    kbit_test_t t;
    assert(kbit_test_init(&t, 420, 300, 1));
    scroll_scene_t s;
    memset(&s, 0, sizeof(s));
    s.item_count = 100000000; /* 100M * 24 > INT_MAX: must not UB-overflow */
    s.list.selected_idx = -1;

    kbit_test_frame(&t, draw_scroll_scene, &s);

    /* Tab cycles: btn_before -> big_list -> btn_after (skipping individual list rows) */
    kbit_test_key(&t, KBIT_KEY_TAB, 0, draw_scroll_scene, &s);
    assert(strcmp(kbit_ui_focused_id(&t.ui), "btn_before") == 0);
    kbit_test_key(&t, KBIT_KEY_TAB, 0, draw_scroll_scene, &s);
    assert(strcmp(kbit_ui_focused_id(&t.ui), "big_list") == 0);

    /* UP when selected_idx == -1 selects last item without int overflow */
    kbit_test_key(&t, KBIT_KEY_UP, 0, draw_scroll_scene, &s);
    assert(s.list.selected_idx == s.item_count - 1);
    assert(s.list.scroll_px >= 0);

    /* HOME jumps cleanly back to 0 */
    kbit_test_key(&t, KBIT_KEY_HOME, 0, draw_scroll_scene, &s);
    assert(s.list.selected_idx == 0);
    assert(s.list.scroll_px == 0);

    /* DOWN moves to 1, next Tab moves directly to btn_after */
    kbit_test_key(&t, KBIT_KEY_DOWN, 0, draw_scroll_scene, &s);
    assert(s.list.selected_idx == 1);
    kbit_test_key(&t, KBIT_KEY_TAB, 0, draw_scroll_scene, &s);
    assert(strcmp(kbit_ui_focused_id(&t.ui), "btn_after") == 0);

    /* Empty list click focuses big_list */
    s.item_count = 0;
    kbit_test_frame(&t, draw_scroll_scene, &s);
    assert(kbit_test_click(&t, "big_list", draw_scroll_scene, &s));
    assert(strcmp(kbit_ui_focused_id(&t.ui), "big_list") == 0);

    kbit_test_free(&t);
}

typedef struct {
    int bg_clicks;
    int kv_clicks;
    int sel_idx;
    bool modal_open;
    int modal_clicks;
} ergo_scene_t;

static void draw_ergo_scene(kbit_ui_t *ui, void *ud) {
    ergo_scene_t *s = ud;
    kbit_topbar_begin(ui, "top", 34);
    kbit_label(ui, "brand", "Ergo", ui->theme.accent);
    kbit_spacer_flex(ui, kbit_measure_button_w(ui, "Open"));
    if (kbit_button(ui, "btn_open", "Open", KBIT_BTN_PRIMARY)) s->modal_open = true;
    kbit_topbar_end(ui);

    kbit_body_begin(ui, "body", 26, 12, 8);
    kbit_label_centered(ui, "hdr", "Centered Heading", ui->theme.text_sec);
    kbit_row_begin(ui, "r1", 28, 8);
    if (kbit_button(ui, "btn_bg", "Background", KBIT_BTN_NORMAL)) s->bg_clicks++;
    kbit_spacer_flex(ui, kbit_measure_badge_w(ui, "OK"));
    kbit_badge(ui, "bdg_ok", "OK", ui->theme.green, ui->theme.green_bg, ui->theme.green_bdr, false);
    kbit_row_end(ui);

    static const char *const modes[] = { "Fast", "Balanced", "Strict" };
    kbit_select(ui, "sel_mode", "Mode", modes, 3, &s->sel_idx);
    if (kbit_kv_row(ui, "kv_dir", "Output Dir", "/tmp/out", ui->theme.text_pri, true)) {
        s->kv_clicks++;
    }
    kbit_body_end(ui);

    kbit_statusbar_begin(ui, "sb", 26);
    kbit_label(ui, "sb_lbl", "Ready", ui->theme.text_sec);
    kbit_statusbar_end(ui);

    if (s->modal_open) {
        kbit_modal_begin(ui, "dlg", "Confirm", 300, 150);
        kbit_label(ui, "dlg_txt", "Proceed with action?", ui->theme.text_pri);
        kbit_row_begin(ui, "dlg_row", 28, 8);
        kbit_spacer_flex(ui, kbit_measure_button_w(ui, "Accept"));
        if (kbit_button(ui, "btn_accept", "Accept", KBIT_BTN_PRIMARY)) {
            s->modal_clicks++;
            s->modal_open = false;
        }
        kbit_row_end(ui);
        kbit_modal_end(ui);
    }
}

static void test_ergonomics_modal_and_hidpi_resize(void) {
    kbit_test_t t;
    assert(kbit_test_init(&t, 640, 400, 1));
    ergo_scene_t s;
    memset(&s, 0, sizeof(s));
    kbit_test_frame(&t, draw_ergo_scene, &s);

    /* Clean layout at 1x */
    kbit_lint_issue_t issues[16];
    assert(kbit_test_lint(&t.ui, issues, 16) == 0);

    /* Verify right-aligned button is near right edge */
    const kbit_node_t *b_open = kbit_test_find(&t, "btn_open");
    assert(b_open != NULL && b_open->rect.x > 500);

    /* Select cycling via click and Left arrow */
    assert(kbit_test_click(&t, "sel_mode", draw_ergo_scene, &s));
    assert(s.sel_idx == 1);
    kbit_test_key(&t, KBIT_KEY_LEFT, 0, draw_ergo_scene, &s);
    assert(s.sel_idx == 0);

    /* Clickable KV row */
    assert(kbit_test_click(&t, "kv_dir", draw_ergo_scene, &s));
    assert(s.kv_clicks == 1);

    /* Open modal, verify layer-aware lint == 0 */
    assert(kbit_test_click(&t, "btn_open", draw_ergo_scene, &s));
    assert(s.modal_open == true);
    assert(kbit_test_lint(&t.ui, issues, 16) == 0);

    /* Clicking background button while modal is open must be blocked */
    int bg_before = s.bg_clicks;
    assert(kbit_test_click(&t, "btn_bg", draw_ergo_scene, &s));
    assert(s.bg_clicks == bg_before);

    /* Clicking modal button works and dismisses modal */
    assert(kbit_test_click(&t, "btn_accept", draw_ergo_scene, &s));
    assert(s.modal_clicks == 1 && s.modal_open == false);

    /* Resize to 2x HiDPI and verify 0 lint issues */
    assert(kbit_test_resize(&t, 1280, 800, 2));
    kbit_test_frame(&t, draw_ergo_scene, &s);
    assert(kbit_test_lint(&t.ui, issues, 16) == 0);

    kbit_test_free(&t);
}

/* ---- 4. Picker URI Decoder ---- */

static void test_picker_uri_decode(void) {
    char out[256];
    assert(kbit_picker_decode_uri("file:///home/user/My%20Videos/", out, sizeof(out)));
    assert(strcmp(out, "/home/user/My Videos") == 0);
    assert(kbit_picker_decode_uri("file://localhost/tmp/test%2B1.png\n", out, sizeof(out)));
    assert(strcmp(out, "/tmp/test+1.png") == 0);
    assert(!kbit_picker_decode_uri("-", out, sizeof(out)));
    assert(!kbit_picker_decode_uri("file:///tmp/bad%00name", out, sizeof(out)));
    assert(!kbit_picker_decode_uri("   ", out, sizeof(out)));
}

/* ---- 5. IPC Server + Client ---- */

static void on_ipc_line(const char *line, void *ud) {
    char *dst = ud;
    snprintf(dst, 256, "%s", line);
}

static void test_ipc_roundtrip(void) {
    char spath[128];
    snprintf(spath, sizeof(spath), "/tmp/kbit-test-ipc-%d.sock", (int)getpid());
    kbit_ipc_server_t srv;
    assert(kbit_ipc_server_init(&srv, spath));

    struct stat st;
    assert(stat(spath, &st) == 0);
    assert((st.st_mode & 0777) == 0600);

    assert(kbit_ipc_send_line(spath, "PING hello world", 16));
    kbit_ipc_server_accept(&srv);
    char received[256] = "";
    for (int i = 0; i < KBIT_IPC_MAX_CLIENTS; i++) {
        if (srv.clients[i].fd >= 0) {
            kbit_ipc_server_read_client(&srv, i, on_ipc_line, received);
        }
    }
    assert(strcmp(received, "PING hello world") == 0);
    kbit_ipc_server_close(&srv);
    assert(stat(spath, &st) != 0);
}

/* ---- 6. Subprocess Spawn, Read & Kill ---- */

static void test_proc_spawn_and_kill(void) {
    kbit_proc_t p;
    char *argv_echo[] = { "/bin/echo", "kbit-proc-ok", NULL };
    assert(kbit_proc_spawn(&p, argv_echo, true, NULL));
    char buf[128] = "";
    size_t got = 0;
    for (int iter = 0; iter < 50 && p.pipe_fd >= 0; iter++) {
        ssize_t n = kbit_proc_read(&p, buf + got, sizeof(buf) - 1 - got);
        if (n > 0) {
            got += (size_t)n;
            buf[got] = '\0';
        } else if (n == 0) {
            break;
        } else {
            usleep(2000);
        }
    }
    assert(strstr(buf, "kbit-proc-ok") != NULL);
    kbit_proc_kill(&p, 50);
    assert(p.exited);

    /* Spawn long-lived sleep and ensure clean group kill leaves no zombie */
    char *argv_sleep[] = { "/bin/sleep", "30", NULL };
    assert(kbit_proc_spawn(&p, argv_sleep, true, NULL));
    assert(p.pid > 0);
    kbit_proc_kill(&p, 30);
    assert(p.exited && p.pid < 0 && p.pipe_fd < 0);
}

/* ---- 7. v0.3 Font, Selection, Text View, Scroll, Table, Layout, Widgets, Overlays & Input ---- */

static void test_font_metrics_and_wrap(void) {
    /* UTF-8 byte<->x mapping and midpoint snapping */
    const char *s = "A\xC2\xB7\xE2\x9C\x93Z"; /* bytes: A(0), ·(1..2), ✓(3..5), Z(6), end(7) */
    assert(kbit_font_x_for_byte(s, 0, 1) == 0);
    assert(kbit_font_x_for_byte(s, 1, 1) == KBIT_FONT_W);
    assert(kbit_font_x_for_byte(s, 3, 1) == 2 * KBIT_FONT_W);
    assert(kbit_font_x_for_byte(s, 6, 1) == 3 * KBIT_FONT_W);
    assert(kbit_font_x_for_byte(s, 7, 1) == 4 * KBIT_FONT_W);
    assert(kbit_font_x_for_byte(s, 99, 2) == 4 * KBIT_FONT_W * 2);
    assert(kbit_font_x_for_byte(s, -5, 1) == 0);

    /* Midpoint snapping at scale=2 (16px per glyph) */
    assert(kbit_font_byte_for_x(s, -10, 2) == 0);
    assert(kbit_font_byte_for_x(s, 7, 2) == 0);
    assert(kbit_font_byte_for_x(s, 9, 2) == 1);   /* past mid of 'A' -> '·' at byte 1 */
    assert(kbit_font_byte_for_x(s, 25, 2) == 3);  /* past mid of '·' -> '✓' at byte 3 */
    assert(kbit_font_byte_for_x(s, 41, 2) == 6);  /* past mid of '✓' -> 'Z' at byte 6 */
    assert(kbit_font_byte_for_x(s, 200, 2) == 7);

    /* Wrap: hard line breaks (\n and \r\n) */
    const char *hard = "hi\r\n\nthere";
    size_t off = 0, llen = 0;
    assert(kbit_font_wrap_next(hard, strlen(hard), 200, 1, &off, &llen));
    assert(llen == 2 && strncmp(hard, "hi", llen) == 0);
    size_t start1 = off;
    assert(kbit_font_wrap_next(hard, strlen(hard), 200, 1, &off, &llen));
    assert(llen == 0 && start1 == 4);
    size_t start2 = off;
    assert(kbit_font_wrap_next(hard, strlen(hard), 200, 1, &off, &llen));
    assert(llen == 5 && strncmp(hard + start2, "there", llen) == 0);
    assert(!kbit_font_wrap_next(hard, strlen(hard), 200, 1, &off, &llen));

    /* Wrap: word break + long URL char-break fallback */
    const char *url = "go https://example.com/averylongpath";
    off = 0;
    int max_w = 10 * KBIT_FONT_W;
    int lines = 0;
    while (off < strlen(url)) {
        size_t before = off;
        assert(kbit_font_wrap_next(url, strlen(url), max_w, 1, &off, &llen));
        assert(off > before);
        assert(llen <= 10);
        lines++;
        assert(lines < 16);
    }
    assert(lines >= 4);

    /* Wrap: narrow max_w < glyph_w still makes strict forward progress over UTF-8 */
    const char *u = "\xE2\x9C\x93\xC2\xB7!";
    off = 0;
    int steps = 0;
    while (kbit_font_wrap_next(u, strlen(u), 1, 1, &off, &llen)) {
        assert(llen >= 1);
        steps++;
        assert(steps <= 6);
    }
    assert(steps == 3);
}

typedef struct {
    char buf[128];
    char pw[64];
    bool submitted;
    const char *lbl;
    const char *view_txt;
    int view_scroll;
} text_v3_t;

static void draw_text_v3(kbit_ui_t *ui, void *ud) {
    text_v3_t *s = ud;
    kbit_vbox_begin(ui, "root", 0, 0, 10, 8);
    kbit_text_input_opts_t opts = {
        .placeholder = "filename",
        .locked_suffix = ".png",
        .out_submitted = &s->submitted,
    };
    kbit_text_input_ex(ui, "inp_suf", s->buf, sizeof(s->buf), 160, &opts);

    kbit_text_input_opts_t pw_opts = {
        .placeholder = "password",
        .password = true,
    };
    kbit_text_input_ex(ui, "inp_pw", s->pw, sizeof(s->pw), 160, &pw_opts);

    kbit_label_selectable(ui, "sel_lbl", s->lbl, ui->theme.text_pri);
    kbit_text_view(ui, "tview", s->view_txt, 80, &s->view_scroll);
    kbit_vbox_end(ui);
}

static void test_text_input_ex_label_and_view(void) {
    kbit_test_t t;
    assert(kbit_test_init(&t, 420, 320, 1));
    mock_clip_t clip, prim;
    memset(&clip, 0, sizeof(clip));
    memset(&prim, 0, sizeof(prim));
    kbit_ui_set_clipboard(&t.ui, mock_clip_read, mock_clip_write, &clip);
    kbit_ui_set_primary_cb(&t.ui, mock_clip_read, mock_clip_write, &prim);

    text_v3_t s;
    memset(&s, 0, sizeof(s));
    s.lbl = "hello world token";
    s.view_txt =
        "Line one has several words that should wrap nicely.\n"
        "Line two is another line for selection.\n"
        "Line three keeps scrolling.\n"
        "Line four keeps scrolling.\n"
        "Line five keeps scrolling.\n"
        "Line six keeps scrolling.\n"
        "Line seven at the end.\n";
    kbit_test_frame(&t, draw_text_v3, &s);

    /* Focus inp_suf and type a long string that scrolls horizontally */
    assert(kbit_test_click(&t, "inp_suf", draw_text_v3, &s));
    kbit_test_type(&t, "0123456789abcdefghijklmnopqrstuvwxyz", draw_text_v3, &s);
    assert(strcmp(s.buf, "0123456789abcdefghijklmnopqrstuvwxyz") == 0);
    assert(t.ui.text_scroll_x > 0);

    /* Ctrl+C with empty selection copies full buffer (compat behavior) */
    kbit_test_key(&t, 'c', KBIT_MOD_CTRL, draw_text_v3, &s);
    assert(strcmp(clip.clip, s.buf) == 0);

    /* Select last 3 chars via Shift+Left and verify Ctrl+C copies slice only */
    kbit_test_key(&t, KBIT_KEY_LEFT, KBIT_MOD_SHIFT, draw_text_v3, &s);
    kbit_test_key(&t, KBIT_KEY_LEFT, KBIT_MOD_SHIFT, draw_text_v3, &s);
    kbit_test_key(&t, KBIT_KEY_LEFT, KBIT_MOD_SHIFT, draw_text_v3, &s);
    kbit_test_key(&t, 'c', KBIT_MOD_CTRL, draw_text_v3, &s);
    assert(strcmp(clip.clip, "xyz") == 0);

    /* Ctrl+X cuts selection */
    kbit_test_key(&t, 'x', KBIT_MOD_CTRL, draw_text_v3, &s);
    assert(strcmp(clip.clip, "xyz") == 0);
    assert(strcmp(s.buf, "0123456789abcdefghijklmnopqrstuvw") == 0);

    /* Ctrl+U clears, middle-click pastes primary */
    kbit_test_key(&t, 'u', KBIT_MOD_CTRL, draw_text_v3, &s);
    assert(strcmp(s.buf, "") == 0);
    snprintf(prim.clip, sizeof(prim.clip), "shot");
    const kbit_node_t *inp = kbit_test_find(&t, "inp_suf");
    assert(inp != NULL);
    kbit_test_mclick_xy(&t, inp->rect.x + 12, inp->rect.y + inp->rect.h / 2, draw_text_v3, &s);
    assert(strcmp(s.buf, "shot") == 0);

    /* Double-click selects word, Ctrl+W/drag-select, triple-click selects all */
    kbit_test_type(&t, " two", draw_text_v3, &s);
    assert(strcmp(s.buf, "shot two") == 0);
    kbit_test_dblclick_xy(&t, inp->rect.x + 8 + 1 * KBIT_FONT_W,
                          inp->rect.y + inp->rect.h / 2, draw_text_v3, &s);
    kbit_test_key(&t, 'c', KBIT_MOD_CTRL, draw_text_v3, &s);
    assert(strcmp(clip.clip, "shot") == 0);

    kbit_test_tripleclick_xy(&t, inp->rect.x + 8 + 1 * KBIT_FONT_W,
                             inp->rect.y + inp->rect.h / 2, draw_text_v3, &s);
    kbit_test_key(&t, 'c', KBIT_MOD_CTRL, draw_text_v3, &s);
    assert(strcmp(clip.clip, "shot two") == 0);

    /* Drag-to-select pixel slice ("hot ") */
    kbit_test_drag_xy(&t, inp->rect.x + 8 + 1 * KBIT_FONT_W, inp->rect.y + inp->rect.h / 2,
                      inp->rect.x + 8 + 5 * KBIT_FONT_W, inp->rect.y + inp->rect.h / 2,
                      4, draw_text_v3, &s);
    kbit_test_key(&t, 'c', KBIT_MOD_CTRL, draw_text_v3, &s);
    assert(strcmp(clip.clip, "hot ") == 0);

    /* Password masking: node value and Ctrl+C/Ctrl+X suppressed */
    assert(kbit_test_click(&t, "inp_pw", draw_text_v3, &s));
    kbit_test_type(&t, "secret", draw_text_v3, &s);
    assert(strcmp(s.pw, "secret") == 0);
    const kbit_node_t *pw_node = kbit_test_find(&t, "inp_pw");
    assert(pw_node != NULL && strstr(pw_node->value, "secret") == NULL);
    snprintf(clip.clip, sizeof(clip.clip), "UNCHANGED");
    kbit_test_key(&t, 'a', KBIT_MOD_CTRL, draw_text_v3, &s);
    kbit_test_key(&t, 'c', KBIT_MOD_CTRL, draw_text_v3, &s);
    assert(strcmp(clip.clip, "UNCHANGED") == 0);
    kbit_test_key(&t, 'x', KBIT_MOD_CTRL, draw_text_v3, &s);
    assert(strcmp(clip.clip, "UNCHANGED") == 0 && strcmp(s.pw, "secret") == 0);

    /* Selectable label: dblclick word -> primary + Ctrl+C, tripleclick -> full, drag -> slice */
    const kbit_node_t *lbl = kbit_test_find(&t, "sel_lbl");
    assert(lbl != NULL);
    kbit_test_dblclick_xy(&t, lbl->rect.x + 7 * KBIT_FONT_W,
                          lbl->rect.y + lbl->rect.h / 2, draw_text_v3, &s);
    assert(strcmp(prim.clip, "world") == 0);
    kbit_test_key(&t, 'c', KBIT_MOD_CTRL, draw_text_v3, &s);
    assert(strcmp(clip.clip, "world") == 0);

    kbit_test_tripleclick_xy(&t, lbl->rect.x + 2 * KBIT_FONT_W,
                             lbl->rect.y + lbl->rect.h / 2, draw_text_v3, &s);
    kbit_test_key(&t, 'c', KBIT_MOD_CTRL, draw_text_v3, &s);
    assert(strcmp(clip.clip, "hello world token") == 0);

    kbit_test_drag_xy(&t, lbl->rect.x + 0, lbl->rect.y + lbl->rect.h / 2,
                      lbl->rect.x + 5 * KBIT_FONT_W, lbl->rect.y + lbl->rect.h / 2,
                      4, draw_text_v3, &s);
    kbit_test_key(&t, 'c', KBIT_MOD_CTRL, draw_text_v3, &s);
    assert(strcmp(clip.clip, "hello") == 0);

    /* Text view: cross-line drag-select, Ctrl+A/C preserving newlines, wheel + scrollbar drag/track */
    const kbit_node_t *tv = kbit_test_find(&t, "tview");
    assert(tv != NULL);
    kbit_test_drag_xy(&t, tv->rect.x + 6, tv->rect.y + 8,
                      tv->rect.x + 120, tv->rect.y + 60, 6, draw_text_v3, &s);
    kbit_test_key(&t, 'c', KBIT_MOD_CTRL, draw_text_v3, &s);
    assert(strstr(clip.clip, "Line") != NULL);
    assert(strchr(clip.clip, '\n') != NULL);

    kbit_test_key(&t, 'a', KBIT_MOD_CTRL, draw_text_v3, &s);
    kbit_test_key(&t, 'c', KBIT_MOD_CTRL, draw_text_v3, &s);
    assert(strcmp(clip.clip, s.view_txt) == 0);

    assert(s.view_scroll == 0);
    assert(kbit_test_scroll(&t, "tview", 1.0, draw_text_v3, &s));
    assert(s.view_scroll > 0);
    int after_wheel = s.view_scroll;

    /* Track click near bottom of text_view scrollbar jumps downward */
    int sb_x = tv->rect.x + tv->rect.w - 3;
    kbit_test_click_xy(&t, sb_x, tv->rect.y + tv->rect.h - 10, draw_text_v3, &s);
    assert(s.view_scroll > after_wheel);

    /* Drag scrollbar thumb back up to top */
    kbit_test_drag_xy(&t, sb_x, tv->rect.y + tv->rect.h - 12,
                      sb_x, tv->rect.y + 6, 6, draw_text_v3, &s);
    assert(s.view_scroll < after_wheel);

    kbit_test_free(&t);
}

typedef struct {
    kbit_scroll_state_t list;
    kbit_table_col_t cols[3];
    kbit_table_sort_t sort;
    int table_scroll;
    int selected_row;
    float split_ratio;
    int canvas_clicks;
    int canvas_rclicks;
    int canvas_dclicks;
    int canvas_last_dx;
    int canvas_last_dy;
    int canvas_lx, canvas_ly;
    double canvas_sx, canvas_sy;
} scroll_table_layout_t;

static void draw_scroll_table_layout(kbit_ui_t *ui, void *ud) {
    scroll_table_layout_t *s = ud;
    kbit_split_begin_drag(ui, "sp", false, &s->split_ratio, 0.25f, 0.75f, 8);

    kbit_vbox_begin(ui, "left", 0, 0, 6, 6);
    kbit_scroll_list_begin(ui, "sl", &s->list, 40, 20, 100);
    kbit_scroll_section(ui, "GROUP A");
    for (int i = s->list.visible_first; i < s->list.visible_last; i++) {
        char id[24], lbl[24];
        snprintf(id, sizeof(id), "li_%d", i);
        snprintf(lbl, sizeof(lbl), "Row %d", i);
        kbit_scroll_list_item(ui, &s->list, i, id, lbl, NULL, NULL, NULL);
    }
    kbit_scroll_list_end(ui, &s->list);

    kbit_table_t tbl;
    if (kbit_table_begin(ui, "tbl", &tbl, s->cols, 3, &s->table_scroll,
                         30 * 22, &s->sort, 110)) {
        for (int r = 0; r < 30; r++) {
            bool clk = false;
            if (kbit_table_row_begin(ui, &tbl, r, 22, r == s->selected_row, &clk)) {
                kbit_rect_t c0 = kbit_table_cell(ui, &tbl, 0);
                kbit_rect_t c1 = kbit_table_cell(ui, &tbl, 1);
                char b0[16], b1[16];
                snprintf(b0, sizeof(b0), "N%d", r);
                snprintf(b1, sizeof(b1), "%d", r * 10);
                kbit_draw_text_clipped(&ui->canvas, c0.x, c0.y + 3, c0.w, b0, ui->theme.text_pri);
                kbit_draw_text_clipped(&ui->canvas, c1.x, c1.y + 3, c1.w, b1, ui->theme.text_sec);
                if (clk) s->selected_row = r;
                kbit_table_row_end(ui, &tbl);
            }
        }
        kbit_table_end(ui, &tbl);
    }
    kbit_vbox_end(ui);

    kbit_split_next(ui);

    kbit_vbox_begin(ui, "right", 0, 0, 6, 6);
    kbit_grid_t g;
    kbit_grid_begin(ui, "grd", &g, 3, 4, 24);
    kbit_rect_t g0 = kbit_grid_cell(ui, &g, 1);
    kbit_rect_t g1 = kbit_grid_cell(ui, &g, 2);
    kbit_rect_t g2 = kbit_grid_cell(ui, &g, 2);
    kbit_rect_t g3 = kbit_grid_cell(ui, &g, 2); /* must wrap to next row */
    assert(g0.y == g1.y && g1.w > g0.w);
    assert(g2.y == g0.y + 28);
    assert(g3.y == g2.y + 28);
    kbit_grid_end(ui, &g);

    kbit_canvas_state_t cs;
    if (kbit_canvas_begin(ui, "cv", 0, 0, &cs)) {
        kbit_draw_rect(&ui->canvas, (kbit_rect_t){ cs.rect.x - 10, cs.rect.y - 10, 500, 500 },
                       ui->theme.sub_bg);
        if (cs.clicked) s->canvas_clicks++;
        if (cs.right_clicked) s->canvas_rclicks++;
        if (cs.double_clicked) s->canvas_dclicks++;
        if (cs.dragging) {
            s->canvas_last_dx = cs.drag_dx;
            s->canvas_last_dy = cs.drag_dy;
        }
        s->canvas_lx = cs.local_mx;
        s->canvas_ly = cs.local_my;
        if (cs.scroll_x != 0.0 || cs.scroll_y != 0.0) {
            s->canvas_sx = cs.scroll_x;
            s->canvas_sy = cs.scroll_y;
        }
        kbit_canvas_end(ui);
    }
    kbit_vbox_end(ui);
    kbit_split_end(ui);
}

static void test_scroll_table_split_grid_canvas(void) {
    kbit_test_t t;
    assert(kbit_test_init(&t, 640, 320, 1));
    scroll_table_layout_t s;
    memset(&s, 0, sizeof(s));
    s.split_ratio = 0.5f;
    s.selected_row = -1;
    s.cols[0] = (kbit_table_col_t){ "Name", 100.0f, 60.0f, true, true };
    s.cols[1] = (kbit_table_col_t){ "Size", 80.0f, 40.0f, true, true };
    s.cols[2] = (kbit_table_col_t){ "Note", 0.0f, 40.0f, false, false };

    kbit_test_frame(&t, draw_scroll_table_layout, &s);

    /* Scroll list: fractional wheel moves smoothly */
    assert(kbit_test_scroll(&t, "sl", 0.05, draw_scroll_table_layout, &s));
    assert(s.list.scroll_px >= 1 && s.list.scroll_px < 20);
    int after_frac = s.list.scroll_px;

    /* Scroll list: track click near bottom jumps down */
    const kbit_node_t *sl = kbit_test_find(&t, "sl");
    assert(sl != NULL);
    int sb_x = sl->rect.x + sl->rect.w - 3;
    kbit_test_click_xy(&t, sb_x, sl->rect.y + sl->rect.h - 8, draw_scroll_table_layout, &s);
    assert(s.list.scroll_px > after_frac);
    int after_track = s.list.scroll_px;

    /* Scroll list: thumb drag up reduces scroll */
    kbit_test_drag_xy(&t, sb_x, sl->rect.y + 18, sb_x, sl->rect.y + 4, 4,
                      draw_scroll_table_layout, &s);
    assert(s.list.scroll_px <= after_track);

    /* Table: sort toggle */
    const kbit_node_t *tbl = kbit_test_find(&t, "tbl");
    assert(tbl != NULL);
    kbit_test_click_xy(&t, tbl->rect.x + 30, tbl->rect.y + 10, draw_scroll_table_layout, &s);
    assert(s.sort.sort_col == 0 && s.sort.sort_desc == true);
    kbit_test_click_xy(&t, tbl->rect.x + 130, tbl->rect.y + 10, draw_scroll_table_layout, &s);
    assert(s.sort.sort_col == 1 && s.sort.sort_desc == false);

    /* Table: col divider drag resize + min_width clamp */
    int div_x = tbl->rect.x + 100;
    kbit_test_drag_xy(&t, div_x, tbl->rect.y + 10, div_x + 40, tbl->rect.y + 10, 4,
                      draw_scroll_table_layout, &s);
    assert(s.cols[0].width > 130.0f);
    kbit_test_drag_xy(&t, tbl->rect.x + (int)s.cols[0].width, tbl->rect.y + 10,
                      tbl->rect.x + 5, tbl->rect.y + 10, 4, draw_scroll_table_layout, &s);
    assert(s.cols[0].width >= 60.0f);

    /* Table: row selection */
    kbit_test_click_xy(&t, tbl->rect.x + 30, tbl->rect.y + 34, draw_scroll_table_layout, &s);
    assert(s.selected_row == 0);
    kbit_test_click_xy(&t, tbl->rect.x + 30, tbl->rect.y + 56, draw_scroll_table_layout, &s);
    assert(s.selected_row == 1);

    /* Draggable split: drag, clamp at max_frac, double-click reset to 0.5 */
    const kbit_node_t *sh = kbit_test_find(&t, "sp_split");
    assert(sh != NULL && sh->kind == KBIT_W_SPLIT_HANDLE);
    kbit_test_drag_xy(&t, sh->rect.x + sh->rect.w / 2, sh->rect.y + 40,
                      620, sh->rect.y + 40, 4, draw_scroll_table_layout, &s);
    assert(fabsf(s.split_ratio - 0.75f) < 0.01f);
    sh = kbit_test_find(&t, "sp_split");
    kbit_test_dblclick_xy(&t, sh->rect.x + sh->rect.w / 2, sh->rect.y + 40,
                          draw_scroll_table_layout, &s);
    assert(fabsf(s.split_ratio - 0.5f) < 0.01f);

    /* Canvas: local coords, drag capture outside bounds, rclick, dblclick, h/v scroll */
    const kbit_node_t *cv = kbit_test_find(&t, "cv");
    assert(cv != NULL);
    /* Verify clip prevented drawing left of canvas rect */
    assert((t.px[cv->rect.y * t.w + (cv->rect.x - 1)] & 0xFFFFFFu) != t.ui.theme.sub_bg);

    int cx = cv->rect.x + 20, cy = cv->rect.y + 20;
    kbit_test_drag_xy(&t, cx, cy, cx + 60, cy + 40, 4, draw_scroll_table_layout, &s);
    assert(s.canvas_last_dx == 60 && s.canvas_last_dy == 40);
    assert(s.canvas_lx == 80 && s.canvas_ly == 60);

    kbit_test_rclick_xy(&t, cx, cy, draw_scroll_table_layout, &s);
    assert(s.canvas_rclicks == 1);
    kbit_test_dblclick_xy(&t, cx, cy, draw_scroll_table_layout, &s);
    assert(s.canvas_dclicks == 1);
    assert(kbit_test_hscroll(&t, "cv", 1.5, -2.0, draw_scroll_table_layout, &s));
    assert(fabs(s.canvas_sx - 1.5) < 1e-6 && fabs(s.canvas_sy - (-2.0)) < 1e-6);

    kbit_test_free(&t);
}

typedef struct {
    int step_val;
    bool chip_sel;
    bool chip_removed;
    bool acc_open;
    int bg_clicks;
    bool pop_open;
    int pop_clicks;
    bool menu_open;
    int menu_ax, menu_ay;
    int menu_action;
    bool dd_open;
    int dd_idx;
} widgets_overlays_t;

static void draw_widgets_overlays(kbit_ui_t *ui, void *ud) {
    widgets_overlays_t *s = ud;
    kbit_vbox_begin(ui, "root", 0, 0, 12, 8);
    kbit_stepper_i(ui, "stp", "Workers", &s->step_val, 1, 5, 1);

    kbit_row_begin(ui, "chip_row", 24, 8);
    bool rem = false;
    if (kbit_chip(ui, "chp", "Tag", s->chip_sel, true, &rem)) {
        s->chip_sel = !s->chip_sel;
    }
    if (rem) s->chip_removed = true;
    if (kbit_button(ui, "btn_bg", "Behind", KBIT_BTN_NORMAL)) s->bg_clicks++;
    const kbit_node_t *bg = kbit_ui_find_node(ui, "btn_bg");
    kbit_rect_t bg_r = bg ? bg->rect : (kbit_rect_t){ 0, 0, 0, 0 };
    if (kbit_button(ui, "btn_pop", "Pop", KBIT_BTN_PRIMARY)) s->pop_open = !s->pop_open;
    const kbit_node_t *bp = kbit_ui_find_node(ui, "btn_pop");
    kbit_rect_t bp_r = bp ? bp->rect : (kbit_rect_t){ 0, 0, 0, 0 };
    kbit_row_end(ui);

    if (kbit_accordion_begin(ui, "acc", "Details", &s->acc_open)) {
        kbit_label(ui, "acc_lbl", "Inside accordion", ui->theme.text_sec);
        kbit_accordion_end(ui);
    }

    static const char *const dd_opts[] = { "Alpha", "Beta", "Gamma" };
    kbit_dropdown(ui, "dd", "Pick", dd_opts, 3, &s->dd_idx, &s->dd_open);
    kbit_vbox_end(ui);

    if (kbit_popover_begin(ui, "pop", bp_r, 180, 70, &s->pop_open)) {
        if (kbit_button(ui, "btn_pop_ok", "PopOK", KBIT_BTN_PRIMARY)) s->pop_clicks++;
        kbit_popover_end(ui);
    }

    if (kbit_context_menu_begin(ui, "ctx", &s->menu_open, &s->menu_ax, &s->menu_ay, 140)) {
        if (kbit_context_menu_item(ui, "Copy", "Ctrl+C", false)) s->menu_action = 1;
        kbit_context_menu_sep(ui);
        if (kbit_context_menu_item(ui, "Disabled", "", true)) s->menu_action = 2;
        if (kbit_context_menu_item(ui, "Delete", "Del", false)) s->menu_action = 3;
        kbit_context_menu_end(ui);
    }

    kbit_tooltip(ui, bg_r, "Helpful tip");
}

static void test_widgets_and_overlays(void) {
    kbit_test_t t;
    assert(kbit_test_init(&t, 500, 360, 1));
    widgets_overlays_t s;
    memset(&s, 0, sizeof(s));
    s.step_val = 2;
    kbit_test_frame(&t, draw_widgets_overlays, &s);

    /* Stepper click + / - and keyboard clamp */
    const kbit_node_t *stp = kbit_test_find(&t, "stp");
    assert(stp != NULL);
    kbit_test_click_xy(&t, stp->rect.x + stp->rect.w - 10, stp->rect.y + stp->rect.h / 2,
                       draw_widgets_overlays, &s);
    assert(s.step_val == 3);
    kbit_test_key(&t, KBIT_KEY_END, 0, draw_widgets_overlays, &s);
    assert(s.step_val == 5);
    kbit_test_key(&t, KBIT_KEY_HOME, 0, draw_widgets_overlays, &s);
    assert(s.step_val == 1);

    /* Chip select + remove X */
    const kbit_node_t *chp = kbit_test_find(&t, "chp");
    assert(chp != NULL);
    kbit_test_click_xy(&t, chp->rect.x + 12, chp->rect.y + chp->rect.h / 2,
                       draw_widgets_overlays, &s);
    assert(s.chip_sel == true && s.chip_removed == false);
    kbit_test_click_xy(&t, chp->rect.x + chp->rect.w - 8, chp->rect.y + chp->rect.h / 2,
                       draw_widgets_overlays, &s);
    assert(s.chip_removed == true);

    /* Accordion toggle */
    assert(kbit_test_click(&t, "acc", draw_widgets_overlays, &s));
    assert(s.acc_open == true);
    assert(kbit_test_find(&t, "acc_lbl") != NULL);
    assert(kbit_test_click(&t, "acc", draw_widgets_overlays, &s));
    assert(s.acc_open == false);

    /* Tooltip 400ms delay */
    const kbit_node_t *bg = kbit_test_find(&t, "btn_bg");
    assert(bg != NULL);
    kbit_test_move(&t, bg->rect.x + 8, bg->rect.y + 8, draw_widgets_overlays, &s);
    bool has_tt = false;
    for (int i = 0; i < t.ui.node_count; i++) {
        if (t.ui.nodes[i].kind == KBIT_W_TOOLTIP) has_tt = true;
    }
    assert(!has_tt);
    kbit_test_advance_ms(&t, 450);
    kbit_test_frame(&t, draw_widgets_overlays, &s);
    for (int i = 0; i < t.ui.node_count; i++) {
        if (t.ui.nodes[i].kind == KBIT_W_TOOLTIP) has_tt = true;
    }
    assert(has_tt);

    /* Popover open, click inside, click outside dismiss + block background */
    assert(kbit_test_click(&t, "btn_pop", draw_widgets_overlays, &s));
    assert(s.pop_open == true);
    assert(kbit_test_click(&t, "btn_pop_ok", draw_widgets_overlays, &s));
    assert(s.pop_clicks == 1);
    int bg_before = s.bg_clicks;
    assert(kbit_test_click(&t, "btn_bg", draw_widgets_overlays, &s));
    assert(s.pop_open == false && s.bg_clicks == bg_before);

    /* Popover Esc dismiss */
    assert(kbit_test_click(&t, "btn_pop", draw_widgets_overlays, &s));
    assert(s.pop_open == true);
    kbit_test_key(&t, KBIT_KEY_ESCAPE, 0, draw_widgets_overlays, &s);
    assert(s.pop_open == false);

    /* Context menu: open, keyboard nav skips separator/disabled, Esc dismiss, item click */
    s.menu_open = true;
    s.menu_ax = 120;
    s.menu_ay = 120;
    kbit_test_frame(&t, draw_widgets_overlays, &s);
    kbit_test_key(&t, KBIT_KEY_DOWN, 0, draw_widgets_overlays, &s);
    kbit_test_key(&t, KBIT_KEY_DOWN, 0, draw_widgets_overlays, &s);
    kbit_test_key(&t, KBIT_KEY_RETURN, 0, draw_widgets_overlays, &s);
    assert(s.menu_action == 3 && s.menu_open == false);

    s.menu_open = true;
    kbit_test_frame(&t, draw_widgets_overlays, &s);
    kbit_test_key(&t, KBIT_KEY_ESCAPE, 0, draw_widgets_overlays, &s);
    assert(s.menu_open == false);

    /* Dropdown: open via click, pick item with arrows + Enter, Esc dismiss */
    assert(kbit_test_click(&t, "dd", draw_widgets_overlays, &s));
    assert(s.dd_open == true);
    kbit_test_key(&t, KBIT_KEY_DOWN, 0, draw_widgets_overlays, &s);
    kbit_test_key(&t, KBIT_KEY_RETURN, 0, draw_widgets_overlays, &s);
    assert(s.dd_idx == 1 && s.dd_open == false);

    kbit_test_free(&t);
}

static void draw_input_scene(kbit_ui_t *ui, void *ud) {
    char *txt = ud;
    kbit_vbox_begin(ui, "root", 0, 0, 10, 10);
    kbit_button(ui, "b_one", "One", KBIT_BTN_NORMAL);
    kbit_text_input(ui, "inp", txt, 32, "hint", 160, NULL);
    kbit_vbox_end(ui);
}

static void test_input_dirty_leave_multiclick_shortcut(void) {
    kbit_test_t t;
    assert(kbit_test_init(&t, 400, 200, 1));
    char txt[32] = "";
    kbit_test_frame(&t, draw_input_scene, txt);

    /* mouse_move returns true on entry, false moving on empty bg, true entering button */
    assert(kbit_ui_mouse_move(&t.ui, 350, 180) == true);
    kbit_test_frame(&t, draw_input_scene, txt);
    assert(kbit_ui_mouse_move(&t.ui, 355, 182) == false);
    const kbit_node_t *b = kbit_test_find(&t, "b_one");
    assert(b != NULL);
    assert(kbit_ui_mouse_move(&t.ui, b->rect.x + 4, b->rect.y + 4) == true);
    kbit_test_frame(&t, draw_input_scene, txt);
    assert(kbit_ui_mouse_move(&t.ui, b->rect.x + 8, b->rect.y + 4) == false);

    /* mouse_leave drag safety: keeps drag state when button held, clears when released */
    kbit_ui_mouse_button_time(&t.ui, b->rect.x + 4, b->rect.y + 4, KBIT_BTN_LEFT, true, 1000);
    snprintf(t.ui.resize_id, sizeof(t.ui.resize_id), "split_x");
    kbit_ui_mouse_leave(&t.ui);
    assert(strcmp(t.ui.resize_id, "split_x") == 0);
    kbit_ui_mouse_button_time(&t.ui, b->rect.x + 4, b->rect.y + 4, KBIT_BTN_LEFT, false, 1020);
    kbit_ui_mouse_leave(&t.ui);
    assert(t.ui.resize_id[0] == '\0');

    /* Multi-click detection: 1 -> 2 -> 3 -> 1 */
    kbit_ui_mouse_button_time(&t.ui, 20, 20, KBIT_BTN_LEFT, true, 2000);
    assert(kbit_ui_click_count(&t.ui) == 1);
    kbit_ui_mouse_button_time(&t.ui, 20, 20, KBIT_BTN_LEFT, false, 2010);
    kbit_ui_mouse_button_time(&t.ui, 21, 20, KBIT_BTN_LEFT, true, 2100);
    assert(kbit_ui_click_count(&t.ui) == 2);
    kbit_ui_mouse_button_time(&t.ui, 21, 20, KBIT_BTN_LEFT, false, 2110);
    kbit_ui_mouse_button_time(&t.ui, 21, 21, KBIT_BTN_LEFT, true, 2200);
    assert(kbit_ui_click_count(&t.ui) == 3);
    kbit_ui_mouse_button_time(&t.ui, 21, 21, KBIT_BTN_LEFT, false, 2210);
    kbit_ui_mouse_button_time(&t.ui, 21, 21, KBIT_BTN_LEFT, true, 2300);
    assert(kbit_ui_click_count(&t.ui) == 1);
    kbit_ui_mouse_button_time(&t.ui, 21, 21, KBIT_BTN_LEFT, false, 2310);

    /* Shortcuts: Ctrl+S matches case-insensitively and consumes; text input protects typing */
    kbit_ui_clear_focus(&t.ui);
    kbit_ui_key(&t.ui, 'S', KBIT_MOD_CTRL, "");
    assert(kbit_ui_shortcut(&t.ui, 's', KBIT_MOD_CTRL) == true);
    assert(kbit_ui_shortcut(&t.ui, 's', KBIT_MOD_CTRL) == false);

    assert(kbit_test_click(&t, "inp", draw_input_scene, txt));
    kbit_ui_key(&t.ui, 'a', 0, "a");
    assert(kbit_ui_shortcut(&t.ui, 'a', 0) == false);
    kbit_ui_key(&t.ui, 's', KBIT_MOD_CTRL, "");
    assert(kbit_ui_shortcut(&t.ui, 's', KBIT_MOD_CTRL) == true);
    kbit_ui_key(&t.ui, 'a', KBIT_MOD_CTRL, "");
    assert(kbit_ui_shortcut(&t.ui, 'a', KBIT_MOD_CTRL) == false);

    kbit_test_free(&t);
}

typedef struct {
    bool dd_open;
    int  dd_idx;
    char text[64];
    bool menu_open;
    int  menu_ax, menu_ay;
    int  menu_action;
} overlay_z_t;

static void draw_overlay_z_scene(kbit_ui_t *ui, void *ud) {
    overlay_z_t *s = ud;
    kbit_panel_begin(ui, "p", 0, 0, 12, 8, ui->theme.panel_bg, ui->theme.hairline);

    static const char *const sorts[] = { "Newest", "Name", "Size" };
    kbit_dropdown(ui, "dd_sort", "Sort Order", sorts, 3, &s->dd_idx, &s->dd_open);

    /* Directly overlaps the open dropdown popup rect and mimics demo.c */
    kbit_text_input_opts_t iopts = {
        .placeholder = "output-name",
        .locked_suffix = ".png",
    };
    kbit_text_input_ex(ui, "txt_file", s->text, sizeof(s->text), 0, &iopts);

    /* Tooltip issued BEFORE an overlapping high-contrast panel */
    kbit_rect_t tip_target = { 20, 140, 80, 24 };
    kbit_draw_rect(&ui->canvas, tip_target, ui->theme.pill_bg);
    kbit_tooltip(ui, tip_target, "Topmost tooltip text");
    kbit_draw_rect(&ui->canvas, (kbit_rect_t){ 20, 150, 220, 60 }, 0xFF00FFu);

    /* Context menu issued BEFORE an overlapping high-contrast filled rect */
    if (kbit_context_menu_begin(ui, "ctx_z", &s->menu_open, &s->menu_ax, &s->menu_ay, 140)) {
        if (kbit_context_menu_item(ui, "Pick Me", "", false)) s->menu_action = 1;
        kbit_context_menu_end(ui);
    }
    kbit_draw_rect(&ui->canvas, (kbit_rect_t){ 260, 140, 140, 60 }, 0x00FF00u);

    kbit_panel_end(ui);
}

static void test_overlay_z_order(void) {
    kbit_test_t t;
    assert(kbit_test_init(&t, 440, 260, 1));
    overlay_z_t s;
    memset(&s, 0, sizeof(s));

    /* Closed dropdown: capture pixel inside txt_file right under dd_sort */
    kbit_test_frame(&t, draw_overlay_z_scene, &s);
    const kbit_node_t *dd = kbit_test_find(&t, "dd_sort");
    const kbit_node_t *txt = kbit_test_find(&t, "txt_file");
    assert(dd != NULL && txt != NULL);

    /* Sample locked ".png" pill interior that sits directly under dd_sort's popup */
    int sx = dd->rect.x + dd->rect.w - 16;
    int sy = txt->rect.y + txt->rect.h / 2;
    assert(sx >= txt->rect.x && sx < txt->rect.x + txt->rect.w);
    uint32_t px_closed = t.px[sy * t.w + sx] & 0xFFFFFFu;
    assert(px_closed == (t.ui.theme.pill_bg & 0xFFFFFFu) ||
           px_closed == (t.ui.theme.text_dim & 0xFFFFFFu));

    /* Open dropdown: popup must paint ON TOP of txt_file (.png pill / input box) */
    assert(kbit_test_click(&t, "dd_sort", draw_overlay_z_scene, &s));
    assert(s.dd_open == true);
    const kbit_node_t *pop = kbit_test_find(&t, "dd_sort_menu");
    assert(pop != NULL);
    /* Verify the popup genuinely overlaps txt_file */
    kbit_rect_t inter = kbit_rect_intersect(pop->rect, txt->rect);
    assert(inter.w > 0 && inter.h > 0);
    /* Sample an interior background pixel of the overlapping popup region */
    int ov_x = inter.x + inter.w - 3;
    int ov_y = inter.y + inter.h / 2;
    uint32_t px_open = t.px[ov_y * t.w + ov_x] & 0xFFFFFFu;
    assert(px_open == (t.ui.theme.panel_bg & 0xFFFFFFu) ||
           px_open == (t.ui.theme.row_sel & 0xFFFFFFu) ||
           px_open == (t.ui.theme.row_hover & 0xFFFFFFu) ||
           px_open == (t.ui.theme.pill_bdr & 0xFFFFFFu));
    /* Specifically verify input's bg/pill color did NOT bleed over the popup border/interior */
    int bdr_x = inter.x + inter.w - 1;
    assert((t.px[ov_y * t.w + bdr_x] & 0xFFFFFFu) == (t.ui.theme.pill_bdr & 0xFFFFFFu));

    /* Hovering an overlapping option sets POINTER cursor and keeps txt_file unhovered */
    int opt_y = pop->rect.y + 4 + (KBIT_FONT_H + 8) / 2;
    if (opt_y < inter.y || opt_y >= inter.y + inter.h) opt_y = inter.y + inter.h / 2;
    int opt_x = inter.x + inter.w / 2;
    kbit_test_move(&t, opt_x, opt_y, draw_overlay_z_scene, &s);
    assert(kbit_ui_cursor(&t.ui) == KBIT_CURSOR_POINTER);
    txt = kbit_test_find(&t, "txt_file");
    assert(txt != NULL && txt->hovered == false);

    /* Click the overlapping option directly over txt_file: selects option, closes, no focus steal */
    int expect_opt = (opt_y - (pop->rect.y + 4)) / (KBIT_FONT_H + 8);
    if (expect_opt < 0) expect_opt = 0;
    if (expect_opt > 2) expect_opt = 2;
    kbit_test_click_xy(&t, opt_x, opt_y, draw_overlay_z_scene, &s);
    assert(s.dd_open == false);
    assert(s.dd_idx == expect_opt);
    assert(strcmp(kbit_ui_focused_id(&t.ui), "txt_file") != 0);

    /* Tooltip issued before overlapping 0xFF00FF rect must render ON TOP after 400ms */
    kbit_test_move(&t, 30, 145, draw_overlay_z_scene, &s);
    kbit_test_advance_ms(&t, 450);
    kbit_test_frame(&t, draw_overlay_z_scene, &s);
    const kbit_node_t *tt = NULL;
    for (int i = 0; i < t.ui.node_count; i++) {
        if (t.ui.nodes[i].kind == KBIT_W_TOOLTIP) {
            tt = &t.ui.nodes[i];
            break;
        }
    }
    assert(tt != NULL);
    int tt_x = tt->rect.x + 2;
    int tt_y = tt->rect.y + tt->rect.h / 2;
    assert((t.px[tt_y * t.w + tt_x] & 0xFFFFFFu) == (t.ui.theme.panel_bg & 0xFFFFFFu));
    assert((t.px[tt_y * t.w + tt->rect.x] & 0xFFFFFFu) == (t.ui.theme.pill_bdr & 0xFFFFFFu));

    /* Context menu issued before overlapping 0x00FF00 rect must render ON TOP */
    s.menu_open = true;
    s.menu_ax = 265;
    s.menu_ay = 142;
    kbit_test_frame(&t, draw_overlay_z_scene, &s);
    const kbit_node_t *mn = kbit_test_find(&t, "ctx_z");
    assert(mn != NULL);
    assert((t.px[(mn->rect.y + 4) * t.w + (mn->rect.x + 4)] & 0xFFFFFFu) ==
           (t.ui.theme.panel_bg & 0xFFFFFFu));
    assert((t.px[(mn->rect.y + 4) * t.w + mn->rect.x] & 0xFFFFFFu) ==
           (t.ui.theme.pill_bdr & 0xFFFFFFu));

    kbit_test_free(&t);
}

/* ---- 8. v0.4 Tests: Font Backend, Styles, Images, Overflow, Anim, Overlays, DnD, IME, Undo, TextArea, ScrollArea, Table Nav ---- */

typedef struct {
    int calls;
    uint32_t last_style;
} custom_font_ud_t;

static int custom_font_line_h(void *ud, int scale) {
    (void)ud;
    return 14 * scale;
}

static int custom_font_glyph_w(void *ud, uint32_t cp, int scale) {
    (void)ud;
    if (cp == 'i' || cp == 'l' || cp == '.') return 4 * scale;
    if (cp == 'W' || cp == 'M') return 12 * scale;
    return 8 * scale;
}

static void custom_font_draw_glyph(void *ud, uint32_t *buf, int bw, int bh, int stride,
                                   int x, int y, uint32_t cp, uint32_t fg, int scale,
                                   uint32_t style) {
    custom_font_ud_t *u = ud;
    u->calls++;
    u->last_style = style;
    int gw = custom_font_glyph_w(ud, cp, scale);
    int gh = 10 * scale;
    uint32_t col = 0xFF000000u | (fg & 0xFFFFFFu);
    for (int ry = y; ry < y + gh && ry < bh; ry++) {
        if (ry < 0) continue;
        for (int rx = x; rx < x + gw - scale && rx < bw; rx++) {
            if (rx < 0) continue;
            buf[(size_t)ry * (size_t)stride + (size_t)rx] = col;
        }
    }
}

static void test_font_backend_styled_and_glyphs(void) {
    custom_font_ud_t fud = { 0, 0 };
    kbit_font_backend_t fb = {
        .line_h = custom_font_line_h,
        .glyph_w = custom_font_glyph_w,
        .draw_glyph = custom_font_draw_glyph,
        .is_mono = false,
        .ud = &fud,
    };

    kbit_font_set_backend(&fb);
    assert(kbit_font_get_backend() == &fb);
    assert(kbit_font_text_width("iWa", 1) == 4 + 12 + 8);
    assert(kbit_font_x_for_byte("iWa", 1, 1) == 4);
    assert(kbit_font_x_for_byte("iWa", 2, 1) == 16);
    assert(kbit_font_byte_for_x("iWa", 5, 1) == 1);
    assert(kbit_font_byte_for_x("iWa", 17, 1) == 2);

    size_t off = 0, llen = 0;
    const char *ws = "iWi Wa";
    assert(kbit_font_wrap_next(ws, strlen(ws), 22, 1, &off, &llen));
    assert(llen == 3); /* "iWi" = 20px fits in 22px */

    uint32_t px[128 * 40];
    memset(px, 0, sizeof(px));
    kbit_canvas_t c = kbit_canvas_make(px, 128, 40, 128, 1);
    int end_x = kbit_draw_text_styled_clipped(&c, 2, 2, 30, "WWWWWW", 0x00FF00u,
                                              KBIT_TEXT_BOLD | KBIT_TEXT_UNDERLINE);
    assert(fud.calls > 0);
    assert((fud.last_style & (KBIT_TEXT_BOLD | KBIT_TEXT_UNDERLINE)) ==
           (KBIT_TEXT_BOLD | KBIT_TEXT_UNDERLINE));
    assert(end_x <= 32);

    kbit_font_set_backend(NULL);
    assert(kbit_font_get_backend() == NULL);

    /* Built-in styled text: BOLD, ITALIC, UNDERLINE, STRIKE */
    memset(px, 0, sizeof(px));
    int norm_px = 0, bold_px = 0;
    kbit_draw_text_styled(&c, 4, 4, "H", 0xFFFFFFu, KBIT_TEXT_NORMAL);
    for (int i = 0; i < 128 * 40; i++) if (px[i] & 0xFFFFFFu) norm_px++;
    memset(px, 0, sizeof(px));
    kbit_draw_text_styled(&c, 4, 4, "H", 0xFFFFFFu, KBIT_TEXT_BOLD);
    for (int i = 0; i < 128 * 40; i++) if (px[i] & 0xFFFFFFu) bold_px++;
    assert(bold_px > norm_px);

    memset(px, 0, sizeof(px));
    kbit_draw_text_styled(&c, 4, 4, "A", 0x00FFFFu, KBIT_TEXT_ITALIC);
    int it_px = 0;
    for (int i = 0; i < 128 * 40; i++) if (px[i] & 0xFFFFFFu) it_px++;
    assert(it_px > 0);

    memset(px, 0, sizeof(px));
    kbit_draw_text_styled(&c, 4, 4, "AB", 0xFF0000u, KBIT_TEXT_UNDERLINE | KBIT_TEXT_STRIKE);
    /* Underline at y = 4 + 16 - 2 = 18; strike at y = 4 + 8 = 12 */
    assert((px[18 * 128 + 4] & 0xFFFFFFu) == 0xFF0000u);
    assert((px[18 * 128 + 19] & 0xFFFFFFu) == 0xFF0000u);
    assert((px[12 * 128 + 4] & 0xFFFFFFu) == 0xFF0000u);
    assert((px[12 * 128 + 19] & 0xFFFFFFu) == 0xFF0000u);

    /* New UTF-8 glyphs must not fall back to '?' */
    const uint8_t *qmark = kbit_font_glyph('?');
    static const uint32_t new_cps[] = {
        0x2190u, 0x2191u, 0x2192u, 0x2193u, 0x2194u,
        0x221Eu, 0x2248u, 0x2260u, 0x2264u, 0x2265u,
        0x25B2u, 0x25BCu, 0x25C0u, 0x25B6u, 0x2605u, 0x2606u,
        0x00E9u, 0x00F6u, 0x00FCu, 0x00F1u, 0x00F8u
    };
    for (size_t i = 0; i < sizeof(new_cps) / sizeof(new_cps[0]); i++) {
        const uint8_t *g = kbit_font_glyph(new_cps[i]);
        assert(g != NULL && g != qmark);
    }
}

static void test_draw_image_and_scaled(void) {
    uint32_t dst[32 * 32];
    kbit_canvas_t c = kbit_canvas_make(dst, 32, 32, 32, 1);

    /* XRGB8888 2x2 */
    uint32_t src_xrgb[4] = { 0x00FF0000u, 0x0000FF00u, 0x000000FFu, 0x00FFFFFFu };
    kbit_image_t img_x = { src_xrgb, 2, 2, 2, KBIT_IMG_XRGB8888 };
    kbit_draw_clear(&c, 0x101010u);
    kbit_draw_image(&c, 4, 4, &img_x, 255);
    assert((dst[4 * 32 + 4] & 0xFFFFFFu) == 0xFF0000u);
    assert((dst[4 * 32 + 5] & 0xFFFFFFu) == 0x00FF00u);
    assert((dst[5 * 32 + 4] & 0xFFFFFFu) == 0x0000FFu);
    assert((dst[5 * 32 + 5] & 0xFFFFFFu) == 0xFFFFFFu);

    /* alpha=0 is a no-op */
    kbit_draw_clear(&c, 0x223344u);
    kbit_draw_image(&c, 0, 0, &img_x, 0);
    assert((dst[0] & 0xFFFFFFu) == 0x223344u);

    /* ARGB8888 partial alpha + transparent pixel */
    uint32_t src_argb[2] = { 0x00FF0000u, 0x800000FFu };
    kbit_image_t img_a = { src_argb, 2, 1, 2, KBIT_IMG_ARGB8888 };
    kbit_draw_clear(&c, 0x000000u);
    kbit_draw_image(&c, 2, 2, &img_a, 255);
    assert((dst[2 * 32 + 2] & 0xFFFFFFu) == 0x000000u);
    assert((dst[2 * 32 + 3] & 0xFFu) >= 120u && (dst[2 * 32 + 3] & 0xFFu) <= 135u);

    /* RGBA8888 byte order: R=0xFF, G=0x00, B=0x20, A=0xFF -> 0xFF2000FF */
    uint32_t src_rgba[1] = { 0xFF2000FFu };
    kbit_image_t img_r = { src_rgba, 1, 1, 1, KBIT_IMG_RGBA8888 };
    kbit_draw_clear(&c, 0x000000u);
    kbit_draw_image(&c, 1, 1, &img_r, 255);
    assert((dst[1 * 32 + 1] & 0xFFFFFFu) == 0xFF0020u);

    /* Clipping check */
    kbit_draw_clear(&c, 0x000000u);
    kbit_rect_t prev = kbit_canvas_clip(&c, (kbit_rect_t){ 5, 5, 4, 4 });
    kbit_draw_image_scaled(&c, (kbit_rect_t){ 0, 0, 16, 16 }, &img_x, false, 255);
    kbit_canvas_unclip(&c, prev);
    assert((dst[4 * 32 + 5] & 0xFFFFFFu) == 0x000000u);
    assert((dst[5 * 32 + 5] & 0xFFFFFFu) == 0xFF0000u);
    assert((dst[9 * 32 + 5] & 0xFFFFFFu) == 0x000000u);

    /* Nearest vs bilinear upscale */
    kbit_draw_clear(&c, 0x000000u);
    kbit_draw_image_scaled(&c, (kbit_rect_t){ 0, 0, 8, 8 }, &img_x, false, 255);
    assert((dst[3 * 32 + 3] & 0xFFFFFFu) == 0xFF0000u); /* pure red corner quadrant */
    kbit_draw_clear(&c, 0x000000u);
    kbit_draw_image_scaled(&c, (kbit_rect_t){ 0, 0, 8, 8 }, &img_x, true, 255);
    uint32_t mid = dst[3 * 32 + 3] & 0xFFFFFFu;
    /* Bilinear blends R, G, B, W so multiple channels are non-zero */
    assert(((mid >> 16) & 0xFFu) > 0u && ((mid >> 8) & 0xFFu) > 0u && (mid & 0xFFu) > 0u);
}

static void draw_overflow_scene(kbit_ui_t *ui, void *ud) {
    (void)ud;
    for (int i = 0; i < KBIT_UI_MAX_NODES + 5; i++) {
        char id[24];
        snprintf(id, sizeof(id), "n_%d", i);
        kbit_register_custom(ui, id, "", (kbit_rect_t){ 4, 4, 10, 10 }, false, NULL, NULL);
    }
}

static void test_overflow_and_lint(void) {
    kbit_test_t t;
    assert(kbit_test_init(&t, 200, 120, 1));
    kbit_test_frame(&t, draw_overflow_scene, NULL);
    assert(kbit_ui_overflowed(&t.ui) == true);
    assert(kbit_ui_overflow_count(&t.ui) == 5);

    kbit_lint_issue_t issues[8];
    int n = kbit_test_lint(&t.ui, issues, 8);
    assert(n >= 1);
    bool found = false;
    for (int i = 0; i < n && i < 8; i++) {
        if (strstr(issues[i].id_a, "node_overflow") != NULL &&
            strstr(issues[i].detail, "5") != NULL) {
            found = true;
        }
    }
    assert(found);
    kbit_test_free(&t);
}

static void test_anim_step_and_timer(void) {
    kbit_test_t t;
    assert(kbit_test_init(&t, 120, 80, 1));
    kbit_anim_t a;
    kbit_anim_set(&a, 0.0f);
    assert(a.val == 0.0f && !a.active);

    t.ui.next_timer_ms = -1;
    t.ui.now_ms = 1000;
    assert(kbit_anim_step(&t.ui, &a, 0.0f, 200, KBIT_EASE_LINEAR) == 0.0f);
    assert(kbit_ui_next_timer_ms(&t.ui) == -1);

    /* Linear animation */
    float v0 = kbit_anim_step(&t.ui, &a, 100.0f, 200, KBIT_EASE_LINEAR);
    assert(fabsf(v0 - 0.0f) < 0.01f && a.active);
    assert(kbit_ui_next_timer_ms(&t.ui) > 0);
    t.ui.now_ms = 1100;
    t.ui.next_timer_ms = -1;
    float v1 = kbit_anim_step(&t.ui, &a, 100.0f, 200, KBIT_EASE_LINEAR);
    assert(fabsf(v1 - 50.0f) < 0.5f);
    assert(kbit_ui_next_timer_ms(&t.ui) > 0);
    t.ui.now_ms = 1200;
    t.ui.next_timer_ms = -1;
    float v2 = kbit_anim_step(&t.ui, &a, 100.0f, 200, KBIT_EASE_LINEAR);
    assert(fabsf(v2 - 100.0f) < 0.01f && !a.active);
    assert(kbit_ui_next_timer_ms(&t.ui) == -1);

    /* Out-quad eases faster early than linear */
    kbit_anim_set(&a, 0.0f);
    t.ui.now_ms = 2000;
    kbit_anim_step(&t.ui, &a, 100.0f, 200, KBIT_EASE_OUT_QUAD);
    t.ui.now_ms = 2100;
    float vq = kbit_anim_step(&t.ui, &a, 100.0f, 200, KBIT_EASE_OUT_QUAD);
    assert(vq > 70.0f && vq < 80.0f); /* 1 - 0.5^2 = 0.75 */

    kbit_anim_set(&a, 0.0f);
    t.ui.now_ms = 3000;
    kbit_anim_step(&t.ui, &a, 100.0f, 200, KBIT_EASE_OUT_CUBIC);
    t.ui.now_ms = 3100;
    float vc = kbit_anim_step(&t.ui, &a, 100.0f, 200, KBIT_EASE_OUT_CUBIC);
    assert(vc > 85.0f && vc < 90.0f); /* 1 - 0.5^3 = 0.875 */

    kbit_anim_set(&a, 0.0f);
    t.ui.now_ms = 4000;
    kbit_anim_step(&t.ui, &a, 100.0f, 200, KBIT_EASE_IN_OUT_QUAD);
    t.ui.now_ms = 4050;
    float vio = kbit_anim_step(&t.ui, &a, 100.0f, 200, KBIT_EASE_IN_OUT_QUAD);
    assert(vio > 10.0f && vio < 15.0f); /* 2 * 0.25^2 = 0.125 */

    kbit_test_free(&t);
}

typedef struct {
    bool pop_open;
    int  pop_clicks;
    bool dd_open;
    int  dd_idx;
    char under_buf[64];
} def_pop_t;

static void draw_deferred_pop_scene(kbit_ui_t *ui, void *ud) {
    def_pop_t *s = ud;
    kbit_rect_t anchor = { 20, 10, 80, 22 };
    if (kbit_popover_begin(ui, "dpop", anchor, 220, 120, &s->pop_open)) {
        if (kbit_button(ui, "pop_btn", "Inside", KBIT_BTN_PRIMARY)) s->pop_clicks++;
        static const char *const opts[] = { "First", "Second", "Third" };
        kbit_dropdown(ui, "pop_dd", "Choice", opts, 3, &s->dd_idx, &s->dd_open);
        kbit_popover_end(ui);
    }

    /* Drawn AFTER the popover, overlapping its interior directly */
    kbit_draw_rect(&ui->canvas, (kbit_rect_t){ 20, 34, 240, 120 }, 0xFF00FFu);
    kbit_vbox_begin(ui, "under", 240, 80, 4, 4);
    kbit_text_input(ui, "under_inp", s->under_buf, sizeof(s->under_buf), "under", 180, NULL);
    kbit_vbox_end(ui);
}

static void test_deferred_popover_and_nested_dropdown(void) {
    kbit_test_t t;
    assert(kbit_test_init(&t, 360, 260, 1));
    def_pop_t s;
    memset(&s, 0, sizeof(s));
    s.pop_open = true;

    kbit_test_frame(&t, draw_deferred_pop_scene, &s);
    const kbit_node_t *pop = kbit_test_find(&t, "dpop");
    assert(pop != NULL);
    /* Deferred popover must paint panel_bg ON TOP of the later 0xFF00FF rect */
    uint32_t corner = t.px[(pop->rect.y + 4) * t.w + (pop->rect.x + pop->rect.w - 4)] & 0xFFFFFFu;
    assert(corner == (t.ui.theme.panel_bg & 0xFFFFFFu));
    uint32_t bdr = t.px[(pop->rect.y + 20) * t.w + pop->rect.x] & 0xFFFFFFu;
    assert(bdr == (t.ui.theme.pill_bdr & 0xFFFFFFu));

    /* Click button inside popover; must hit pop_btn and NOT focus under_inp */
    assert(kbit_test_click(&t, "pop_btn", draw_deferred_pop_scene, &s));
    assert(s.pop_clicks == 1);
    assert(strcmp(kbit_ui_focused_id(&t.ui), "under_inp") != 0);

    /* Open nested dropdown inside popover */
    assert(kbit_test_click(&t, "pop_dd", draw_deferred_pop_scene, &s));
    assert(s.dd_open == true && s.pop_open == true);

    /* Esc closes dropdown FIRST while keeping parent popover open */
    kbit_test_key(&t, KBIT_KEY_ESCAPE, 0, draw_deferred_pop_scene, &s);
    assert(s.dd_open == false && s.pop_open == true);

    /* Open dropdown again, click option via mouse -> selects item, keeps popover open */
    assert(kbit_test_click(&t, "pop_dd", draw_deferred_pop_scene, &s));
    assert(s.dd_open == true);
    const kbit_node_t *ddm = kbit_test_find(&t, "pop_dd_menu");
    assert(ddm != NULL);
    int opt1_y = ddm->rect.y + 4 + (KBIT_FONT_H + 8) + (KBIT_FONT_H + 8) / 2;
    kbit_test_click_xy(&t, ddm->rect.x + 20, opt1_y, draw_deferred_pop_scene, &s);
    assert(s.dd_open == false && s.dd_idx == 1 && s.pop_open == true);

    /* Second Esc closes popover */
    kbit_test_key(&t, KBIT_KEY_ESCAPE, 0, draw_deferred_pop_scene, &s);
    assert(s.pop_open == false);

    kbit_test_free(&t);
}

typedef struct {
    int  payload;
    bool dropped;
    int  dropped_val;
    bool tgt_hov;
    bool bad_dropped;
    bool bad_hov;
} dnd_scene_t;

static void draw_dnd_scene(kbit_ui_t *ui, void *ud) {
    dnd_scene_t *s = ud;
    kbit_rect_t src_r = { 20, 20, 80, 30 };
    kbit_rect_t good_r = { 160, 20, 100, 50 };
    kbit_rect_t bad_r = { 160, 90, 100, 40 };
    kbit_draw_rect(&ui->canvas, src_r, ui->theme.pill_bg);
    kbit_draw_rect(&ui->canvas, good_r, ui->theme.sub_bg);
    kbit_draw_rect(&ui->canvas, bad_r, ui->theme.sub_bg);
    kbit_dnd_source(ui, "src", src_r, "task", &s->payload, sizeof(s->payload), "Task 42");
    const void *data = NULL;
    size_t sz = 0;
    if (kbit_dnd_target(ui, "good_tgt", good_r, "task", &data, &sz, &s->tgt_hov)) {
        s->dropped = true;
        if (data && sz == sizeof(int)) s->dropped_val = *(const int *)data;
    }
    if (kbit_dnd_target(ui, "bad_tgt", bad_r, "image", &data, &sz, &s->bad_hov)) {
        s->bad_dropped = true;
    }
}

static void test_dnd_and_file_drop(void) {
    kbit_test_t t;
    assert(kbit_test_init(&t, 320, 180, 1));
    dnd_scene_t s;
    memset(&s, 0, sizeof(s));
    s.payload = 42;
    kbit_test_frame(&t, draw_dnd_scene, &s);

    /* Drag to mismatched target -> not hovered, not dropped */
    kbit_test_drag_xy(&t, 50, 35, 200, 110, 4, draw_dnd_scene, &s);
    assert(!s.bad_dropped && !s.bad_hov);

    /* Drag to matching target -> dropped with payload 42 */
    kbit_test_drag_xy(&t, 50, 35, 200, 45, 4, draw_dnd_scene, &s);
    assert(s.dropped && s.dropped_val == 42);

    /* External file drop queue */
    kbit_test_drop_files(&t.ui, 180, 40, "/tmp/a.png\n/tmp/b.png");
    char out[128] = "";
    assert(!kbit_ui_take_drop(&t.ui, (kbit_rect_t){ 0, 0, 50, 50 }, out, sizeof(out)));
    assert(kbit_ui_take_drop(&t.ui, (kbit_rect_t){ 160, 20, 100, 50 }, out, sizeof(out)));
    assert(strcmp(out, "/tmp/a.png\n/tmp/b.png") == 0);
    assert(!kbit_ui_take_drop(&t.ui, (kbit_rect_t){ 160, 20, 100, 50 }, out, sizeof(out)));

    kbit_test_free(&t);
}

typedef struct {
    char inp[128];
    char area[256];
    int  area_scroll;
} ime_scene_t;

static void draw_ime_scene(kbit_ui_t *ui, void *ud) {
    ime_scene_t *s = ud;
    kbit_vbox_begin(ui, "root", 0, 0, 10, 8);
    kbit_text_input_ex(ui, "ime_inp", s->inp, sizeof(s->inp), 200, NULL);
    kbit_text_area_opts_t ao = { .placeholder = "notes", .word_wrap = true };
    kbit_text_area(ui, "ime_area", s->area, sizeof(s->area), 90, &s->area_scroll, &ao);
    kbit_vbox_end(ui);
}

static void test_ime_preedit_and_commit(void) {
    kbit_test_t t;
    assert(kbit_test_init(&t, 320, 200, 1));
    ime_scene_t s;
    memset(&s, 0, sizeof(s));
    kbit_test_frame(&t, draw_ime_scene, &s);

    assert(kbit_test_click(&t, "ime_inp", draw_ime_scene, &s));
    kbit_test_ime_preedit(&t.ui, "kanji", 1, 4);
    kbit_test_frame(&t, draw_ime_scene, &s);
    assert(t.ui.ime_want_active);
    assert(strcmp(t.ui.ime_preedit, "kanji") == 0);
    kbit_test_ime_commit(&t.ui, "OK!");
    kbit_test_frame(&t, draw_ime_scene, &s);
    assert(strcmp(s.inp, "OK!") == 0);
    assert(t.ui.ime_preedit[0] == '\0');

    assert(kbit_test_click(&t, "ime_area", draw_ime_scene, &s));
    kbit_test_ime_preedit(&t.ui, "abc", 0, 3);
    kbit_test_frame(&t, draw_ime_scene, &s);
    assert(t.ui.ime_want_active);
    kbit_test_ime_commit(&t.ui, "line1");
    kbit_test_frame(&t, draw_ime_scene, &s);
    assert(strcmp(s.area, "line1") == 0);

    kbit_test_free(&t);
}

typedef struct {
    char a[128];
    char b[128];
} undo_scene_t;

static void draw_undo_scene(kbit_ui_t *ui, void *ud) {
    undo_scene_t *s = ud;
    kbit_vbox_begin(ui, "root", 0, 0, 10, 8);
    kbit_text_input(ui, "u_a", s->a, sizeof(s->a), "a", 120, NULL);
    kbit_text_input(ui, "u_b", s->b, sizeof(s->b), "b", 120, NULL);
    kbit_vbox_end(ui);
}

static void test_undo_redo_and_persistent_slots(void) {
    kbit_test_t t;
    assert(kbit_test_init(&t, 300, 140, 1));
    undo_scene_t s;
    memset(&s, 0, sizeof(s));
    kbit_test_frame(&t, draw_undo_scene, &s);

    assert(kbit_test_click(&t, "u_a", draw_undo_scene, &s));
    /* Type rapidly -> coalesced into one undo step */
    kbit_test_type(&t, "hello", draw_undo_scene, &s);
    assert(strcmp(s.a, "hello") == 0);

    /* Wait past UNDO_COALESCE_MS (1500ms) and type more (space->non-space also splits word undo) */
    kbit_test_advance_ms(&t, 1600);
    kbit_test_type(&t, " world", draw_undo_scene, &s);
    assert(strcmp(s.a, "hello world") == 0);

    /* Ctrl+Z undoes "world" (word boundary), then " ", Ctrl+Shift+Z / Ctrl+Y redo */
    kbit_test_key(&t, 'z', KBIT_MOD_CTRL, draw_undo_scene, &s);
    assert(strcmp(s.a, "hello ") == 0);
    kbit_test_key(&t, 'z', KBIT_MOD_CTRL, draw_undo_scene, &s);
    assert(strcmp(s.a, "hello") == 0);
    kbit_test_key(&t, 'z', KBIT_MOD_CTRL | KBIT_MOD_SHIFT, draw_undo_scene, &s);
    assert(strcmp(s.a, "hello ") == 0);
    kbit_test_key(&t, 'y', KBIT_MOD_CTRL, draw_undo_scene, &s);
    assert(strcmp(s.a, "hello world") == 0);
    /* One more pair with non-space rapid typing coalesced into single step */
    kbit_test_advance_ms(&t, 1600);
    kbit_test_type(&t, "!", draw_undo_scene, &s);
    kbit_test_type(&t, "?", draw_undo_scene, &s);
    assert(strcmp(s.a, "hello world!?") == 0);
    kbit_test_key(&t, 'z', KBIT_MOD_CTRL, draw_undo_scene, &s);
    assert(strcmp(s.a, "hello world") == 0);
    kbit_test_key(&t, 'y', KBIT_MOD_CTRL, draw_undo_scene, &s);
    assert(strcmp(s.a, "hello world!?") == 0);

    /* Persistent scroll/caret slots across focus switch */
    kbit_test_type(&t, "_0123456789abcdef", draw_undo_scene, &s);
    assert(t.ui.text_scroll_x > 0);
    int saved_sx = t.ui.text_scroll_x;
    assert(kbit_test_click(&t, "u_b", draw_undo_scene, &s));
    kbit_test_type(&t, "xy", draw_undo_scene, &s);
    assert(t.ui.text_scroll_x == 0);
    assert(kbit_test_click(&t, "u_a", draw_undo_scene, &s));
    assert(t.ui.text_scroll_x >= saved_sx / 2);

    kbit_test_free(&t);
}

typedef struct {
    char buf[512];
    int  scroll;
} area_scene_t;

static void draw_area_scene(kbit_ui_t *ui, void *ud) {
    area_scene_t *s = ud;
    kbit_vbox_begin(ui, "root", 0, 0, 10, 8);
    kbit_text_area_opts_t ao = { .placeholder = "type", .word_wrap = true };
    kbit_text_area(ui, "ta", s->buf, sizeof(s->buf), 80, &s->scroll, &ao);
    kbit_vbox_end(ui);
}

static void test_text_area_multiline(void) {
    kbit_test_t t;
    assert(kbit_test_init(&t, 280, 140, 1));
    mock_clip_t clip = { "" };
    kbit_ui_set_clipboard(&t.ui, mock_clip_read, mock_clip_write, &clip);

    area_scene_t s;
    memset(&s, 0, sizeof(s));
    kbit_test_frame(&t, draw_area_scene, &s);

    assert(kbit_test_click(&t, "ta", draw_area_scene, &s));
    kbit_test_type(&t, "alpha", draw_area_scene, &s);
    kbit_test_key(&t, KBIT_KEY_RETURN, 0, draw_area_scene, &s);
    kbit_test_type(&t, "beta", draw_area_scene, &s);
    assert(strcmp(s.buf, "alpha\nbeta") == 0);

    /* Up arrow moves to first line; typing inserts before '\n' */
    kbit_test_key(&t, KBIT_KEY_UP, 0, draw_area_scene, &s);
    kbit_test_type(&t, "!", draw_area_scene, &s);
    assert(strcmp(s.buf, "alph!a\nbeta") == 0);

    /* Drag-select across lines and copy */
    const kbit_node_t *ta = kbit_test_find(&t, "ta");
    assert(ta != NULL);
    kbit_test_drag_xy(&t, ta->rect.x + 8, ta->rect.y + 8,
                      ta->rect.x + 40, ta->rect.y + 30, 4, draw_area_scene, &s);
    kbit_test_key(&t, 'c', KBIT_MOD_CTRL, draw_area_scene, &s);
    assert(strchr(clip.clip, '\n') != NULL);

    /* Overflow height & wheel scroll */
    kbit_test_key(&t, 'a', KBIT_MOD_CTRL, draw_area_scene, &s);
    kbit_test_type(&t, "L1\nL2\nL3\nL4\nL5\nL6\nL7\nL8\n", draw_area_scene, &s);
    snprintf(s.buf, sizeof(s.buf), "L1\nL2\nL3\nL4\nL5\nL6\nL7\nL8\nL9\n");
    s.scroll = 0;
    kbit_test_frame(&t, draw_area_scene, &s);
    assert(kbit_test_scroll(&t, "ta", 2.0, draw_area_scene, &s));
    assert(s.scroll > 0);

    char json[4096];
    kbit_test_tree_json(&t.ui, json, sizeof(json));
    assert(strstr(json, "\"kind\":\"text_area\"") != NULL);

    kbit_test_free(&t);
}

typedef struct {
    kbit_scroll_area_t sa;
    kbit_table_col_t   cols[3];
    kbit_table_sort_t  sort;
    int                tbl_sy;
    int                tbl_sx;
    int                sel_row;
    bool               activated;
} sa_tbl_scene_t;

static void draw_sa_tbl_scene(kbit_ui_t *ui, void *ud) {
    sa_tbl_scene_t *s = ud;
    kbit_vbox_begin(ui, "root", 0, 0, 8, 8);
    if (kbit_scroll_area_begin(ui, "sarea", &s->sa, 240, 80, 400, 0)) {
        for (int i = 0; i < 8; i++) {
            char id[16], lbl[24];
            snprintf(id, sizeof(id), "sa_b%d", i);
            snprintf(lbl, sizeof(lbl), "Item %d", i);
            kbit_button(ui, id, lbl, KBIT_BTN_NORMAL);
        }
        kbit_scroll_area_end(ui, &s->sa);
    }

    kbit_table_t tbl;
    kbit_table_set_scroll_x(&tbl, &s->tbl_sx);
    if (kbit_table_begin(ui, "ntbl", &tbl, s->cols, 3, &s->tbl_sy, 20 * 20, &s->sort, 90)) {
        for (int r = 0; r < 20; r++) {
            bool clk = false;
            if (kbit_table_row_begin(ui, &tbl, r, 20, r == s->sel_row, &clk)) {
                if (clk) s->sel_row = r;
                kbit_table_row_end(ui, &tbl);
            }
        }
        kbit_table_nav(ui, &tbl, 20, 20, &s->sel_row, &s->activated);
        kbit_table_end(ui, &tbl);
    }
    kbit_vbox_end(ui);
}

static void test_scroll_area_and_table_nav_hscroll(void) {
    kbit_test_t t;
    assert(kbit_test_init(&t, 320, 240, 1));
    sa_tbl_scene_t s;
    memset(&s, 0, sizeof(s));
    s.cols[0] = (kbit_table_col_t){ "Col0", 160.0f, 60.0f, true, true };
    s.cols[1] = (kbit_table_col_t){ "Col1", 160.0f, 60.0f, true, true };
    s.cols[2] = (kbit_table_col_t){ "Col2", 160.0f, 60.0f, true, true };
    s.sel_row = -1;

    /* Frame 1 measures auto-height, frame 2 enables Vbar */
    kbit_test_frame(&t, draw_sa_tbl_scene, &s);
    kbit_test_frame(&t, draw_sa_tbl_scene, &s);
    assert(s.sa.content_h > 80);
    assert(s.sa.show_vbar && s.sa.show_hbar);

    assert(kbit_test_hscroll(&t, "sarea", 2.0, 2.0, draw_sa_tbl_scene, &s));
    assert(s.sa.scroll_x > 0 && s.sa.scroll_y > 0);

    char json[8192];
    kbit_test_tree_json(&t.ui, json, sizeof(json));
    assert(strstr(json, "\"kind\":\"scroll_area\"") != NULL);

    /* Table horizontal scroll (pre-begin kbit_table_set_scroll_x) */
    assert(kbit_test_hscroll(&t, "ntbl", 2.0, 0.0, draw_sa_tbl_scene, &s));
    assert(s.tbl_sx > 0);

    /* Table keyboard nav: click row 0 to focus, then Down/PageDown/End/Home/Up/Enter */
    const kbit_node_t *ntbl = kbit_test_find(&t, "ntbl");
    assert(ntbl != NULL);
    kbit_test_click_xy(&t, ntbl->rect.x + 20, ntbl->rect.y + 30, draw_sa_tbl_scene, &s);
    assert(s.sel_row == 0);
    kbit_test_key(&t, KBIT_KEY_DOWN, 0, draw_sa_tbl_scene, &s);
    assert(s.sel_row == 1);
    kbit_test_key(&t, KBIT_KEY_PAGE_DOWN, 0, draw_sa_tbl_scene, &s);
    assert(s.sel_row > 1);
    kbit_test_key(&t, KBIT_KEY_END, 0, draw_sa_tbl_scene, &s);
    assert(s.sel_row == 19);
    kbit_test_key(&t, KBIT_KEY_PAGE_UP, 0, draw_sa_tbl_scene, &s);
    assert(s.sel_row < 19);
    kbit_test_key(&t, KBIT_KEY_HOME, 0, draw_sa_tbl_scene, &s);
    assert(s.sel_row == 0);
    kbit_test_key(&t, KBIT_KEY_RETURN, 0, draw_sa_tbl_scene, &s);
    assert(s.activated == true);

    kbit_test_free(&t);
}

/* ---- 9. v0.5 Capabilities, Historical Regressions (Section A), & Fixed Counterexamples (Section B) ---- */

static void test_version_and_capabilities(void) {
    assert(KBIT_VERSION_MAJOR == 0);
    assert(KBIT_VERSION_MINOR == 5);
    assert(KBIT_VERSION_PATCH == 0);
    assert(strcmp(kbit_version_string(), KBIT_VERSION_STR) == 0);
    assert(strcmp(kbit_version_string(), "0.5.0") == 0);

    char small[16];
    memset(small, 0x5A, sizeof(small));
    assert(kbit_test_capabilities_json(NULL, 64) == -1);
    assert(kbit_test_capabilities_json(small, 0) == -1);
    int n_small = kbit_test_capabilities_json(small, sizeof(small));
    assert(n_small == (int)sizeof(small) - 1);
    assert(small[sizeof(small) - 1] == '\0');

    char full[2048];
    int n_full = kbit_test_capabilities_json(full, sizeof(full));
    assert(n_full > 100 && n_full < (int)sizeof(full));
    assert(full[n_full] == '\0');
    assert(strstr(full, "\"framework\":\"kbit\"") != NULL);
    assert(strstr(full, "\"version\":\"0.5.0\"") != NULL);
    assert(strstr(full, "\"language\":\"C11\"") != NULL);
    assert(strstr(full, "\"threads\":1") != NULL);
    assert(strstr(full, "\"malloc_per_frame\":false") != NULL);
    assert(strstr(full, "\"ui_max_nodes\":384") != NULL);
    assert(strstr(full, "\"ui_max_stack\":24") != NULL);
    assert(strstr(full, "\"overlay_stack_max\":4") != NULL);
    assert(strstr(full, "\"widget_count\":34") != NULL);
    assert(strstr(full, "\"INFO\"") != NULL);
    assert(strstr(full, "\"LINT\"") != NULL);
    assert(strstr(full, "\"TREE\"") != NULL);
}

typedef struct {
    bool                modal_open;
    bool                ctx_open;
    int                 ctx_ax, ctx_ay;
    bool                acc_open;
    bool                pop_open;
    bool                pop_cv_clicked;
    bool                pop_cv_hovered;
    int                 kp_btn;
    bool                kp_tog;
    bool                kp_chk;
    int                 kp_rad;
    int                 kp_tab;
    int                 kp_pill;
    int                 kp_sel;
    int                 kp_kv;
    int                 kp_chip;
    bool                kp_acc;
    char                inp[64];
    int                 tv_scroll;
    kbit_scroll_state_t list;
    kbit_scroll_area_t  sa;
} hist_a_t;

static void draw_hist_a_scene(kbit_ui_t *ui, void *ud) {
    hist_a_t *s = ud;
    kbit_vbox_begin(ui, "root", 0, 0, 8, 6);
    kbit_hbox_begin(ui, "hb_center", 0, 28, 4, 6);
    if (kbit_button(ui, "hb_btn", "Hi", KBIT_BTN_NORMAL)) s->kp_btn++;
    kbit_hbox_end(ui);

    kbit_text_input(ui, "ha_inp", s->inp, sizeof(s->inp), "inp", 160, NULL);

    kbit_scroll_list_begin(ui, "ha_list", &s->list, 10, 20, 60);
    for (int i = s->list.visible_first; i < s->list.visible_last; i++) {
        char id[24];
        snprintf(id, sizeof(id), "hl_%d", i);
        kbit_scroll_list_item(ui, &s->list, i, id, id, NULL, NULL, NULL);
    }
    kbit_scroll_list_end(ui, &s->list);

    if (kbit_accordion_begin(ui, "ha_acc", "Section", &s->acc_open)) {
        kbit_button(ui, "ha_acc_btn", "Child", KBIT_BTN_NORMAL);
        kbit_accordion_end(ui);
    }

    if (kbit_scroll_area_begin(ui, "ha_sa", &s->sa, 200, 40, 0, 120)) {
        kbit_button(ui, "ha_sa_b0", "Tall0", KBIT_BTN_NORMAL);
        kbit_button(ui, "ha_sa_b1", "Tall1", KBIT_BTN_NORMAL);
        kbit_button(ui, "ha_sa_b2", "Tall2", KBIT_BTN_NORMAL);
        kbit_scroll_area_end(ui, &s->sa);
    }

    kbit_text_view(ui, "ha_tv",
                   "Edge hit test line one\nLine two\nLine three\nLine four\nLine five\nLine six\n",
                   60, &s->tv_scroll);
    kbit_vbox_end(ui);

    if (s->modal_open) {
        kbit_modal_begin(ui, "ha_modal", "Modal", 240, 120);
        kbit_button(ui, "m_b1", "M1", KBIT_BTN_PRIMARY);
        kbit_button(ui, "m_b2", "M2", KBIT_BTN_NORMAL);
        kbit_modal_end(ui);
    }

    if (kbit_popover_begin(ui, "ha_pop", (kbit_rect_t){ 260, 20, 40, 20 }, 160, 90, &s->pop_open)) {
        kbit_canvas_state_t cs;
        if (kbit_canvas_begin(ui, "pop_cv", 120, 50, &cs)) {
            if (cs.clicked) s->pop_cv_clicked = true;
            if (cs.hovered) s->pop_cv_hovered = true;
            kbit_canvas_end(ui);
        }
        kbit_popover_end(ui);
    }

    if (kbit_context_menu_begin(ui, "ha_ctx", &s->ctx_open, &s->ctx_ax, &s->ctx_ay, 120)) {
        (void)kbit_context_menu_item(ui, "One", "", false);
        kbit_context_menu_end(ui);
    }
}

static void draw_kp_enter_scene(kbit_ui_t *ui, void *ud) {
    hist_a_t *s = ud;
    kbit_vbox_begin(ui, "kp_root", 0, 0, 8, 4);
    if (kbit_button(ui, "kp_b", "B", KBIT_BTN_NORMAL)) s->kp_btn++;
    kbit_toggle(ui, "kp_t", "T", &s->kp_tog);
    kbit_checkbox(ui, "kp_c", "C", &s->kp_chk);
    kbit_radio(ui, "kp_r", "R", &s->kp_rad, 1);
    static const char *const opts[] = { "A", "B" };
    kbit_tabs(ui, "kp_tb", opts, 2, &s->kp_tab);
    kbit_pills(ui, "kp_pl", opts, 2, &s->kp_pill);
    kbit_select(ui, "kp_sl", "S", opts, 2, &s->kp_sel);
    if (kbit_kv_row(ui, "kp_kv", "K", "V", 0, true)) s->kp_kv++;
    if (kbit_chip(ui, "kp_ch", "Ch", false, false, NULL)) s->kp_chip++;
    if (kbit_accordion_begin(ui, "kp_ac", "Ac", &s->kp_acc)) kbit_accordion_end(ui);
    kbit_vbox_end(ui);
}

static void test_historical_regressions_section_a(void) {
    /* 1. kbit.pc.in static link Requires & agent/invariants doc metadata */
    FILE *fp = fopen("kbit.pc.in", "rb");
    assert(fp != NULL);
    char pc_buf[1024];
    size_t pc_n = fread(pc_buf, 1, sizeof(pc_buf) - 1, fp);
    fclose(fp);
    pc_buf[pc_n] = '\0';
    assert(strstr(pc_buf, "Requires: wayland-client wayland-cursor xkbcommon") != NULL);
    assert(strstr(pc_buf, "Libs: -L${libdir} -lkbit -lm") != NULL);
    assert(strstr(pc_buf, "agent_doc=") != NULL);
    assert(strstr(pc_buf, "invariants_doc=") != NULL);
    assert(strstr(pc_buf, "tools_dir=") != NULL);

    kbit_test_t t;
    assert(kbit_test_init(&t, 480, 420, 1));
    hist_a_t s;
    memset(&s, 0, sizeof(s));
    s.acc_open = true;
    kbit_test_frame(&t, draw_hist_a_scene, &s);

    /* 2. hbox vertical centering when inner_h (20) < rh (24) < bounds.h (28) */
    const kbit_node_t *hb = kbit_test_find(&t, "hb_center");
    const kbit_node_t *hbtn = kbit_test_find(&t, "hb_btn");
    assert(hb != NULL && hbtn != NULL);
    assert(hb->rect.h == 28 && hbtn->rect.h == 24);
    assert(hbtn->rect.y == hb->rect.y + 2);
    assert(hbtn->rect.y + hbtn->rect.h <= hb->rect.y + hb->rect.h);

    /* 3. Expanded accordion + tall scroll_area children + toast + modal -> lint == 0 */
    kbit_lint_issue_t issues[16];
    int n_hist = kbit_test_lint(&t.ui, issues, 16);
    if (n_hist != 0) {
        for (int i = 0; i < n_hist && i < 16; i++) {
            fprintf(stderr, "hist_a lint[%d]: kind=%d a=%s b=%s (%s)\n",
                    i, issues[i].kind, issues[i].id_a, issues[i].id_b, issues[i].detail);
        }
    }
    assert(n_hist == 0);
    s.modal_open = true;
    kbit_toast_show(&t.ui, "Saved cleanly", 2000, t.now_ms);
    kbit_test_frame(&t, draw_hist_a_scene, &s);
    assert(kbit_test_lint(&t.ui, issues, 16) == 0);

    /* 4. cycle_focus modal isolation & never landing on KBIT_W_LIST_ITEM */
    kbit_ui_clear_focus(&t.ui);
    for (int i = 0; i < 8; i++) {
        kbit_test_key(&t, KBIT_KEY_TAB, 0, draw_hist_a_scene, &s);
        const char *fid = kbit_ui_focused_id(&t.ui);
        assert(strcmp(fid, "m_b1") == 0 || strcmp(fid, "m_b2") == 0);
        const kbit_node_t *fn = kbit_test_find(&t, fid);
        assert(fn != NULL && fn->layer == 1 && fn->kind != KBIT_W_LIST_ITEM);
    }
    for (int i = 0; i < 4; i++) {
        kbit_test_key(&t, KBIT_KEY_TAB, KBIT_MOD_SHIFT, draw_hist_a_scene, &s);
        const char *fid = kbit_ui_focused_id(&t.ui);
        assert(strcmp(fid, "m_b1") == 0 || strcmp(fid, "m_b2") == 0);
    }
    s.modal_open = false;
    kbit_toast_show(&t.ui, NULL, 0, t.now_ms);
    kbit_test_frame(&t, draw_hist_a_scene, &s);
    for (int i = 0; i < 16; i++) {
        kbit_test_key(&t, KBIT_KEY_TAB, 0, draw_hist_a_scene, &s);
        const kbit_node_t *fn = kbit_test_find(&t, kbit_ui_focused_id(&t.ui));
        assert(fn != NULL && fn->kind != KBIT_W_LIST_ITEM);
    }

    /* 5. text_select_all resets when focus leaves text input */
    assert(kbit_test_click(&t, "ha_inp", draw_hist_a_scene, &s));
    kbit_test_type(&t, "abc", draw_hist_a_scene, &s);
    kbit_test_key(&t, 'a', KBIT_MOD_CTRL, draw_hist_a_scene, &s);
    assert(t.ui.text_select_all == true);
    kbit_ui_set_focus(&t.ui, "hb_btn");
    assert(t.ui.text_select_all == false);

    /* 6. Fresh context menu open clears focus_id */
    assert(kbit_test_click(&t, "ha_inp", draw_hist_a_scene, &s));
    assert(strcmp(kbit_ui_focused_id(&t.ui), "ha_inp") == 0);
    s.ctx_open = true;
    s.ctx_ax = 200;
    s.ctx_ay = 100;
    kbit_test_frame(&t, draw_hist_a_scene, &s);
    assert(kbit_ui_focused_id(&t.ui)[0] == '\0');
    s.ctx_open = false;
    kbit_test_frame(&t, draw_hist_a_scene, &s);

    /* 7. kbit_text_view click 1px inside every edge (left of scrollbar) focuses & sets caret */
    const kbit_node_t *tv = kbit_test_find(&t, "ha_tv");
    assert(tv != NULL);
    int edge_pts[4][2] = {
        { tv->rect.x + 1, tv->rect.y + 1 },
        { tv->rect.x + tv->rect.w - 10, tv->rect.y + 1 },
        { tv->rect.x + 1, tv->rect.y + tv->rect.h - 2 },
        { tv->rect.x + tv->rect.w - 10, tv->rect.y + tv->rect.h - 2 },
    };
    for (int e = 0; e < 4; e++) {
        kbit_ui_clear_focus(&t.ui);
        kbit_test_click_xy(&t, edge_pts[e][0], edge_pts[e][1], draw_hist_a_scene, &s);
        assert(strcmp(kbit_ui_focused_id(&t.ui), "ha_tv") == 0);
    }

    /* 8. Deterministic multi-click timing via kbit_test_advance_ms (50ms vs 450ms) */
    kbit_test_advance_ms(&t, 500);
    kbit_test_click_xy(&t, 450, 390, draw_hist_a_scene, &s);
    assert(kbit_ui_click_count(&t.ui) == 1);
    kbit_test_advance_ms(&t, 50);
    kbit_test_click_xy(&t, 450, 390, draw_hist_a_scene, &s);
    assert(kbit_ui_click_count(&t.ui) == 2);
    kbit_test_advance_ms(&t, 50);
    kbit_test_click_xy(&t, 450, 390, draw_hist_a_scene, &s);
    assert(kbit_ui_click_count(&t.ui) == 3);
    kbit_test_advance_ms(&t, 450);
    kbit_test_click_xy(&t, 450, 390, draw_hist_a_scene, &s);
    assert(kbit_ui_click_count(&t.ui) == 1);

    /* 9. kbit_canvas_begin inside kbit_popover_begin: hit-testing & layer == modal + overlay */
    s.pop_open = true;
    kbit_test_frame(&t, draw_hist_a_scene, &s);
    const kbit_node_t *pcv = kbit_test_find(&t, "pop_cv");
    assert(pcv != NULL && pcv->layer == 1);
    kbit_test_move(&t, pcv->rect.x + 10, pcv->rect.y + 10, draw_hist_a_scene, &s);
    assert(s.pop_cv_hovered == true);
    assert(kbit_test_click(&t, "pop_cv", draw_hist_a_scene, &s));
    assert(s.pop_cv_clicked == true);

    /* 10. KBIT_KEY_KP_ENTER activates every focusable widget */
    hist_a_t kp;
    memset(&kp, 0, sizeof(kp));
    kbit_test_frame(&t, draw_kp_enter_scene, &kp);
    static const char *const kp_ids[] = {
        "kp_b", "kp_t", "kp_c", "kp_r", "kp_tb_1", "kp_pl_1", "kp_sl", "kp_kv", "kp_ch", "kp_ac"
    };
    for (size_t i = 0; i < sizeof(kp_ids) / sizeof(kp_ids[0]); i++) {
        kbit_ui_set_focus(&t.ui, kp_ids[i]);
        kbit_test_key(&t, KBIT_KEY_KP_ENTER, 0, draw_kp_enter_scene, &kp);
    }
    assert(kp.kp_btn == 1 && kp.kp_tog && kp.kp_chk && kp.kp_rad == 1);
    assert(kp.kp_tab == 1 && kp.kp_pill == 1 && kp.kp_sel == 1);
    assert(kp.kp_kv == 1 && kp.kp_chip == 1 && kp.kp_acc);

    kbit_test_free(&t);
}

typedef struct {
    int   bg_clicks;
    bool  pop_open;
    bool  dd_open;
    int   dd_idx;
    bool  ctx_open;
    int   ctx_ax, ctx_ay;
    bool  modal_open;
    kbit_scroll_area_t modal_sa;
    bool  bg_dropped;
    bool  modal_dropped;
    int   step_val;
    int   slider_v;
    char  inp[64];
    char  area[128];
    int   area_scroll;
    kbit_scroll_area_t dyn_sa;
    int   dyn_content_h;
    bool  dd80_open;
    int   dd80_idx;
} ce_ui_t;

static void draw_clickthrough_scene(kbit_ui_t *ui, void *ud) {
    ce_ui_t *s = ud;
    /* Background button placed at (40, 40) BEFORE overlays */
    kbit_vbox_begin(ui, "bg_box", 300, 200, 40, 8);
    if (kbit_button(ui, "bg_btn", "Background Target", KBIT_BTN_PRIMARY)) s->bg_clicks++;
    kbit_vbox_end(ui);

    if (kbit_popover_begin(ui, "ct_pop", (kbit_rect_t){ 30, 12, 60, 20 }, 220, 100, &s->pop_open)) {
        kbit_label(ui, "ct_pl", "Overlay Cover", ui->theme.text_pri);
        kbit_popover_end(ui);
    }
    if (kbit_context_menu_begin(ui, "ct_ctx", &s->ctx_open, &s->ctx_ax, &s->ctx_ay, 200)) {
        (void)kbit_context_menu_item(ui, "Menu Cover 1", "", false);
        (void)kbit_context_menu_item(ui, "Menu Cover 2", "", false);
        kbit_context_menu_end(ui);
    }
    if (s->dd_open) {
        kbit_vbox_begin(ui, "dd_box", 240, 40, 10, 4);
        static const char *const opts[] = { "Opt 1", "Opt 2", "Opt 3", "Opt 4" };
        kbit_dropdown(ui, "ct_dd", "", opts, 4, &s->dd_idx, &s->dd_open);
        kbit_vbox_end(ui);
    }
}

static void draw_modal_hscroll_drop_scene(kbit_ui_t *ui, void *ud) {
    ce_ui_t *s = ud;
    char out[64] = "";
    if (kbit_ui_take_drop(ui, (kbit_rect_t){ 0, 0, 400, 300 }, out, sizeof(out))) s->bg_dropped = true;

    if (kbit_popover_begin(ui, "bg_pop", (kbit_rect_t){ 10, 10, 40, 20 }, 120, 60, &s->pop_open)) {
        kbit_label(ui, "bg_pl", "Pop", ui->theme.text_pri);
        kbit_popover_end(ui);
    }
    if (s->modal_open) {
        kbit_modal_begin(ui, "m8", "Modal 8", 280, 180);
        if (kbit_scroll_area_begin(ui, "m8_sa", &s->modal_sa, 220, 60, 500, 60)) {
            kbit_button(ui, "m8_btn", "Inside Modal", KBIT_BTN_NORMAL);
            kbit_scroll_area_end(ui, &s->modal_sa);
        }
        if (kbit_ui_take_drop(ui, (kbit_rect_t){ 0, 0, 400, 300 }, out, sizeof(out))) s->modal_dropped = true;
        kbit_modal_end(ui);
    }
}

static void draw_nested_pop_and_vbox_scene(kbit_ui_t *ui, void *ud) {
    int *opened = ud;
    *opened = 0;
    bool o[6] = { true, true, true, true, true, true };
    bool entered[6] = { false, false, false, false, false, false };
    for (int i = 0; i < 6; i++) {
        char id[16];
        snprintf(id, sizeof(id), "np_%d", i);
        if (kbit_popover_begin(ui, id, (kbit_rect_t){ 10 + i * 5, 10 + i * 5, 40, 20 }, 140, 80, &o[i])) {
            entered[i] = true;
            (*opened)++;
            assert(ui->overlay_depth <= KBIT_UI_OVERLAY_STACK_MAX);
        }
    }
    for (int i = 5; i >= 0; i--) {
        if (entered[i]) kbit_popover_end(ui);
    }
    assert(ui->overlay_depth == 0);

    /* Nest 30 vboxes (> KBIT_UI_MAX_STACK = 24) */
    kbit_rect_t clip_before = ui->canvas.clip;
    int depth_before = ui->stack_depth;
    for (int i = 0; i < 30; i++) {
        char id[16];
        snprintf(id, sizeof(id), "vb_%d", i);
        kbit_vbox_begin(ui, id, 0, 0, 1, 1);
        assert(ui->stack_depth <= KBIT_UI_MAX_STACK);
    }
    for (int i = 0; i < 30; i++) kbit_vbox_end(ui);
    assert(ui->stack_depth == depth_before);
    assert(ui->canvas.clip.x == clip_before.x && ui->canvas.clip.y == clip_before.y &&
           ui->canvas.clip.w == clip_before.w && ui->canvas.clip.h == clip_before.h);
}

static void draw_chord_and_misc_scene(kbit_ui_t *ui, void *ud) {
    ce_ui_t *s = ud;
    kbit_vbox_begin(ui, "cm_root", 0, 0, 8, 6);
    kbit_slider_i(ui, "cm_sld", "S", &s->slider_v, 0, 100, 160);
    kbit_stepper_i(ui, "cm_stp", "Stp", &s->step_val, 0, 100, 1);
    kbit_text_input(ui, "cm_inp", s->inp, sizeof(s->inp), "inp", 160, NULL);
    kbit_text_area_opts_t ao = { .word_wrap = true };
    kbit_text_area(ui, "cm_area", s->area, sizeof(s->area), 56, &s->area_scroll, &ao);
    if (kbit_scroll_area_begin(ui, "cm_sa", &s->dyn_sa, 160, 50, 0, s->dyn_content_h)) {
        kbit_label(ui, "cm_sl", "Content", ui->theme.text_pri);
        kbit_scroll_area_end(ui, &s->dyn_sa);
    }
    static const char *dd80[80];
    static bool dd80_init = false;
    if (!dd80_init) {
        for (int i = 0; i < 80; i++) dd80[i] = "Opt";
        dd80_init = true;
    }
    kbit_dropdown(ui, "cm_dd80", "D80", dd80, 80, &s->dd80_idx, &s->dd80_open);
    kbit_vbox_end(ui);
}

static void draw_reinit_undo_scene(kbit_ui_t *ui, void *ud) {
    char *buf = ud;
    kbit_vbox_begin(ui, "ru", 0, 0, 8, 8);
    kbit_text_input(ui, "same_id", buf, 64, "h", 160, NULL);
    kbit_vbox_end(ui);
}

static void test_counterexamples_ui_overlay_input(void) {
    kbit_test_t t;
    assert(kbit_test_init(&t, 400, 320, 1));

    /* #4 & #17 & #9: 6 nested popovers + 30 nested vboxes */
    int pop_opened = 0;
    kbit_test_frame(&t, draw_nested_pop_and_vbox_scene, &pop_opened);
    assert(pop_opened == KBIT_UI_OVERLAY_STACK_MAX);

    /* #6: Click-through behind open popover, context menu, and dropdown */
    ce_ui_t s;
    memset(&s, 0, sizeof(s));
    s.pop_open = true;
    kbit_ui_mouse_move(&t.ui, 5, 5); /* OUTSIDE popover */
    kbit_test_frame(&t, draw_clickthrough_scene, &s);
    const kbit_node_t *bgb = kbit_test_find(&t, "bg_btn");
    assert(bgb != NULL);
    /* Jump straight onto overlapping background button and click -> MUST NOT fire */
    kbit_test_click_xy(&t, bgb->rect.x + 10, bgb->rect.y + 10, draw_clickthrough_scene, &s);
    assert(s.bg_clicks == 0);

    /* Same for context menu */
    s.pop_open = false;
    s.ctx_open = true;
    s.ctx_ax = bgb->rect.x - 4;
    s.ctx_ay = bgb->rect.y - 4;
    kbit_ui_mouse_move(&t.ui, 5, 5);
    kbit_test_frame(&t, draw_clickthrough_scene, &s);
    kbit_test_click_xy(&t, bgb->rect.x + 10, bgb->rect.y + 10, draw_clickthrough_scene, &s);
    assert(s.bg_clicks == 0);

    /* Same for dropdown */
    s.ctx_open = false;
    s.dd_open = true;
    kbit_ui_mouse_move(&t.ui, 390, 310);
    kbit_test_frame(&t, draw_clickthrough_scene, &s);
    const kbit_node_t *ddm = kbit_test_find(&t, "ct_dd_menu");
    if (ddm != NULL) {
        kbit_rect_t ov = kbit_rect_intersect(ddm->rect, bgb->rect);
        if (ov.w > 0 && ov.h > 0) {
            kbit_test_click_xy(&t, ov.x + 4, ov.y + 4, draw_clickthrough_scene, &s);
            assert(s.bg_clicks == 0);
        }
    }

    /* #7: Multi-click timestamp wraparound across UINT32_MAX + INT_MIN coord diff */
    kbit_ui_mouse_button_time(&t.ui, 50, 50, KBIT_BTN_LEFT, true, 0xFFFFFFF0u);
    assert(kbit_ui_click_count(&t.ui) == 1);
    kbit_ui_mouse_button_time(&t.ui, 50, 50, KBIT_BTN_LEFT, false, 0xFFFFFFFAu);
    kbit_ui_mouse_button_time(&t.ui, 50, 50, KBIT_BTN_LEFT, true, 0x00000054u);
    assert(kbit_ui_click_count(&t.ui) == 2);
    kbit_ui_mouse_button_time(&t.ui, 50, 50, KBIT_BTN_LEFT, false, 0x00000060u);
    kbit_ui_mouse_button_time(&t.ui, INT_MIN, INT_MAX, KBIT_BTN_LEFT, true, 0x00000070u);
    assert(kbit_ui_click_count(&t.ui) == 1);
    kbit_ui_mouse_button_time(&t.ui, 0, 0, KBIT_BTN_LEFT, false, 0x00000080u);
    /* Reset input state from #7's un-framed press/release before #8 */
    kbit_ui_init(&t.ui);

    /* #8 & #16: Modal restores scroll_delta_x, stashes mouse_pressed_mask (background popover stays open),
       blocks background drop, and unhandled drop expires at kbit_ui_end */
    memset(&s, 0, sizeof(s));
    s.pop_open = true;
    s.modal_open = true;
    kbit_test_frame(&t, draw_modal_hscroll_drop_scene, &s);
    assert(kbit_test_hscroll(&t, "m8_sa", 2.0, 0.0, draw_modal_hscroll_drop_scene, &s));
    assert(s.modal_sa.scroll_x > 0);
    assert(kbit_test_click(&t, "m8_btn", draw_modal_hscroll_drop_scene, &s));
    assert(s.pop_open == true); /* background popover was NOT dismissed by click inside modal */

    /* Drop while modal open -> blocked on background, accepted by modal */
    kbit_test_drop_files(&t.ui, 200, 150, "/tmp/modal_drop.txt");
    kbit_test_frame(&t, draw_modal_hscroll_drop_scene, &s);
    assert(!s.bg_dropped && s.modal_dropped);

    /* Unhandled drop expires at kbit_ui_end */
    s.modal_open = false;
    kbit_test_drop_files(&t.ui, 999, 999, "/tmp/missed.txt");
    kbit_test_frame(&t, draw_modal_hscroll_drop_scene, &s);
    assert(t.ui.has_drop_files == false);

    /* #10, #15, #18, #19 */
    memset(&s, 0, sizeof(s));
    s.dyn_content_h = 200;
    s.step_val = 5;
    kbit_test_frame(&t, draw_chord_and_misc_scene, &s);

    /* #10A: Chorded right-hold + left-press + left-release clears active_id / text_dragging / scroll_drag_id */
    const kbit_node_t *sld = kbit_test_find(&t, "cm_sld");
    assert(sld != NULL);
    kbit_test_mouse_down(&t, 10, 10, KBIT_BTN_RIGHT, draw_chord_and_misc_scene, &s);
    kbit_test_mouse_down(&t, sld->rect.x + 10, sld->rect.y + 4, KBIT_BTN_LEFT, draw_chord_and_misc_scene, &s);
    assert(t.ui.active_id[0] != '\0');
    kbit_test_mouse_up(&t, sld->rect.x + 10, sld->rect.y + 4, KBIT_BTN_LEFT, draw_chord_and_misc_scene, &s);
    assert(t.ui.active_id[0] == '\0');
    kbit_test_mouse_up(&t, 10, 10, KBIT_BTN_RIGHT, draw_chord_and_misc_scene, &s);

    /* #10B: Dynamic scrollbar hide clears scroll_drag_id */
    const kbit_node_t *sa = kbit_test_find(&t, "cm_sa");
    assert(sa != NULL);
    kbit_test_mouse_down(&t, sa->rect.x + sa->rect.w - 3, sa->rect.y + 6, KBIT_BTN_LEFT, draw_chord_and_misc_scene, &s);
    assert(t.ui.scroll_drag_id[0] != '\0');
    s.dyn_content_h = 10; /* shrinks below view -> scrollbar hides */
    kbit_test_frame(&t, draw_chord_and_misc_scene, &s);
    assert(t.ui.scroll_drag_id[0] == '\0');
    kbit_test_mouse_up(&t, sa->rect.x + sa->rect.w - 3, sa->rect.y + 6, KBIT_BTN_LEFT, draw_chord_and_misc_scene, &s);

    /* #10C: mouse_leave clears dnd_active */
    t.ui.dnd_active = true;
    kbit_ui_mouse_leave(&t.ui);
    assert(t.ui.dnd_active == false);

    /* #18: Holding mouse down on stepper sets next_timer_ms > 0 */
    const kbit_node_t *stp = kbit_test_find(&t, "cm_stp");
    assert(stp != NULL);
    kbit_test_mouse_down(&t, stp->rect.x + stp->rect.w - 6, stp->rect.y + stp->rect.h / 2,
                         KBIT_BTN_LEFT, draw_chord_and_misc_scene, &s);
    assert(t.ui.next_timer_ms > 0 && kbit_ui_next_timer_ms(&t.ui) > 0);
    kbit_test_mouse_up(&t, stp->rect.x + stp->rect.w - 6, stp->rect.y + stp->rect.h / 2,
                       KBIT_BTN_LEFT, draw_chord_and_misc_scene, &s);

    /* #15: kbit_ui_shortcut does NOT steal printable keys or Ctrl+Z/Ctrl+Y from focused KBIT_W_TEXT_AREA */
    assert(kbit_test_click(&t, "cm_area", draw_chord_and_misc_scene, &s));
    kbit_ui_key(&t.ui, 'a', 0, "a");
    assert(kbit_ui_shortcut(&t.ui, 'a', 0) == false);
    kbit_ui_key(&t.ui, 'z', KBIT_MOD_CTRL, "");
    assert(kbit_ui_shortcut(&t.ui, 'z', KBIT_MOD_CTRL) == false);
    kbit_ui_key(&t.ui, 'y', KBIT_MOD_CTRL, "");
    assert(kbit_ui_shortcut(&t.ui, 'y', KBIT_MOD_CTRL) == false);
    kbit_ui_key(&t.ui, 's', KBIT_MOD_CTRL, "");
    assert(kbit_ui_shortcut(&t.ui, 's', KBIT_MOD_CTRL) == true);

    /* #19: Dropdown with count=80 clamps keyboard navigation to <= 64 drawn items */
    kbit_ui_mouse_leave(&t.ui);
    kbit_ui_set_focus(&t.ui, "cm_dd80");
    kbit_test_key(&t, KBIT_KEY_RETURN, 0, draw_chord_and_misc_scene, &s);
    assert(s.dd80_open == true);
    kbit_test_key(&t, KBIT_KEY_UP, 0, draw_chord_and_misc_scene, &s); /* wraps from 0 to 63, NOT 79 */
    kbit_test_key(&t, KBIT_KEY_RETURN, 0, draw_chord_and_misc_scene, &s);
    assert(s.dd80_open == false && s.dd80_idx == 63);

    /* #13: Re-initializing kbit_ui_init(&ui) at same stack address never leaks prior undo history */
    char buf1[64] = "", buf2[64] = "world";
    kbit_test_frame(&t, draw_reinit_undo_scene, buf1);
    assert(kbit_test_click(&t, "same_id", draw_reinit_undo_scene, buf1));
    kbit_test_type(&t, "hello", draw_reinit_undo_scene, buf1);
    assert(strcmp(buf1, "hello") == 0);
    kbit_ui_init(&t.ui); /* re-init at exact same address! */
    kbit_test_frame(&t, draw_reinit_undo_scene, buf2);
    assert(kbit_test_click(&t, "same_id", draw_reinit_undo_scene, buf2));
    kbit_test_key(&t, 'z', KBIT_MOD_CTRL, draw_reinit_undo_scene, buf2);
    assert(strcmp(buf2, "world") == 0);

    /* #23: NULL ui passed to widgets/layout/overlay returns safely */
    bool dummy_b = false;
    int dummy_i = 0;
    float dummy_f = 0.0f;
    static const char *const dummy_opts[] = { "A" };
    kbit_label(NULL, "a", "b", 0);
    kbit_label_centered(NULL, "a", "b", 0);
    assert(!kbit_badge(NULL, "a", "b", 0, 0, 0, true));
    assert(!kbit_button(NULL, "a", "b", KBIT_BTN_NORMAL));
    assert(!kbit_toggle(NULL, "a", "b", &dummy_b));
    assert(!kbit_checkbox(NULL, "a", "b", &dummy_b));
    assert(!kbit_radio(NULL, "a", "b", &dummy_i, 0));
    assert(!kbit_tabs(NULL, "a", dummy_opts, 1, &dummy_i));
    assert(!kbit_pills(NULL, "a", dummy_opts, 1, &dummy_i));
    kbit_progress(NULL, "a", 0.5f, 6, 0, "p");
    assert(!kbit_select(NULL, "a", "b", dummy_opts, 1, &dummy_i));
    assert(!kbit_kv_row(NULL, "a", "k", "v", 0, true));
    assert(!kbit_slider_f(NULL, "a", "b", &dummy_f, 0.0f, 1.0f, 100));
    assert(!kbit_slider_i(NULL, "a", "b", &dummy_i, 0, 10, 100));
    assert(!kbit_stepper_i(NULL, "a", "b", &dummy_i, 0, 10, 1));
    assert(!kbit_chip(NULL, "a", "b", false, true, &dummy_b));
    assert(!kbit_accordion_begin(NULL, "a", "b", &dummy_b));
    kbit_accordion_end(NULL);
    assert(!kbit_dropdown(NULL, "a", "b", dummy_opts, 1, &dummy_i, &dummy_b));
    assert(!kbit_popover_begin(NULL, "a", (kbit_rect_t){ 0, 0, 10, 10 }, 100, 50, &dummy_b));
    kbit_popover_end(NULL);
    assert(!kbit_context_menu_begin(NULL, "a", &dummy_b, &dummy_i, &dummy_i, 100));
    kbit_context_menu_end(NULL);
    kbit_tooltip(NULL, (kbit_rect_t){ 0, 0, 10, 10 }, "hi");
    kbit_modal_begin(NULL, "a", "t", 100, 100);
    kbit_modal_end(NULL);
    assert(!kbit_text_input(NULL, "a", buf1, sizeof(buf1), "p", 100, NULL));
    assert(!kbit_text_view(NULL, "a", "txt", 50, &dummy_i));
    assert(!kbit_text_area(NULL, "a", buf1, sizeof(buf1), 50, &dummy_i, NULL));

    kbit_test_free(&t);
}

typedef struct {
    char sl[16];
    char ml[2048];
    int  ml_scroll;
    char tv[2048];
    int  tv_scroll;
} utf8_ce_t;

static void draw_utf8_ce_scene(kbit_ui_t *ui, void *ud) {
    utf8_ce_t *s = ud;
    kbit_vbox_begin(ui, "u11", 0, 0, 8, 6);
    kbit_text_input(ui, "u11_sl", s->sl, sizeof(s->sl), "sl", 200, NULL);
    kbit_text_area_opts_t ao = { .word_wrap = false };
    kbit_text_area(ui, "u11_ml", s->ml, sizeof(s->ml), 64, &s->ml_scroll, &ao);
    kbit_text_view(ui, "u11_tv", s->tv, 64, &s->tv_scroll);
    kbit_vbox_end(ui);
}

static void assert_valid_utf8_str(const char *s) {
    const unsigned char *p = (const unsigned char *)s;
    while (*p) {
        if (*p < 0x80u) { p++; continue; }
        if ((*p & 0xE0u) == 0xC0u) { assert((p[1] & 0xC0u) == 0x80u); p += 2; continue; }
        if ((*p & 0xF0u) == 0xE0u) { assert((p[1] & 0xC0u) == 0x80u && (p[2] & 0xC0u) == 0x80u); p += 3; continue; }
        if ((*p & 0xF8u) == 0xF0u) { assert((p[1] & 0xC0u) == 0x80u && (p[2] & 0xC0u) == 0x80u && (p[3] & 0xC0u) == 0x80u); p += 4; continue; }
        assert(0 && "invalid UTF-8 lead/continuation byte");
    }
}

static void test_counterexamples_utf8_and_font_backend(void) {
    kbit_test_t t;
    assert(kbit_test_init(&t, 360, 240, 1));
    mock_clip_t clip;
    memset(&clip, 0, sizeof(clip));
    kbit_ui_set_clipboard(&t.ui, mock_clip_read, mock_clip_write, &clip);

    utf8_ce_t s;
    memset(&s, 0, sizeof(s));
    /* #11D: >1024-byte UTF-8 single line without breaking multi-byte chars */
    size_t pos = 0;
    while (pos + 4 < sizeof(s.tv) - 1) {
        memcpy(s.tv + pos, "\xE2\x82\xAC", 3); /* € */
        pos += 3;
    }
    s.tv[pos] = '\0';
    memcpy(s.ml, s.tv, pos + 1);
    kbit_test_frame(&t, draw_utf8_ce_scene, &s);

    /* #11B: UTF-8 boundary snapping after external buf change */
    snprintf(s.sl, sizeof(s.sl), "ab");
    assert(kbit_test_click(&t, "u11_sl", draw_utf8_ce_scene, &s));
    t.ui.caret_pos = 1;
    t.ui.sel_anchor = 1;
    t.ui.sel_head = 1;
    /* Caller replaces buffer externally with 3-byte UTF-8 "€" while caret_pos==1 (mid-codepoint!) */
    snprintf(s.sl, sizeof(s.sl), "\xE2\x82\xAC");
    kbit_test_type(&t, "x", draw_utf8_ce_scene, &s);
    assert_valid_utf8_str(s.sl);
    assert(strcmp(s.sl, "x\xE2\x82\xAC") == 0);

    /* #11C: ime_commit with embedded newline strips '\n' in single-line input */
    s.sl[0] = '\0';
    kbit_test_frame(&t, draw_utf8_ce_scene, &s);
    kbit_test_ime_commit(&t.ui, "a\nb");
    kbit_test_frame(&t, draw_utf8_ce_scene, &s);
    assert(strchr(s.sl, '\n') == NULL && strchr(s.sl, '\r') == NULL);
    assert(strcmp(s.sl, "a b") == 0);

    /* #11A: Paste with incomplete trailing UTF-8 lead byte trims cleanly */
    s.sl[0] = '\0';
    kbit_test_frame(&t, draw_utf8_ce_scene, &s);
    memcpy(clip.clip, "ok\xC3", 4); /* truncated 2-byte sequence */
    kbit_test_key(&t, 'v', KBIT_MOD_CTRL, draw_utf8_ce_scene, &s);
    assert_valid_utf8_str(s.sl);
    assert(strcmp(s.sl, "ok") == 0);

    /* #24 (font backend): kbit_draw_text, kbit_draw_text_clipped, kbit_draw_text_selected all invoke custom backend */
    custom_font_ud_t fud = { 0, 0 };
    kbit_font_backend_t fb = {
        .line_h = custom_font_line_h,
        .glyph_w = custom_font_glyph_w,
        .draw_glyph = custom_font_draw_glyph,
        .is_mono = false,
        .ud = &fud,
    };
    kbit_font_set_backend(&fb);
    uint32_t px[128 * 40];
    memset(px, 0, sizeof(px));
    kbit_canvas_t c = kbit_canvas_make(px, 128, 40, 128, 1);

    fud.calls = 0;
    kbit_draw_text(&c, 2, 2, "iWa", 0xFFFFFFu);
    assert(fud.calls == 3);

    fud.calls = 0;
    kbit_draw_text_clipped(&c, 2, 2, 24, "iWaW", 0xFFFFFFu);
    assert(fud.calls > 0);

    fud.calls = 0;
    kbit_draw_text_selected(&c, 2, 2, "iWa", 0, 2, 0xFFFFFFu, 0x333333u, 0x000000u);
    assert(fud.calls == 3);
    kbit_font_set_backend(NULL);

    kbit_test_free(&t);
}

static void draw_many_lint_issues_scene(kbit_ui_t *ui, void *ud) {
    (void)ud;
    for (int i = 0; i < 40; i++) {
        char id[64];
        snprintf(id, sizeof(id), "bad\"\\id_%d", i);
        kbit_register_custom(ui, id, "L\"\\", (kbit_rect_t){ 280 + i, 10, 80, 20 }, true, NULL, NULL);
    }
}

static void test_counterexamples_proc_toml_ipc_lint(void) {
    /* #5 & #12 (proc): kbit_proc_spawn when fd 0 & fd 1 are closed (forces pfd[1] == STDOUT_FILENO)
       and kbit_proc_kill(INT_MAX) has zero signed int overflow UB */
    fflush(stdout);
    pid_t sub = fork();
    assert(sub >= 0);
    if (sub == 0) {
        close(STDIN_FILENO);
        close(STDOUT_FILENO);
        kbit_proc_t pc;
        char *argv_fd1[] = { "/bin/echo", "fd1-closed-ok", NULL };
        if (!kbit_proc_spawn(&pc, argv_fd1, true, NULL)) _exit(10);
        char obuf[128] = "";
        size_t ogot = 0;
        for (int i = 0; i < 60 && pc.pipe_fd >= 0; i++) {
            ssize_t n = kbit_proc_read(&pc, obuf + ogot, sizeof(obuf) - 1 - ogot);
            if (n > 0) { ogot += (size_t)n; obuf[ogot] = '\0'; }
            else if (n == 0) break;
            else usleep(2000);
        }
        bool ok = (strstr(obuf, "fd1-closed-ok") != NULL);
        kbit_proc_kill(&pc, INT_MAX);
        _exit((ok && pc.exited) ? 0 : 11);
    }
    int wstatus = 0;
    assert(waitpid(sub, &wstatus, 0) == sub);
    assert(WIFEXITED(wstatus) && WEXITSTATUS(wstatus) == 0);

    /* #24 (proc): re-spawning active kbit_proc_t cleanly reaps/closes prior handle */
    kbit_proc_t p;
    char out[128] = "";
    size_t got = 0;
    char *argv_sleep[] = { "/bin/sleep", "30", NULL };
    assert(kbit_proc_spawn(&p, argv_sleep, true, NULL));
    assert(p.pid > 0 && p.pipe_fd >= 0);
    char *argv_re[] = { "/bin/echo", "respawn-ok", NULL };
    assert(kbit_proc_spawn(&p, argv_re, true, NULL));
    out[0] = '\0';
    got = 0;
    for (int i = 0; i < 60 && p.pipe_fd >= 0; i++) {
        ssize_t n = kbit_proc_read(&p, out + got, sizeof(out) - 1 - got);
        if (n > 0) { got += (size_t)n; out[got] = '\0'; }
        else if (n == 0) break;
        else usleep(2000);
    }
    assert(strstr(out, "respawn-ok") != NULL);
    kbit_proc_kill(&p, 50);

    /* #24 (toml): kbit_toml_escape ALWAYS NUL-terminates out on false; bootstrap rejects oversized path */
    for (size_t cap = 1; cap <= 6; cap++) {
        char buf[16];
        memset(buf, 0x5A, sizeof(buf));
        assert(!kbit_toml_escape("a\"b\\c\nd", buf, cap));
        assert(memchr(buf, '\0', cap) != NULL);
    }
    char huge_path[4200];
    memset(huge_path, 'a', sizeof(huge_path) - 1);
    huge_path[0] = '/';
    huge_path[sizeof(huge_path) - 1] = '\0';
    assert(!kbit_toml_bootstrap(huge_path, NULL, "k = 1\n"));

    /* #1: 40+ lint issues with quotes & backslashes + JSON escaping safety */
    kbit_test_t t;
    assert(kbit_test_init(&t, 300, 120, 1));
    kbit_test_frame(&t, draw_many_lint_issues_scene, NULL);
    kbit_lint_issue_t issues[32];
    int total = kbit_test_lint(&t.ui, issues, 32);
    assert(total >= 40);
    char jbuf[16384];
    size_t jlen = kbit_test_tree_json(&t.ui, jbuf, sizeof(jbuf));
    assert(jlen > 0 && jlen < sizeof(jbuf));
    assert(strstr(jbuf, "bad\\\"\\\\id_0") != NULL);
    kbit_test_free(&t);
}

int main(void) {
    printf("Running kbit unit tests:\n");
    RUN_TEST(test_font_utf8_and_bar);
    RUN_TEST(test_canvas_clipping);
    RUN_TEST(test_ui_widgets_and_png);
    RUN_TEST(test_layout_linter_catches_bugs);
    RUN_TEST(test_text_input_editing_and_clipboard);
    RUN_TEST(test_scroll_list_overflow_and_tab_focus);
    RUN_TEST(test_ergonomics_modal_and_hidpi_resize);
    RUN_TEST(test_toml_and_helpers);
    RUN_TEST(test_picker_uri_decode);
    RUN_TEST(test_ipc_roundtrip);
    RUN_TEST(test_proc_spawn_and_kill);
    RUN_TEST(test_font_metrics_and_wrap);
    RUN_TEST(test_text_input_ex_label_and_view);
    RUN_TEST(test_scroll_table_split_grid_canvas);
    RUN_TEST(test_widgets_and_overlays);
    RUN_TEST(test_input_dirty_leave_multiclick_shortcut);
    RUN_TEST(test_overlay_z_order);
    RUN_TEST(test_font_backend_styled_and_glyphs);
    RUN_TEST(test_draw_image_and_scaled);
    RUN_TEST(test_overflow_and_lint);
    RUN_TEST(test_anim_step_and_timer);
    RUN_TEST(test_deferred_popover_and_nested_dropdown);
    RUN_TEST(test_dnd_and_file_drop);
    RUN_TEST(test_ime_preedit_and_commit);
    RUN_TEST(test_undo_redo_and_persistent_slots);
    RUN_TEST(test_text_area_multiline);
    RUN_TEST(test_scroll_area_and_table_nav_hscroll);
    RUN_TEST(test_version_and_capabilities);
    RUN_TEST(test_historical_regressions_section_a);
    RUN_TEST(test_counterexamples_ui_overlay_input);
    RUN_TEST(test_counterexamples_utf8_and_font_backend);
    RUN_TEST(test_counterexamples_proc_toml_ipc_lint);
    printf("All %d kbit unit tests passed.\n", g_tests_run);
    return 0;
}
