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
    printf("All %d kbit unit tests passed.\n", g_tests_run);
    return 0;
}
