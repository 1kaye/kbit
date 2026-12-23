use kbit::draw;
use kbit::loop_ev::{EventLoop, LoopControl, handle_csd_control};
use kbit::wl::{WlCallbacks, WlConfig, WlWindow};
use kbit::{
    Anim, BTN_RIGHT, BtnStyle, Ease, FONT_H, Image, ImgFmt, KEY_ESCAPE, MOD_CTRL, Rect,
    ScrollAreaState, ScrollState, TableCol, TableSort, TableState, TextAreaOpts, TextInputOpts,
    TextStyle, Ui, UiFrame,
};
use std::cell::RefCell;
use std::cmp::Ordering;
use std::process::ExitCode;
use std::rc::Rc;

const DEMO_LIST_ITEMS: i32 = 200;
const DEMO_TABLE_ROWS: usize = 40;
const DEMO_MAX_STAMPS: usize = 24;

#[derive(Clone, Copy)]
struct TableRow {
    name: &'static str,
    size_kb: i32,
    status: &'static str,
}

const BASE_ROWS: [TableRow; DEMO_TABLE_ROWS] = [
    TableRow { name: "kbit_wl.c", size_kb: 48, status: "core" },
    TableRow { name: "kbit_loop.c", size_kb: 22, status: "core" },
    TableRow { name: "kbit_font.c", size_kb: 31, status: "draw" },
    TableRow { name: "kbit_draw.c", size_kb: 14, status: "draw" },
    TableRow { name: "kbit_ui_core.c", size_kb: 18, status: "ui" },
    TableRow { name: "kbit_ui_layout.c", size_kb: 16, status: "ui" },
    TableRow { name: "kbit_ui_widgets.c", size_kb: 36, status: "ui" },
    TableRow { name: "kbit_ui_text.c", size_kb: 38, status: "ui" },
    TableRow { name: "kbit_ui_scroll.c", size_kb: 21, status: "ui" },
    TableRow { name: "kbit_ui_overlay.c", size_kb: 24, status: "ui" },
    TableRow { name: "kbit_proc.c", size_kb: 9, status: "sys" },
    TableRow { name: "kbit_picker.c", size_kb: 12, status: "sys" },
    TableRow { name: "kbit_ipc.c", size_kb: 8, status: "sys" },
    TableRow { name: "kbit_toml.c", size_kb: 11, status: "sys" },
    TableRow { name: "kbit_test.c", size_kb: 15, status: "test" },
    TableRow { name: "test_kbit.c", size_kb: 29, status: "test" },
    TableRow { name: "test_props.c", size_kb: 13, status: "test" },
    TableRow { name: "demo.c", size_kb: 14, status: "app" },
    TableRow { name: "counter.c", size_kb: 4, status: "app" },
    TableRow { name: "kbit.h", size_kb: 26, status: "hdr" },
    TableRow { name: "kbit_wl.h", size_kb: 6, status: "hdr" },
    TableRow { name: "kbit_ui_internal.h", size_kb: 5, status: "hdr" },
    TableRow { name: "Makefile", size_kb: 5, status: "build" },
    TableRow { name: "kbit.pc.in", size_kb: 1, status: "build" },
    TableRow { name: "README.md", size_kb: 12, status: "doc" },
    TableRow { name: "alpha.bin", size_kb: 104, status: "asset" },
    TableRow { name: "beta.bin", size_kb: 64, status: "asset" },
    TableRow { name: "gamma.bin", size_kb: 256, status: "asset" },
    TableRow { name: "delta.bin", size_kb: 16, status: "asset" },
    TableRow { name: "epsilon.bin", size_kb: 88, status: "asset" },
    TableRow { name: "zeta.bin", size_kb: 42, status: "asset" },
    TableRow { name: "eta.bin", size_kb: 19, status: "asset" },
    TableRow { name: "theta.bin", size_kb: 73, status: "asset" },
    TableRow { name: "iota.bin", size_kb: 5, status: "asset" },
    TableRow { name: "kappa.bin", size_kb: 91, status: "asset" },
    TableRow { name: "lambda.bin", size_kb: 33, status: "asset" },
    TableRow { name: "mu.bin", size_kb: 27, status: "asset" },
    TableRow { name: "nu.bin", size_kb: 61, status: "asset" },
    TableRow { name: "xi.bin", size_kb: 12, status: "asset" },
    TableRow { name: "omega.bin", size_kb: 140, status: "asset" },
];

