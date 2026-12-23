#![forbid(unsafe_code)]

use kbit::draw;
use kbit::loop_ev::{EventLoop, LoopControl, handle_csd_control};
use kbit::wl::{WlCallbacks, WlConfig, WlWindow};
use kbit::{
    Anim, BTN_RIGHT, BtnStyle, Ease, FONT_H, Image, ImgFmt, KEY_ESCAPE, MOD_CTRL, Rect,
    ScrollAreaState, ScrollState, TableCol, TableSort, TableState, TextAreaOpts, TextInputOpts,
    TextStyle, UI_MAX_NODES, Ui, UiFrame, VERSION_STR,
};
use std::cell::RefCell;
use std::cmp::Ordering;
use std::process::ExitCode;
use std::rc::Rc;

const DEMO_LIST_ITEMS: i32 = 200;
const DEMO_MAX_STAMPS: usize = 24;

#[derive(Clone, Copy)]
struct TableRow {
    name: &'static str,
    size_kb: i32,
    layer: &'static str,
    path: &'static str,
}

const BASE_ROWS: &[TableRow] = &[
    TableRow { name: "color.rs", size_kb: 4, layer: "core", path: "rust/kbit-core/src/color.rs" },
    TableRow { name: "types.rs", size_kb: 28, layer: "core", path: "rust/kbit-core/src/types.rs" },
    TableRow { name: "font.rs", size_kb: 42, layer: "draw", path: "rust/kbit-core/src/font.rs" },
    TableRow { name: "draw.rs", size_kb: 56, layer: "draw", path: "rust/kbit-core/src/draw.rs" },
    TableRow { name: "ui/mod.rs", size_kb: 9, layer: "ui", path: "rust/kbit-core/src/ui/mod.rs" },
    TableRow { name: "ui/core.rs", size_kb: 54, layer: "ui", path: "rust/kbit-core/src/ui/core.rs" },
    TableRow { name: "ui/layout.rs", size_kb: 21, layer: "ui", path: "rust/kbit-core/src/ui/layout.rs" },
    TableRow { name: "ui/widgets.rs", size_kb: 44, layer: "ui", path: "rust/kbit-core/src/ui/widgets.rs" },
    TableRow { name: "ui/text.rs", size_kb: 96, layer: "ui", path: "rust/kbit-core/src/ui/text.rs" },
    TableRow { name: "ui/scroll.rs", size_kb: 48, layer: "ui", path: "rust/kbit-core/src/ui/scroll.rs" },
    TableRow { name: "ui/overlay.rs", size_kb: 50, layer: "ui", path: "rust/kbit-core/src/ui/overlay.rs" },
    TableRow { name: "toml.rs", size_kb: 26, layer: "data", path: "rust/kbit-core/src/toml.rs" },
    TableRow { name: "test_harness.rs", size_kb: 52, layer: "test", path: "rust/kbit-core/src/test_harness.rs" },
    TableRow { name: "sys.rs", size_kb: 18, layer: "sys", path: "rust/kbit/src/sys.rs" },
    TableRow { name: "wl_ffi.rs", size_kb: 19, layer: "wl", path: "rust/kbit/src/wl_ffi.rs" },
    TableRow { name: "wl.rs", size_kb: 128, layer: "wl", path: "rust/kbit/src/wl.rs" },
    TableRow { name: "loop_ev.rs", size_kb: 36, layer: "sys", path: "rust/kbit/src/loop_ev.rs" },
    TableRow { name: "proc_sys.rs", size_kb: 12, layer: "sys", path: "rust/kbit/src/proc_sys.rs" },
    TableRow { name: "ipc.rs", size_kb: 9, layer: "sys", path: "rust/kbit/src/ipc.rs" },
    TableRow { name: "picker.rs", size_kb: 24, layer: "sys", path: "rust/kbit/src/picker.rs" },
    TableRow { name: "build.rs", size_kb: 6, layer: "build", path: "rust/kbit/build.rs" },
    TableRow { name: "counter.rs", size_kb: 5, layer: "app", path: "rust/kbit/examples/counter.rs" },
    TableRow { name: "demo.rs", size_kb: 24, layer: "app", path: "rust/kbit/examples/demo.rs" },
    TableRow { name: "kbit-bench", size_kb: 34, layer: "bench", path: "rust/kbit-bench/src/main.rs" },
    TableRow { name: "parity_and_props", size_kb: 40, layer: "test", path: "rust/kbit-core/tests/parity_and_props.rs" },
    TableRow { name: "zero_alloc_frame", size_kb: 4, layer: "test", path: "rust/kbit-core/tests/zero_alloc_frame.rs" },
    TableRow { name: "INVARIANTS.md", size_kb: 32, layer: "doc", path: "INVARIANTS.md" },
    TableRow { name: "README.md", size_kb: 11, layer: "doc", path: "README.md" },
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
    live_active: bool,
    strict_mode: bool,
    show_modal: bool,
    split_ratio: f32,
    data_split_ratio: f32,
    gfx_split_ratio: f32,
    gain: f32,
    gain_anim: Anim,
    concurrency: i32,
    filename: String,
    notes: String,
    notes_scroll: i32,
    last_drop: String,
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
            live_active: true,
            strict_mode: true,
            show_modal: false,
            split_ratio: 0.50,
            data_split_ratio: 0.58,
            gfx_split_ratio: 0.54,
            gain: 0.65,
            gain_anim: Anim::new(0.65),
            concurrency: 3,
            filename: String::new(),
            notes: concat!(
                "Multiline TextArea with word-wrap, Up/Down/Enter, drag-select,\n",
                "Ctrl+C/X/V clipboard, IME preedit, and Undo/Redo:\n",
                "  Ctrl+Z undo   |   Ctrl+Shift+Z or Ctrl+Y redo\n",
                "Drop files from your compositor onto the drop zone below."
            )
            .to_string(),
            notes_scroll: 0,
            last_drop: String::new(),
            chip_sel: [true, false, false],
            chip_vis: [true, true, true],
            list: ScrollState::default(),
            lab_scroll: ScrollAreaState::default(),
            cols: [
                TableCol { label: "Module", width: 170.0, min_width: 90.0, resizable: true, sortable: true },
                TableCol { label: "Size", width: 84.0, min_width: 60.0, resizable: true, sortable: true },
                TableCol { label: "Layer", width: 86.0, min_width: 60.0, resizable: true, sortable: true },
                TableCol { label: "Path", width: 340.0, min_width: 120.0, resizable: true, sortable: false },
            ],
            sort: TableSort::default(),
            table_scroll: 0,
            table_scroll_x: 0,
            selected_row: 0,
            dnd_count: 0,
            dnd_payload: 1i32.to_ne_bytes(),
            dot_x: 160,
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
        self.radio_mode = 0;
        self.sort_mode = 0;
        self.split_ratio = 0.50;
        self.filename.clear();
        self.chip_sel = [true, false, false];
        self.chip_vis = [true, true, true];
    }
}

