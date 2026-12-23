#![forbid(unsafe_code)]

use core::cmp::Ordering;
use kbit_core::draw;
use kbit_core::{
    Anim, BtnStyle, Ease, FONT_H, Grid, IdStr, Image, ImgFmt, LabelStr, Rect, ScrollAreaState,
    ScrollState, SmallStr, TableCol, TableSort, TableState, TextAreaOpts, TextInputOpts,
    TextStyle, ToastStr, UI_MAX_NODES, UiFrame, VERSION_STR, ValueStr, WIDGET_KIND_COUNT, kfmt,
};

pub const DEMO_LIST_ITEMS: i32 = 200;
pub const DEMO_MAX_STAMPS: usize = 24;

#[derive(Clone, Copy)]
pub struct TableRow {
    pub name: &'static str,
    pub size_kb: i32,
    pub layer: &'static str,
    pub path: &'static str,
}

pub const BASE_ROWS: &[TableRow] = &[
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
    TableRow { name: "demo.rs", size_kb: 28, layer: "app", path: "rust/examples/demo/src/lib.rs" },
    TableRow { name: "kbit-bench", size_kb: 34, layer: "bench", path: "rust/kbit-bench/src/main.rs" },
    TableRow { name: "parity_and_props", size_kb: 40, layer: "test", path: "rust/kbit-core/tests/parity_and_props.rs" },
    TableRow { name: "zero_alloc_frame", size_kb: 4, layer: "test", path: "rust/examples/demo/tests/zero_alloc_frame.rs" },
    TableRow { name: "INVARIANTS.md", size_kb: 32, layer: "doc", path: "INVARIANTS.md" },
    TableRow { name: "README.md", size_kb: 11, layer: "doc", path: "README.md" },
];

const VIEW_DOC: &str = concat!(
    "kbit::text_view is a read-only, word-wrapped, scrollable text widget ",
    "with O(1) wrap-cache validation, drag-selection, Ctrl+C copy, and zero ",
    "per-frame heap allocations.\n\n",
    "Features demonstrated across all 5 tabs:\n",
    "- Inputs: plain text_input, prefix, locked suffix, password, read-only, ",
    "selectable label, float/int sliders, stepper, accordion, select, dropdown, ",
    "toggle, checkbox, radio, pills.\n",
    "- Buttons & Grid: all 6 BtnStyle variants, badges, removable chips, ",
    "centered labels, kv_rows, 3-col grid with colspan, popover + nested dropdown, ",
    "context menu, modal, toast, tooltip, and all 4 Ease curves.\n",
    "- Text & Scroll: text_view, virtualized scroll_list (200 rows), multiline ",
    "text_area with Undo/Redo & word-wrap toggle, and 2D scroll_area.\n",
    "- Data & DnD: sortable/resizable/h-scroll table with keyboard nav, internal ",
    "DnD source/target, external Wayland file drop, and register_custom.\n",
    "- Canvas & Draw: pan/drag/stamp canvas, XRGB/ARGB/RGBA images, nearest vs ",
    "bilinear scaling, styled/selected text, UTF-8 glyphs, and scrollbars."
);

const TABS: [&str; 5] = ["Input", "Btns", "Text", "Data", "Draw"];
const PILLS: [&str; 3] = ["Best", "1080p", "720p"];
const SEL_OPTS: [&str; 3] = ["Compact", "Standard", "Expanded"];
const DD_OPTS: [&str; 4] = ["Newest", "Oldest", "Name", "Size"];
const POP_OPTS: [&str; 3] = ["Fast", "Balanced", "Quality"];
const CHIPS: [&str; 4] = ["wayland", "rust", "no-gl", "0-alloc"];
const CHIP_IDS: [&str; 4] = ["chip_0", "chip_1", "chip_2", "chip_3"];
const EASE_IDS: [&str; 4] = ["ease_prog_0", "ease_prog_1", "ease_prog_2", "ease_prog_3"];
const SWATCH_COLORS: [u32; 6] = [0x3B82F6, 0x22C55E, 0xF59E0B, 0xEF4444, 0xA855F7, 0x14B8A6];
const SWATCH_IDS: [&str; 6] = [
    "custom_sw_0",
    "custom_sw_1",
    "custom_sw_2",
    "custom_sw_3",
    "custom_sw_4",
    "custom_sw_5",
];

const EASES: [(&str, Ease, u32); 4] = [
    ("Linear", Ease::Linear, 0x94A3B8),
    ("OutQuad", Ease::OutQuad, 0x3B82F6),
    ("InOutQuad", Ease::InOutQuad, 0xF59E0B),
    ("OutCubic", Ease::OutCubic, 0x22C55E),
];

pub struct DemoState {
    pub active_tab: usize,
    pub badge_on: bool,
    pub split_ratio: f32,
    pub text_split: f32,
    pub data_split: f32,
    pub gfx_split: f32,

    pub plain_input: String,
    pub prefixed_input: String,
    pub suffix_input: String,
    pub secret_input: String,
    pub readonly_input: String,

    pub toggle_val: bool,
    pub check_val: bool,
    pub radio_val: i32,
    pub pill_idx: usize,
    pub select_idx: usize,
    pub dd_idx: usize,
    pub dd_open: bool,

    pub gain: f32,
    pub gain_anim: Anim,
    pub int_pct: i32,
    pub workers: i32,
    pub acc_open: bool,

