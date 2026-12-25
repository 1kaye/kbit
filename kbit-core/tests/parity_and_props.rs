use kbit_core::draw;
use kbit_core::font;
use kbit_core::test_harness::{
    TestHarness, capabilities_json, encode_png, lint_with_viewport, png_write,
};
use kbit_core::toml;
use kbit_core::types::{
    Anim, BTN_LEFT, BtnStyle, Canvas, Cursor, Ease, FONT_H, FONT_W, FontBackend, Image, ImgFmt,
    KEY_BACKSPACE, KEY_DELETE, KEY_DOWN, KEY_END, KEY_ESCAPE, KEY_HOME, KEY_ISO_LEFT_TAB,
    KEY_KP_ENTER, KEY_LEFT, KEY_PAGE_DOWN, KEY_PAGE_UP, KEY_RETURN, KEY_RIGHT, KEY_SPACE, KEY_TAB,
    KEY_UP, LintIssue, LintKind, MOD_ALT, MOD_CTRL, MOD_LOGO, MOD_SHIFT, MemoryClipboard,
    MenuState, Rect, ScrollAreaState, ScrollState, TableCol, TableSort, TextAreaOpts,
    TextInputOpts, TextStyle, UI_MAX_NODES, UI_OVERLAY_STACK_MAX, WidgetKind,
};
use kbit_core::{Ui, UiFrame, VERSION_MAJOR, VERSION_MINOR, VERSION_PATCH, VERSION_STR, version_string};
use std::cell::Cell;
use std::rc::Rc;

struct Rng64(u64);

impl Rng64 {
    fn new(seed: u64) -> Self {
        Self(seed)
    }

    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn u32_mod(&mut self, n: u32) -> u32 {
        (self.next() % (n as u64)) as u32
    }

    fn range(&mut self, lo: i32, hi: i32) -> i32 {
        let span = (hi as i64) - (lo as i64) + 1;
        lo + ((self.next() % (span as u64)) as i32)
    }
}

struct BackendGuard;

impl Drop for BackendGuard {
    fn drop(&mut self) {
        font::set_backend(None);
    }
}

struct CountingFontBackend {
    calls: Rc<Cell<i32>>,
    last_style: Rc<Cell<u32>>,
    cell_w: i32,
    cell_h: i32,
}

impl FontBackend for CountingFontBackend {
    fn line_h(&self, scale: i32) -> i32 {
        self.cell_h * scale.max(1)
    }

    fn glyph_w(&self, _cp: u32, scale: i32) -> i32 {
        self.cell_w * scale.max(1)
    }

    fn draw_glyph(
        &self,
        buf: &mut [u32],
        bw: i32,
        bh: i32,
        stride: i32,
        x: i32,
        y: i32,
        _cp: u32,
        fg: u32,
        _scale: i32,
        style: TextStyle,
    ) {
        self.calls.set(self.calls.get() + 1);
        self.last_style.set(style.bits());
        if x >= 0 && y >= 0 && x < bw && y < bh && stride >= bw {
            let idx = (y as usize) * (stride as usize) + (x as usize);
            if idx < buf.len() {
                buf[idx] = 0xFF00_0000 | (fg & 0x00FF_FFFF);
            }
        }
    }
}

fn check_png_bytes(data: &[u8], expected_px: &[u32], w: usize, h: usize, stride: usize) {
    assert!(data.len() >= 43 + 20);
    assert_eq!(&data[0..8], &[137, 80, 78, 71, 13, 10, 26, 10]);
    assert_eq!(&data[12..16], b"IHDR");
    assert_eq!(u32::from_be_bytes(data[16..20].try_into().unwrap()) as usize, w);
    assert_eq!(u32::from_be_bytes(data[20..24].try_into().unwrap()) as usize, h);
    assert_eq!(data[24], 8);
    assert_eq!(data[25], 2);

    let crc32_ref = |bytes: &[u8]| -> u32 {
        let mut c = 0xFFFF_FFFFu32;
        for &b in bytes {
            c ^= b as u32;
            for _ in 0..8 {
                c = if (c & 1) != 0 {
                    0xEDB8_8320 ^ (c >> 1)
                } else {
                    c >> 1
                };
            }
        }
        c ^ 0xFFFF_FFFF
    };

    let ihdr_crc = u32::from_be_bytes(data[29..33].try_into().unwrap());
    assert_eq!(ihdr_crc, crc32_ref(&data[12..29]));

    let idat_len = u32::from_be_bytes(data[33..37].try_into().unwrap()) as usize;
    assert_eq!(&data[37..41], b"IDAT");
    let idat_end = 41 + idat_len;
    assert_eq!(idat_end + 4 + 12, data.len());
    let idat_crc = u32::from_be_bytes(data[idat_end..idat_end + 4].try_into().unwrap());
    assert_eq!(idat_crc, crc32_ref(&data[37..idat_end]));
    assert_eq!(
        &data[idat_end + 4..],
        &[0, 0, 0, 0, b'I', b'E', b'N', b'D', 0xAE, 0x42, 0x60, 0x82]
    );

    let z = &data[41..idat_end];
    assert_eq!(z[0], 0x78);
    assert_eq!(z[1], 0x01);
    let mut raw = Vec::with_capacity(h * (1 + w * 3));
    let mut pos = 2usize;
    let mut saw_final = false;
    while pos + 5 <= z.len() - 4 {
        let bfinal = z[pos];
        let len = u16::from_le_bytes([z[pos + 1], z[pos + 2]]) as usize;
        let nlen = u16::from_le_bytes([z[pos + 3], z[pos + 4]]);
        assert_eq!(len as u16, !nlen);
        pos += 5;
        assert!(pos + len <= z.len() - 4);
        raw.extend_from_slice(&z[pos..pos + len]);
        pos += len;
        if bfinal == 1 {
            saw_final = true;
            break;
        }
        assert_eq!(bfinal, 0);
    }
    assert!(saw_final);
    assert_eq!(pos, z.len() - 4);

    let mut s1 = 1u32;
    let mut s2 = 0u32;
    for &b in &raw {
        s1 = (s1 + b as u32) % 65521;
        s2 = (s2 + s1) % 65521;
    }
    let adler = u32::from_be_bytes(z[z.len() - 4..].try_into().unwrap());
    assert_eq!(adler, (s2 << 16) | s1);

    let row_bytes = 1 + w * 3;
    assert_eq!(raw.len(), h * row_bytes);
    for y in 0..h {
        let r_off = y * row_bytes;
        assert_eq!(raw[r_off], 0);
        for x in 0..w {
            let px = expected_px[y * stride + x];
            let p = r_off + 1 + x * 3;
            assert_eq!(raw[p], ((px >> 16) & 0xFF) as u8);
            assert_eq!(raw[p + 1], ((px >> 8) & 0xFF) as u8);
            assert_eq!(raw[p + 2], (px & 0xFF) as u8);
        }
    }
}

#[test]
fn parity_font_utf8_and_bar() {
    assert_eq!(font::char_count("hello"), 5);
    assert_eq!(font::char_count("a→b•c"), 5);
    assert_eq!(font::text_width("abc", 1), 3 * FONT_W);
    assert_eq!(font::text_width("abc", 2), 3 * FONT_W * 2);
    assert_eq!(font::line_height(1), FONT_H);
    assert_eq!(font::line_height(2), FONT_H * 2);

    let mut px = vec![0xFF10_2030u32; 128 * 64];
    font::draw_bar(&mut px, 128, 64, 8, 1, "hello", 2, 0xFF_FF_FF, 0, 0x20_20_20, 0);
    assert!(px.iter().all(|&p| p == 0xFF10_2030));
    font::draw_bar(&mut px, 128, 64, 8, 1, "a→b", 1, 0xFF_FF_FF, 255, 0x20_20_20, 255);
    assert_eq!(px[8 * 128 + 2], 0xFF20_2020);
    assert_eq!(px[7 * 128 + 2], 0xFF10_2030);
    assert!(px[8 * 128..32 * 128].contains(&0xFFFF_FFFF));
}

#[test]
fn parity_canvas_clipping() {
    let mut px = vec![0u32; 64 * 64];
    let mut c = Canvas::new(&mut px, 64, 64, 64, 1);
    draw::clear(&mut c, 0x11_22_33);
    let prev = c.clip(Rect::new(10, 10, 20, 20));
    draw::rect(&mut c, Rect::new(0, 0, 64, 64), 0xAA_BB_CC);
    c.unclip(prev);

    assert_eq!(px[9 * 64 + 10], 0xFF11_2233);
    assert_eq!(px[10 * 64 + 10], 0xFFAA_BBCC);
    assert_eq!(px[29 * 64 + 29], 0xFFAA_BBCC);
    assert_eq!(px[30 * 64 + 10], 0xFF11_2233);
}

#[test]
fn parity_ui_widgets_and_png() {
    let mut h = TestHarness::new(640, 480, 1).unwrap();
    let mut tab = 0usize;
    let mut pill = 0usize;
    let mut tog = false;
    let mut chk = false;
    let mut rad = 0usize;
    let mut sf = 0.5f32;
    let mut si = 10i32;
    let mut clicks = 0i32;

    let draw_scene = |f: &mut UiFrame<'_, '_>,
                      tab: &mut usize,
                      pill: &mut usize,
                      tog: &mut bool,
                      chk: &mut bool,
                      rad: &mut usize,
                      sf: &mut f32,
                      si: &mut i32,
                      clicks: &mut i32| {
        let th = f.ui.theme;
        f.col("root", 640, 480, 12, 8, |f| {
            let _ = f.tabs("tabs", &["One", "Two", "Three"], tab);
            let _ = f.pills("pills", &["A", "B"], pill);
            if f.button("btn_ok", "Apply", BtnStyle::Primary) {
                *clicks += 1;
            }
            let _ = f.toggle("tog", "Dark Mode", tog);
            let _ = f.checkbox("chk", "Auto-save", chk);
            f.row("rad_row", 24, 12, |f| {
                let _ = f.radio("rad0", "Low", rad, 0);
                let _ = f.radio("rad1", "High", rad, 1);
            });
            let _ = f.slider_f("sf", "Gain", sf, 0.0, 1.0, 160);
            let _ = f.slider_i("si", "Count", si, 0, 100, 160);
            f.progress("prog", *sf, 10, th.prog_run, Some("50%"));
        });
    };

    h.frame(|f| {
        draw_scene(
            f, &mut tab, &mut pill, &mut tog, &mut chk, &mut rad, &mut sf, &mut si, &mut clicks,
        )
    });
    assert!(h.lint(32).is_empty());

    assert!(h.click("btn_ok", |f| {
        draw_scene(
            f, &mut tab, &mut pill, &mut tog, &mut chk, &mut rad, &mut sf, &mut si, &mut clicks,
        )
    }));
    assert_eq!(clicks, 1);

    assert!(h.click("tog", |f| {
        draw_scene(
            f, &mut tab, &mut pill, &mut tog, &mut chk, &mut rad, &mut sf, &mut si, &mut clicks,
        )
    }));
    assert!(tog);

    assert!(h.click("chk", |f| {
        draw_scene(
            f, &mut tab, &mut pill, &mut tog, &mut chk, &mut rad, &mut sf, &mut si, &mut clicks,
        )
    }));
    assert!(chk);

    assert!(h.click("rad1", |f| {
        draw_scene(
            f, &mut tab, &mut pill, &mut tog, &mut chk, &mut rad, &mut sf, &mut si, &mut clicks,
        )
    }));
    assert_eq!(rad, 1);

    assert!(h.drag("sf", 0.9, 0.5, |f| {
        draw_scene(
            f, &mut tab, &mut pill, &mut tog, &mut chk, &mut rad, &mut sf, &mut si, &mut clicks,
        )
    }));
    assert!(sf > 0.75);

    let json = h.tree_json();
    assert!(json.contains("\"id\":\"btn_ok\""));
    assert!(json.contains("\"kind\":\"slider\""));

    let path = std::env::temp_dir().join("kbit_parity_widgets.png");
    assert!(h.write_png(&path));
    let bytes = std::fs::read(&path).unwrap();
    let _ = std::fs::remove_file(&path);
    check_png_bytes(&bytes, &h.px, 640, 480, 640);
}

#[test]
fn parity_layout_linter_catches_bugs() {
    let mut h = TestHarness::new(200, 120, 1).unwrap();
    h.frame(|f| {
        f.col("root", 200, 120, 4, 4, |f| {
            let _ = f.register_custom("oob_n", "OOB", Rect::new(180, 10, 40, 20), true);
            let _ = f.register_custom("ov_a", "A", Rect::new(10, 40, 50, 20), true);
            let _ = f.register_custom("ov_b", "B", Rect::new(30, 45, 50, 20), true);
            let _ = f.register_custom("zero_n", "Z", Rect::new(10, 80, 0, 20), true);
            let _ = f.register_custom("dup_n", "D1", Rect::new(10, 90, 20, 10), true);
            let _ = f.register_custom("dup_n", "D2", Rect::new(40, 90, 20, 10), true);
        });
    });
    let issues = h.lint(32);
    assert!(issues.iter().any(|i| i.kind == LintKind::Oob));
    assert!(issues.iter().any(|i| i.kind == LintKind::Overlap));
    assert!(issues.iter().any(|i| i.kind == LintKind::ZeroSize));
    assert!(issues.iter().any(|i| i.kind == LintKind::DupId));
}

#[test]
fn parity_text_input_editing_and_clipboard() {
    let mut h = TestHarness::new(400, 120, 1).unwrap();
    h.ui.set_clipboard(Some(Box::new(MemoryClipboard::new())));
    let mut buf = String::new();
    let mut submitted = false;

    let draw_ti = |f: &mut UiFrame<'_, '_>, buf: &mut String, submitted: &mut bool| {
        f.col("root", 400, 120, 12, 8, |f| {
            let out = f.text_input("ti", buf, 64, Some("Type..."), 240);
            if out.submitted {
                *submitted = true;
            }
        });
    };

    h.frame(|f| draw_ti(f, &mut buf, &mut submitted));
    assert!(h.click("ti", |f| draw_ti(f, &mut buf, &mut submitted)));
    h.type_text("hello world", |f| draw_ti(f, &mut buf, &mut submitted));
    assert_eq!(buf, "hello world");

    h.key(b'w' as u32, MOD_CTRL, |f| draw_ti(f, &mut buf, &mut submitted));
    assert_eq!(buf, "hello ");

    h.key(b'a' as u32, MOD_CTRL, |f| draw_ti(f, &mut buf, &mut submitted));
    h.key(b'c' as u32, MOD_CTRL, |f| draw_ti(f, &mut buf, &mut submitted));
    let mut clip = String::new();
    assert!(h.ui.clipboard_read(&mut clip));
    assert_eq!(clip, "hello ");

    h.key(b'u' as u32, MOD_CTRL, |f| draw_ti(f, &mut buf, &mut submitted));
    assert_eq!(buf, "");

    h.key(b'v' as u32, MOD_CTRL, |f| draw_ti(f, &mut buf, &mut submitted));
    assert_eq!(buf, "hello ");

    h.key(KEY_KP_ENTER, 0, |f| draw_ti(f, &mut buf, &mut submitted));
    assert!(submitted);
}

#[test]
fn parity_scroll_list_overflow_and_tab_focus() {
    let mut h = TestHarness::new(400, 260, 1).unwrap();
    let mut st = ScrollState {
        selected_idx: 0,
        ..ScrollState::default()
    };

    let draw_list = |f: &mut UiFrame<'_, '_>, st: &mut ScrollState, count: usize| {
        f.col("root", 400, 260, 8, 6, |f| {
            let _ = f.button("b_top", "Top", BtnStyle::Normal);
            *st = f.scroll_list("sl", *st, count, 24, 140, |f, _idx, item| {
                f.list_item_text(&item, "Item", 0);
            });
            let _ = f.button("b_bot", "Bottom", BtnStyle::Normal);
        });
    };

    h.frame(|f| draw_list(f, &mut st, 100_000_000));
    assert!(st.visible_last >= st.visible_first);

    h.ui.set_focus("b_top");
    h.key(KEY_TAB, 0, |f| draw_list(f, &mut st, 100));
    assert_eq!(h.ui.focused_id(), "sl");
    h.key(KEY_TAB, 0, |f| draw_list(f, &mut st, 100));
    assert_eq!(h.ui.focused_id(), "b_bot");

    h.ui.set_focus("sl");
    h.key(KEY_DOWN, 0, |f| draw_list(f, &mut st, 100));
    assert_eq!(st.selected_idx, 1);
    h.key(KEY_HOME, 0, |f| draw_list(f, &mut st, 100));
    assert_eq!(st.selected_idx, 0);
    h.key(KEY_UP, 0, |f| draw_list(f, &mut st, 100));
    assert_eq!(st.selected_idx, 0);

    let mut empty_st = ScrollState::default();
    h.frame(|f| draw_list(f, &mut empty_st, 0));
    assert!(h.click("sl", |f| draw_list(f, &mut empty_st, 0)));
}