fn compare_table_rows(a: &TableRow, b: &TableRow, s: TableSort) -> Ordering {
    let cmp = match s.sort_col {
        0 => a.name.cmp(b.name),
        1 => a.size_kb.cmp(&b.size_kb),
        _ => a.layer.cmp(b.layer),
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
        "badge_mode",
        if d.live_active { "SAFE RUST" } else { "PAUSED" },
        if d.live_active { theme.green } else { theme.amber },
        if d.live_active { theme.green_bg } else { theme.amber_bg },
        if d.live_active { theme.green_bdr } else { theme.amber_bdr },
        true,
    ) {
        d.live_active = !d.live_active;
        let now = frame.now_ms;
        frame.toast_show(
            if d.live_active { "Live state active" } else { "Live state paused" },
            2000,
            now,
        );
    }
    frame.spacer(12);
    const TAB_LABELS: [&str; 3] = ["Controls", "Data", "Graphics"];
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
            frame.split_begin_drag("main_split", false, &mut d.split_ratio, 0.32, 0.70, 12);

            frame.panel_begin("panel_left", 0, 0, 12, 8, theme.panel_bg, theme.hairline);
            frame.label("sec_controls", "CONTROLS & INPUTS (R-CLICK MENU)", theme.text_sec);
            frame.divider();

            frame.row_begin("btn_row", 28, 8);
            if frame.button("btn_primary", "Toast", BtnStyle::Primary) {
                d.clicks += 1;
                let tmsg = format!("Primary action #{} triggered", d.clicks);
                let now = frame.now_ms;
                frame.toast_show(&tmsg, 2200, now);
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

            frame.toggle("tog_live", "Live state updates", &mut d.live_active);
            frame.checkbox("chk_strict", "Strict layout validation", &mut d.strict_mode);

            frame.row_begin("radio_row", 22, 14);
            frame.radio("rad_auto", "Auto", &mut d.radio_mode, 0);
            frame.radio("rad_fast", "Fast", &mut d.radio_mode, 1);
            frame.radio("rad_qual", "Quality", &mut d.radio_mode, 2);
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
                frame.toast_show(&msg, 2200, now);
            }

            frame.label_selectable(
                "lbl_sel",
                "Selectable: drag, dbl/triple-click, Ctrl+C",
                theme.text_sec,
            );
            frame.panel_end();

            frame.split_next();

            frame.panel_begin("panel_right", 0, 0, 12, 8, theme.panel_bg, theme.hairline);
            frame.label("sec_meters", "METERS & VIRTUAL LIST", theme.text_sec);
            frame.divider();

            if frame.slider_f("sld_gain", "Gain / Progress", &mut d.gain, 0.0, 1.0, 0) {
                d.gain_anim.set(d.gain);
            }
            frame.row_begin("gain_presets", 26, 6);
            if frame.button("btn_g0", "0%", BtnStyle::Normal) {
                d.gain = 0.0;
            }
            if frame.button("btn_g50", "50%", BtnStyle::Normal) {
                d.gain = 0.5;
            }
            if frame.button("btn_g100", "100%", BtnStyle::Normal) {
                d.gain = 1.0;
            }
            frame.row_end();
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
            if d.chip_vis.iter().any(|&v| !v) {
                frame.spacer_flex(frame.measure_button_w("Restore"));
                if frame.button("btn_restore_chips", "Restore", BtnStyle::Normal) {
                    d.chip_vis = [true, true, true];
                }
            }
            frame.row_end();

            if frame.accordion_begin("acc_prog", "Transfer Meters", &mut d.acc_open) {
                let anim_gain = frame.anim_step(&mut d.gain_anim, d.gain, 180, Ease::OutCubic);
                let plbl = format!("Transfer ({:.0}%)", (anim_gain * 100.0) as f64);
                frame.progress("prog_main", anim_gain, 6, theme.prog_run, Some(&plbl));
                let worker_frac = (d.concurrency as f32) / 8.0;
                let wlbl = format!("Workers ({}/8)", d.concurrency);
                frame.progress("prog_workers", worker_frac, 6, theme.prog_done, Some(&wlbl));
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
                        frame.toast_show(&lbl, 1800, now);
                    }
                }
            }
            frame.scroll_list_end(&mut d.list);

            frame.panel_end();
            frame.split_end();
        }
        1 => {
            let nrows = BASE_ROWS.len();
            let mut order: Vec<usize> = (0..nrows).collect();
            order.sort_by(|&a, &b| compare_table_rows(&BASE_ROWS[a], &BASE_ROWS[b], d.sort));

            frame.split_begin_drag("data_split", true, &mut d.data_split_ratio, 0.30, 0.78, 10);

            let mut tbl = TableState::default();
            let row_h_log = 24;
            UiFrame::table_set_scroll_x(&mut tbl, d.table_scroll_x);
            if frame.table_begin(
                "demo_table",
                &mut tbl,
                &mut d.cols,
                &mut d.table_scroll,
                (nrows as i32) * row_h_log * sc,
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
                        frame.with_canvas(|c| {
                            draw::text_clipped(c, c0.x, ty, c0.w, tr.name, theme.text_pri);
                            draw::text_clipped(c, c1.x, ty, c1.w, &sz, theme.text_sec);
                            draw::text_clipped(c, c2.x, ty, c2.w, tr.layer, theme.accent);
                            draw::text_clipped(c, c3.x, ty, c3.w, tr.path, theme.text_dim);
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
                    nrows as i32,
                    row_h_log * sc,
                    &mut d.selected_row,
                    Some(&mut activated),
                );
                if activated && d.selected_row >= 0 && (d.selected_row as usize) < nrows {
                    let msg = format!("Selected {}", BASE_ROWS[order[d.selected_row as usize]].path);
                    let now = frame.now_ms;
                    frame.toast_show(&msg, 2000, now);
                }
                frame.table_end(&mut tbl, &mut d.table_scroll, Some(&mut d.table_scroll_x));
            }

            frame.split_next();

            frame.panel_begin("notes_panel", 0, 0, 10, 6, theme.panel_bg, theme.hairline);
            let lines = d.notes.bytes().filter(|&b| b == b'\n').count() + 1;
            let meta = format!("NOTES ({} B, {} lines)", d.notes.len(), lines);
            frame.row_begin("notes_hdr", 28, 8);
            frame.label("notes_lbl", &meta, theme.text_sec);
            frame.spacer_flex(frame.measure_button_w("Clear"));
            if frame.button("btn_notes_clear", "Clear", BtnStyle::Normal) {
                d.notes.clear();
            }
            frame.row_end();

            let drop_r = frame.alloc_rect(0, 26 * sc);
            let mut dropped = String::new();
            if frame.take_drop(drop_r, &mut dropped) {
                d.last_drop = dropped.lines().next().unwrap_or("").to_string();
                let now = frame.now_ms;
                frame.toast_show("File dropped", 1800, now);
            }
            let drop_txt = if d.last_drop.is_empty() {
                "Drop external files here (Wayland DnD)".to_string()
            } else {
                format!("Last drop: {}", d.last_drop)
            };
            frame.with_canvas(|c| {
                draw::rect(c, drop_r, theme.sub_bg);
                draw::rect_outline(c, drop_r, theme.hairline, sc);
                let ty = drop_r.y + (drop_r.h - FONT_H * sc) / 2;
                draw::text_clipped(
                    c,
                    drop_r.x + 8 * sc,
                    ty,
                    (drop_r.w - 16 * sc).max(0),
                    &drop_txt,
                    if d.last_drop.is_empty() { theme.text_dim } else { theme.green },
                );
            });

            let ta_opts = TextAreaOpts {
                placeholder: Some("Multiline notes (Ctrl+Z undo, Ctrl+Shift+Z / Ctrl+Y redo)"),
                word_wrap: true,
                ..TextAreaOpts::default()
            };
            frame.text_area(
                "demo_text_area",
                &mut d.notes,
                1023,
                0,
                &mut d.notes_scroll,
                &ta_opts,
            );
            frame.panel_end();

            frame.split_end();
        }
        _ => {
            frame.split_begin_drag("gfx_split", false, &mut d.gfx_split_ratio, 0.35, 0.72, 12);

            frame.panel_begin("cv_panel", 0, 0, 10, 6, theme.panel_bg, theme.hairline);
            frame.label(
                "cv_hdr",
                "CANVAS: drag marker  dbl-click stamp  r-click reset  scroll pan",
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
                    "local=({},{}) pan=({},{}) stamps={}",
                    cs.local_mx, cs.local_my, d.pan_x, d.pan_y, d.stamp_count
                );
                let pat = Image::new(&d.test_pattern, 16, 16, 16, ImgFmt::Xrgb8888);

                frame.with_canvas(|c| {
                    draw::rect(c, cs.rect, theme.sub_bg);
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
                        (cs.rect.w - 20 * sc).max(0),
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
            frame.panel_end();

            frame.split_next();

            frame.panel_begin("lab_panel", 0, 0, 12, 8, theme.panel_bg, theme.hairline);
            frame.label("about_title", &format!("kbit v{VERSION_STR} — Safe Rust"), theme.accent);
            frame.kv_row("kv_core", "Core", "forbid(unsafe_code)", theme.green, false);
            let node_info = format!("{}/{} (Threads=1, {}x)", frame.nodes().len(), UI_MAX_NODES, sc);
            frame.kv_row("kv_rt", "Runtime", &node_info, theme.text_pri, false);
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
            let src_r = frame.alloc_rect(104 * sc, 30 * sc);
            frame.with_canvas(|c| {
                draw::rect(c, src_r, theme.pill_act_bg);
                draw::rect_outline(c, src_r, theme.accent, sc);
                draw::text_clipped(
                    c,
                    src_r.x + 8 * sc,
                    src_r.y + 7 * sc,
                    (src_r.w - 16 * sc).max(0),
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
                    (dst_r.w - 16 * sc).max(0),
                    &dlbl,
                    if outcome.hovered { theme.accent } else { theme.text_sec },
                );
            });
            frame.row_end();
            frame.divider();

            frame.label("sa_hdr", "2D SCROLL AREA (AUTO-H + V/H BARS)", theme.text_sec);
            if frame.scroll_area_begin("lab_sa", &mut d.lab_scroll, 0, 0, 500 * sc, 0) {
                for i in 0..14 {
                    let sid = format!("sa_row_{i}");
                    let slbl = format!(
                        "Scrollable row #{:02} — wide horizontal content for H-bar test",
                        i + 1
                    );
                    frame.label(
                        &sid,
                        &slbl,
                        if (i & 1) != 0 { theme.text_sec } else { theme.text_pri },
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
        "Tab: focus  R-click: menu  Ctrl+Q: quit  Gain: {:.0}%  Selected: #{}",
        (d.gain * 100.0) as f64,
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
                frame.toast_show("Context menu action", 1800, now);
            }
            if frame.context_menu_item("Toggle Live Badge", None, false) {
                d.live_active = !d.live_active;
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
        init_w: 920,
        init_h: 580,
        min_w: 640,
        min_h: 420,
        enable_dnd: true,
        enable_clipboard: true,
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
        on_text_preedit: Some({
            let ui = ui.clone();
            let ctrl = ctrl.clone();
            Box::new(move |utf8, c0, c1| {
                ui.borrow_mut().ime_preedit(utf8, c0, c1);
                ctrl.mark_dirty();
            })
        }),
        on_text_commit: Some({
            let ui = ui.clone();
            let ctrl = ctrl.clone();
            Box::new(move |utf8| {
                ui.borrow_mut().ime_commit(utf8);
                ctrl.mark_dirty();
            })
        }),
        on_drop: Some({
            let ui = ui.clone();
            let ctrl = ctrl.clone();
            Box::new(move |bytes| {
                if let Ok(s) = std::str::from_utf8(bytes) {
                    let mut u = ui.borrow_mut();
                    let x = u.mouse_x;
                    let y = u.mouse_y;
                    u.drop_files(x, y, s);
                    ctrl.mark_dirty();
                }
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