    pub chip_sel: [bool; 4],
    pub chip_vis: [bool; 4],
    pub active_btn: bool,
    pub btn_clicks: i32,

    pub pop_open: bool,
    pub pop_dd_idx: usize,
    pub pop_dd_open: bool,
    pub menu_open: bool,
    pub menu_ax: i32,
    pub menu_ay: i32,
    pub show_modal: bool,

    pub ease_target: f32,
    pub ease_anims: [Anim; 4],

    pub view_scroll: i32,
    pub list: ScrollState,
    pub notes: String,
    pub notes_scroll: i32,
    pub notes_wrap: bool,
    pub sa: ScrollAreaState,

    pub cols: [TableCol<'static>; 4],
    pub sort: TableSort,
    pub row_order: [usize; BASE_ROWS.len()],
    pub last_sort: TableSort,
    pub table_scroll: i32,
    pub table_scroll_x: i32,
    pub selected_row: i32,
    pub dnd_count: i32,
    pub dnd_payload: [u8; 4],
    pub last_drop: SmallStr<128>,
    pub swatch_idx: usize,

    pub dot_x: i32,
    pub dot_y: i32,
    pub pan_x: i32,
    pub pan_y: i32,
    pub stamp_x: [i32; DEMO_MAX_STAMPS],
    pub stamp_y: [i32; DEMO_MAX_STAMPS],
    pub stamp_count: usize,
    pub pat_xrgb: [u32; 16 * 16],
    pub pat_argb: [u32; 16 * 16],
    pub pat_rgba: [u32; 16 * 16],
}

impl Default for DemoState {
    fn default() -> Self {
        Self::new()
    }
}

impl DemoState {
    pub fn new() -> Self {
        let mut xrgb = [0u32; 16 * 16];
        let mut argb = [0u32; 16 * 16];
        let mut rgba = [0u32; 16 * 16];
        for y in 0..16 {
            for x in 0..16 {
                let r = ((x * 255) / 15) as u32;
                let g = ((y * 255) / 15) as u32;
                let b = if (((x / 2) + (y / 2)) & 1) != 0 { 220 } else { 40 };
                let a = if (3..=12).contains(&x) && (3..=12).contains(&y) {
                    255
                } else {
                    110
                };
                let pr = (r * a) / 255;
                let pg = (g * a) / 255;
                let pb = (b * a) / 255;
                let idx = y * 16 + x;
                xrgb[idx] = 0xFF00_0000 | (r << 16) | (g << 8) | b;
                argb[idx] = (a << 24) | (pr << 16) | (pg << 8) | pb;
                rgba[idx] = (a << 24) | (b << 16) | (g << 8) | r;
            }
        }
        let default_sort = TableSort::default();
        let mut row_order: [usize; BASE_ROWS.len()] = core::array::from_fn(|i| i);
        row_order.sort_unstable_by(|&a, &b| compare_rows(&BASE_ROWS[a], &BASE_ROWS[b], default_sort));
        Self {
            active_tab: 0,
            badge_on: true,
            split_ratio: 0.50,
            text_split: 0.46,
            data_split: 0.62,
            gfx_split: 0.56,

            plain_input: String::from("plain text"),
            prefixed_input: String::from("example.org/file"),
            suffix_input: String::new(),
            secret_input: String::from("hunter2"),
            readonly_input: format!("kbit v{VERSION_STR} (read-only)"),

            toggle_val: true,
            check_val: true,
            radio_val: 0,
            pill_idx: 0,
            select_idx: 1,
            dd_idx: 0,
            dd_open: false,

            gain: 0.65,
            gain_anim: Anim::new(0.65),
            int_pct: 42,
            workers: 4,
            acc_open: true,

            chip_sel: [true, false, false, true],
            chip_vis: [true, true, true, true],
            active_btn: true,
            btn_clicks: 0,

            pop_open: false,
            pop_dd_idx: 0,
            pop_dd_open: false,
            menu_open: false,
            menu_ax: 0,
            menu_ay: 0,
            show_modal: false,

            ease_target: 1.0,
            ease_anims: [Anim::new(0.0); 4],

            view_scroll: 0,
            list: ScrollState::default(),
            notes: String::from(concat!(
                "Editable multiline TextArea:\n",
                "- Word-wrap toggle above\n",
                "- Drag-select, Up/Down/Home/End\n",
                "- Ctrl+C/X/V clipboard + IME preedit\n",
                "- Ctrl+Z undo | Ctrl+Shift+Z / Ctrl+Y redo"
            )),
            notes_scroll: 0,
            notes_wrap: true,
            sa: ScrollAreaState::default(),

            cols: [
                TableCol { label: "Module", width: 170.0, min_width: 90.0, resizable: true, sortable: true },
                TableCol { label: "Size", width: 84.0, min_width: 60.0, resizable: true, sortable: true },
                TableCol { label: "Layer", width: 86.0, min_width: 60.0, resizable: true, sortable: true },
                TableCol { label: "Path", width: 340.0, min_width: 120.0, resizable: true, sortable: false },
            ],
            sort: default_sort,
            row_order,
            last_sort: default_sort,
            table_scroll: 0,
            table_scroll_x: 0,
            selected_row: 0,
            dnd_count: 0,
            dnd_payload: 1i32.to_ne_bytes(),
            last_drop: SmallStr::new(),
            swatch_idx: 0,

            dot_x: 160,
            dot_y: 120,
            pan_x: 0,
            pan_y: 0,
            stamp_x: [0; DEMO_MAX_STAMPS],
            stamp_y: [0; DEMO_MAX_STAMPS],
            stamp_count: 0,
            pat_xrgb: xrgb,
            pat_argb: argb,
            pat_rgba: rgba,
        }
    }