struct DemoState {
    active_tab: usize,
    quality_pill: usize,
    radio_mode: i32,
    sort_mode: usize,
    dd_open: bool,
    pop_open: bool,
    pop_dd_open: bool,
    pop_dd_idx: usize,
    menu_open: bool,
    menu_ax: i32,
    menu_ay: i32,
    acc_open: bool,
    enable_tor: bool,
    strict_privacy: bool,
    show_modal: bool,
    split_ratio: f32,
    data_split_ratio: f32,
    gain: f32,
    gain_anim: Anim,
    concurrency: i32,
    filename: String,
    notes: String,
    notes_scroll: i32,
    chip_sel: [bool; 3],
    chip_vis: [bool; 3],
    list: ScrollState,
    lab_scroll: ScrollAreaState,
    cols: [TableCol<'static>; 4],
    sort: TableSort,
    table_scroll: i32,
    table_scroll_x: i32,
    selected_row: i32,
    dnd_count: i32,
    dnd_payload: [u8; 4],
    dot_x: i32,
    dot_y: i32,
    pan_x: i32,
    pan_y: i32,
    stamp_x: [i32; DEMO_MAX_STAMPS],
    stamp_y: [i32; DEMO_MAX_STAMPS],
    stamp_count: usize,
    clicks: i32,
    test_pattern: [u32; 16 * 16],
}

impl DemoState {
    fn new() -> Self {
        let mut pat = [0u32; 16 * 16];
        for y in 0..16 {
            for x in 0..16 {
                let r = ((x * 255) / 15) as u32;
                let g = ((y * 255) / 15) as u32;
                let b = if (((x / 2) + (y / 2)) & 1) != 0 {
                    210u32
                } else {
                    40u32
                };
                pat[y * 16 + x] = 0xFF00_0000 | (r << 16) | (g << 8) | b;
            }
        }
        Self {
            active_tab: 0,
            quality_pill: 0,
            radio_mode: 0,
            sort_mode: 0,
            dd_open: false,
            pop_open: false,
            pop_dd_open: false,
            pop_dd_idx: 0,
            menu_open: false,
            menu_ax: 0,
            menu_ay: 0,
            acc_open: true,
            enable_tor: true,
            strict_privacy: true,
            show_modal: false,
            split_ratio: 0.52,
            data_split_ratio: 0.58,
            gain: 0.65,
            gain_anim: Anim::new(0.65),
            concurrency: 3,
            filename: String::new(),
            notes: concat!(
                "kbit_text_area supports multiline word-wrap, Up/Down/Enter,\n",
                "drag selection, Ctrl+C/X/V, and coalesced Undo/Redo:\n",
                "  Ctrl+Z undo   |   Ctrl+Shift+Z or Ctrl+Y redo\n",
                "Above: table horizontal scroll + arrow/Page/Home/End nav."
            )
            .to_string(),
            notes_scroll: 0,
            chip_sel: [true, false, false],
            chip_vis: [true, true, true],
            list: ScrollState::default(),
            lab_scroll: ScrollAreaState::default(),
            cols: [
                TableCol { label: "File", width: 260.0, min_width: 100.0, resizable: true, sortable: true },
                TableCol { label: "Size", width: 140.0, min_width: 64.0, resizable: true, sortable: true },
                TableCol { label: "Group", width: 140.0, min_width: 60.0, resizable: true, sortable: true },
                TableCol { label: "Path", width: 360.0, min_width: 120.0, resizable: true, sortable: false },
            ],
            sort: TableSort::default(),
            table_scroll: 0,
            table_scroll_x: 0,
            selected_row: 0,
            dnd_count: 0,
            dnd_payload: 1i32.to_ne_bytes(),
            dot_x: 180,
            dot_y: 140,
            pan_x: 0,
            pan_y: 0,
            stamp_x: [0; DEMO_MAX_STAMPS],
            stamp_y: [0; DEMO_MAX_STAMPS],
            stamp_count: 0,
            clicks: 0,
            test_pattern: pat,
        }
    }

