#include "kbit.h"

#include <assert.h>
#include <fcntl.h>
#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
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
    printf("All %d kbit unit tests passed.\n", g_tests_run);
    return 0;
}