    pub fn reset_inputs(&mut self) {
        self.plain_input.clear();
        self.plain_input.push_str("plain text");
        self.prefixed_input.clear();
        self.prefixed_input.push_str("example.org/file");
        self.suffix_input.clear();
        self.secret_input.clear();
        self.secret_input.push_str("hunter2");
        self.toggle_val = true;
        self.check_val = true;
        self.radio_val = 0;
        self.pill_idx = 0;
        self.select_idx = 1;
        self.dd_idx = 0;
        self.gain = 0.65;
        self.gain_anim.set(0.65);
        self.int_pct = 42;
        self.workers = 4;
        self.chip_sel = [true, false, false, true];
        self.chip_vis = [true, true, true, true];
    }

    pub fn replay_ease(&mut self) {
        self.ease_target = if self.ease_target > 0.5 { 0.0 } else { 1.0 };
    }
}

fn compare_rows(a: &TableRow, b: &TableRow, s: TableSort) -> Ordering {
    let cmp = match s.sort_col {
        0 => a.name.cmp(b.name),
        1 => a.size_kb.cmp(&b.size_kb),
        _ => a.layer.cmp(b.layer),
    };
    if s.sort_desc { cmp.reverse() } else { cmp }
}

pub fn draw_demo(frame: &mut UiFrame<'_, '_>, d: &mut DemoState) {
    let sc = frame.scale();
    let theme = frame.theme;

    frame.topbar_begin("topbar", 34);
    frame.label("brand", "kbit", theme.accent);
    frame.spacer(6);
    if frame.badge(
        "badge_top",
        if d.badge_on { "RUST" } else { "OFF" },
        if d.badge_on { theme.green } else { theme.amber },
        if d.badge_on { theme.green_bg } else { theme.amber_bg },
        if d.badge_on { theme.green_bdr } else { theme.amber_bdr },
        true,
    ) {
        d.badge_on = !d.badge_on;
        let now = frame.now_ms;
        frame.toast_show(
            if d.badge_on { "State active" } else { "State paused" },
            1600,
            now,
        );
    }
    frame.spacer(8);
    frame.tabs("main_tabs", &TABS, &mut d.active_tab);
    let modal_w = frame.measure_button_w("Modal");
    frame.spacer_flex(modal_w);
    if frame.button("btn_open_modal", "Modal", BtnStyle::Normal) {
        d.show_modal = true;
    }
    frame.topbar_end();

    frame.body_begin("content", 26, 12, 10);

    let mut pop_anchor = Rect::ZERO;
    let mut tip_rect = Rect::ZERO;
    let mut lbl_buf = LabelStr::new();
    let mut id_buf = IdStr::new();
    let mut val_buf = ValueStr::new();
    let mut toast_buf = ToastStr::new();

    match d.active_tab {
        0 => {
            frame.split_begin_drag("inp_split", false, &mut d.split_ratio, 0.34, 0.68, 12);

            frame.panel_begin("inp_left", 0, 0, 12, 6, theme.panel_bg, theme.hairline);
            frame.label("hdr_txt_inputs", "TEXT INPUT VARIANTS", theme.text_sec);
            frame.divider();

            frame.label("lbl_plain", "Plain (no suffix)", theme.text_dim);
            let mut sub_plain = false;
            frame.text_input(
                "inp_plain",
                &mut d.plain_input,
                128,
                Some("Type anything..."),
                0,
                Some(&mut sub_plain),
            );
            if sub_plain {
                let now = frame.now_ms;
                let msg = kfmt!(&mut toast_buf, "Plain submitted: {}", d.plain_input);
                frame.toast_show(msg, 2000, now);
            }

            frame.label("lbl_prefix", "Prefix (https://)", theme.text_dim);
            let prefix_opts = TextInputOpts {
                prefix: Some("https://"),
                placeholder: Some("host/path"),
                ..Default::default()
            };
            frame.text_input_ex("inp_prefix", &mut d.prefixed_input, 128, 0, &prefix_opts, None);

            frame.label("lbl_suffix", "Locked suffix (.png)", theme.text_dim);
            let mut sub_suf = false;
            let suf_opts = TextInputOpts {
                locked_suffix: Some(".png"),
                placeholder: Some("output-name"),
                ..Default::default()
            };
            frame.text_input_ex(
                "inp_suffix",
                &mut d.suffix_input,
                95,
                0,
                &suf_opts,
                Some(&mut sub_suf),
            );
            if sub_suf {
                let name = if d.suffix_input.is_empty() {
                    "untitled"
                } else {
                    &d.suffix_input
                };
                let msg = kfmt!(&mut toast_buf, "Saved: {name}.png");
                let now = frame.now_ms;
                frame.toast_show(msg, 2000, now);
            }

            frame.label("lbl_pw", "Password masked", theme.text_dim);
            let pw_opts = TextInputOpts {
                password: true,
                placeholder: Some("secret"),
                ..Default::default()
            };
            frame.text_input_ex("inp_pw", &mut d.secret_input, 64, 0, &pw_opts, None);

            frame.label("lbl_ro", "Read-only (copyable)", theme.text_dim);
            let ro_opts = TextInputOpts {
                read_only: true,
                ..Default::default()
            };
            frame.text_input_ex("inp_ro", &mut d.readonly_input, 64, 0, &ro_opts, None);

            frame.divider();
            frame.label_selectable(
                "lbl_sel",
                "Selectable label: drag, dbl/triple-click, Ctrl+C",
                theme.text_sec,
            );
            frame.panel_end();

            frame.split_next();

            frame.panel_begin("inp_right", 0, 0, 8, 3, theme.panel_bg, theme.hairline);
            frame.label("hdr_choice", "RANGE, CHOICE & METERS", theme.text_sec);

            if frame.slider_f("sld_gain", "Float Gain", &mut d.gain, 0.0, 1.0, 0) {
                d.gain_anim.set(d.gain);
            }
            frame.row_begin("gain_presets", 24, 4);
            if frame.button("btn_g0", "0%", BtnStyle::Normal) {
                d.gain = 0.0;
            }
            if frame.button("btn_g50", "50%", BtnStyle::Normal) {
                d.gain = 0.5;
            }
            if frame.button("btn_g100", "100%", BtnStyle::Normal) {
                d.gain = 1.0;
            }
            frame.spacer_flex(frame.measure_button_w("Reset"));
            if frame.button("btn_reset_all", "Reset", BtnStyle::Danger) {
                d.reset_inputs();
            }
            frame.row_end();

            frame.slider_i("sld_int", "Int Value", &mut d.int_pct, 0, 100, 0);
            frame.stepper_i("stp_jobs", "Workers", &mut d.workers, 1, 16, 1);

            if frame.accordion_begin("acc_meters", "Meters (accordion)", &mut d.acc_open) {
                let anim_g = frame.anim_step(&mut d.gain_anim, d.gain, 180, Ease::OutCubic);
                let glbl = kfmt!(&mut lbl_buf, "Gain ({:.0}%)", (anim_g * 100.0) as f64);
                frame.progress("prog_gain", anim_g, 5, theme.prog_run, Some(glbl));

                let ilbl = kfmt!(&mut lbl_buf, "Int ({}%)", d.int_pct);
                frame.progress("prog_int", d.int_pct as f32 / 100.0, 5, theme.accent, Some(ilbl));

                let wlbl = kfmt!(&mut lbl_buf, "Workers ({}/16)", d.workers);
                frame.progress("prog_work", d.workers as f32 / 16.0, 5, theme.prog_done, Some(wlbl));
                frame.accordion_end();
            }

            frame.divider();
            frame.row_begin("bool_row", 22, 10);
            frame.toggle("tog_demo", "Toggle", &mut d.toggle_val);
            frame.checkbox("chk_demo", "Check", &mut d.check_val);
            frame.row_end();

            frame.row_begin("rad_row", 20, 8);
            frame.radio("rad_0", "Auto", &mut d.radio_val, 0);
            frame.radio("rad_1", "Fast", &mut d.radio_val, 1);
            frame.radio("rad_2", "Best", &mut d.radio_val, 2);
            frame.row_end();

            frame.pills("inp_pills", &PILLS, &mut d.pill_idx);
            frame.select("inp_select", "Select", &SEL_OPTS, &mut d.select_idx);
            frame.dropdown("inp_dd", "Dropdown", &DD_OPTS, &mut d.dd_idx, &mut d.dd_open);
            frame.panel_end();
            frame.split_end();
        }
        1 => {
            frame.split_begin_drag("btn_split", false, &mut d.split_ratio, 0.35, 0.68, 12);

            frame.panel_begin("btn_left", 0, 0, 12, 8, theme.panel_bg, theme.hairline);
            frame.label("hdr_btns", "ALL 6 BUTTON STYLES", theme.text_sec);
            frame.divider();

            frame.row_begin("btns_r1", 26, 6);
            if frame.button("b_norm", "Normal", BtnStyle::Normal) {
                d.btn_clicks += 1;
            }
            if frame.button("b_prim", "Primary", BtnStyle::Primary) {
                d.btn_clicks += 1;
            }
            frame.row_end();

            frame.row_begin("btns_r2", 26, 6);
            if frame.button(
                "b_act",
                if d.active_btn { "Active*" } else { "Active" },
                if d.active_btn { BtnStyle::Active } else { BtnStyle::Normal },
            ) {
                d.active_btn = !d.active_btn;
                d.btn_clicks += 1;
            }
            if frame.button("b_dang", "Danger", BtnStyle::Danger) {
                d.btn_clicks = 0;
            }
            frame.row_end();

            frame.row_begin("btns_r3", 26, 6);
            let _ = frame.button("b_dis", "Disabled", BtnStyle::Disabled);
            if frame.button("b_ghost", "Ghost", BtnStyle::Ghost) {
                d.btn_clicks += 1;
            }
            frame.row_end();

            let clicks_lbl = kfmt!(&mut lbl_buf, "Total clicks: {}", d.btn_clicks);
            frame.label_centered("lbl_cnt", clicks_lbl, theme.text_sec);
            frame.divider();

            frame.label("hdr_badges", "BADGES & CHIPS", theme.text_sec);
            frame.row_begin("badge_row", 24, 4);
            let _ = frame.badge("bd_ok", "OK", theme.green, theme.green_bg, theme.green_bdr, false);
            let _ = frame.badge("bd_warn", "WARN", theme.amber, theme.amber_bg, theme.amber_bdr, false);
            let _ = frame.badge("bd_acc", "RUST", theme.accent, theme.pill_act_bg, theme.accent, false);
            frame.row_end();

            frame.row_begin("chips_r1", 24, 6);
            for i in 0..2 {
                if !d.chip_vis[i] {
                    continue;
                }
                let mut rem = false;
                if frame.chip(CHIP_IDS[i], CHIPS[i], d.chip_sel[i], true, Some(&mut rem)) {
                    d.chip_sel[i] = !d.chip_sel[i];
                }
                if rem {
                    d.chip_vis[i] = false;
                }
            }
            frame.row_end();
            frame.row_begin("chips_r2", 24, 6);
            for i in 2..4 {
                if !d.chip_vis[i] {
                    continue;
                }
                let mut rem = false;
                if frame.chip(CHIP_IDS[i], CHIPS[i], d.chip_sel[i], true, Some(&mut rem)) {
                    d.chip_sel[i] = !d.chip_sel[i];
                }
                if rem {
                    d.chip_vis[i] = false;
                }
            }
            if d.chip_vis.iter().any(|&v| !v)
                && frame.button("btn_chips_restore", "Restore", BtnStyle::Normal)
            {
                d.chip_vis = [true; 4];
            }
            frame.row_end();

            frame.divider();
            frame.label("hdr_grid", "GRID LAYOUT (3 COLS + COLSPAN)", theme.text_sec);
            let mut grid = Grid::default();
            frame.grid_begin("demo_grid", &mut grid, 3, 6, 26);
            let cells: [(i32, &str, u32); 5] = [
                (1, "col 1", theme.sub_bg),
                (1, "col 2", theme.sub_bg),
                (1, "col 3", theme.sub_bg),
                (2, "colspan = 2", theme.pill_act_bg),
                (1, "col 3", theme.sub_bg),
            ];
            for (span, txt, bg) in cells {
                let r = frame.grid_cell(&mut grid, span);
                frame.with_canvas(|c| {
                    draw::rect(c, r, bg);
                    draw::rect_outline(c, r, theme.hairline, sc);
                    let ty = r.y + (r.h - FONT_H * sc) / 2;
                    draw::text_clipped(c, r.x + 8 * sc, ty, (r.w - 16 * sc).max(0), txt, theme.text_pri);
                });
            }
            frame.grid_end(&mut grid);
            frame.panel_end();

            frame.split_next();

            frame.panel_begin("btn_right", 0, 0, 12, 8, theme.panel_bg, theme.hairline);
            frame.label("hdr_ov", "OVERLAYS & FEEDBACK (R-CLICK TOO)", theme.text_sec);
            frame.divider();

            frame.row_begin("ov_r1", 26, 6);
            if frame.button("btn_pop", "Popover", BtnStyle::Primary) {
                d.pop_open = !d.pop_open;
            }
            if let Some(n) = frame.find_node("btn_pop") {
                pop_anchor = n.rect;
            }
            if frame.button("btn_ctx", "Menu", BtnStyle::Normal)
                && let Some(n) = frame.find_node("btn_ctx")
            {
                d.menu_open = true;
                d.menu_ax = n.rect.x;
                d.menu_ay = n.rect.y + n.rect.h;
            }
            frame.row_end();
            frame.row_begin("ov_r2", 26, 6);
            if frame.button("btn_toast", "Toast", BtnStyle::Normal) {
                let now = frame.now_ms;
                frame.toast_show("Toast notification from kbit", 2200, now);
            }
            if let Some(n) = frame.find_node("btn_toast") {
                tip_rect = n.rect;
            }
            if frame.button("btn_modal_2", "Modal", BtnStyle::Normal) {
                d.show_modal = true;
            }
            frame.row_end();

            frame.kv_row("kv_ver", "Version", VERSION_STR, theme.accent, false);
            let wk_lbl = kfmt!(&mut val_buf, "{WIDGET_KIND_COUNT} built-in");
            frame.kv_row("kv_widgets", "Widget Kinds", wk_lbl, theme.green, false);
            frame.kv_row("kv_safety", "kbit-core", "forbid(unsafe_code)", theme.green, false);
            frame.divider();

            frame.row_begin("ease_hdr", 26, 8);
            frame.label("lbl_ease", "EASING", theme.text_sec);
            frame.spacer_flex(frame.measure_button_w("Replay"));
            if frame.button("btn_ease_replay", "Replay", BtnStyle::Primary) {
                d.replay_ease();
            }
            frame.row_end();

            for (idx, (name, ease, col)) in EASES.into_iter().enumerate() {
                let v = frame.anim_step(&mut d.ease_anims[idx], d.ease_target, 650, ease);
                let lbl = kfmt!(&mut lbl_buf, "{name} ({:.0}%)", (v * 100.0) as f64);
                frame.progress(EASE_IDS[idx], v, 8, col, Some(lbl));
            }
            frame.panel_end();
            frame.split_end();
        }
        2 => {
            frame.split_begin_drag("txt_split", false, &mut d.text_split, 0.34, 0.66, 12);

            frame.panel_begin("txt_left", 0, 0, 12, 8, theme.panel_bg, theme.hairline);
            frame.label("hdr_tv", "TEXT_VIEW (READ-ONLY, SELECTABLE)", theme.text_sec);
            frame.text_view("demo_tv", VIEW_DOC, 180 * sc, &mut d.view_scroll);
            frame.divider();

            frame.scroll_section("VIRTUALIZED SCROLL_LIST (200 ITEMS)");
            frame.scroll_list_begin("demo_list", &mut d.list, DEMO_LIST_ITEMS, 24, 0);
            for i in d.list.visible_first..d.list.visible_last {
                let id = kfmt!(&mut id_buf, "li_{i}");
                let tag = match i % 3 {
                    0 => "[Ready]",
                    1 => "[Queued]",
                    _ => "[Done]",
                };
                let lbl = kfmt!(&mut lbl_buf, "Entry #{:03}  {tag}", i + 1);
                let mut rr = Rect::ZERO;
                let (mut clicked, mut hovered) = (false, false);
                if frame.scroll_list_item(
                    &mut d.list,
                    i,
                    id,
                    lbl,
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
                        draw::text_clipped(c, rr.x + 10 * sc, ty, (rr.w - 20 * sc).max(0), lbl, col);
                    });
                    if clicked {
                        let now = frame.now_ms;
                        frame.toast_show(lbl, 1600, now);
                    }
                }
            }
            frame.scroll_list_end(&mut d.list);
            frame.panel_end();

            frame.split_next();

            frame.panel_begin("txt_right", 0, 0, 12, 8, theme.panel_bg, theme.hairline);
            let lines = d.notes.bytes().filter(|&b| b == b'\n').count() + 1;
            frame.row_begin("ta_hdr", 28, 6);
            let ta_lbl = kfmt!(&mut lbl_buf, "NOTES ({}B/{}L)", d.notes.len(), lines);
            frame.label("ta_lbl", ta_lbl, theme.text_sec);
            frame.spacer_flex(frame.measure_button_w("Clear"));
            if frame.button("btn_ta_clear", "Clear", BtnStyle::Normal) {
                d.notes.clear();
            }
            frame.row_end();
            frame.checkbox("chk_wrap", "Word wrap", &mut d.notes_wrap);

            let ta_opts = TextAreaOpts {
                placeholder: Some("Multiline notes (Ctrl+Z undo, Ctrl+Shift+Z / Ctrl+Y redo)"),
                word_wrap: d.notes_wrap,
                ..Default::default()
            };
            frame.text_area(
                "demo_ta",
                &mut d.notes,
                1023,
                160 * sc,
                &mut d.notes_scroll,
                &ta_opts,
            );

            frame.divider();
            frame.label("sa_hdr", "2D SCROLL_AREA (AUTO-H + V/H BARS)", theme.text_sec);
            if frame.scroll_area_begin("demo_sa", &mut d.sa, 0, 0, 560 * sc, 0) {
                for i in 0..16 {
                    let sid = kfmt!(&mut id_buf, "sa_r_{i}");
                    let slbl = kfmt!(
                        &mut lbl_buf,
                        "Row #{:02} — wide horizontal content for testing both scrollbars smoothly",
                        i + 1
                    );
                    frame.label(sid, slbl, if (i & 1) != 0 { theme.text_sec } else { theme.text_pri });
                }
                frame.scroll_area_end(&mut d.sa);
            }
            frame.panel_end();
            frame.split_end();
        }
        3 => {
            let nrows = BASE_ROWS.len();
            if d.sort.sort_col != d.last_sort.sort_col || d.sort.sort_desc != d.last_sort.sort_desc {
                let sort = d.sort;
                d.row_order
                    .sort_unstable_by(|&a, &b| compare_rows(&BASE_ROWS[a], &BASE_ROWS[b], sort));
                d.last_sort = sort;
            }

            frame.split_begin_drag("data_split", true, &mut d.data_split, 0.35, 0.80, 10);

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
                for (i, &ord) in d.row_order.iter().enumerate() {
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
                        let sz = kfmt!(&mut val_buf, "{} KB", tr.size_kb);
                        frame.with_canvas(|c| {
                            draw::text_clipped(c, c0.x, ty, c0.w, tr.name, theme.text_pri);
                            draw::text_clipped(c, c1.x, ty, c1.w, sz, theme.text_sec);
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
                    let path = BASE_ROWS[d.row_order[d.selected_row as usize]].path;
                    let msg = kfmt!(&mut toast_buf, "Opened {path}");
                    let now = frame.now_ms;
                    frame.toast_show(msg, 1800, now);
                }
                frame.table_end(&mut tbl, &mut d.table_scroll, Some(&mut d.table_scroll_x));
            }

            frame.split_next();

            frame.panel_begin("dnd_panel", 0, 0, 12, 8, theme.panel_bg, theme.hairline);
            frame.label("hdr_dnd", "INTERNAL DND, FILE DROP & CUSTOM WIDGET", theme.text_sec);
            frame.divider();

            frame.row_begin("dnd_row", 32, 10);
            let src_r = frame.alloc_rect(110 * sc, 30 * sc);
            frame.with_canvas(|c| {
                draw::rect(c, src_r, theme.pill_act_bg);
                draw::rect_outline(c, src_r, theme.accent, sc);
                let ty = src_r.y + (src_r.h - FONT_H * sc) / 2;
                draw::text_clipped(c, src_r.x + 8 * sc, ty, (src_r.w - 16 * sc).max(0), "Drag Me", theme.pill_act_fg);
            });
            frame.dnd_source("demo_dnd_src", src_r, "demo_item", &d.dnd_payload, "Payload");

            let dst_r = frame.alloc_rect(220 * sc, 30 * sc);
            frame.with_canvas(|c| {
                draw::rect(c, dst_r, theme.sub_bg);
                draw::rect_outline(c, dst_r, theme.hairline, sc);
            });
            let outcome = frame.dnd_target("demo_dnd_dst", dst_r, "demo_item");
            if outcome.dropped {
                d.dnd_count += 1;
                let now = frame.now_ms;
                frame.toast_show("Internal DnD dropped!", 1600, now);
            }
            let dlbl = if outcome.hovered {
                "Release to drop"
            } else {
                kfmt!(&mut lbl_buf, "Internal target ({})", d.dnd_count)
            };
            frame.with_canvas(|c| {
                let ty = dst_r.y + (dst_r.h - FONT_H * sc) / 2;
                draw::text_clipped(
                    c,
                    dst_r.x + 8 * sc,
                    ty,
                    (dst_r.w - 16 * sc).max(0),
                    dlbl,
                    if outcome.hovered { theme.accent } else { theme.text_sec },
                );
            });

            let drop_r = frame.alloc_rect(0, 30 * sc);
            let mut dropped = String::new();
            if frame.take_drop(drop_r, &mut dropped) {
                d.last_drop.set(dropped.lines().next().unwrap_or(""));
                let now = frame.now_ms;
                frame.toast_show("External file dropped", 1600, now);
            }
            let ext_txt = if d.last_drop.is_empty() {
                "Drop OS files here (Wayland DnD)"
            } else {
                kfmt!(&mut toast_buf, "Dropped: {}", d.last_drop.as_str())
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
                    ext_txt,
                    if d.last_drop.is_empty() { theme.text_dim } else { theme.green },
                );
            });
            frame.row_end();