#[test]
fn parity_ergonomics_modal_and_hidpi_resize() {
    let mut h = TestHarness::new(640, 420, 1).unwrap();
    let mut modal = true;
    let mut bg_clicks = 0i32;
    let mut modal_clicks = 0i32;
    let mut sel_idx = 0usize;

    let draw_scene = |f: &mut UiFrame<'_, '_>,
                      modal: bool,
                      bg_clicks: &mut i32,
                      modal_clicks: &mut i32,
                      sel_idx: &mut usize| {
        let th = f.ui.theme;
        f.topbar("tb", 36, |f| {
            f.label("title", "App", th.text_pri);
            let _ = f.right_badge("bdg", "OK", th.green, th.green_bg, th.green_bdr, false);
        });
        f.body("body", 0, 12, 8, |f| {
            f.label_centered("ctr", "Centered", th.text_sec);
            if f.button("bg_btn", "Background", BtnStyle::Normal) {
                *bg_clicks += 1;
            }
            let _ = f.select("sel", "Mode", &["Alpha", "Beta"], sel_idx);
            let _ = f.kv_row("kv", "Key", "Val", th.text_pri, false);
        });
        let _ = f.modal("mdl", "Confirm", 240, 140, modal, |f| {
            if f.button("mdl_ok", "Confirm", BtnStyle::Primary) {
                *modal_clicks += 1;
            }
        });
    };

    h.frame(|f| draw_scene(f, modal, &mut bg_clicks, &mut modal_clicks, &mut sel_idx));
    assert!(h.lint(32).is_empty());

    assert!(h.click("bg_btn", |f| {
        draw_scene(f, modal, &mut bg_clicks, &mut modal_clicks, &mut sel_idx)
    }));
    assert_eq!(bg_clicks, 0);

    assert!(h.click("mdl_ok", |f| {
        draw_scene(f, modal, &mut bg_clicks, &mut modal_clicks, &mut sel_idx)
    }));
    assert_eq!(modal_clicks, 1);

    modal = false;
    assert!(h.resize(1280, 840, 2));
    h.frame(|f| draw_scene(f, modal, &mut bg_clicks, &mut modal_clicks, &mut sel_idx));
    assert!(h.lint(32).is_empty());
    let tb = h.find("tb").unwrap();
    assert_eq!(tb.rect.h, 72);
}

#[test]
fn parity_toml_and_helpers() {
    let mut pairs: Vec<(String, String, String)> = Vec::new();
    let sample = "[app]\nname = \"kbit\\napp\"\nwidth = 640\nflag = true\n# comment\n[colors]\nbg = \"#112233\"\n";
    assert!(toml::parse_str(sample, |s, k, v| {
        pairs.push((s.to_owned(), k.to_owned(), v.to_owned()));
    }));
    assert!(pairs.iter().any(|(s, k, v)| s == "app" && k == "name" && v == "kbit\napp"));
    assert!(pairs.iter().any(|(s, k, v)| s == "app" && k == "width" && v == "640"));
    assert!(pairs.iter().any(|(s, k, v)| s == "colors" && k == "bg" && v == "#112233"));

    assert_eq!(toml::parse_bool("true"), Some(true));
    assert_eq!(toml::parse_bool("false"), Some(false));
    assert_eq!(toml::parse_bool("maybe"), None);
    assert_eq!(toml::parse_int("42", 0, 100), Some(42));
    assert_eq!(toml::parse_int("999", 0, 100), Some(100));
    assert_eq!(toml::parse_int("abc", 0, 100), None);
    assert!((toml::parse_double("3.5", 0.0, 10.0).unwrap() - 3.5).abs() < 1e-9);
    assert_eq!(toml::parse_hex_rgb("#112233"), Some(0x11_22_33));
    assert_eq!(toml::parse_hex_rgb("112233"), Some(0x11_22_33));
    assert_eq!(toml::parse_hex_rgb("zzzzzz"), None);
    assert_eq!(toml::parse_hex_byte("FF"), Some(255));
    assert_eq!(toml::parse_hex_byte("0xFF"), None);

    let mut esc = String::new();
    toml::escape("a\"b\\c\nd\t", &mut esc);
    assert_eq!(esc, "a\\\"b\\\\c\\nd\\t");

    let mut buf = [0u8; 8];
    assert!(toml::escape_into_buf("hello", &mut buf).is_some());
    assert!(toml::escape_into_buf("a\"b\\c\nd\tefg", &mut buf).is_none());

    let tmp_dir = std::env::temp_dir().join("kbit_parity_toml_boot");
    let _ = std::fs::remove_dir_all(&tmp_dir);
    let boot_path = tmp_dir.join("cfg.toml");
    assert!(toml::bootstrap(&boot_path, None, Some("k = 1\n")));
    assert_eq!(std::fs::read_to_string(&boot_path).unwrap(), "k = 1\n");
    assert!(toml::bootstrap(&boot_path, None, Some("k = 2\n")));
    assert_eq!(std::fs::read_to_string(&boot_path).unwrap(), "k = 1\n");
    let _ = std::fs::remove_dir_all(&tmp_dir);

    let cfg = toml::config_path("kbit_test", "config.toml");
    assert!(cfg.is_some());
}

#[test]
fn parity_font_metrics_and_wrap() {
    let s = "a→b";
    assert_eq!(font::x_for_byte(s, 0, 1), 0);
    assert_eq!(font::x_for_byte(s, 1, 1), FONT_W);
    assert_eq!(font::x_for_byte(s, 4, 1), 2 * FONT_W);
    assert_eq!(font::byte_for_x(s, 0, 1), 0);
    assert_eq!(font::byte_for_x(s, FONT_W - 1, 1), 1);
    assert_eq!(font::byte_for_x(s, FONT_W + 1, 1), 1);
    assert_eq!(font::byte_for_x(s, 2 * FONT_W, 1), 4);

    let hard = "ab\r\ncd\n\nef";
    let mut off = 0usize;
    let mut lines = Vec::new();
    while let Some(vlen) = font::wrap_next(hard, 400, 1, &mut off) {
        lines.push(vlen);
    }
    assert_eq!(lines, vec![2, 2, 0, 2]);

    let url = "https://example.com/very/long/path";
    let mut uoff = 0usize;
    let mut count = 0;
    while font::wrap_next(url, 8 * FONT_W, 1, &mut uoff).is_some() {
        count += 1;
        assert!(count < 20);
    }
    assert!(count >= 4);

    let narrow = "a→b•c";
    let mut noff = 0usize;
    let mut nlines = 0;
    while font::wrap_next(narrow, 1, 1, &mut noff).is_some() {
        nlines += 1;
        assert!(nlines <= 10);
    }
    assert_eq!(nlines, 5);
}

#[test]
fn parity_text_input_ex_label_and_view() {
    let mut h = TestHarness::new(500, 320, 1).unwrap();
    h.ui.set_clipboard(Some(Box::new(MemoryClipboard::new())));
    h.ui.set_primary(Some(Box::new(MemoryClipboard::new())));
    let mut buf = String::from("hello world");
    let mut pw_buf = String::from("secret123");
    let mut tv_scroll = 0i32;

    let draw_scene = |f: &mut UiFrame<'_, '_>,
                      buf: &mut String,
                      pw_buf: &mut String,
                      tv_scroll: &mut i32| {
        let th = f.ui.theme;
        f.col("root", 500, 320, 12, 8, |f| {
            let opts = TextInputOpts {
                locked_suffix: Some(".txt"),
                ..TextInputOpts::default()
            };
            let _ = f.text_input_opts("ti_ex", buf, 64, 180, &opts);
            let pw_opts = TextInputOpts {
                password: true,
                ..TextInputOpts::default()
            };
            let _ = f.text_input_opts("ti_pw", pw_buf, 64, 180, &pw_opts);
            let _ = f.label_selectable("lbl_sel", "Selectable text here", th.text_pri);
            let _ = f.text_view(
                "tv",
                "Line one\nLine two\nLine three\nLine four\nLine five\nLine six\nLine seven",
                72,
                tv_scroll,
            );
        });
    };

    h.frame(|f| draw_scene(f, &mut buf, &mut pw_buf, &mut tv_scroll));
    let pw_node = h.find("ti_pw").unwrap();
    assert!(!pw_node.value.as_str().contains("secret123"));

    assert!(h.click("ti_pw", |f| {
        draw_scene(f, &mut buf, &mut pw_buf, &mut tv_scroll)
    }));
    h.key(b'a' as u32, MOD_CTRL, |f| {
        draw_scene(f, &mut buf, &mut pw_buf, &mut tv_scroll)
    });
    h.key(b'c' as u32, MOD_CTRL, |f| {
        draw_scene(f, &mut buf, &mut pw_buf, &mut tv_scroll)
    });
    let mut clip = String::new();
    assert!(!h.ui.clipboard_read(&mut clip) || !clip.contains("secret123"));

    assert!(h.dblclick("ti_ex", |f| {
        draw_scene(f, &mut buf, &mut pw_buf, &mut tv_scroll)
    }));
    h.key(b'c' as u32, MOD_CTRL, |f| {
        draw_scene(f, &mut buf, &mut pw_buf, &mut tv_scroll)
    });
    assert!(h.ui.clipboard_read(&mut clip));
    assert!(!clip.is_empty());

    assert!(h.ui.primary_write("PRIM"));
    let ti_r = h.find("ti_ex").unwrap().rect;
    h.mclick_xy(ti_r.x + 12, ti_r.y + ti_r.h / 2, |f| {
        draw_scene(f, &mut buf, &mut pw_buf, &mut tv_scroll)
    });
    assert!(buf.contains("PRIM"));

    let tv_r = h.find("tv").unwrap().rect;
    h.drag_xy(tv_r.x + 8, tv_r.y + 8, tv_r.x + 64, tv_r.y + 40, 4, |f| {
        draw_scene(f, &mut buf, &mut pw_buf, &mut tv_scroll)
    });
    h.key(b'c' as u32, MOD_CTRL, |f| {
        draw_scene(f, &mut buf, &mut pw_buf, &mut tv_scroll)
    });
    assert!(h.ui.clipboard_read(&mut clip));
    assert!(clip.contains('\n'));

    assert!(h.scroll(Some("tv"), 3.0, |f| {
        draw_scene(f, &mut buf, &mut pw_buf, &mut tv_scroll)
    }));
    assert!(tv_scroll > 0);
}