    fn reset_controls(&mut self) {
        self.gain = 0.65;
        self.concurrency = 3;
        self.quality_pill = 0;
        self.sort_mode = 0;
        self.split_ratio = 0.52;
        self.filename.clear();
        self.chip_sel = [true, false, false];
        self.chip_vis = [true, true, true];
    }
}

fn compare_table_rows(a: &TableRow, b: &TableRow, s: TableSort) -> Ordering {
    let cmp = match s.sort_col {
        0 => a.name.cmp(b.name),
        1 => a.size_kb.cmp(&b.size_kb),
        _ => a.status.cmp(b.status),
    };
    if s.sort_desc { cmp.reverse() } else { cmp }
}

fn draw_demo(frame: &mut UiFrame<'_, '_>, d: &mut DemoState) {
    let sc = frame.scale();
    let theme = frame.theme;

    frame.topbar_begin("topbar", 34);
    frame.label("brand", "kbit", theme.accent);
    frame.spacer(8);
    if frame.badge(
        "badge_privacy",
        if d.enable_tor { "TOR READY" } else { "DIRECT" },
        if d.enable_tor { theme.green } else { theme.amber },
        if d.enable_tor { theme.green_bg } else { theme.amber_bg },
        if d.enable_tor { theme.green_bdr } else { theme.amber_bdr },
        true,
    ) {
        d.enable_tor = !d.enable_tor;
        let now = frame.now_ms;
        frame.toast_show(
            if d.enable_tor {
                "Tor privacy enabled"
            } else {
                "Direct mode enabled"
            },
            2500,
            now,
        );
    }
    frame.spacer(12);
    const TAB_LABELS: [&str; 4] = ["Controls", "Data", "Canvas", "v0.4"];
    frame.tabs("main_tabs", &TAB_LABELS, &mut d.active_tab);
    let modal_btn_w = frame.measure_button_w("Modal");
    frame.spacer_flex(modal_btn_w);
    if frame.button("btn_open_modal", "Modal", BtnStyle::Normal) {
        d.show_modal = true;
    }
    frame.topbar_end();

    frame.body_begin("content", 26, 12, 10);

    let mut toast_tip_rect = Rect::ZERO;
    let mut info_anchor = Rect::ZERO;

    match d.active_tab {
        0 => {
            frame.split_begin_drag("main_split", false, &mut d.split_ratio, 0.30, 0.72, 12);

            frame.panel_begin("panel_left", 0, 0, 12, 8, theme.panel_bg, theme.hairline);
            frame.label("sec_controls", "CONTROLS & INPUTS (R-CLICK MENU)", theme.text_sec);
            frame.divider();

            frame.row_begin("btn_row", 28, 8);
            if frame.button("btn_primary", "Toast", BtnStyle::Primary) {
                d.clicks += 1;
                let tmsg = format!("Primary action #{} triggered", d.clicks);
                let now = frame.now_ms;
                frame.toast_show(&tmsg, 2500, now);
            }
            if let Some(bt) = frame.find_node("btn_primary") {
                toast_tip_rect = bt.rect;
            }
            if frame.button("btn_info", "Info", BtnStyle::Normal) {
                d.pop_open = !d.pop_open;
            }
            if let Some(bi) = frame.find_node("btn_info") {
                info_anchor = bi.rect;
            }
            if frame.button("btn_secondary", "Reset", BtnStyle::Normal) {
                d.reset_controls();
            }
            frame.row_end();

            frame.toggle("tog_tor", "Route traffic through Tor", &mut d.enable_tor);
            frame.checkbox("chk_strict", "Fail-closed strict privacy", &mut d.strict_privacy);

            frame.row_begin("radio_row", 22, 14);
            frame.radio("rad_auto", "Auto", &mut d.radio_mode, 0);
            frame.radio("rad_media", "Media", &mut d.radio_mode, 1);
            frame.radio("rad_file", "File", &mut d.radio_mode, 2);
            frame.row_end();

            const QUALS: [&str; 4] = ["Best", "1080p", "720p", "Audio"];
            frame.pills("qual_pills", &QUALS, &mut d.quality_pill);

            const SORTS: [&str; 3] = ["Newest", "Name", "Size"];
            frame.dropdown("dd_sort", "Sort Order", &SORTS, &mut d.sort_mode, &mut d.dd_open);

            let mut submitted = false;
            let iopts = TextInputOpts {
                placeholder: Some("output-name"),
                locked_suffix: Some(".png"),
                ..TextInputOpts::default()
            };
            frame.text_input_ex("txt_file", &mut d.filename, 95, 0, &iopts, Some(&mut submitted));
            if submitted {
                let name = if d.filename.is_empty() {
                    "untitled"
                } else {
                    d.filename.as_str()
                };
                let msg = format!("Saved: {name}.png");
                let now = frame.now_ms;
                frame.toast_show(&msg, 2500, now);
            }

            frame.label_selectable(
                "lbl_sel",
                "Selectable: drag, dbl/triple-click, Ctrl+C",
                theme.text_sec,
            );
            frame.panel_end();

            frame.split_next();

            frame.panel_begin("panel_right", 0, 0, 12, 8, theme.panel_bg, theme.hairline);
            frame.label("sec_meters", "WIDGETS & LIST", theme.text_sec);
            frame.divider();

            frame.slider_f("sld_gain", "Gain / Progress", &mut d.gain, 0.0, 1.0, 220);
            frame.stepper_i("stp_jobs", "Workers", &mut d.concurrency, 1, 8, 1);

            const CHIP_NAMES: [&str; 3] = ["wayland", "rust", "no-gl"];
            frame.row_begin("chip_row", 24, 6);
            for i in 0..3 {
                if !d.chip_vis[i] {
                    continue;
                }
                let cid = format!("chip_{i}");
                let mut rem = false;
                if frame.chip(&cid, CHIP_NAMES[i], d.chip_sel[i], true, Some(&mut rem)) {
                    d.chip_sel[i] = !d.chip_sel[i];
                }
                if rem {
                    d.chip_vis[i] = false;
                }
            }
            frame.row_end();

            if frame.accordion_begin("acc_prog", "Transfer Meters", &mut d.acc_open) {
                let anim_gain = frame.anim_step(&mut d.gain_anim, d.gain, 220, Ease::OutCubic);
                let plbl = format!("Transfer ({:.0}%)", (anim_gain * 100.0) as f64);
                frame.progress("prog_main", anim_gain, 6, theme.prog_run, Some(&plbl));
                frame.progress("prog_done", 1.0, 6, theme.prog_done, Some("Completed (100%)"));
                frame.accordion_end();
            }

            frame.scroll_section("RECENT ENTRIES");
            frame.scroll_list_begin("mini_list", &mut d.list, DEMO_LIST_ITEMS, 24, 0);
            for i in d.list.visible_first..d.list.visible_last {
                let id = format!("item_{i}");
                let tag = match i % 3 {
                    0 => "[Ready]",
                    1 => "[Queued]",
                    _ => "[Done]",
                };
                let lbl = format!("Entry #{:03}  {tag}", i + 1);
                let mut rr = Rect::ZERO;
                let mut clicked = false;
                let mut hovered = false;
                if frame.scroll_list_item(
                    &mut d.list,
                    i,
                    &id,
                    &lbl,
                    Some(&mut rr),
                    Some(&mut clicked),
                    Some(&mut hovered),
                ) {
                    let ty = rr.y + (rr.h - FONT_H * sc) / 2;
                    let col = if d.list.selected_idx == i {
                        theme.accent
                    } else {
                        theme.text_pri
                    };
                    frame.with_canvas(|c| {
                        draw::text_clipped(c, rr.x + 10 * sc, ty, rr.w - 20 * sc, &lbl, col);
                    });
                    if clicked {
                        let now = frame.now_ms;
                        frame.toast_show(&lbl, 2000, now);
                    }
                }
            }
            frame.scroll_list_end(&mut d.list);

            frame.panel_end();
            frame.split_end();
        }
        1 => {
            let mut order: [usize; DEMO_TABLE_ROWS] = core::array::from_fn(|i| i);
            order.sort_by(|&a, &b| compare_table_rows(&BASE_ROWS[a], &BASE_ROWS[b], d.sort));

            frame.split_begin_drag("data_split", true, &mut d.data_split_ratio, 0.30, 0.80, 10);

            let mut tbl = TableState::default();
            let row_h_log = 24;
            UiFrame::table_set_scroll_x(&mut tbl, d.table_scroll_x);
            if frame.table_begin(
                "demo_table",
                &mut tbl,
                &mut d.cols,
                &mut d.table_scroll,
                (DEMO_TABLE_ROWS as i32) * row_h_log * sc,
                Some(&mut d.sort),
                0,
            ) {
                for (i, &ord) in order.iter().enumerate() {
                    let tr = &BASE_ROWS[ord];
                    let mut clk = false;
                    if frame.table_row_begin(
                        &mut tbl,
                        i as i32,
                        row_h_log,
                        i as i32 == d.selected_row,
                        Some(&mut clk),
                    ) {
                        let c0 = frame.table_cell(&tbl, 0);
                        let c1 = frame.table_cell(&tbl, 1);
                        let c2 = frame.table_cell(&tbl, 2);
                        let c3 = frame.table_cell(&tbl, 3);
                        let ty = c0.y + (c0.h - FONT_H * sc) / 2;
                        let sz = format!("{} KB", tr.size_kb);
                        let path_buf = format!("src/{}", tr.name);
                        frame.with_canvas(|c| {
                            draw::text_clipped(c, c0.x, ty, c0.w, tr.name, theme.text_pri);
                            draw::text_clipped(c, c1.x, ty, c1.w, &sz, theme.text_sec);
                            draw::text_clipped(c, c2.x, ty, c2.w, tr.status, theme.accent);
                            draw::text_clipped(c, c3.x, ty, c3.w, &path_buf, theme.text_dim);
                        });
                        if clk {
                            d.selected_row = i as i32;
                        }
                        frame.table_row_end(&mut tbl);
                    }
                }
                let mut activated = false;
                frame.table_nav(
                    &mut tbl,
                    DEMO_TABLE_ROWS as i32,
                    row_h_log * sc,
                    &mut d.selected_row,
                    Some(&mut activated),
                );
                if activated && d.selected_row >= 0 && (d.selected_row as usize) < DEMO_TABLE_ROWS {
                    let msg = format!("Opened {}", BASE_ROWS[order[d.selected_row as usize]].name);
                    let now = frame.now_ms;
                    frame.toast_show(&msg, 2000, now);
                }
                frame.table_end(&mut tbl, &mut d.table_scroll, Some(&mut d.table_scroll_x));
            }

            frame.split_next();

            let ta_opts = TextAreaOpts {
                placeholder: Some("Multiline notes (Ctrl+Z undo, Ctrl+Shift+Z / Ctrl+Y redo)"),
                word_wrap: true,
                ..TextAreaOpts::default()
            };
            frame.text_area(
                "demo_text_area",
                &mut d.notes,
                511,
                0,
                &mut d.notes_scroll,
                &ta_opts,
            );

            frame.split_end();
        }
        2 => {
            frame.label(
                "cv_hdr",
                "Interactive Canvas: drag marker  dbl-click stamp  r-click reset  h/v scroll pan",
                theme.text_sec,
            );
            if let Some(cs) = frame.canvas_begin("demo_canvas", 0, 0) {
                if cs.scroll_x != 0.0 || cs.scroll_y != 0.0 {
                    d.pan_x -= (cs.scroll_x * 20.0 * sc as f64) as i32;
                    d.pan_y -= (cs.scroll_y * 20.0 * sc as f64) as i32;
                }
                if cs.dragging {
                    d.dot_x = cs.local_mx - d.pan_x;
                    d.dot_y = cs.local_my - d.pan_y;
                }
                if cs.double_clicked && d.stamp_count < DEMO_MAX_STAMPS {
                    d.stamp_x[d.stamp_count] = cs.local_mx - d.pan_x;
                    d.stamp_y[d.stamp_count] = cs.local_my - d.pan_y;
                    d.stamp_count += 1;
                }
                if cs.right_clicked {
                    d.stamp_count = 0;
                    d.pan_x = 0;
                    d.pan_y = 0;
                    d.dot_x = cs.rect.w / 2;
                    d.dot_y = cs.rect.h / 2;
                }

                let hud = format!(
                    "local=({},{}) drag=({},{}) pan=({},{}) stamps={}",
                    cs.local_mx, cs.local_my, cs.drag_dx, cs.drag_dy, d.pan_x, d.pan_y, d.stamp_count
                );
                let pat = Image::new(&d.test_pattern, 16, 16, 16, ImgFmt::Xrgb8888);

                frame.with_canvas(|c| {
                    draw::rect(c, cs.rect, theme.panel_bg);
                    let step = 32 * sc;
                    let ox = d.pan_x.rem_euclid(step);
                    let oy = d.pan_y.rem_euclid(step);
                    let mut x = cs.rect.x + ox;
                    while x < cs.rect.x + cs.rect.w {
                        draw::vline(c, x, cs.rect.y, cs.rect.h, theme.row_sep, sc);
                        x += step;
                    }
                    let mut y = cs.rect.y + oy;
                    while y < cs.rect.y + cs.rect.h {
                        draw::hline(c, cs.rect.x, y, cs.rect.w, theme.row_sep, sc);
                        y += step;
                    }
                    for i in 0..d.stamp_count {
                        draw::circle(
                            c,
                            cs.rect.x + d.stamp_x[i] + d.pan_x,
                            cs.rect.y + d.stamp_y[i] + d.pan_y,
                            7 * sc,
                            theme.green,
                        );
                    }
                    draw::circle(
                        c,
                        cs.rect.x + d.dot_x + d.pan_x,
                        cs.rect.y + d.dot_y + d.pan_y,
                        10 * sc,
                        theme.accent,
                    );
                    draw::rect_outline(c, cs.rect, theme.hairline, sc);
                    draw::text_clipped(
                        c,
                        cs.rect.x + 10 * sc,
                        cs.rect.y + 8 * sc,
                        cs.rect.w - 20 * sc,
                        &hud,
                        theme.text_pri,
                    );

                    let sz = 64 * sc;
                    if cs.rect.w > sz * 2 + 32 * sc && cs.rect.h > sz + 48 * sc {
                        let ix = cs.rect.x + cs.rect.w - sz * 2 - 20 * sc;
                        let iy = cs.rect.y + cs.rect.h - sz - 12 * sc;
                        draw::text(c, ix, iy - 18 * sc, "nearest", theme.text_dim);
                        let nr = Rect::new(ix, iy, sz, sz);
                        draw::image_scaled(c, nr, &pat, false, 255);
                        draw::rect_outline(c, nr, theme.hairline, sc);
                        draw::text(c, ix + sz + 8 * sc, iy - 18 * sc, "bilinear", theme.text_dim);
                        let br = Rect::new(ix + sz + 8 * sc, iy, sz, sz);
                        draw::image_scaled(c, br, &pat, true, 255);
                        draw::rect_outline(c, br, theme.hairline, sc);
                    }
                });
                frame.canvas_end();
            }
        }
        _ => {
            frame.split_begin_drag("lab_split", false, &mut d.split_ratio, 0.35, 0.70, 12);

            frame.panel_begin("about_panel", 0, 0, 12, 8, theme.panel_bg, theme.hairline);
            frame.label("about_title", "kbit v0.5 - Native Wayland UI", theme.accent);
            frame.divider();
            frame.kv_row("kv_lang", "Core", "Safe Rust, Threads=1", theme.text_pri, false);
            frame.kv_row("kv_wl", "Wayland", "text-input-v3, popup", theme.green, false);
            frame.kv_row("kv_ui", "v0.4 UI", "scroll/text, anim, DnD", theme.text_pri, false);
            frame.divider();
            frame.label("style_hdr", "STYLED TEXT & UTF-8 GLYPHS", theme.text_sec);
            let sr = frame.alloc_rect(0, 20 * sc);
            if sr.w > 0 && sr.h > 0 {
                frame.with_canvas(|c| {
                    let cx = draw::text_styled(c, sr.x, sr.y, "Bold ", theme.text_pri, TextStyle::BOLD);
                    let cx = draw::text_styled(c, cx, sr.y, "Italic ", theme.accent, TextStyle::ITALIC);
                    let cx = draw::text_styled(c, cx, sr.y, "Under ", theme.green, TextStyle::UNDERLINE);
                    draw::text_styled(c, cx, sr.y, "Strike", theme.amber, TextStyle::STRIKE);
                });
            }
            frame.label(
                "glyph_row",
                "Glyphs: \u{2190}\u{2191}\u{2192}\u{2193} \u{2260} \u{2264} \u{2265} \u{221E} \u{2605}\u{2606} \u{2713}\u{2715} caf\u{00E9}",
                theme.text_sec,
            );
            frame.divider();
            frame.label("dnd_hdr", "INTERNAL DRAG & DROP", theme.text_sec);
            frame.row_begin("dnd_row", 32, 10);
            let src_r = frame.alloc_rect(110 * sc, 30 * sc);
            frame.with_canvas(|c| {
                draw::rect(c, src_r, theme.pill_act_bg);
                draw::rect_outline(c, src_r, theme.accent, sc);
                draw::text_clipped(
                    c,
                    src_r.x + 8 * sc,
                    src_r.y + 7 * sc,
                    src_r.w - 16 * sc,
                    "Drag Me",
                    theme.pill_act_fg,
                );
            });
            frame.dnd_source("demo_dnd_src", src_r, "demo_item", &d.dnd_payload, "Payload");

            let dst_r = frame.alloc_rect(0, 30 * sc);
            frame.with_canvas(|c| {
                draw::rect(c, dst_r, theme.sub_bg);
                draw::rect_outline(c, dst_r, theme.hairline, sc);
            });
            let outcome = frame.dnd_target("demo_dnd_dst", dst_r, "demo_item");
            if outcome.dropped {
                d.dnd_count += 1;
                let now = frame.now_ms;
                frame.toast_show("Dropped onto target!", 1800, now);
            }
            let dlbl = if outcome.hovered {
                "Release to drop".to_string()
            } else {
                format!("Drop target ({})", d.dnd_count)
            };
            frame.with_canvas(|c| {
                draw::text_clipped(
                    c,
                    dst_r.x + 8 * sc,
                    dst_r.y + 7 * sc,
                    dst_r.w - 16 * sc,
                    &dlbl,
                    if outcome.hovered {
                        theme.accent
                    } else {
                        theme.text_sec
                    },
                );
            });
            frame.row_end();
            frame.panel_end();

            frame.split_next();

            frame.panel_begin("sa_panel", 0, 0, 12, 8, theme.panel_bg, theme.hairline);
            frame.label("sa_hdr", "2D SCROLL AREA (AUTO-H + V/H BARS)", theme.text_sec);
            frame.divider();
            if frame.scroll_area_begin("lab_sa", &mut d.lab_scroll, 0, 0, 520 * sc, 0) {
                for i in 0..16 {
                    let sid = format!("sa_row_{i}");
                    let slbl = format!(
                        "Scrollable row #{:02} — wide horizontal content for H-scrollbar test",
                        i + 1
                    );
                    frame.label(
                        &sid,
                        &slbl,
                        if (i & 1) != 0 {
                            theme.text_sec
                        } else {
                            theme.text_pri
                        },
                    );
                }
                frame.scroll_area_end(&mut d.lab_scroll);
            }
            frame.panel_end();
            frame.split_end();
        }
    }

    frame.body_end();

    frame.statusbar_begin("statusbar", 26);
    let status = format!(
        "Tab: focus  Drag split/scrollbar/text  R-click: menu  Ctrl+Q: quit  Selected: #{}",
        d.list.selected_idx + 1
    );
    frame.label("status_text", &status, theme.text_sec);
    frame.statusbar_end();

    if d.active_tab == 0 {
        if frame.popover_begin("info_pop", info_anchor, 250, 128, &mut d.pop_open) {
            frame.label("pop_t", "Deferred Popover", theme.accent);
            frame.label("pop_b", "Supports nested dropdowns.", theme.text_sec);
            const POP_OPTS: [&str; 3] = ["Fast", "Balanced", "Quality"];
            frame.dropdown(
                "pop_dd",
                "Preset",
                &POP_OPTS,
                &mut d.pop_dd_idx,
                &mut d.pop_dd_open,
            );
            if frame.button("btn_pop_close", "Dismiss", BtnStyle::Primary) {
                d.pop_open = false;
            }
            frame.popover_end();
        }

        if frame.context_menu_begin("ctx_menu", &mut d.menu_open, &mut d.menu_ax, &mut d.menu_ay, 190) {
            if frame.context_menu_item("Trigger Toast", Some("T"), false) {
                d.clicks += 1;
                let now = frame.now_ms;
                frame.toast_show("Context menu action", 2000, now);
            }
            if frame.context_menu_item("Toggle Tor", None, false) {
                d.enable_tor = !d.enable_tor;
            }
            frame.context_menu_sep();
            if frame.context_menu_item("Reset Controls", Some("R"), false) {
                d.reset_controls();
            }
            frame.context_menu_end(&mut d.menu_open);
        }

        if toast_tip_rect.w > 0 && !d.pop_open && !d.menu_open && !d.dd_open {
            frame.tooltip(toast_tip_rect, "Show a toast notification (400ms hover)");
        }
    }

    if d.show_modal {
        frame.modal_begin("demo_modal", "Modal Dialog", 360, 170);
        frame.label("modal_msg", "Background input is isolated while open.", theme.text_pri);
        frame.label("modal_hint", "Press Escape or click Close to dismiss.", theme.text_sec);
        frame.spacer_flex(30 * sc);
        frame.row_begin("modal_btns", 28, 8);
        let close_w = frame.measure_button_w("Close");
        frame.spacer_flex(close_w);
        if frame.button("btn_modal_close", "Close", BtnStyle::Primary) {
            d.show_modal = false;
        }
        frame.row_end();
        frame.modal_end();
    }
}

fn main() -> ExitCode {
    let ui = Rc::new(RefCell::new(Ui::new()));
    let ctrl = LoopControl::new();
    let state = Rc::new(RefCell::new(DemoState::new()));

    let cfg = WlConfig {
        app_id: "kbit-demo".to_string(),
        title: "kbit UI demo".to_string(),
        init_w: 860,
        init_h: 560,
        min_w: 640,
        min_h: 420,
        ..WlConfig::default()
    };

    let cbs = WlCallbacks {
        on_key: Some({
            let ui = ui.clone();
            let ctrl = ctrl.clone();
            let state = state.clone();
            Box::new(move |sym, _utf32, mods, utf8| {
                let mut d = state.borrow_mut();
                if sym == KEY_ESCAPE && d.show_modal {
                    d.show_modal = false;
                    ctrl.mark_dirty();
                    return;
                }
                let mut u = ui.borrow_mut();
                if sym == KEY_ESCAPE
                    && !d.pop_open
                    && !d.menu_open
                    && !d.dd_open
                    && u.focused_id().is_empty()
                {
                    ctrl.quit();
                    return;
                }
                if (mods & MOD_CTRL) != 0 && (sym == b'q' as u32 || sym == b'Q' as u32) {
                    ctrl.quit();
                    return;
                }
                u.key(sym, mods, utf8);
                ctrl.mark_dirty();
            })
        }),
        on_pointer_move: Some({
            let ui = ui.clone();
            let ctrl = ctrl.clone();
            Box::new(move |x, y| {
                if ui.borrow_mut().mouse_move(x, y) {
                    ctrl.mark_dirty();
                }
            })
        }),
        on_pointer_button_time: Some({
            let ui = ui.clone();
            let ctrl = ctrl.clone();
            let state = state.clone();
            Box::new(move |x, y, btn, pressed, time_ms| {
                ui.borrow_mut()
                    .mouse_button_time(x, y, btn, pressed, time_ms);
                let mut d = state.borrow_mut();
                if pressed && btn == BTN_RIGHT && d.active_tab == 0 {
                    d.menu_open = true;
                    d.menu_ax = x;
                    d.menu_ay = y;
                }
                ctrl.mark_dirty();
            })
        }),
        on_pointer_leave: Some({
            let ui = ui.clone();
            let ctrl = ctrl.clone();
            Box::new(move || {
                ui.borrow_mut().mouse_leave();
                ctrl.mark_dirty();
            })
        }),
        on_scroll_xy: Some({
            let ui = ui.clone();
            let ctrl = ctrl.clone();
            Box::new(move |dx, dy, _px, _py| {
                ui.borrow_mut().scroll_xy(dx, dy);
                ctrl.mark_dirty();
            })
        }),
        on_resize: Some({
            let ctrl = ctrl.clone();
            Box::new(move |_pw, _ph, _s120, _sc| {
                ctrl.mark_dirty();
            })
        }),
        on_close: Some({
            let ctrl = ctrl.clone();
            Box::new(move || {
                ctrl.quit();
            })
        }),
        ..WlCallbacks::default()
    };

    let Some(wl) = WlWindow::create(&cfg, cbs) else {
        eprintln!("kbit-demo: failed to connect to Wayland display");
        return ExitCode::FAILURE;
    };
    let wl = Rc::new(RefCell::new(wl));

    let mut ev_loop = EventLoop::with_shared(Some(wl.clone()), ctrl.clone());
    ev_loop.set_ui_shared(
        ui,
        Box::new(move |frame| {
            handle_csd_control(frame, &mut wl.borrow_mut(), &ctrl, "kbit UI demo");
            let mut d = state.borrow_mut();
            draw_demo(frame, &mut d);
        }),
    );

    ev_loop.run();
    ExitCode::SUCCESS
}