            frame.row_begin("swatch_row", 28, 6);
            frame.label("swatch_lbl", "register_custom:", theme.text_sec);
            for (i, &col) in SWATCH_COLORS.iter().enumerate() {
                let r = frame.alloc_rect(28 * sc, 24 * sc);
                let (_, clicked, hovered) = frame.register_custom(SWATCH_IDS[i], SWATCH_IDS[i], r, true);
                if clicked {
                    d.swatch_idx = i;
                }
                let sel = d.swatch_idx == i;
                frame.with_canvas(|c| {
                    draw::rect(c, r, col);
                    if sel {
                        draw::focus_ring(c, r, 0xFFFFFF);
                    } else if hovered {
                        draw::rect_outline(c, r, theme.text_pri, sc);
                    }
                });
            }
            frame.spacer(6);
            let sw_lbl = kfmt!(&mut val_buf, "Selected #{:06X}", SWATCH_COLORS[d.swatch_idx]);
            frame.label("swatch_val", sw_lbl, SWATCH_COLORS[d.swatch_idx]);
            frame.row_end();
            frame.panel_end();
            frame.split_end();
        }
        _ => {
            frame.split_begin_drag("gfx_split", false, &mut d.gfx_split, 0.38, 0.72, 12);

            frame.panel_begin("cv_panel", 0, 0, 10, 6, theme.panel_bg, theme.hairline);
            frame.label(
                "cv_hdr",
                "CANVAS: drag dot  dbl-click stamp  r-click reset  scroll pan",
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

                let hud = kfmt!(
                    &mut lbl_buf,
                    "local=({},{}) pan=({},{}) stamps={}",
                    cs.local_mx,
                    cs.local_my,
                    d.pan_x,
                    d.pan_y,
                    d.stamp_count
                );
                let img_xrgb = Image::new(&d.pat_xrgb, 16, 16, 16, ImgFmt::Xrgb8888);
                let img_argb = Image::new(&d.pat_argb, 16, 16, 16, ImgFmt::Argb8888);
                let img_rgba = Image::new(&d.pat_rgba, 16, 16, 16, ImgFmt::Rgba8888);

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
                        hud,
                        theme.text_pri,
                    );

                    let sz = 54 * sc;
                    if cs.rect.w > sz * 3 + 36 * sc && cs.rect.h > sz * 2 + 64 * sc {
                        let bx = cs.rect.x + 12 * sc;
                        let by = cs.rect.y + cs.rect.h - sz - 12 * sc;
                        for (idx, (lbl, img, bilin, alpha)) in [
                            ("XRGB near", &img_xrgb, false, 255u8),
                            ("ARGB bilin", &img_argb, true, 255u8),
                            ("RGBA a=180", &img_rgba, true, 180u8),
                        ]
                        .into_iter()
                        .enumerate()
                        {
                            let rx = bx + (idx as i32) * (sz + 10 * sc);
                            let rr = Rect::new(rx, by, sz, sz);
                            draw::text(c, rx, by - 16 * sc, lbl, theme.text_dim);
                            draw::image_scaled(c, rr, img, bilin, alpha);
                            draw::rect_outline(c, rr, theme.hairline, sc);
                        }
                        let raw_x = bx;
                        let raw_y = by - 46 * sc;
                        draw::text(c, raw_x, raw_y - 16 * sc, "1:1 image()", theme.text_dim);
                        draw::image(c, raw_x, raw_y, &img_xrgb, 255);
                        draw::image(c, raw_x + 22, raw_y, &img_argb, 200);
                        draw::image(c, raw_x + 44, raw_y, &img_rgba, 255);
                    }
                });
                frame.canvas_end();
            }
            frame.panel_end();

            frame.split_next();

            frame.panel_begin("draw_panel", 0, 0, 12, 8, theme.panel_bg, theme.hairline);
            frame.label("hdr_draw", "FONT, TEXT & DRAW PRIMITIVES", theme.text_sec);
            frame.divider();

            let sr = frame.alloc_rect(0, 20 * sc);
            frame.with_canvas(|c| {
                let cx = draw::text_styled(c, sr.x, sr.y, "Bold ", theme.text_pri, TextStyle::BOLD);
                let cx = draw::text_styled(c, cx, sr.y, "Italic ", theme.accent, TextStyle::ITALIC);
                let cx = draw::text_styled(c, cx, sr.y, "Under ", theme.green, TextStyle::UNDERLINE);
                draw::text_styled(c, cx, sr.y, "Strike", theme.amber, TextStyle::STRIKE);
            });

            let sel_r = frame.alloc_rect(0, 20 * sc);
            frame.with_canvas(|c| {
                draw::text_selected(
                    c,
                    sel_r.x,
                    sel_r.y,
                    "draw::text_selected highlight demo",
                    6,
                    19,
                    theme.text_pri,
                    theme.accent,
                    0x000000,
                );
            });

            frame.label(
                "glyph_row",
                "UTF-8: \u{2190}\u{2191}\u{2192}\u{2193} \u{2260} \u{2264} \u{2265} \u{221E} \u{2605}\u{2606} \u{2713}\u{2715} caf\u{00E9}",
                theme.text_sec,
            );
            frame.divider();

            frame.label("hdr_sb", "SCROLLBAR PRIMITIVES (V & H)", theme.text_sec);
            let sb_r = frame.alloc_rect(0, 44 * sc);
            frame.with_canvas(|c| {
                let vtrk = Rect::new(sb_r.x, sb_r.y, 10 * sc, sb_r.h);
                draw::scrollbar(c, vtrk, 400, 120, 80, theme.sub_bg, theme.accent);
                let htrk = Rect::new(
                    sb_r.x + 20 * sc,
                    sb_r.y + sb_r.h / 2 - 5 * sc,
                    (sb_r.w - 28 * sc).max(0),
                    10 * sc,
                );
                draw::scrollbar_h(c, htrk, 600, 180, 160, theme.sub_bg, theme.green);
            });

            frame.divider();
            frame.kv_row("rt_ver", "kbit", VERSION_STR, theme.accent, false);
            let nodes_lbl = kfmt!(&mut val_buf, "{}/{}", frame.nodes().len(), UI_MAX_NODES);
            frame.kv_row("rt_nodes", "Nodes", nodes_lbl, theme.text_pri, false);
            let scale_lbl = kfmt!(&mut val_buf, "{sc}x (Threads=1)");
            frame.kv_row("rt_scale", "Scale", scale_lbl, theme.green, false);
            frame.panel_end();
            frame.split_end();
        }
    }

    frame.body_end();

    frame.statusbar_begin("statusbar", 26);
    let status = kfmt!(
        &mut lbl_buf,
        "Tab: focus  R-click: menu  Ctrl+Q: quit  Gain: {:.0}%  Clicks: {}  List: #{}",
        (d.gain * 100.0) as f64,
        d.btn_clicks,
        d.list.selected_idx + 1
    );
    frame.label("status_text", status, theme.text_sec);
    frame.statusbar_end();

    if d.active_tab == 1 {
        if frame.popover_begin("info_pop", pop_anchor, 250, 128, &mut d.pop_open) {
            frame.label("pop_t", "Deferred Popover", theme.accent);
            frame.label("pop_b", "Supports nested dropdowns.", theme.text_sec);
            frame.dropdown("pop_dd", "Preset", &POP_OPTS, &mut d.pop_dd_idx, &mut d.pop_dd_open);
            if frame.button("btn_pop_close", "Dismiss", BtnStyle::Primary) {
                d.pop_open = false;
            }
            frame.popover_end();
        }
        if tip_rect.w > 0 && !d.pop_open && !d.menu_open {
            frame.tooltip(tip_rect, "Triggers a kbit toast (400ms hover)");
        }
    }

    if frame.context_menu_begin("ctx_menu", &mut d.menu_open, &mut d.menu_ax, &mut d.menu_ay, 196) {
        if frame.context_menu_item("Trigger Toast", Some("T"), false) {
            let now = frame.now_ms;
            frame.toast_show("Context menu item clicked", 1800, now);
        }
        if frame.context_menu_item("Toggle Top Badge", None, false) {
            d.badge_on = !d.badge_on;
        }
        let _ = frame.context_menu_item("Disabled Item", None, true);
        frame.context_menu_sep();
        if frame.context_menu_item("Reset Inputs", Some("R"), false) {
            d.reset_inputs();
        }
        frame.context_menu_end(&mut d.menu_open);
    }

    if d.show_modal {
        frame.modal_begin("demo_modal", "Modal Dialog", 360, 170);
        frame.label("modal_msg", "Background input is isolated while open.", theme.text_pri);
        frame.label("modal_hint", "Press Escape or click Close to dismiss.", theme.text_sec);
        frame.spacer_flex(30 * sc);
        frame.row_begin("modal_btns", 28, 8);
        let cw = frame.measure_button_w("Close");
        frame.spacer_flex(cw);
        if frame.button("btn_modal_close", "Close", BtnStyle::Primary) {
            d.show_modal = false;
        }
        frame.row_end();
        frame.modal_end();
    }
}