#[test]
fn parity_scroll_table_split_grid_canvas() {
    let mut h = TestHarness::new(640, 420, 1).unwrap();
    let mut ratio = 0.5f32;
    let mut tbl_scroll = 0i32;
    let mut sort = TableSort {
        sort_col: 0,
        sort_desc: false,
    };
    let mut cols = [
        TableCol {
            label: "Name",
            width: 120.0,
            min_width: 50.0,
            resizable: true,
            sortable: true,
        },
        TableCol {
            label: "Size",
            width: 0.0,
            min_width: 50.0,
            resizable: false,
            sortable: true,
        },
    ];
    let mut sel_row = 0usize;
    let mut cv_rclick = false;
    let mut cv_dbl = false;
    let mut cv_hscroll = 0.0f64;

    let draw_scene = |f: &mut UiFrame<'_, '_>,
                      ratio: &mut f32,
                      tbl_scroll: &mut i32,
                      sort: &mut TableSort,
                      cols: &mut [TableCol<'_>; 2],
                      sel_row: &mut usize,
                      cv_rclick: &mut bool,
                      cv_dbl: &mut bool,
                      cv_hscroll: &mut f64| {
        let th = f.ui.theme;
        f.col("root", 640, 420, 8, 6, |f| {
            *ratio = f
                .split_drag("sp", false, *ratio, 0.2, 0.8, 6, |f, pane| {
                    if pane == 0 {
                        f.table("tbl", cols, tbl_scroll, None, 240, Some(sort), 180, |f, tb| {
                            for r in 0..10usize {
                                if f.table_row(tb, r, 24, r == *sel_row, |f, row| {
                                    f.cell_text(row.cell(0), "Row", th.text_pri);
                                }) {
                                    *sel_row = r;
                                }
                            }
                        });
                    } else {
                        f.col("rhs", 0, 0, 0, 6, |f| {
                            f.grid("grid", 3, 4, 24, |_f, g| {
                                let g0 = g.cell(2);
                                let g1 = g.cell(1);
                                assert!(g0.w > g1.w);
                            });
                            f.canvas("cv", 200, 120, |f, cs| {
                                if cs.right_clicked {
                                    *cv_rclick = true;
                                }
                                if cs.double_clicked {
                                    *cv_dbl = true;
                                }
                                if cs.scroll_x != 0.0 {
                                    *cv_hscroll = cs.scroll_x;
                                }
                                f.with_canvas(|c| {
                                    draw::rect(c, cs.rect, 0x22_33_44);
                                });
                            });
                        });
                    }
                })
                .ratio;
        });
    };

    h.frame(|f| {
        draw_scene(
            f,
            &mut ratio,
            &mut tbl_scroll,
            &mut sort,
            &mut cols,
            &mut sel_row,
            &mut cv_rclick,
            &mut cv_dbl,
            &mut cv_hscroll,
        )
    });
    let tbl_r = h.find("tbl").unwrap().rect;
    h.click_xy(tbl_r.x + 20, tbl_r.y + 10, |f| {
        draw_scene(
            f,
            &mut ratio,
            &mut tbl_scroll,
            &mut sort,
            &mut cols,
            &mut sel_row,
            &mut cv_rclick,
            &mut cv_dbl,
            &mut cv_hscroll,
        )
    });
    assert!(sort.sort_desc);

    let cv_r = h.find("cv").unwrap().rect;
    h.rclick_xy(cv_r.x + 20, cv_r.y + 20, |f| {
        draw_scene(
            f,
            &mut ratio,
            &mut tbl_scroll,
            &mut sort,
            &mut cols,
            &mut sel_row,
            &mut cv_rclick,
            &mut cv_dbl,
            &mut cv_hscroll,
        )
    });
    assert!(cv_rclick);

    h.dblclick_xy(cv_r.x + 20, cv_r.y + 20, |f| {
        draw_scene(
            f,
            &mut ratio,
            &mut tbl_scroll,
            &mut sort,
            &mut cols,
            &mut sel_row,
            &mut cv_rclick,
            &mut cv_dbl,
            &mut cv_hscroll,
        )
    });
    assert!(cv_dbl);

    assert!(h.hscroll(Some("cv"), 2.5, 0.0, |f| {
        draw_scene(
            f,
            &mut ratio,
            &mut tbl_scroll,
            &mut sort,
            &mut cols,
            &mut sel_row,
            &mut cv_rclick,
            &mut cv_dbl,
            &mut cv_hscroll,
        )
    }));
    assert!((cv_hscroll - 2.5).abs() < 1e-6);

    let sp_r = h.find_by_kind(WidgetKind::SplitHandle).next().unwrap().rect;
    h.drag_xy(sp_r.x + sp_r.w / 2, sp_r.y + 40, sp_r.x + 120, sp_r.y + 40, 4, |f| {
        draw_scene(
            f,
            &mut ratio,
            &mut tbl_scroll,
            &mut sort,
            &mut cols,
            &mut sel_row,
            &mut cv_rclick,
            &mut cv_dbl,
            &mut cv_hscroll,
        )
    });
    assert!(ratio > 0.5 && ratio <= 0.8);
}

#[test]
fn parity_widgets_and_overlays() {
    let mut h = TestHarness::new(560, 360, 1).unwrap();
    let mut step = 5i32;
    let mut chip_sel = false;
    let mut chip_rm = false;
    let mut acc_open = false;
    let mut pop_open = true;
    let mut ctx_open = false;
    let mut ctx_x = 120i32;
    let mut ctx_y = 120i32;
    let mut ctx_picked = -1i32;
    let mut dd_open = false;
    let mut dd_idx = 0usize;
    let mut bg_hits = 0i32;

    let draw_scene = |f: &mut UiFrame<'_, '_>,
                      step: &mut i32,
                      chip_sel: &mut bool,
                      chip_rm: &mut bool,
                      acc_open: &mut bool,
                      pop_open: &mut bool,
                      ctx_open: &mut bool,
                      ctx_x: &mut i32,
                      ctx_y: &mut i32,
                      ctx_picked: &mut i32,
                      dd_open: &mut bool,
                      dd_idx: &mut usize,
                      bg_hits: &mut i32| {
        let th = f.ui.theme;
        f.col("root", 560, 360, 12, 8, |f| {
            let _ = f.stepper_i("stp", "Count", step, 0, 10, 1);
            let chp = f.chip("chp", "Tag", *chip_sel, true);
            if chp.clicked {
                *chip_sel = !*chip_sel;
            }
            if chp.removed {
                *chip_rm = true;
            }
            *acc_open = f.accordion("acc", "More", *acc_open, |f| {
                f.label("acc_in", "Inside", th.text_pri);
            });
            if f.button("bg_b", "Bg", BtnStyle::Normal) {
                *bg_hits += 1;
            }
            let _ = dd_open;
            let _ = f.dropdown("dd", "Choice", &["A", "B", "C"], dd_idx);
        });

        let anchor = Rect::new(200, 40, 80, 24);
        if f.popover("pop", anchor, 140, 72, *pop_open, |f| {
            let _ = f.button("pop_b", "Act", BtnStyle::Primary);
        })
        .dismissed
        {
            *pop_open = false;
        }
        let next_ctx = f.context_menu(
            "ctx",
            MenuState {
                open: *ctx_open,
                ax: *ctx_x,
                ay: *ctx_y,
            },
            140,
            |f| {
                if f.context_menu_item("First", None, false) {
                    *ctx_picked = 0;
                }
                f.context_menu_sep();
                if f.context_menu_item("Disabled", None, true) {
                    *ctx_picked = 1;
                }
                if f.context_menu_item("Second", None, false) {
                    *ctx_picked = 2;
                }
            },
        );
        *ctx_open = next_ctx.open;
        *ctx_x = next_ctx.ax;
        *ctx_y = next_ctx.ay;
        f.tooltip(Rect::new(400, 10, 80, 24), "Tip");
    };

    h.frame(|f| {
        draw_scene(
            f, &mut step, &mut chip_sel, &mut chip_rm, &mut acc_open, &mut pop_open,
            &mut ctx_open, &mut ctx_x, &mut ctx_y, &mut ctx_picked, &mut dd_open, &mut dd_idx,
            &mut bg_hits,
        )
    });
    assert!(pop_open);
    assert!(h.click("pop_b", |f| {
        draw_scene(
            f, &mut step, &mut chip_sel, &mut chip_rm, &mut acc_open, &mut pop_open,
            &mut ctx_open, &mut ctx_x, &mut ctx_y, &mut ctx_picked, &mut dd_open, &mut dd_idx,
            &mut bg_hits,
        )
    }));
    let bg_r = h.find("bg_b").unwrap().rect;
    h.click_xy(bg_r.x + 8, bg_r.y + 8, |f| {
        draw_scene(
            f, &mut step, &mut chip_sel, &mut chip_rm, &mut acc_open, &mut pop_open,
            &mut ctx_open, &mut ctx_x, &mut ctx_y, &mut ctx_picked, &mut dd_open, &mut dd_idx,
            &mut bg_hits,
        )
    });
    assert!(!pop_open);
    assert_eq!(bg_hits, 0);

    h.ui.set_focus("stp");
    h.key(KEY_END, 0, |f| {
        draw_scene(
            f, &mut step, &mut chip_sel, &mut chip_rm, &mut acc_open, &mut pop_open,
            &mut ctx_open, &mut ctx_x, &mut ctx_y, &mut ctx_picked, &mut dd_open, &mut dd_idx,
            &mut bg_hits,
        )
    });
    assert_eq!(step, 10);
    h.key(KEY_HOME, 0, |f| {
        draw_scene(
            f, &mut step, &mut chip_sel, &mut chip_rm, &mut acc_open, &mut pop_open,
            &mut ctx_open, &mut ctx_x, &mut ctx_y, &mut ctx_picked, &mut dd_open, &mut dd_idx,
            &mut bg_hits,
        )
    });
    assert_eq!(step, 0);

    assert!(h.click("acc", |f| {
        draw_scene(
            f, &mut step, &mut chip_sel, &mut chip_rm, &mut acc_open, &mut pop_open,
            &mut ctx_open, &mut ctx_x, &mut ctx_y, &mut ctx_picked, &mut dd_open, &mut dd_idx,
            &mut bg_hits,
        )
    }));
    assert!(acc_open);

    ctx_open = true;
    h.frame(|f| {
        draw_scene(
            f, &mut step, &mut chip_sel, &mut chip_rm, &mut acc_open, &mut pop_open,
            &mut ctx_open, &mut ctx_x, &mut ctx_y, &mut ctx_picked, &mut dd_open, &mut dd_idx,
            &mut bg_hits,
        )
    });
    h.key(KEY_DOWN, 0, |f| {
        draw_scene(
            f, &mut step, &mut chip_sel, &mut chip_rm, &mut acc_open, &mut pop_open,
            &mut ctx_open, &mut ctx_x, &mut ctx_y, &mut ctx_picked, &mut dd_open, &mut dd_idx,
            &mut bg_hits,
        )
    });
    h.key(KEY_DOWN, 0, |f| {
        draw_scene(
            f, &mut step, &mut chip_sel, &mut chip_rm, &mut acc_open, &mut pop_open,
            &mut ctx_open, &mut ctx_x, &mut ctx_y, &mut ctx_picked, &mut dd_open, &mut dd_idx,
            &mut bg_hits,
        )
    });
    h.key(KEY_RETURN, 0, |f| {
        draw_scene(
            f, &mut step, &mut chip_sel, &mut chip_rm, &mut acc_open, &mut pop_open,
            &mut ctx_open, &mut ctx_x, &mut ctx_y, &mut ctx_picked, &mut dd_open, &mut dd_idx,
            &mut bg_hits,
        )
    });
    assert_eq!(ctx_picked, 2);
    assert!(!ctx_open);

    h.frame(|f| {
        draw_scene(
            f, &mut step, &mut chip_sel, &mut chip_rm, &mut acc_open, &mut pop_open,
            &mut ctx_open, &mut ctx_x, &mut ctx_y, &mut ctx_picked, &mut dd_open, &mut dd_idx,
            &mut bg_hits,
        )
    });
    h.move_to(410, 20, |f| {
        draw_scene(
            f, &mut step, &mut chip_sel, &mut chip_rm, &mut acc_open, &mut pop_open,
            &mut ctx_open, &mut ctx_x, &mut ctx_y, &mut ctx_picked, &mut dd_open, &mut dd_idx,
            &mut bg_hits,
        )
    });
    assert!(h.find_by_kind(WidgetKind::Tooltip).next().is_none());
    h.advance_ms(450);
    h.frame(|f| {
        draw_scene(
            f, &mut step, &mut chip_sel, &mut chip_rm, &mut acc_open, &mut pop_open,
            &mut ctx_open, &mut ctx_x, &mut ctx_y, &mut ctx_picked, &mut dd_open, &mut dd_idx,
            &mut bg_hits,
        )
    });
    assert!(h.find_by_kind(WidgetKind::Tooltip).next().is_some());
}

#[test]
fn parity_input_dirty_leave_multiclick_shortcut() {
    let mut h = TestHarness::new(400, 200, 1).unwrap();
    let mut ti = String::from("abc");
    let draw_s = |f: &mut UiFrame<'_, '_>, ti: &mut String| {
        f.col("root", 400, 200, 12, 8, |f| {
            let _ = f.button("b1", "One", BtnStyle::Normal);
            let _ = f.text_input("ti", ti, 64, None, 160);
        });
    };
    h.frame(|f| draw_s(f, &mut ti));
    assert!(h.ui.mouse_move(380, 180));
    h.frame(|f| draw_s(f, &mut ti));
    assert!(!h.ui.mouse_move(385, 185));
    let b1 = h.find("b1").unwrap().rect;
    assert!(h.ui.mouse_move(b1.x + 4, b1.y + 4));

    h.ui.mouse_button_time(10, 10, BTN_LEFT, true, 1000);
    assert_eq!(h.ui.click_count(), 1);
    h.ui.mouse_button_time(10, 10, BTN_LEFT, false, 1020);
    h.ui.mouse_button_time(10, 10, BTN_LEFT, true, 1080);
    assert_eq!(h.ui.click_count(), 2);
    h.ui.mouse_button_time(10, 10, BTN_LEFT, false, 1100);
    h.ui.mouse_button_time(10, 10, BTN_LEFT, true, 1160);
    assert_eq!(h.ui.click_count(), 3);
    h.ui.mouse_button_time(10, 10, BTN_LEFT, false, 1180);
    h.ui.mouse_button_time(10, 10, BTN_LEFT, true, 1240);
    assert_eq!(h.ui.click_count(), 1);
    h.ui.resize_id.set("split_x");
    h.ui.mouse_leave();
    assert_eq!(h.ui.resize_id.as_str(), "split_x");
    h.ui.mouse_button_time(10, 10, BTN_LEFT, false, 1260);
    h.ui.mouse_leave();
    assert!(h.ui.resize_id.is_empty());

    h.ui.clear_focus();
    h.ui.key(b'S' as u32, MOD_CTRL, "");
    assert!(h.ui.shortcut(b's' as u32, MOD_CTRL));
    assert!(!h.ui.shortcut(b's' as u32, MOD_CTRL));

    h.ui.set_focus("ti");
    h.frame(|f| draw_s(f, &mut ti));
    h.ui.key(b'c' as u32, MOD_CTRL, "");
    assert!(!h.ui.shortcut(b'c' as u32, MOD_CTRL));
}

#[test]
fn parity_overlay_z_order() {
    let mut h = TestHarness::new(400, 260, 1).unwrap();
    let mut dd_idx = 0usize;
    let mut buf = String::from("underneath");

    let draw_s = |f: &mut UiFrame<'_, '_>, dd_idx: &mut usize, buf: &mut String| {
        f.col("root", 400, 260, 12, 8, |f| {
            let _ = f.dropdown("dd", "Pick", &["Alpha", "Beta", "Gamma"], dd_idx);
            let _ = f.text_input("ti", buf, 64, None, 376);
        });
    };
    h.frame(|f| draw_s(f, &mut dd_idx, &mut buf));
    assert!(h.click("dd", |f| draw_s(f, &mut dd_idx, &mut buf)));
    let pop_r = h.find("dd_menu").unwrap().rect;
    let ti_r = h.find("ti").unwrap().rect;
    let inter = pop_r.intersect(ti_r);
    assert!(!inter.is_empty());
    let ox = inter.x + inter.w / 2;
    let oy = inter.y + inter.h / 2;
    h.move_to(ox, oy, |f| {
        draw_s(f, &mut dd_idx, &mut buf)
    });
    assert_eq!(h.ui.cursor(), Cursor::Pointer);
    assert!(!h.find("ti").unwrap().hovered);
    h.click_xy(ox, oy, |f| {
        draw_s(f, &mut dd_idx, &mut buf)
    });
    assert!(h.find("dd_menu").is_none());
    assert_ne!(h.ui.focused_id(), "ti");
}

#[test]
fn parity_font_backend_styled_and_glyphs() {
    let _guard = BackendGuard;
    let calls = Rc::new(Cell::new(0));
    let last_style = Rc::new(Cell::new(0u32));
    font::set_backend(Some(Rc::new(CountingFontBackend {
        calls: Rc::clone(&calls),
        last_style: Rc::clone(&last_style),
        cell_w: 10,
        cell_h: 20,
    })));
    assert!(font::has_backend());
    assert_eq!(font::line_height(1), 20);
    assert_eq!(font::glyph_width(b'A' as u32, 1), 10);

    let mut px = vec![0u32; 200 * 60];
    let mut c = Canvas::new(&mut px, 200, 60, 200, 1);
    let _ = draw::text(&mut c, 0, 0, "ab", 0xFF_FF_FF);
    assert_eq!(calls.get(), 2);
    let _ = draw::text_clipped(&mut c, 0, 20, 15, "abcd", 0xFF_FF_FF);
    assert!(calls.get() > 2);
    let prev = calls.get();
    let _ = draw::text_styled(
        &mut c,
        0,
        0,
        "xy",
        0xFF_FF_FF,
        TextStyle::BOLD | TextStyle::UNDERLINE,
    );
    assert_eq!(calls.get(), prev + 2);
    assert_eq!(last_style.get(), (TextStyle::BOLD | TextStyle::UNDERLINE).bits());
    let prev2 = calls.get();
    let _ = draw::text_styled_clipped(&mut c, 0, 0, 100, "z", 0xFF_FF_FF, TextStyle::ITALIC);
    assert_eq!(calls.get(), prev2 + 1);
    assert_eq!(last_style.get(), TextStyle::ITALIC.bits());
    let prev3 = calls.get();
    draw::text_selected(&mut c, 0, 0, "hi", 0, 2, 0xFF_FF_FF, 0x00_44_AA, 0xFF_FF_FF);
    assert_eq!(calls.get(), prev3 + 2);

    font::set_backend(None);
    let fallback = font::glyph_bitmap(0xFFFD);
    let extra_cps: [u32; 21] = [
        0x2018, 0x2019, 0x201C, 0x201D, 0x2013, 0x2014, 0x2022, 0x2026, 0x2190, 0x2191, 0x2192,
        0x2193, 0x25B2, 0x25BC, 0x25B6, 0x25C0, 0x2713, 0x2715, 0x00B0, 0x00B1, 0x00D7,
    ];
    for cp in extra_cps {
        assert_ne!(font::glyph_bitmap(cp), fallback, "missing glyph U+{cp:04X}");
    }
}

#[test]
fn parity_draw_image_and_scaled() {
    let mut px = vec![0xFF10_2030u32; 32 * 32];
    let mut c = Canvas::new(&mut px, 32, 32, 32, 1);
    let src_xrgb = [0xFFAA_BBCCu32; 4];
    let img_xrgb = Image {
        px: &src_xrgb,
        w: 2,
        h: 2,
        stride: 2,
        fmt: ImgFmt::Xrgb8888,
    };
    draw::image(&mut c, 4, 4, &img_xrgb, 0);
    assert_eq!(c.px[4 * 32 + 4], 0xFF10_2030);
    draw::image(&mut c, 4, 4, &img_xrgb, 255);
    assert_eq!(c.px[4 * 32 + 4], 0xFFAA_BBCC);

    let src_premul = [0xFFFF_0000u32, 0x0000_0000u32, 0xFFFF_0000u32, 0x0000_0000u32];
    let img_argb = Image {
        px: &src_premul,
        w: 2,
        h: 2,
        stride: 2,
        fmt: ImgFmt::Argb8888,
    };
    draw::clear(&mut c, 0x00_FF_00);
    draw::image_scaled(&mut c, Rect::new(0, 0, 8, 8), &img_argb, true, 255);
    for p in &c.px[0..8] {
        let r = (*p >> 16) & 0xFF;
        let g = (*p >> 8) & 0xFF;
        let b = *p & 0xFF;
        assert_eq!(b, 0);
        assert!(r + g >= 245 && r + g <= 265);
    }

    let src_rgba = [0xFF00_00FFu32; 4];
    let img_rgba = Image {
        px: &src_rgba,
        w: 2,
        h: 2,
        stride: 2,
        fmt: ImgFmt::Rgba8888,
    };
    draw::clear(&mut c, 0x00_00_00);
    draw::image(&mut c, 10, 10, &img_rgba, 255);
    assert_eq!(c.px[10 * 32 + 10], 0xFFFF_0000);
}

#[test]
fn parity_overflow_and_lint() {
    let mut h = TestHarness::new(400, 400, 1).unwrap();
    h.frame(|f| {
        f.col("root", 400, 400, 0, 0, |f| {
            for i in 0..(UI_MAX_NODES + 4) {
                let id = format!("n{i}");
                let _ = f.register_custom(&id, "", Rect::new((i as i32) % 300, 0, 1, 1), false);
            }
        });
    });
    assert!(h.ui.overflowed());
    assert_eq!(h.ui.overflow_count(), 5);
    let issues = h.lint(64);
    assert!(issues.iter().any(|i| i.id_a.eq_str("node_overflow")));
}

#[test]
fn parity_anim_step_and_timer() {
    let mut ui = Ui::new();
    let mut a = Anim::new(0.0);
    ui.set_time(1000);
    let v0 = ui.anim_step(&mut a, 1.0, 200, Ease::Linear);
    assert!((v0 - 0.0).abs() < 1e-6);
    assert!(ui.next_timer_ms() > 0);
    ui.set_time(1100);
    let v1 = ui.anim_step(&mut a, 1.0, 200, Ease::Linear);
    assert!((v1 - 0.5).abs() < 1e-3);
    ui.set_time(1250);
    let v2 = ui.anim_step(&mut a, 1.0, 200, Ease::Linear);
    assert!((v2 - 1.0).abs() < 1e-6);

    for ease in [Ease::OutQuad, Ease::OutCubic, Ease::InOutQuad] {
        let mut ae = Anim::new(0.0);
        ui.set_time(2000);
        let _ = ui.anim_step(&mut ae, 1.0, 100, ease);
        ui.set_time(2050);
        let mid = ui.anim_step(&mut ae, 1.0, 100, ease);
        assert!(mid > 0.0 && mid < 1.0);
        ui.set_time(2150);
        let fin = ui.anim_step(&mut ae, 1.0, 100, ease);
        assert!((fin - 1.0).abs() < 1e-6);
    }
}

#[test]
fn parity_deferred_popover_and_nested_dropdown() {
    let mut h = TestHarness::new(500, 320, 1).unwrap();
    let mut pop_open = true;
    let mut dd_idx = 0usize;
    let mut pop_clicks = 0i32;

    let draw_s = |f: &mut UiFrame<'_, '_>,
                  pop_open: &mut bool,
                  dd_idx: &mut usize,
                  pop_clicks: &mut i32| {
        f.col("root", 500, 320, 8, 6, |f| {
            let anchor = Rect::new(40, 20, 80, 24);
            if f.popover("pop", anchor, 200, 120, *pop_open, |f| {
                if f.button("pop_btn", "Inside", BtnStyle::Normal) {
                    *pop_clicks += 1;
                }
                let _ = f.dropdown("nest_dd", "Pick", &["X", "Y", "Z"], dd_idx);
            })
            .dismissed
            {
                *pop_open = false;
            }
            f.with_canvas(|c| {
                draw::rect(c, Rect::new(40, 48, 200, 120), 0xFF_00_FF);
            });
        });
    };

    h.frame(|f| draw_s(f, &mut pop_open, &mut dd_idx, &mut pop_clicks));
    assert!(h.click("nest_dd", |f| draw_s(f, &mut pop_open, &mut dd_idx, &mut pop_clicks)));
    assert!(h.find("nest_dd_menu").is_some());
    let pop_r = h.find("pop").unwrap().rect;
    let center_px = h.px[(pop_r.y + 4) as usize * 500 + (pop_r.x + 4) as usize];
    assert_ne!(center_px, 0xFFFF_00FF);

    h.key(KEY_ESCAPE, 0, |f| {
        draw_s(f, &mut pop_open, &mut dd_idx, &mut pop_clicks)
    });
    assert!(h.find("nest_dd_menu").is_none());
    assert!(pop_open);

    assert!(h.click("pop_btn", |f| {
        draw_s(f, &mut pop_open, &mut dd_idx, &mut pop_clicks)
    }));
    assert_eq!(pop_clicks, 1);
    assert!(pop_open);

    h.key(KEY_ESCAPE, 0, |f| {
        draw_s(f, &mut pop_open, &mut dd_idx, &mut pop_clicks)
    });
    assert!(!pop_open);
}

#[test]
fn parity_dnd_and_file_drop() {
    let mut h = TestHarness::new(400, 240, 1).unwrap();
    let mut wrong_drop = false;
    let mut right_drop = false;
    let mut got_payload = Vec::new();
    let mut dropped_file = String::new();

    let draw_s = |f: &mut UiFrame<'_, '_>,
                  wrong_drop: &mut bool,
                  right_drop: &mut bool,
                  got_payload: &mut Vec<u8>,
                  dropped_file: &mut String| {
        f.col("root", 400, 240, 8, 8, |f| {
            let src_r = Rect::new(10, 10, 80, 32);
            let bad_r = Rect::new(120, 10, 80, 32);
            let ok_r = Rect::new(240, 10, 80, 32);
            let _ = f.dnd_source("src", src_r, "item", b"payload42", "Drag");
            let o_bad = f.dnd_target("bad", bad_r, "other");
            if o_bad.dropped {
                *wrong_drop = true;
            }
            let o_ok = f.dnd_target("ok", ok_r, "item");
            if o_ok.dropped {
                *right_drop = true;
                got_payload.clear();
                got_payload.extend_from_slice(f.ui.dnd_payload());
            }
            let drop_zone = Rect::new(10, 100, 200, 80);
            let _ = f.take_drop(drop_zone, dropped_file);
        });
    };

    h.frame(|f| {
        draw_s(
            f,
            &mut wrong_drop,
            &mut right_drop,
            &mut got_payload,
            &mut dropped_file,
        )
    });
    h.drag_xy(40, 24, 150, 24, 4, |f| {
        draw_s(
            f,
            &mut wrong_drop,
            &mut right_drop,
            &mut got_payload,
            &mut dropped_file,
        )
    });
    assert!(!wrong_drop);

    h.drag_xy(40, 24, 270, 24, 4, |f| {
        draw_s(
            f,
            &mut wrong_drop,
            &mut right_drop,
            &mut got_payload,
            &mut dropped_file,
        )
    });
    assert!(right_drop);
    assert_eq!(got_payload, b"payload42");

    h.drop_files(50, 120, "/tmp/demo.txt");
    h.frame(|f| {
        draw_s(
            f,
            &mut wrong_drop,
            &mut right_drop,
            &mut got_payload,
            &mut dropped_file,
        )
    });
    assert_eq!(dropped_file, "/tmp/demo.txt");

    dropped_file.clear();
    h.drop_files(350, 200, "/tmp/missed.txt");
    h.frame(|f| {
        draw_s(
            f,
            &mut wrong_drop,
            &mut right_drop,
            &mut got_payload,
            &mut dropped_file,
        )
    });
    assert!(dropped_file.is_empty());
    h.frame(|f| {
        draw_s(
            f,
            &mut wrong_drop,
            &mut right_drop,
            &mut got_payload,
            &mut dropped_file,
        )
    });
    assert!(dropped_file.is_empty());
}

#[test]
fn parity_ime_preedit_and_commit() {
    let mut h = TestHarness::new(400, 220, 1).unwrap();
    let mut single = String::from("ab");
    let mut multi = String::from("xy");
    let mut ta_scroll = 0i32;

    let draw_s = |f: &mut UiFrame<'_, '_>,
                  single: &mut String,
                  multi: &mut String,
                  ta_scroll: &mut i32| {
        f.col("root", 400, 220, 8, 8, |f| {
            let _ = f.text_input("si", single, 64, None, 200);
            let _ = f.text_area("ta", multi, 128, 80, ta_scroll, &TextAreaOpts::default());
        });
    };

    h.frame(|f| draw_s(f, &mut single, &mut multi, &mut ta_scroll));
    assert!(h.click("si", |f| draw_s(f, &mut single, &mut multi, &mut ta_scroll)));
    h.ime_preedit("ni", 0, 2);
    h.frame(|f| draw_s(f, &mut single, &mut multi, &mut ta_scroll));
    h.ime_commit("你");
    h.frame(|f| draw_s(f, &mut single, &mut multi, &mut ta_scroll));
    assert!(single.contains("你"));

    assert!(h.click("ta", |f| draw_s(f, &mut single, &mut multi, &mut ta_scroll)));
    h.ime_preedit("hao", 0, 3);
    h.frame(|f| draw_s(f, &mut single, &mut multi, &mut ta_scroll));
    h.ime_commit("好\n世");
    h.frame(|f| draw_s(f, &mut single, &mut multi, &mut ta_scroll));
    assert!(multi.contains("好\n世"));
}

#[test]
fn parity_undo_redo_and_persistent_slots() {
    let mut h = TestHarness::new(400, 200, 1).unwrap();
    let mut a = String::new();
    let mut b = String::from("other");

    let draw_s = |f: &mut UiFrame<'_, '_>, a: &mut String, b: &mut String| {
        f.col("root", 400, 200, 8, 8, |f| {
            let _ = f.text_input("a", a, 64, None, 200);
            let _ = f.text_input("b", b, 64, None, 200);
        });
    };

    h.frame(|f| draw_s(f, &mut a, &mut b));
    assert!(h.click("a", |f| draw_s(f, &mut a, &mut b)));
    h.type_text("foo", |f| draw_s(f, &mut a, &mut b));
    h.type_text(" bar", |f| draw_s(f, &mut a, &mut b));
    assert_eq!(a, "foo bar");

    h.key(b'z' as u32, MOD_CTRL, |f| draw_s(f, &mut a, &mut b));
    assert_eq!(a, "foo ");
    h.key(b'z' as u32, MOD_CTRL, |f| draw_s(f, &mut a, &mut b));
    assert_eq!(a, "");

    h.key(b'z' as u32, MOD_CTRL | MOD_SHIFT, |f| draw_s(f, &mut a, &mut b));
    assert_eq!(a, "foo ");
    h.key(b'y' as u32, MOD_CTRL, |f| draw_s(f, &mut a, &mut b));
    assert_eq!(a, "foo bar");

    h.key(KEY_LEFT, 0, |f| draw_s(f, &mut a, &mut b));
    assert!(h.click("b", |f| draw_s(f, &mut a, &mut b)));
    assert!(h.click("a", |f| draw_s(f, &mut a, &mut b)));
    h.type_text("!", |f| draw_s(f, &mut a, &mut b));
    assert!(a.contains('!'));
}

#[test]
fn parity_text_area_multiline() {
    let mut h = TestHarness::new(400, 220, 1).unwrap();
    h.ui.set_clipboard(Some(Box::new(MemoryClipboard::new())));
    let mut buf = String::from("one\ntwo\nthree\nfour\nfive\nsix");
    let mut scroll = 0i32;

    let draw_s = |f: &mut UiFrame<'_, '_>, buf: &mut String, scroll: &mut i32| {
        f.col("root", 400, 220, 8, 8, |f| {
            let _ = f.text_area("ta", buf, 256, 72, scroll, &TextAreaOpts::default());
        });
    };

    h.frame(|f| draw_s(f, &mut buf, &mut scroll));
    let json = h.tree_json();
    assert!(json.contains("\"kind\":\"text_area\""));

    assert!(h.click("ta", |f| draw_s(f, &mut buf, &mut scroll)));
    h.key(KEY_RETURN, 0, |f| draw_s(f, &mut buf, &mut scroll));
    h.type_text("X", |f| draw_s(f, &mut buf, &mut scroll));
    assert!(buf.contains("\nX"));

    h.key(KEY_UP, 0, |f| draw_s(f, &mut buf, &mut scroll));
    h.type_text("Y", |f| draw_s(f, &mut buf, &mut scroll));
    assert!(buf.contains('Y'));

    assert!(h.scroll(Some("ta"), 3.0, |f| draw_s(f, &mut buf, &mut scroll)));
    assert!(scroll > 0);
}

#[test]
fn parity_scroll_area_and_table_nav_hscroll() {
    let mut h = TestHarness::new(420, 320, 1).unwrap();
    let mut sa = ScrollAreaState::default();
    let mut tbl_scroll = 0i32;
    let mut tbl_scroll_x = 0i32;
    let mut sel_row = 0usize;
    let mut activated = false;
    let mut cols = [
        TableCol {
            label: "C0",
            width: 240.0,
            min_width: 60.0,
            resizable: true,
            sortable: false,
        },
        TableCol {
            label: "C1",
            width: 240.0,
            min_width: 60.0,
            resizable: true,
            sortable: false,
        },
    ];

    let draw_s = |f: &mut UiFrame<'_, '_>,
                  sa: &mut ScrollAreaState,
                  cols: &mut [TableCol<'_>; 2],
                  tbl_scroll: &mut i32,
                  tbl_scroll_x: &mut i32,
                  sel_row: &mut usize,
                  activated: &mut bool| {
        let th = f.ui.theme;
        f.col("root", 420, 320, 8, 8, |f| {
            *sa = f.scroll_area("sa", *sa, 240, 80, 400, 0, |f| {
                for i in 0..8 {
                    let id = format!("l{i}");
                    f.label(&id, "Wide content line inside scroll area", th.text_pri);
                }
            });

            f.table("tbl", cols, tbl_scroll, Some(tbl_scroll_x), 480, None, 140, |f, tb| {
                let nav = f.table_nav(tb, 20, 24, sel_row);
                if nav.activated {
                    *activated = true;
                }
                for r in 0..20usize {
                    let _ = f.table_row(tb, r, 24, r == *sel_row, |_f, _row| {});
                }
            });
        });
    };

    h.frame(|f| {
        draw_s(
            f,
            &mut sa,
            &mut cols,
            &mut tbl_scroll,
            &mut tbl_scroll_x,
            &mut sel_row,
            &mut activated,
        )
    });
    h.frame(|f| {
        draw_s(
            f,
            &mut sa,
            &mut cols,
            &mut tbl_scroll,
            &mut tbl_scroll_x,
            &mut sel_row,
            &mut activated,
        )
    });
    assert!(sa.show_vbar);
    assert!(sa.show_hbar);
    assert!(h.hscroll(Some("sa"), 2.0, 0.0, |f| {
        draw_s(
            f,
            &mut sa,
            &mut cols,
            &mut tbl_scroll,
            &mut tbl_scroll_x,
            &mut sel_row,
            &mut activated,
        )
    }));
    assert!(sa.scroll_x > 0);

    assert!(h.hscroll(Some("tbl"), 2.0, 0.0, |f| {
        draw_s(
            f,
            &mut sa,
            &mut cols,
            &mut tbl_scroll,
            &mut tbl_scroll_x,
            &mut sel_row,
            &mut activated,
        )
    }));
    assert!(tbl_scroll_x > 0);

    h.ui.set_focus("tbl");
    h.key(KEY_DOWN, 0, |f| {
        draw_s(
            f,
            &mut sa,
            &mut cols,
            &mut tbl_scroll,
            &mut tbl_scroll_x,
            &mut sel_row,
            &mut activated,
        )
    });
    assert_eq!(sel_row, 1);
    h.key(KEY_PAGE_DOWN, 0, |f| {
        draw_s(
            f,
            &mut sa,
            &mut cols,
            &mut tbl_scroll,
            &mut tbl_scroll_x,
            &mut sel_row,
            &mut activated,
        )
    });
    assert!(sel_row > 1);
    h.key(KEY_END, 0, |f| {
        draw_s(
            f,
            &mut sa,
            &mut cols,
            &mut tbl_scroll,
            &mut tbl_scroll_x,
            &mut sel_row,
            &mut activated,
        )
    });
    assert_eq!(sel_row, 19);
    h.key(KEY_PAGE_UP, 0, |f| {
        draw_s(
            f,
            &mut sa,
            &mut cols,
            &mut tbl_scroll,
            &mut tbl_scroll_x,
            &mut sel_row,
            &mut activated,
        )
    });
    assert!(sel_row < 19);
    h.key(KEY_HOME, 0, |f| {
        draw_s(
            f,
            &mut sa,
            &mut cols,
            &mut tbl_scroll,
            &mut tbl_scroll_x,
            &mut sel_row,
            &mut activated,
        )
    });
    assert_eq!(sel_row, 0);
    h.key(KEY_RETURN, 0, |f| {
        draw_s(
            f,
            &mut sa,
            &mut cols,
            &mut tbl_scroll,
            &mut tbl_scroll_x,
            &mut sel_row,
            &mut activated,
        )
    });
    assert!(activated);
}

#[test]
fn parity_version_and_capabilities() {
    assert_eq!(VERSION_MAJOR, 0);
    assert_eq!(VERSION_MINOR, 5);
    assert_eq!(VERSION_PATCH, 0);
    assert_eq!(VERSION_STR, "0.5.0");
    assert_eq!(version_string(), "0.5.0");

    let caps = capabilities_json();
    assert!(caps.contains("\"widget_count\":34"));
    assert!(caps.contains("\"ui_max_nodes\":384"));
    assert!(caps.contains("\"ui_max_stack\":24"));
    assert!(caps.contains("\"overlay_stack_max\":4"));
    assert!(caps.contains("\"threads\":1"));
    assert!(caps.contains("\"malloc_per_frame\":false"));
    assert!(caps.contains("\"language\":\"Rust\""));
    assert!(caps.contains("\"inspect_socket\""));
}

#[test]
fn parity_historical_regressions_section_a() {
    let mut h = TestHarness::new(560, 380, 1).unwrap();
    let mut acc_open = true;
    let mut sa = ScrollAreaState::default();
    let modal = true;
    h.ui.set_time(1000);
    h.ui.toast("Toast notice", 5000);

    let draw_s = |f: &mut UiFrame<'_, '_>,
                  acc_open: &mut bool,
                  sa: &mut ScrollAreaState,
                  modal: bool| {
        let th = f.ui.theme;
        f.col("root", 560, 380, 8, 8, |f| {
            f.hbox("hb", 400, 40, 4, 8, |f| {
                let _ = f.button("hb_b", "Btn", BtnStyle::Normal);
            });
            *acc_open = f.accordion("acc", "Open", *acc_open, |f| {
                *sa = f.scroll_area("sa", *sa, 240, 64, 0, 0, |f| {
                    f.label("sa0", "Row 0", th.text_pri);
                    f.label("sa1", "Row 1", th.text_pri);
                });
            });
        });
        let _ = f.modal("mdl", "Dialog", 240, 120, modal, |f| {
            let _ = f.button("m1", "One", BtnStyle::Primary);
            let _ = f.button("m2", "Two", BtnStyle::Normal);
        });
    };

    h.frame(|f| draw_s(f, &mut acc_open, &mut sa, modal));
    h.frame(|f| draw_s(f, &mut acc_open, &mut sa, modal));
    assert!(h.lint(32).is_empty());

    let hb = h.find("hb").unwrap().rect;
    let hb_b = h.find("hb_b").unwrap().rect;
    assert!((hb_b.y - hb.y) > 0);

    h.ui.set_focus("m1");
    h.key(KEY_TAB, 0, |f| draw_s(f, &mut acc_open, &mut sa, modal));
    assert_eq!(h.ui.focused_id(), "m2");
    h.key(KEY_TAB, 0, |f| draw_s(f, &mut acc_open, &mut sa, modal));
    assert_eq!(h.ui.focused_id(), "m1");

    let pop_open = true;
    h.frame(|f| {
        f.col("root", 560, 380, 8, 8, |f| {
            let _ = f.popover("pop", Rect::new(20, 20, 80, 24), 160, 100, pop_open, |f| {
                f.canvas("pop_cv", 120, 60, |_f, _cs| {});
            });
        });
    });
    assert_eq!(h.find("pop_cv").unwrap().layer, 1);

    let mut tog = false;
    let mut chk = false;
    let mut rad = 0usize;
    let mut btn_hits = 0i32;
    let mut sel_idx = 0usize;
    let mut dd_idx = 0usize;
    let mut dd_open = false;
    let mut acc2 = false;
    let mut chp_hits = 0i32;
    let draw_kp = |f: &mut UiFrame<'_, '_>,
                   tog: &mut bool,
                   chk: &mut bool,
                   rad: &mut usize,
                   btn_hits: &mut i32,
                   sel_idx: &mut usize,
                   dd_idx: &mut usize,
                   dd_open: &mut bool,
                   acc2: &mut bool,
                   chp_hits: &mut i32| {
        f.col("root", 560, 380, 8, 4, |f| {
            if f.button("kp_btn", "B", BtnStyle::Normal) {
                *btn_hits += 1;
            }
            let _ = f.toggle("kp_tog", "T", tog);
            let _ = f.checkbox("kp_chk", "C", chk);
            let _ = f.radio("kp_rad", "R", rad, 1);
            let _ = f.select("kp_sel", "S", &["A", "B"], sel_idx);
            let _ = dd_open;
            let _ = f.dropdown("kp_dd", "D", &["X", "Y"], dd_idx);
            *acc2 = f.accordion("kp_acc", "A", *acc2, |_f| {});
            if f.chip("kp_chp", "Ch", false, false).clicked {
                *chp_hits += 1;
            }
        });
    };
    h.frame(|f| {
        draw_kp(
            f,
            &mut tog,
            &mut chk,
            &mut rad,
            &mut btn_hits,
            &mut sel_idx,
            &mut dd_idx,
            &mut dd_open,
            &mut acc2,
            &mut chp_hits,
        )
    });
    let mut dd_opened_via_kp = false;
    for id in [
        "kp_btn", "kp_tog", "kp_chk", "kp_rad", "kp_sel", "kp_dd", "kp_acc", "kp_chp",
    ] {
        h.ui.set_focus(id);
        h.key(KEY_KP_ENTER, 0, |f| {
            draw_kp(
                f,
                &mut tog,
                &mut chk,
                &mut rad,
                &mut btn_hits,
                &mut sel_idx,
                &mut dd_idx,
                &mut dd_open,
                &mut acc2,
                &mut chp_hits,
            )
        });
        if id == "kp_dd" {
            dd_opened_via_kp = h.find("kp_dd_menu").is_some();
            h.key(KEY_ESCAPE, 0, |f| {
                draw_kp(
                    f,
                    &mut tog,
                    &mut chk,
                    &mut rad,
                    &mut btn_hits,
                    &mut sel_idx,
                    &mut dd_idx,
                    &mut dd_open,
                    &mut acc2,
                    &mut chp_hits,
                )
            });
        }
    }
    assert_eq!(btn_hits, 1);
    assert!(tog);
    assert!(chk);
    assert_eq!(rad, 1);
    assert_eq!(sel_idx, 1);
    assert!(dd_opened_via_kp);
    assert!(acc2);
    assert_eq!(chp_hits, 1);
}

#[test]
fn parity_counterexamples_ui_overlay_input() {
    fn nest_pops(f: &mut UiFrame<'_, '_>, opens: &mut [bool], i: usize) -> usize {
        let Some((first, rest)) = opens.split_first_mut() else {
            return 0;
        };
        let id = format!("p{i}");
        let mut d = 0usize;
        let res = f.popover(&id, Rect::new(10 + (i as i32) * 12, 10, 60, 20), 120, 80, *first, |f| {
            d = 1 + nest_pops(f, rest, i + 1);
        });
        *first = res.open;
        if res.open { d } else { 0 }
    }

    fn nest_cols(f: &mut UiFrame<'_, '_>, i: usize, max: usize) {
        if i >= max {
            return;
        }
        let id = format!("vb{i}");
        f.col(&id, 400, 300, 2, 2, |f| nest_cols(f, i + 1, max));
    }

    let mut h = TestHarness::new(500, 360, 1).unwrap();
    let mut opens = [true; 6];
    h.frame(|f| {
        f.col("root", 500, 360, 4, 4, |f| {
            let depth = nest_pops(f, &mut opens, 0);
            assert!(depth <= UI_OVERLAY_STACK_MAX);
        });
    });

    h.frame(|f| {
        nest_cols(f, 0, 30);
    });

    h.ui.mouse_button_time(10, 10, BTN_LEFT, true, u32::MAX - 10);
    h.ui.mouse_button_time(10, 10, BTN_LEFT, false, u32::MAX - 5);
    h.ui.mouse_button_time(10, 10, BTN_LEFT, true, 20);
    assert_eq!(h.ui.click_count(), 2);
    h.ui.mouse_button_time(i32::MIN, i32::MAX, BTN_LEFT, false, 30);
    h.ui.mouse_button_time(i32::MAX, i32::MIN, BTN_LEFT, true, 40);
    assert_eq!(h.ui.click_count(), 1);

    let mut ta = String::from("abc");
    let mut ta_scroll = 0i32;
    let draw_ta = |f: &mut UiFrame<'_, '_>, ta: &mut String, ta_scroll: &mut i32| {
        f.col("root", 500, 360, 8, 8, |f| {
            let _ = f.text_area("ta", ta, 128, 80, ta_scroll, &TextAreaOpts::default());
        });
    };
    h.frame(|f| draw_ta(f, &mut ta, &mut ta_scroll));
    h.ui.set_focus("ta");
    h.frame(|f| draw_ta(f, &mut ta, &mut ta_scroll));
    h.ui.key(b'z' as u32, MOD_CTRL, "");
    assert!(!h.ui.shortcut(b'z' as u32, MOD_CTRL));
    h.ui.key(b'y' as u32, MOD_CTRL, "");
    assert!(!h.ui.shortcut(b'y' as u32, MOD_CTRL));

    let opts80: Vec<&str> = (0..80).map(|_| "opt").collect();
    let mut dd_idx = 0usize;
    let draw_dd80 = |f: &mut UiFrame<'_, '_>, dd_idx: &mut usize| {
        f.col("root", 500, 360, 8, 8, |f| {
            let _ = f.dropdown("dd80", "Many", &opts80, dd_idx);
        });
    };
    h.frame(|f| draw_dd80(f, &mut dd_idx));
    assert!(h.click("dd80", |f| draw_dd80(f, &mut dd_idx)));
    assert!(h.find("dd80_menu").is_some());

    let mut u_buf = String::new();
    let draw_u = |f: &mut UiFrame<'_, '_>, u_buf: &mut String| {
        f.col("root", 500, 360, 8, 8, |f| {
            let _ = f.text_input("u_ti", u_buf, 64, None, 200);
        });
    };
    h.frame(|f| draw_u(f, &mut u_buf));
    assert!(h.click("u_ti", |f| draw_u(f, &mut u_buf)));
    h.type_text("secret", |f| draw_u(f, &mut u_buf));
    assert_eq!(u_buf, "secret");
    h.ui.reset();
    u_buf = String::from("fresh");
    h.frame(|f| draw_u(f, &mut u_buf));
    assert!(h.click("u_ti", |f| draw_u(f, &mut u_buf)));
    h.key(b'z' as u32, MOD_CTRL, |f| draw_u(f, &mut u_buf));
    assert_eq!(u_buf, "fresh");
}

#[test]
fn parity_counterexamples_utf8_and_font_backend() {
    let mut h = TestHarness::new(480, 200, 1).unwrap();
    let mut long_utf8 = "é".repeat(700);
    let draw_s = |f: &mut UiFrame<'_, '_>, s: &mut String| {
        f.col("root", 480, 200, 8, 8, |f| {
            let _ = f.text_input("lu", s, 2048, None, 300);
        });
    };
    h.frame(|f| draw_s(f, &mut long_utf8));
    assert!(h.click("lu", |f| draw_s(f, &mut long_utf8)));
    h.key(KEY_END, 0, |f| draw_s(f, &mut long_utf8));
    h.key(KEY_BACKSPACE, 0, |f| draw_s(f, &mut long_utf8));
    assert_eq!(long_utf8.chars().count(), 699);

    long_utf8.truncate(10);
    h.key(KEY_LEFT, 0, |f| draw_s(f, &mut long_utf8));
    h.key(KEY_DELETE, 0, |f| draw_s(f, &mut long_utf8));
    assert!(long_utf8.chars().count() <= 5);

    let mut sl = String::from("ok");
    h.frame(|f| draw_s(f, &mut sl));
    assert!(h.click("lu", |f| draw_s(f, &mut sl)));
    h.ime_commit("a\nb\rc");
    h.frame(|f| draw_s(f, &mut sl));
    assert!(!sl.contains('\n'));
    assert!(!sl.contains('\r'));

    h.frame(|f| {
        f.col("root", 480, 200, 4, 4, |f| {
            for i in 0..45 {
                let id = format!("q\"{i}\\x");
                let _ = f.register_custom(&id, "lbl\"\\q", Rect::new(470, 10, 40, 20), true);
            }
        });
    });
    let issues = h.lint(64);
    assert!(issues.len() >= 40);
    let json = h.tree_json();
    assert!(json.contains("\\\""));
    assert!(json.contains("\\\\"));
}

#[test]
fn prop_utf8_fuzz() {
    let mut rng = Rng64::new(0x5EED_1234_CAFE_BABE);
    let mut buf = [0u8; 64];
    for _ in 0..2000 {
        let len = (rng.u32_mod(63) + 1) as usize;
        for b in &mut buf[..len] {
            *b = (rng.next() & 0xFF) as u8;
        }
        let mut pos = 0usize;
        let mut steps = 0usize;
        while pos < len {
            let Some((cp, adv)) = font::utf8_next(&buf[pos..len]) else {
                break;
            };
            assert!((1..=4).contains(&adv));
            assert!(pos + adv <= len);
            assert!(cp <= 0x10_FFFF);
            assert!(!(0xD800..=0xDFFF).contains(&cp));
            pos += adv;
            steps += 1;
            assert!(steps <= len);
        }
        assert_eq!(pos, len);
    }
}

#[test]
fn prop_font_bar_bounds() {
    let mut rng = Rng64::new(0x5EED_1234_CAFE_BABE ^ 0x1111);
    const GUARD: usize = 64;
    const SENTINEL: u32 = 0xDEAD_BEEF;
    let texts = ["", "a", "hello world", "a→b•c✓", "0123456789abcdef"];
    for _ in 0..500 {
        let bw = rng.range(1, 96);
        let bh = rng.range(1, 64);
        let body = (bh as usize) * (bw as usize);
        let mut mem = vec![SENTINEL; GUARD + body + GUARD];
        mem[GUARD..GUARD + body].fill(0xFF10_2030);
        let y_top = rng.range(-40, bh + 40);
        let scale = rng.range(-2, 4);
        let text = texts[rng.u32_mod(texts.len() as u32) as usize];
        let cursor = rng.range(-5, 20);
        let fg = (rng.next() as u32) & 0x00FF_FFFF;
        let bg = (rng.next() as u32) & 0x00FF_FFFF;
        let fg_a = (rng.next() & 0xFF) as u8;
        let bg_a = (rng.next() & 0xFF) as u8;
        font::draw_bar(
            &mut mem[GUARD..GUARD + body],
            bw,
            bh,
            y_top,
            scale,
            text,
            cursor,
            fg,
            fg_a,
            bg,
            bg_a,
        );
        for &g in &mem[..GUARD] {
            assert_eq!(g, SENTINEL);
        }
        for &g in &mem[GUARD + body..] {
            assert_eq!(g, SENTINEL);
        }
    }
}

#[test]
fn prop_rect_algebra() {
    let mut rng = Rng64::new(0x5EED_1234_CAFE_BABE ^ 0x2222);
    let edges = [
        i32::MIN,
        i32::MIN + 1,
        -1000,
        -1,
        0,
        1,
        100,
        i32::MAX - 10,
        i32::MAX,
    ];
    for i in 0..3000 {
        let pick = |rng: &mut Rng64, idx: usize| -> i32 {
            if idx.is_multiple_of(3) {
                edges[rng.u32_mod(edges.len() as u32) as usize]
            } else {
                rng.range(-5000, 5000)
            }
        };
        let a = Rect::new(pick(&mut rng, i), pick(&mut rng, i + 1), pick(&mut rng, i + 2), pick(&mut rng, i + 3));
        let b = Rect::new(pick(&mut rng, i + 4), pick(&mut rng, i + 5), pick(&mut rng, i + 6), pick(&mut rng, i + 7));
        let ab = a.intersect(b);
        let ba = b.intersect(a);
        assert_eq!(ab.is_empty(), ba.is_empty());
        if !ab.is_empty() {
            assert_eq!(ab, ba);
            assert!(a.contains(ab.x, ab.y));
            assert!(b.contains(ab.x, ab.y));
            let px = ab.x.saturating_add(ab.w / 2);
            let py = ab.y.saturating_add(ab.h / 2);
            assert!(ab.contains(px, py));
            assert!(a.contains(px, py));
            assert!(b.contains(px, py));
        }
    }
}

#[test]
fn prop_toml_fuzz() {
    let mut rng = Rng64::new(0x5EED_1234_CAFE_BABE ^ 0x3333);
    let alphabet = [
        'a', 'b', 'c', 'X', 'Y', 'Z', '0', '1', '2', '3', '=', '[', ']', '"', '\'', '\\', '#',
        '\n', '\r', '\t', ' ', ',', '.', '-', '_', '{', '}', 'é', '→',
    ];
    let mut s = String::with_capacity(256);
    for _ in 0..1500 {
        s.clear();
        let len = rng.u32_mod(200) as usize;
        for _ in 0..len {
            let idx = rng.u32_mod(alphabet.len() as u32) as usize;
            s.push(alphabet[idx]);
        }
        let mut count = 0usize;
        let _ = toml::parse_str(&s, |_sec, _k, _v| {
            count += 1;
        });
        let mut esc = String::new();
        toml::escape(&s, &mut esc);
        let _ = toml::parse_bool(&s);
        let _ = toml::parse_int(&s, -100, 100);
        let _ = toml::parse_double(&s, -100.0, 100.0);
        let _ = toml::parse_hex_rgb(&s);
        let _ = toml::parse_hex_byte(&s);
    }
}

#[test]
fn prop_ui_fuzz() {
    let mut rng = Rng64::new(0x5EED_1234_CAFE_BABE ^ 0x4444);
    let mut h = TestHarness::new(640, 480, 1).unwrap();
    let mut tab = 0usize;
    let mut tog = false;
    let mut chk = false;
    let mut sf = 0.5f32;
    let mut buf = String::from("hello");

    let draw_s = |f: &mut UiFrame<'_, '_>,
                  tab: &mut usize,
                  tog: &mut bool,
                  chk: &mut bool,
                  sf: &mut f32,
                  buf: &mut String| {
        f.col("root", 640, 480, 12, 8, |f| {
            let _ = f.tabs("tabs", &["One", "Two", "Three"], tab);
            let _ = f.button("btn", "Go", BtnStyle::Primary);
            let _ = f.toggle("tog", "Toggle", tog);
            let _ = f.checkbox("chk", "Check", chk);
            let _ = f.slider_f("sf", "Val", sf, 0.0, 1.0, 160);
            let _ = f.text_input("ti", buf, 64, Some("Type"), 220);
        });
    };

    for step in 0..600 {
        match rng.u32_mod(5) {
            0 => {
                let x = rng.range(0, 639);
                let y = rng.range(0, 479);
                h.move_to(x, y, |f| draw_s(f, &mut tab, &mut tog, &mut chk, &mut sf, &mut buf));
            }
            1 => {
                let x = rng.range(0, 639);
                let y = rng.range(0, 479);
                h.click_xy(x, y, |f| draw_s(f, &mut tab, &mut tog, &mut chk, &mut sf, &mut buf));
            }
            2 => {
                let keys = [KEY_TAB, KEY_RETURN, KEY_BACKSPACE, KEY_LEFT, KEY_RIGHT, KEY_HOME, KEY_END];
                let k = keys[rng.u32_mod(keys.len() as u32) as usize];
                h.key(k, 0, |f| draw_s(f, &mut tab, &mut tog, &mut chk, &mut sf, &mut buf));
            }
            3 => {
                let ch = (b'a' + (rng.u32_mod(26) as u8)) as char;
                let mut tmp = [0u8; 4];
                h.type_text(ch.encode_utf8(&mut tmp), |f| {
                    draw_s(f, &mut tab, &mut tog, &mut chk, &mut sf, &mut buf)
                });
            }
            _ => {
                h.advance_ms(16);
                h.frame(|f| draw_s(f, &mut tab, &mut tog, &mut chk, &mut sf, &mut buf));
            }
        }
        assert!(sf.is_finite() && (0.0..=1.0).contains(&sf));
        assert!(buf.len() <= 64);
        if step % 100 == 0 {
            assert!(h.lint(32).is_empty());
        }
    }
}

#[test]
fn prop_png_dimensions() {
    let mut rng = Rng64::new(0x5EED_1234_CAFE_BABE ^ 0x5555);
    for &(w, h) in &[(1usize, 1usize), (7, 3), (64, 64), (257, 131)] {
        let stride = w + 5;
        let mut px = vec![0u32; h * stride];
        for p in &mut px {
            *p = 0xFF00_0000 | ((rng.next() as u32) & 0x00FF_FFFF);
        }
        let encoded = encode_png(&px, w as i32, h as i32, stride as i32).unwrap();
        check_png_bytes(&encoded, &px, w, h, stride);

        let path = std::env::temp_dir().join(format!("kbit_prop_png_{w}x{h}.png"));
        assert!(png_write(&path, &px, w as i32, h as i32, stride as i32));
        let disk = std::fs::read(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(disk, encoded);
    }
}

#[test]
fn prop_font_wrap_and_metrics() {
    let mut rng = Rng64::new(0x5EED_1234_CAFE_BABE ^ 0x6666);
    let pool = ["a", "b", " ", "\n", "\r\n", "é", "→", "•", "✓"];
    let mut s = String::with_capacity(256);
    for _ in 0..1500 {
        s.clear();
        let n = rng.u32_mod(48) as usize;
        for _ in 0..n {
            s.push_str(pool[rng.u32_mod(pool.len() as u32) as usize]);
        }
        let scale = rng.range(1, 3);
        let max_w = rng.range(1, 160);
        let mut off = 0usize;
        let mut iters = 0usize;
        while let Some(vlen) = font::wrap_next(&s, max_w, scale, &mut off) {
            assert!(off <= s.len());
            assert!(s.is_char_boundary(off));
            assert!(vlen <= s.len());
            iters += 1;
            assert!(iters <= s.len() + 2);
        }
        assert_eq!(off, s.len());

        let tx = rng.range(-10, font::text_width(&s, scale) + 20);
        let bp = font::byte_for_x(&s, tx, scale);
        assert!(bp >= 0 && (bp as usize) <= s.len());
        assert!(s.is_char_boundary(bp as usize));
        let xb = font::x_for_byte(&s, bp, scale);
        assert!(xb >= 0);
    }
}

#[test]
fn prop_ui_v3_fuzz() {
    let mut rng = Rng64::new(0x5EED_1234_CAFE_BABE ^ 0x7777);
    let mut h = TestHarness::new(640, 420, 1).unwrap();
    let mut ratio = 0.45f32;
    let mut step = 3i32;
    let mut acc = true;
    let mut dd_idx = 0usize;
    let mut dd_open = false;
    let mut pop_open = false;
    let mut tbl_scroll = 0i32;
    let mut cols = [
        TableCol {
            label: "A",
            width: 100.0,
            min_width: 40.0,
            resizable: true,
            sortable: true,
        },
        TableCol {
            label: "B",
            width: 0.0,
            min_width: 40.0,
            resizable: false,
            sortable: false,
        },
    ];

    let draw_s = |f: &mut UiFrame<'_, '_>,
                  ratio: &mut f32,
                  step: &mut i32,
                  acc: &mut bool,
                  dd_idx: &mut usize,
                  dd_open: &mut bool,
                  pop_open: &mut bool,
                  tbl_scroll: &mut i32,
                  cols: &mut [TableCol<'_>; 2]| {
        let th = f.ui.theme;
        f.col("root", 640, 420, 8, 6, |f| {
            *ratio = f
                .split_drag("sp", false, *ratio, 0.2, 0.8, 6, |f, pane| {
                    if pane == 0 {
                        f.col("l", 0, 0, 0, 4, |f| {
                            let _ = f.stepper_i("st", "N", step, 0, 20, 1);
                            *acc = f.accordion("ac", "Sec", *acc, |f| {
                                f.label("al", "In", th.text_pri);
                            });
                            let _ = dd_open;
                            let _ = f.dropdown("dd", "Opt", &["X", "Y", "Z"], dd_idx);
                        });
                    } else {
                        f.table("tb", cols, tbl_scroll, None, 240, None, 200, |f, tb| {
                            for r in 0..8usize {
                                let _ = f.table_row(tb, r, 24, r == 0, |_f, _row| {});
                            }
                        });
                    }
                })
                .ratio;
        });
        if f.popover("pop", Rect::new(40, 40, 80, 24), 140, 72, *pop_open, |f| {
            let _ = f.button("pb", "OK", BtnStyle::Normal);
        })
        .dismissed
        {
            *pop_open = false;
        }
    };

    for _ in 0..500 {
        match rng.u32_mod(5) {
            0 => pop_open = !pop_open,
            1 => {
                let x = rng.range(0, 639);
                let y = rng.range(0, 419);
                h.click_xy(x, y, |f| {
                    draw_s(
                        f, &mut ratio, &mut step, &mut acc, &mut dd_idx, &mut dd_open,
                        &mut pop_open, &mut tbl_scroll, &mut cols,
                    )
                });
            }
            2 => {
                h.key(KEY_ESCAPE, 0, |f| {
                    draw_s(
                        f, &mut ratio, &mut step, &mut acc, &mut dd_idx, &mut dd_open,
                        &mut pop_open, &mut tbl_scroll, &mut cols,
                    )
                });
            }
            3 => {
                let dy = rng.range(-4, 4) as f64;
                let _ = h.scroll(Some("tb"), dy, |f| {
                    draw_s(
                        f, &mut ratio, &mut step, &mut acc, &mut dd_idx, &mut dd_open,
                        &mut pop_open, &mut tbl_scroll, &mut cols,
                    )
                });
            }
            _ => {
                h.frame(|f| {
                    draw_s(
                        f, &mut ratio, &mut step, &mut acc, &mut dd_idx, &mut dd_open,
                        &mut pop_open, &mut tbl_scroll, &mut cols,
                    )
                });
            }
        }
        assert!(ratio.is_finite() && (0.2..=0.8).contains(&ratio));
        assert!((0..=20).contains(&step));
        assert!(tbl_scroll >= 0);
    }
}

#[test]
fn prop_image_blit_bounds() {
    let mut rng = Rng64::new(0x5EED_1234_CAFE_BABE ^ 0x8888);
    const GUARD: usize = 64;
    const SENTINEL: u32 = 0xCAFE_BABE;
    let fmts = [ImgFmt::Xrgb8888, ImgFmt::Argb8888, ImgFmt::Rgba8888];
    for _ in 0..300 {
        let cw = rng.range(1, 48);
        let ch = rng.range(1, 48);
        let cstride = cw + rng.range(0, 8);
        let cbody = (ch as usize) * (cstride as usize);
        let mut cmem = vec![SENTINEL; GUARD + cbody + GUARD];
        cmem[GUARD..GUARD + cbody].fill(0xFF00_0000);

        let iw = rng.range(1, 24);
        let ih = rng.range(1, 24);
        let istride = iw + rng.range(0, 6);
        let mut ipx = vec![0u32; (ih as usize) * (istride as usize)];
        for p in &mut ipx {
            *p = rng.next() as u32;
        }
        let img = Image {
            px: &ipx,
            w: iw,
            h: ih,
            stride: istride,
            fmt: fmts[rng.u32_mod(3) as usize],
        };
        let mut c = Canvas::new(&mut cmem[GUARD..GUARD + cbody], cw, ch, cstride, 1);
        let alpha = (rng.next() & 0xFF) as u8;
        let x = rng.range(-20, cw + 20);
        let y = rng.range(-20, ch + 20);
        draw::image(&mut c, x, y, &img, alpha);
        let dst = Rect::new(rng.range(-16, cw + 16), rng.range(-16, ch + 16), rng.range(-8, 48), rng.range(-8, 48));
        draw::image_scaled(&mut c, dst, &img, (rng.next() & 1) != 0, alpha);

        for &g in &cmem[..GUARD] {
            assert_eq!(g, SENTINEL);
        }
        for &g in &cmem[GUARD + cbody..] {
            assert_eq!(g, SENTINEL);
        }
    }
}

#[test]
fn prop_ui_v4_fuzz() {
    let mut rng = Rng64::new(0x5EED_1234_CAFE_BABE ^ 0x9999);
    let mut h = TestHarness::new(560, 380, 1).unwrap();
    let mut sa = ScrollAreaState::default();
    let mut ta = String::from("line 1\nline 2");
    let mut ta_scroll = 0i32;
    let mut pop = false;

    let draw_s = |f: &mut UiFrame<'_, '_>,
                  sa: &mut ScrollAreaState,
                  ta: &mut String,
                  ta_scroll: &mut i32,
                  pop: &mut bool| {
        let th = f.ui.theme;
        f.col("root", 560, 380, 8, 6, |f| {
            let _ = f.text_area("ta", ta, 256, 80, ta_scroll, &TextAreaOpts::default());
            *sa = f.scroll_area("sa", *sa, 300, 100, 0, 0, |f| {
                for i in 0..6 {
                    let id = format!("s{i}");
                    f.label(&id, "Scroll item", th.text_pri);
                }
            });
            let _ = f.dnd_source("ds", Rect::new(10, 260, 60, 24), "t", b"123", "D");
            let _ = f.dnd_target("dt", Rect::new(90, 260, 60, 24), "t");
        });
        if f.popover("p", Rect::new(200, 20, 80, 24), 140, 72, *pop, |f| {
            let _ = f.button("pb", "P", BtnStyle::Normal);
        })
        .dismissed
        {
            *pop = false;
        }
    };

    for _ in 0..500 {
        match rng.u32_mod(6) {
            0 => pop = !pop,
            1 => {
                h.ime_preedit("a", 0, 1);
                h.frame(|f| draw_s(f, &mut sa, &mut ta, &mut ta_scroll, &mut pop));
            }
            2 => {
                h.ime_commit("é");
                h.frame(|f| draw_s(f, &mut sa, &mut ta, &mut ta_scroll, &mut pop));
            }
            3 => {
                let x = rng.range(0, 559);
                let y = rng.range(0, 379);
                h.click_xy(x, y, |f| draw_s(f, &mut sa, &mut ta, &mut ta_scroll, &mut pop));
            }
            4 => {
                let _ = h.hscroll(Some("sa"), rng.range(-3, 3) as f64, rng.range(-3, 3) as f64, |f| {
                    draw_s(f, &mut sa, &mut ta, &mut ta_scroll, &mut pop)
                });
            }
            _ => {
                h.key(KEY_RETURN, 0, |f| draw_s(f, &mut sa, &mut ta, &mut ta_scroll, &mut pop));
            }
        }
        assert!(ta.len() <= 256);
        assert!(ta_scroll >= 0);
        assert!(sa.scroll_y >= 0 && sa.scroll_x >= 0);
    }
}

#[test]
fn prop_scroll_list_extremes() {
    let mut rng = Rng64::new(0x5EED_1234_CAFE_BABE ^ 0xAAAA);
    let mut h = TestHarness::new(400, 240, 1).unwrap();
    let counts: [usize; 9] = [0, 1, 2, 10, 1000, 1_000_000, 100_000_000, (i32::MAX / 2) as usize, usize::MAX];
    for _ in 0..120 {
        let count = counts[rng.u32_mod(counts.len() as u32) as usize];
        let ih = rng.range(-2, 48);
        let hp = rng.range(-4, 200);
        let mut st = ScrollState {
            scroll_px: rng.range(-100, 100_000),
            selected_idx: rng.u32_mod(200) as usize,
            ..ScrollState::default()
        };
        h.frame(|f| {
            f.col("root", 400, 240, 4, 4, |f| {
                let mut drawn = 0usize;
                st = f.scroll_list("sl", st, count, ih, hp, |f, _idx, item| {
                    f.list_item_text(&item, "X", 0);
                    drawn += 1;
                    assert!(drawn <= 256);
                });
            });
        });
        assert!(st.scroll_px >= 0);
        assert!(st.visible_last >= st.visible_first);
        assert!(st.visible_last <= count);
    }
}

#[test]
fn prop_scroll_area_stack_clip() {
    let mut cases = 0usize;
    for &scale in &[1i32, 2i32] {
        let mut h = TestHarness::new(320 * scale, 240 * scale, scale).unwrap();
        let mut w_log = -10;
        while w_log <= 40 {
            let mut h_log = -10;
            while h_log <= 40 {
                let mut sa = ScrollAreaState::default();
                h.frame(|f| {
                    f.col("root", 320, 240, 4, 4, |f| {
                        let before_clip = f.canvas_meta().clip;
                        sa = f.scroll_area("sa", sa, w_log, h_log, 100, 100, |f| {
                            f.label("in", "x", f.ui.theme.text_pri);
                        });
                        let _ = sa;
                        let after_clip = f.canvas_meta().clip;
                        assert_eq!(before_clip, after_clip);
                    });
                });
                cases += 1;
                h_log += 2;
            }
            w_log += 2;
        }
    }
    assert_eq!(cases, 1352);
}

#[test]
fn prop_stride_and_overflow_safety() {
    let mut px = vec![0u32; 64];
    let mut bad = Canvas::new(&mut px, 16, 16, 4, 1);
    assert!(!bad.is_valid());
    draw::clear(&mut bad, 0xFF_00_00);
    draw::rect(&mut bad, Rect::new(0, 0, 10, 10), 0x00_FF_00);
    draw::circle(&mut bad, 4, 4, 3, 0x00_00_FF);
    draw::progress(&mut bad, Rect::new(0, 0, 10, 4), f32::NAN, 0, 0xFF);
    assert!(encode_png(&px, 16, 16, 4).is_none());
    assert!(encode_png(&px, 0, 16, 16).is_none());
    assert!(encode_png(&px, 20000, 1, 20000).is_none());

    let mut h = TestHarness::new(320, 240, 1).unwrap();
    let mut sf = f32::NAN;
    let mut ratio = f32::INFINITY;
    let mut tbl_scroll = i32::MIN;
    let mut cols = [
        TableCol {
            label: "N",
            width: f32::NAN,
            min_width: f32::NEG_INFINITY,
            resizable: true,
            sortable: true,
        },
        TableCol {
            label: "I",
            width: f32::INFINITY,
            min_width: f32::NAN,
            resizable: true,
            sortable: false,
        },
    ];
    h.ui.scroll_xy(f64::NAN, f64::INFINITY);
    h.frame(|f| {
        f.col("root", 320, 240, 4, 4, |f| {
            let _ = f.slider_f("sf", "S", &mut sf, 0.0, 1.0, 100);
            ratio = f
                .split_drag("sp", false, ratio, 0.2, 0.8, 4, |f, pane| {
                    if pane == 0 {
                        f.table("tb", &mut cols, &mut tbl_scroll, None, i32::MAX, None, 100, |_f, _tb| {});
                    } else {
                        let _ = f.register_custom("ext", "E", Rect::new(i32::MAX - 4, i32::MIN + 4, i32::MAX, 20), true);
                    }
                })
                .ratio;
            let _ = ratio;
        });
    });
    let mut issues: Vec<LintIssue> = Vec::new();
    let _ = lint_with_viewport(&h.ui, 320, 240, &mut issues, 32);
}

#[test]
fn prop_utf8_text_invariants() {
    let mut rng = Rng64::new(0x5EED_1234_CAFE_BABE ^ 0xBBBB);
    let mut h = TestHarness::new(480, 260, 1).unwrap();
    h.ui.set_clipboard(Some(Box::new(MemoryClipboard::new())));
    let mut sl = String::from("a→b");
    let mut ml = String::from("héllo\n世•界");
    let mut ml_scroll = 0i32;
    let chunks = ["a", " ", "é", "→", "你", "a\nb", "✓"];

    let draw_s = |f: &mut UiFrame<'_, '_>, sl: &mut String, ml: &mut String, ml_scroll: &mut i32| {
        f.col("root", 480, 260, 8, 8, |f| {
            let _ = f.text_input("sl", sl, 96, None, 260);
            let _ = f.text_area("ml", ml, 160, 96, ml_scroll, &TextAreaOpts::default());
        });
    };

    h.frame(|f| draw_s(f, &mut sl, &mut ml, &mut ml_scroll));
    assert!(h.click("sl", |f| draw_s(f, &mut sl, &mut ml, &mut ml_scroll)));
    for step in 0..300 {
        if step == 150 {
            assert!(h.click("ml", |f| draw_s(f, &mut sl, &mut ml, &mut ml_scroll)));
        }
        match rng.u32_mod(9) {
            0 => {
                let s = chunks[rng.u32_mod(chunks.len() as u32) as usize];
                h.type_text(s, |f| draw_s(f, &mut sl, &mut ml, &mut ml_scroll));
            }
            1 => {
                let s = chunks[rng.u32_mod(chunks.len() as u32) as usize];
                h.ime_commit(s);
                h.frame(|f| draw_s(f, &mut sl, &mut ml, &mut ml_scroll));
            }
            2 => h.key(KEY_BACKSPACE, 0, |f| draw_s(f, &mut sl, &mut ml, &mut ml_scroll)),
            3 => h.key(KEY_DELETE, 0, |f| draw_s(f, &mut sl, &mut ml, &mut ml_scroll)),
            4 => h.key(KEY_LEFT, 0, |f| draw_s(f, &mut sl, &mut ml, &mut ml_scroll)),
            5 => h.key(KEY_RIGHT, 0, |f| draw_s(f, &mut sl, &mut ml, &mut ml_scroll)),
            6 => h.key(b'a' as u32, MOD_CTRL, |f| draw_s(f, &mut sl, &mut ml, &mut ml_scroll)),
            7 => h.key(b'z' as u32, MOD_CTRL, |f| draw_s(f, &mut sl, &mut ml, &mut ml_scroll)),
            _ => {
                let target = if step < 150 { &mut sl } else { &mut ml };
                if !target.is_empty() {
                    let mut cut = rng.u32_mod(target.len() as u32) as usize;
                    while cut > 0 && !target.is_char_boundary(cut) {
                        cut -= 1;
                    }
                    target.truncate(cut);
                }
                h.frame(|f| draw_s(f, &mut sl, &mut ml, &mut ml_scroll));
            }
        }
        assert!(sl.len() <= 96);
        assert!(ml.len() <= 160);
        assert!(!sl.contains('\n') && !sl.contains('\r'));
    }
}

#[test]
fn regression_tab_with_utf8_cycles_focus_without_inserting_space() {
    let mut h = TestHarness::new_logical(420, 240, 1).unwrap();
    let mut ti = String::from("abc");
    let mut ta = String::from("def");
    let mut ta_scroll = 0i32;

    let draw = |f: &mut UiFrame<'_, '_>, ti: &mut String, ta: &mut String, ta_scroll: &mut i32| {
        f.col("root", 420, 240, 8, 8, |f| {
            let _ = f.text_input("ti", ti, 64, None, 200);
            let _ = f.text_area("ta", ta, 128, 60, ta_scroll, &TextAreaOpts::default());
            let _ = f.button("btn", "Next", BtnStyle::Normal);
        });
    };

    h.frame(|f| draw(f, &mut ti, &mut ta, &mut ta_scroll));
    assert!(h.click("ti", |f| draw(f, &mut ti, &mut ta, &mut ta_scroll)));
    assert_eq!(h.ui.focused_id(), "ti");

    h.ui.key(KEY_TAB, 0, "\t");
    h.frame(|f| draw(f, &mut ti, &mut ta, &mut ta_scroll));
    assert_eq!(ti, "abc");
    assert_eq!(h.ui.focused_id(), "ta");

    h.ui.key(KEY_TAB, 0, "\t");
    h.frame(|f| draw(f, &mut ti, &mut ta, &mut ta_scroll));
    assert_eq!(ta, "def");
    assert_eq!(h.ui.focused_id(), "btn");

    h.ui.key(KEY_ISO_LEFT_TAB, MOD_SHIFT, "\t");
    h.frame(|f| draw(f, &mut ti, &mut ta, &mut ta_scroll));
    assert_eq!(ta, "def");
    assert_eq!(h.ui.focused_id(), "ta");
}

#[test]
fn regression_shortcut_inside_frame_protects_editor_and_stepper() {
    let mut h = TestHarness::new_logical(440, 260, 1).unwrap();
    let mut buf = String::from("hello");
    let mut step = 5i32;
    let mut bare_fired = 0i32;
    let mut ctrl_c_fired = 0i32;
    let mut ctrl_s_fired = 0i32;
    let mut digit_fired = 0i32;
    let mut plus_fired = 0i32;

    let draw = |f: &mut UiFrame<'_, '_>,
                buf: &mut String,
                step: &mut i32,
                bare_fired: &mut i32,
                ctrl_c_fired: &mut i32,
                ctrl_s_fired: &mut i32,
                digit_fired: &mut i32,
                plus_fired: &mut i32| {
        if f.shortcut(b'a' as u32, 0) {
            *bare_fired += 1;
        }
        if f.shortcut(b'1' as u32, 0) {
            *digit_fired += 1;
        }
        if f.shortcut(b'+' as u32, 0) {
            *plus_fired += 1;
        }
        if f.shortcut(b'c' as u32, MOD_CTRL) {
            *ctrl_c_fired += 1;
        }
        if f.shortcut(b's' as u32, MOD_CTRL) {
            *ctrl_s_fired += 1;
        }
        f.col("root", 440, 260, 8, 8, |f| {
            let _ = f.text_input("ti", buf, 64, None, 200);
            let _ = f.stepper_i("stp", "Count", step, -10, 100, 1);
        });
    };

    h.frame(|f| {
        draw(
            f,
            &mut buf,
            &mut step,
            &mut bare_fired,
            &mut ctrl_c_fired,
            &mut ctrl_s_fired,
            &mut digit_fired,
            &mut plus_fired,
        )
    });
    assert!(h.click("ti", |f| {
        draw(
            f,
            &mut buf,
            &mut step,
            &mut bare_fired,
            &mut ctrl_c_fired,
            &mut ctrl_s_fired,
            &mut digit_fired,
            &mut plus_fired,
        )
    }));

    h.ui.key(b'a' as u32, 0, "a");
    h.frame(|f| {
        draw(
            f,
            &mut buf,
            &mut step,
            &mut bare_fired,
            &mut ctrl_c_fired,
            &mut ctrl_s_fired,
            &mut digit_fired,
            &mut plus_fired,
        )
    });
    assert_eq!(bare_fired, 0);
    assert_eq!(buf, "helloa");

    h.ui.key(b'c' as u32, MOD_CTRL, "");
    h.frame(|f| {
        draw(
            f,
            &mut buf,
            &mut step,
            &mut bare_fired,
            &mut ctrl_c_fired,
            &mut ctrl_s_fired,
            &mut digit_fired,
            &mut plus_fired,
        )
    });
    assert_eq!(ctrl_c_fired, 0);

    h.ui.key(b's' as u32, MOD_CTRL, "");
    h.frame(|f| {
        draw(
            f,
            &mut buf,
            &mut step,
            &mut bare_fired,
            &mut ctrl_c_fired,
            &mut ctrl_s_fired,
            &mut digit_fired,
            &mut plus_fired,
        )
    });
    assert_eq!(ctrl_s_fired, 1);

    h.ui.set_focus("stp");
    h.frame(|f| {
        draw(
            f,
            &mut buf,
            &mut step,
            &mut bare_fired,
            &mut ctrl_c_fired,
            &mut ctrl_s_fired,
            &mut digit_fired,
            &mut plus_fired,
        )
    });
    h.ui.key(b'+' as u32, 0, "+");
    h.frame(|f| {
        draw(
            f,
            &mut buf,
            &mut step,
            &mut bare_fired,
            &mut ctrl_c_fired,
            &mut ctrl_s_fired,
            &mut digit_fired,
            &mut plus_fired,
        )
    });
    assert_eq!(plus_fired, 0);
    assert_eq!(step, 6);

    h.ui.key(b'1' as u32, 0, "1");
    h.frame(|f| {
        draw(
            f,
            &mut buf,
            &mut step,
            &mut bare_fired,
            &mut ctrl_c_fired,
            &mut ctrl_s_fired,
            &mut digit_fired,
            &mut plus_fired,
        )
    });
    assert_eq!(digit_fired, 0);
    h.ui.key(KEY_RETURN, 0, "\r");
    h.frame(|f| {
        draw(
            f,
            &mut buf,
            &mut step,
            &mut bare_fired,
            &mut ctrl_c_fired,
            &mut ctrl_s_fired,
            &mut digit_fired,
            &mut plus_fired,
        )
    });
    assert_eq!(step, 1);
}

#[test]
fn regression_overlay_clickthrough_toggle_and_outside_dismiss() {
    let mut h = TestHarness::new_logical(500, 340, 1).unwrap();
    let mut pop_open = true;
    let mut dd_idx = 0usize;
    let mut sib_before = 0i32;
    let mut sib_after = 0i32;

    let draw_nested = |f: &mut UiFrame<'_, '_>,
                       pop_open: &mut bool,
                       dd_idx: &mut usize,
                       sib_before: &mut i32,
                       sib_after: &mut i32| {
        f.col("root", 500, 340, 8, 8, |f| {
            let anchor = Rect::new(20, 10, 80, 24);
            let res = f.popover("pop", anchor, 220, 180, *pop_open, |f| {
                if f.button("sib_before", "SiblingBeforeWide", BtnStyle::Normal) {
                    *sib_before += 1;
                }
                let _ = f.dropdown("nest_dd", "", &["AlphaOption", "BetaOption", "GammaOption", "DeltaOption"], dd_idx);
                if f.button("sib_after", "SiblingAfterWide", BtnStyle::Normal) {
                    *sib_after += 1;
                }
            });
            *pop_open = res.open;
        });
    };

    h.frame(|f| draw_nested(f, &mut pop_open, &mut dd_idx, &mut sib_before, &mut sib_after));
    assert!(h.click("nest_dd", |f| {
        draw_nested(f, &mut pop_open, &mut dd_idx, &mut sib_before, &mut sib_after)
    }));
    let menu_r = h.find("nest_dd_menu").unwrap().rect;
    let sib_r = h.find("sib_after").unwrap().rect;
    let overlap = menu_r.intersect(sib_r);
    assert!(!overlap.is_empty());
    h.click_xy(overlap.x + overlap.w / 2, overlap.y + overlap.h / 2, |f| {
        draw_nested(f, &mut pop_open, &mut dd_idx, &mut sib_before, &mut sib_after)
    });
    assert_eq!(sib_after, 0, "clicking child dropdown item must not click through to sibling");
    assert_eq!(sib_before, 0);
    assert!(pop_open);
    assert!(h.find("nest_dd_menu").is_none());

    assert!(h.click("nest_dd", |f| {
        draw_nested(f, &mut pop_open, &mut dd_idx, &mut sib_before, &mut sib_after)
    }));
    assert!(h.find("nest_dd_menu").is_some());
    let sb_r = h.find("sib_before").unwrap().rect;
    h.click_xy(sb_r.x + 8, sb_r.y + 8, |f| {
        draw_nested(f, &mut pop_open, &mut dd_idx, &mut sib_before, &mut sib_after)
    });
    assert_eq!(sib_before, 0, "outside click dismissing child dropdown must not fire earlier popover sibling");
    assert!(h.find("nest_dd_menu").is_none());
    assert!(pop_open);

    let mut h2 = TestHarness::new_logical(480, 300, 1).unwrap();
    let mut bg_early = 0i32;
    let mut dd2_idx = 0usize;
    let mut pop2_open = false;
    let mut ctx2 = MenuState::default();

    let draw_main = |f: &mut UiFrame<'_, '_>,
                     bg_early: &mut i32,
                     dd2_idx: &mut usize,
                     pop2_open: &mut bool,
                     ctx2: &mut MenuState| {
        f.col("root", 480, 300, 8, 8, |f| {
            if f.button("bg_early", "EarlyBG", BtnStyle::Normal) {
                *bg_early += 1;
            }
            let _ = f.dropdown("dd2", "Mode", &["One", "Two", "Three"], dd2_idx);
            let anc = f.available_rect();
            let toggle_r = Rect::new(anc.x, anc.y, f.sc_px(f.measure_button_w("TogglePop")), f.sc_px(24));
            if f.button("pop_tog", "TogglePop", BtnStyle::Normal) {
                *pop2_open = !*pop2_open;
            }
            let res = f.popover("pop2", toggle_r, 150, 80, *pop2_open, |f| {
                let _ = f.button("in_pop2", "InPop", BtnStyle::Normal);
            });
            *pop2_open = res.open;
            *ctx2 = f.context_menu("ctx2", *ctx2, 120, |f| {
                let _ = f.context_menu_item("Do", None, false);
            });
        });
    };

    h2.frame(|f| draw_main(f, &mut bg_early, &mut dd2_idx, &mut pop2_open, &mut ctx2));
    assert!(h2.click("dd2", |f| draw_main(f, &mut bg_early, &mut dd2_idx, &mut pop2_open, &mut ctx2)));
    assert!(h2.find("dd2_menu").is_some());
    let dd2_menu = h2.find("dd2_menu").unwrap().rect;
    h2.move_to(dd2_menu.x + 10, dd2_menu.y + 10, |f| {
        draw_main(f, &mut bg_early, &mut dd2_idx, &mut pop2_open, &mut ctx2)
    });
    assert!(h2.click("dd2", |f| draw_main(f, &mut bg_early, &mut dd2_idx, &mut pop2_open, &mut ctx2)));
    assert!(h2.find("dd2_menu").is_none(), "clicking open dropdown button must toggle it closed");

    assert!(h2.click("dd2", |f| draw_main(f, &mut bg_early, &mut dd2_idx, &mut pop2_open, &mut ctx2)));
    assert!(h2.find("dd2_menu").is_some());
    let bg_r = h2.find("bg_early").unwrap().rect;
    h2.click_xy(bg_r.x + 5, bg_r.y + 5, |f| {
        draw_main(f, &mut bg_early, &mut dd2_idx, &mut pop2_open, &mut ctx2)
    });
    assert!(h2.find("dd2_menu").is_none());
    assert_eq!(bg_early, 0, "outside click dismissing dropdown must not activate earlier button");

    assert!(h2.click("pop_tog", |f| draw_main(f, &mut bg_early, &mut dd2_idx, &mut pop2_open, &mut ctx2)));
    assert!(pop2_open);
    let pop2_r = h2.find("pop2").unwrap().rect;
    h2.move_to(pop2_r.x + 10, pop2_r.y + 10, |f| {
        draw_main(f, &mut bg_early, &mut dd2_idx, &mut pop2_open, &mut ctx2)
    });
    assert!(h2.click("pop_tog", |f| draw_main(f, &mut bg_early, &mut dd2_idx, &mut pop2_open, &mut ctx2)));
    assert!(!pop2_open, "clicking open popover anchor toggle must close popover");

    assert!(h2.click("pop_tog", |f| draw_main(f, &mut bg_early, &mut dd2_idx, &mut pop2_open, &mut ctx2)));
    assert!(pop2_open);
    h2.click_xy(bg_r.x + 5, bg_r.y + 5, |f| {
        draw_main(f, &mut bg_early, &mut dd2_idx, &mut pop2_open, &mut ctx2)
    });
    assert!(!pop2_open);
    assert_eq!(bg_early, 0, "outside click dismissing popover must not activate earlier button");

    ctx2.open_at(220, 120);
    h2.frame(|f| draw_main(f, &mut bg_early, &mut dd2_idx, &mut pop2_open, &mut ctx2));
    assert!(ctx2.open);
    h2.click_xy(bg_r.x + 5, bg_r.y + 5, |f| {
        draw_main(f, &mut bg_early, &mut dd2_idx, &mut pop2_open, &mut ctx2)
    });
    assert!(!ctx2.open);
    assert_eq!(bg_early, 0, "outside click dismissing context_menu must not activate earlier button");
}

#[test]
fn regression_dropdown_internal_state_scroll_clip_and_sibling_close() {
    let mut h = TestHarness::new_logical(480, 360, 1).unwrap();
    let opts: Vec<String> = (0..100).map(|i| format!("Option {i:02}")).collect();
    let opt_refs: Vec<&str> = opts.iter().map(|s| s.as_str()).collect();
    let mut idx1 = 0usize;
    let mut idx2 = 0usize;
    let mut sa = ScrollAreaState::default();

    let draw = |f: &mut UiFrame<'_, '_>,
                idx1: &mut usize,
                idx2: &mut usize,
                sa: &mut ScrollAreaState| {
        f.col("root", 480, 360, 8, 8, |f| {
            let _ = f.dropdown("dd_a", "Big", &opt_refs, idx1);
            let _ = f.dropdown("dd_b", "Sib", &["X", "Y"], idx2);
            *sa = f.scroll_area("sa", *sa, 300, 60, 0, 260, |f| {
                let _ = f.dropdown("dd_in_sa", "InSA", &["P", "Q"], &mut 0usize);
                for i in 0..8 {
                    let id = kbit_core::kfmt!("pad_{i}");
                    f.label(id.as_str(), "Spacer line", f.ui.theme.text_sec);
                }
            });
        });
    };

    h.frame(|f| draw(f, &mut idx1, &mut idx2, &mut sa));
    assert!(h.click("dd_a", |f| draw(f, &mut idx1, &mut idx2, &mut sa)));
    assert!(h.find("dd_a_menu").is_some());

    h.key(KEY_END, 0, |f| draw(f, &mut idx1, &mut idx2, &mut sa));
    h.key(KEY_RETURN, 0, |f| draw(f, &mut idx1, &mut idx2, &mut sa));
    assert_eq!(idx1, 99, "dropdown must support >64 options");
    assert!(h.find("dd_a_menu").is_none());

    assert!(h.click("dd_a", |f| draw(f, &mut idx1, &mut idx2, &mut sa)));
    assert!(h.find("dd_a_menu").is_some());
    h.key(KEY_PAGE_UP, 0, |f| draw(f, &mut idx1, &mut idx2, &mut sa));
    h.key(KEY_RETURN, 0, |f| draw(f, &mut idx1, &mut idx2, &mut sa));
    assert!(idx1 < 99);

    assert!(h.click("dd_b", |f| draw(f, &mut idx1, &mut idx2, &mut sa)));
    assert!(h.find("dd_b_menu").is_some());
    h.ui.set_focus("dd_a");
    h.key(KEY_SPACE, 0, |f| draw(f, &mut idx1, &mut idx2, &mut sa));
    assert!(h.find("dd_b_menu").is_none(), "opening sibling dropdown closes previous");
    assert!(h.find("dd_a_menu").is_some());

    h.key(KEY_ESCAPE, 0, |f| draw(f, &mut idx1, &mut idx2, &mut sa));
    assert!(h.click("dd_in_sa", |f| draw(f, &mut idx1, &mut idx2, &mut sa)));
    assert!(h.find("dd_in_sa_menu").is_some());
    sa.scroll_y = 180;
    h.frame(|f| draw(f, &mut idx1, &mut idx2, &mut sa));
    assert!(h.find("dd_in_sa_menu").is_none(), "clipped dropdown anchor must auto-close");
}

#[test]
fn regression_modal_escape_outcome_and_child_overlay_priority() {
    let mut h = TestHarness::new_logical(420, 260, 1).unwrap();
    let mut open = true;
    let mut dd_idx = 0usize;

    let draw = |f: &mut UiFrame<'_, '_>, open: &mut bool, dd_idx: &mut usize| {
        f.col("root", 420, 260, 8, 8, |f| {
            let _ = f.button("bg", "BG", BtnStyle::Normal);
        });
        let res = f.modal("mdl", "Dialog", 260, 160, *open, |f| {
            let _ = f.dropdown("m_dd", "Pick", &["A", "B"], dd_idx);
        });
        *open = res.open;
    };

    h.frame(|f| draw(f, &mut open, &mut dd_idx));
    assert!(h.click("m_dd", |f| draw(f, &mut open, &mut dd_idx)));
    assert!(h.find("m_dd_menu").is_some());

    h.key(KEY_ESCAPE, 0, |f| draw(f, &mut open, &mut dd_idx));
    assert!(h.find("m_dd_menu").is_none());
    assert!(open, "first Escape closes child dropdown, not parent modal");

    h.key(KEY_ESCAPE, 0, |f| draw(f, &mut open, &mut dd_idx));
    assert!(!open, "second Escape dismisses modal");
}

#[test]
fn regression_tooltip_schedules_wakeup_timer() {
    let mut h = TestHarness::new_logical(320, 200, 1).unwrap();
    let target = Rect::new(40, 40, 80, 24);
    let draw = |f: &mut UiFrame<'_, '_>| {
        f.tooltip(target, "Helpful tip");
    };

    h.move_to(50, 50, draw);
    assert_eq!(h.ui.next_timer_ms(), 400);
    assert!(h.find_by_kind(WidgetKind::Tooltip).next().is_none());

    h.advance_ms(150);
    h.frame(draw);
    assert_eq!(h.ui.next_timer_ms(), 250);
    assert!(h.find_by_kind(WidgetKind::Tooltip).next().is_none());

    h.advance_ms(260);
    h.frame(draw);
    assert!(h.find_by_kind(WidgetKind::Tooltip).next().is_some());
    assert_eq!(h.ui.next_timer_ms(), -1);
}

#[test]
fn regression_nested_scroll_no_double_scroll() {
    let mut h = TestHarness::new_logical(420, 360, 1).unwrap();
    let mut outer = ScrollAreaState::default();
    let mut inner_sa = ScrollAreaState::default();
    let mut inner_sl = ScrollState::default();
    let mut tv_scroll = 0i32;

    let long_tv = "Line of wrapped text content.\n".repeat(20);
    let draw = |f: &mut UiFrame<'_, '_>,
                outer: &mut ScrollAreaState,
                inner_sa: &mut ScrollAreaState,
                inner_sl: &mut ScrollState,
                tv_scroll: &mut i32| {
        f.col("root", 420, 360, 8, 8, |f| {
            *outer = f.scroll_area("outer_sa", *outer, 360, 200, 0, 500, |f| {
                *inner_sa = f.scroll_area("inner_sa", *inner_sa, 300, 60, 0, 240, |f| {
                    for i in 0..8 {
                        let id = kbit_core::kfmt!("isa_{i}");
                        f.label(id.as_str(), "Inner SA row", f.ui.theme.text_pri);
                    }
                });
                *inner_sl = f.scroll_list("inner_sl", *inner_sl, 20, 22, 60, |f, i, item| {
                    let lbl = kbit_core::kfmt!("Row {i}");
                    f.list_item_text(&item, lbl.as_str(), f.ui.theme.text_pri);
                });
                let _ = f.text_view("inner_tv", &long_tv, 60, tv_scroll);
            });
        });
    };

    h.frame(|f| draw(f, &mut outer, &mut inner_sa, &mut inner_sl, &mut tv_scroll));
    h.frame(|f| draw(f, &mut outer, &mut inner_sa, &mut inner_sl, &mut tv_scroll));
    assert!(h.scroll(Some("inner_sa"), 2.0, |f| {
        draw(f, &mut outer, &mut inner_sa, &mut inner_sl, &mut tv_scroll)
    }));
    assert!(inner_sa.scroll_y > 0);
    assert_eq!(outer.scroll_y, 0, "inner scroll_area must prevent outer scroll_area double-scroll");

    assert!(h.scroll(Some("inner_sl"), 2.0, |f| {
        draw(f, &mut outer, &mut inner_sa, &mut inner_sl, &mut tv_scroll)
    }));
    assert!(inner_sl.scroll_px > 0);
    assert_eq!(outer.scroll_y, 0, "inner scroll_list must prevent outer scroll_area double-scroll");

    assert!(h.scroll(Some("inner_tv"), 2.0, |f| {
        draw(f, &mut outer, &mut inner_sa, &mut inner_sl, &mut tv_scroll)
    }));
    assert!(tv_scroll > 0);
    assert_eq!(outer.scroll_y, 0, "inner text_view must prevent outer scroll_area double-scroll");
}

#[test]
fn regression_ime_commit_long_cjk_and_batched_key() {
    let mut h = TestHarness::new_logical(420, 160, 1).unwrap();
    let mut buf = String::new();
    let long_cjk = "日本語の長い変換確定テスト文字列二十文字以上です";
    assert!(long_cjk.len() > 32);

    let draw = |f: &mut UiFrame<'_, '_>, buf: &mut String| {
        f.col("root", 420, 160, 8, 8, |f| {
            let _ = f.text_input("ti", buf, 256, None, 380);
        });
    };

    h.frame(|f| draw(f, &mut buf));
    assert!(h.click("ti", |f| draw(f, &mut buf)));
    h.ime_commit(long_cjk);
    h.ui.key(b'!' as u32, 0, "!");
    h.frame(|f| draw(f, &mut buf));
    assert_eq!(buf, format!("{long_cjk}!"));
}

#[test]
fn regression_stepper_minus_paste_and_alt_logo_mods() {
    let mut h = TestHarness::new_logical(360, 160, 1).unwrap();
    h.ui.set_clipboard(Some(Box::new(MemoryClipboard {
        text: "-3".to_string(),
    })));
    let mut val = -5i32;

    let draw = |f: &mut UiFrame<'_, '_>, val: &mut i32| {
        f.col("root", 360, 160, 8, 8, |f| {
            let _ = f.stepper_i("stp", "Offset", val, -100, 100, 1);
        });
    };

    h.frame(|f| draw(f, &mut val));
    h.ui.set_focus("stp");

    h.ui.key(b'1' as u32, MOD_ALT, "1");
    h.frame(|f| draw(f, &mut val));
    assert_eq!(val, -5);
    h.ui.key(KEY_LEFT, MOD_ALT, "");
    h.frame(|f| draw(f, &mut val));
    assert_eq!(val, -5);
    h.ui.key(KEY_UP, MOD_LOGO, "");
    h.frame(|f| draw(f, &mut val));
    assert_eq!(val, -5);

    let stp_r = h.find("stp").unwrap().rect;
    h.click_xy(stp_r.x + stp_r.w / 2, stp_r.y + stp_r.h / 2, |f| draw(f, &mut val));
    h.key(KEY_HOME, 0, |f| draw(f, &mut val));
    h.ui.key(b'-' as u32, 0, "-");
    h.frame(|f| draw(f, &mut val));
    h.key(b'v' as u32, MOD_CTRL, |f| draw(f, &mut val));
    h.key(KEY_RETURN, 0, |f| draw(f, &mut val));
    assert_eq!(val, -5, "typing '-' or pasting '-3' before '-' must not corrupt buffer");
}

#[test]
fn regression_canvas_delta_toast_dedup_and_convenience_helpers() {
    let mut h = TestHarness::new_logical(360, 200, 2).unwrap();
    assert_eq!(h.w, 720);
    assert_eq!(h.h, 400);
    assert_eq!(h.scale, 2);

    let mut deltas = Vec::new();
    let mut dropped = None;
    let mut measured_w = 0;

    let draw = |f: &mut UiFrame<'_, '_>,
                deltas: &mut Vec<(i32, i32, i32, i32)>,
                dropped: &mut Option<String>,
                measured_w: &mut i32| {
        let th = f.ui.theme;
        f.topbar("tb", 32, |f| {
            *measured_w = f.measure_text_w("Status");
            f.right_label("rl", "Status", th.text_sec);
        });
        f.body("body", 0, 8, 8, |f| {
            f.canvas("cv", 200, 100, |f, cs| {
                deltas.push((cs.delta_x, cs.delta_y, cs.drag_dx, cs.drag_dy));
                f.cell_text_right(cs.rect, "Right", th.text_pri);
                if let Some(d) = f.take_drop_str(cs.rect) {
                    *dropped = Some(d.as_str().to_string());
                }
            });
        });
        f.toast_draw();
        f.toast_draw();
    };

    h.ui.set_time(1000);
    h.ui.toast("Saved", 5000);
    h.frame(|f| draw(f, &mut deltas, &mut dropped, &mut measured_w));
    assert!(measured_w > 0);
    assert_eq!(
        h.ui.nodes().iter().filter(|n| n.id == "_toast").count(),
        1,
        "duplicate toast_draw calls must not emit duplicate _toast nodes"
    );
    h.assert_clean();

    let cv_r = h.find("cv").unwrap().rect;
    deltas.clear();
    h.ui.mouse_button(cv_r.x + 20, cv_r.y + 20, BTN_LEFT, true);
    h.frame(|f| draw(f, &mut deltas, &mut dropped, &mut measured_w));
    assert_eq!(deltas.last().copied(), Some((0, 0, 0, 0)));

    h.ui.mouse_move(cv_r.x + 30, cv_r.y + 24);
    h.ui.mouse_move(cv_r.x + 35, cv_r.y + 30);
    h.frame(|f| draw(f, &mut deltas, &mut dropped, &mut measured_w));
    assert_eq!(deltas.last().copied(), Some((15, 10, 15, 10)));

    h.frame(|f| draw(f, &mut deltas, &mut dropped, &mut measured_w));
    assert_eq!(deltas.last().copied(), Some((0, 0, 15, 10)));

    h.ui.mouse_move(cv_r.x + 40, cv_r.y + 32);
    h.frame(|f| draw(f, &mut deltas, &mut dropped, &mut measured_w));
    assert_eq!(deltas.last().copied(), Some((5, 2, 20, 12)));

    h.ui.mouse_button(cv_r.x + 40, cv_r.y + 32, BTN_LEFT, false);
    h.ui.drop_files(cv_r.x + 10, cv_r.y + 10, "file:///tmp/a%20b.png");
    h.frame(|f| draw(f, &mut deltas, &mut dropped, &mut measured_w));
    assert_eq!(dropped.as_deref(), Some("file:///tmp/a%20b.png"));
    assert_eq!(
        kbit_core::decode_uri(dropped.as_deref().unwrap()).as_deref(),
        Some("/tmp/a b.png")
    );
}
