#![forbid(unsafe_code)]

use core::cmp::Ordering;
use kbit_core::draw;
use kbit_core::{
    Anim, BtnStyle, Ease, Image, ImgFmt, MenuState, Rect, ScrollAreaState, ScrollState, SmallStr,
    TableCol, TableSort, TextAreaOpts, TextInputOpts, TextStyle, UI_MAX_NODES, UiFrame,
    VERSION_STR, WIDGET_KIND_COUNT, kfmt,
};

pub const DEMO_LIST_ITEMS: usize = 200;
pub const DEMO_MAX_STAMPS: usize = 24;

#[derive(Clone, Copy)]
pub struct DemoRow {
    pub name: &'static str,
    pub size_kb: i32,
    pub layer: &'static str,
    pub path: &'static str,
}

pub const BASE_ROWS: &[DemoRow] = &[
    DemoRow { name: "color.rs", size_kb: 4, layer: "core", path: "kbit-core/src/color.rs" },
    DemoRow { name: "types.rs", size_kb: 28, layer: "core", path: "kbit-core/src/types.rs" },
    DemoRow { name: "font.rs", size_kb: 42, layer: "draw", path: "kbit-core/src/font.rs" },
    DemoRow { name: "draw.rs", size_kb: 56, layer: "draw", path: "kbit-core/src/draw.rs" },
    DemoRow { name: "ui/mod.rs", size_kb: 9, layer: "ui", path: "kbit-core/src/ui/mod.rs" },
    DemoRow { name: "ui/core.rs", size_kb: 54, layer: "ui", path: "kbit-core/src/ui/core.rs" },
    DemoRow { name: "ui/layout.rs", size_kb: 21, layer: "ui", path: "kbit-core/src/ui/layout.rs" },
    DemoRow { name: "ui/widgets.rs", size_kb: 44, layer: "ui", path: "kbit-core/src/ui/widgets.rs" },
    DemoRow { name: "ui/text.rs", size_kb: 96, layer: "ui", path: "kbit-core/src/ui/text.rs" },
    DemoRow { name: "ui/scroll.rs", size_kb: 48, layer: "ui", path: "kbit-core/src/ui/scroll.rs" },
    DemoRow { name: "ui/overlay.rs", size_kb: 50, layer: "ui", path: "kbit-core/src/ui/overlay.rs" },
    DemoRow { name: "toml.rs", size_kb: 26, layer: "data", path: "kbit-core/src/toml.rs" },
    DemoRow { name: "test_harness.rs", size_kb: 52, layer: "test", path: "kbit-core/src/test_harness.rs" },
    DemoRow { name: "sys.rs", size_kb: 18, layer: "sys", path: "kbit/src/sys.rs" },
    DemoRow { name: "wl_ffi.rs", size_kb: 19, layer: "wl", path: "kbit/src/wl_ffi.rs" },
    DemoRow { name: "wl.rs", size_kb: 128, layer: "wl", path: "kbit/src/wl.rs" },
    DemoRow { name: "loop_ev.rs", size_kb: 36, layer: "sys", path: "kbit/src/loop_ev.rs" },
    DemoRow { name: "proc_sys.rs", size_kb: 12, layer: "sys", path: "kbit/src/proc_sys.rs" },
    DemoRow { name: "ipc.rs", size_kb: 9, layer: "sys", path: "kbit/src/ipc.rs" },
    DemoRow { name: "picker.rs", size_kb: 24, layer: "sys", path: "kbit/src/picker.rs" },
    DemoRow { name: "build.rs", size_kb: 6, layer: "build", path: "kbit/build.rs" },
    DemoRow { name: "counter.rs", size_kb: 5, layer: "app", path: "examples/counter/src/lib.rs" },
    DemoRow { name: "demo.rs", size_kb: 28, layer: "app", path: "examples/demo/src/lib.rs" },
    DemoRow { name: "kbit-bench", size_kb: 34, layer: "bench", path: "kbit-bench/src/main.rs" },
    DemoRow { name: "parity_and_props", size_kb: 40, layer: "test", path: "kbit-core/tests/parity_and_props.rs" },
    DemoRow { name: "zero_alloc_frame", size_kb: 4, layer: "test", path: "examples/demo/tests/zero_alloc_frame.rs" },
    DemoRow { name: "INVARIANTS.md", size_kb: 32, layer: "doc", path: "INVARIANTS.md" },
    DemoRow { name: "README.md", size_kb: 11, layer: "doc", path: "README.md" },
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
const CHIPS: [(&str, &str); 4] = [
    ("chip_0", "wayland"),
    ("chip_1", "rust"),
    ("chip_2", "no-gl"),
    ("chip_3", "0-alloc"),
];
const SWATCHES: [(&str, u32); 6] = [
    ("custom_sw_0", 0x3B82F6),
    ("custom_sw_1", 0x22C55E),
    ("custom_sw_2", 0xF59E0B),
    ("custom_sw_3", 0xEF4444),
    ("custom_sw_4", 0xA855F7),
    ("custom_sw_5", 0x14B8A6),
];
const EASES: [(&str, &str, Ease, u32); 4] = [
    ("ease_prog_0", "Linear", Ease::Linear, 0x94A3B8),
    ("ease_prog_1", "OutQuad", Ease::OutQuad, 0x3B82F6),
    ("ease_prog_2", "InOutQuad", Ease::InOutQuad, 0xF59E0B),
    ("ease_prog_3", "OutCubic", Ease::OutCubic, 0x22C55E),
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
    pub radio_val: usize,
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
    pub menu: MenuState,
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
    pub selected_row: usize,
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
        let (mut xrgb, mut argb, mut rgba) = ([0u32; 256], [0u32; 256], [0u32; 256]);
        for y in 0..16 {
            for x in 0..16 {
                let (r, g) = (((x * 255) / 15) as u32, ((y * 255) / 15) as u32);
                let b = if (((x / 2) + (y / 2)) & 1) != 0 { 220 } else { 40 };
                let a = if (3..=12).contains(&x) && (3..=12).contains(&y) { 255 } else { 110 };
                let idx = y * 16 + x;
                xrgb[idx] = 0xFF00_0000 | (r << 16) | (g << 8) | b;
                argb[idx] = (a << 24) | (((r * a) / 255) << 16) | (((g * a) / 255) << 8) | ((b * a) / 255);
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
            chip_vis: [true; 4],
            active_btn: true,
            btn_clicks: 0,
            pop_open: false,
            pop_dd_idx: 0,
            pop_dd_open: false,
            menu: MenuState::default(),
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
        self.chip_vis = [true; 4];
    }

    pub fn replay_ease(&mut self) {
        self.ease_target = if self.ease_target > 0.5 { 0.0 } else { 1.0 };
    }
}

fn compare_rows(a: &DemoRow, b: &DemoRow, s: TableSort) -> Ordering {
    let cmp = match s.sort_col {
        0 => a.name.cmp(b.name),
        1 => a.size_kb.cmp(&b.size_kb),
        _ => a.layer.cmp(b.layer),
    };
    if s.sort_desc { cmp.reverse() } else { cmp }
}

fn draw_box_label(f: &mut UiFrame<'_, '_>, r: Rect, bg: u32, bdr: u32, text: &str, fg: u32) {
    let sc = f.scale();
    let pad = 8 * sc;
    f.with_canvas(|c| {
        draw::rect(c, r, bg);
        draw::rect_outline(c, r, bdr, sc);
    });
    f.cell_text(Rect::new(r.x + pad, r.y, (r.w - pad * 2).max(0), r.h), text, fg);
}

pub fn draw_demo(frame: &mut UiFrame<'_, '_>, d: &mut DemoState) {
    let theme = frame.theme;
    let mut pop_anchor = Rect::ZERO;
    let mut tip_rect = Rect::ZERO;

    frame.topbar("topbar", 34, |f| {
        f.label("brand", "kbit", theme.accent);
        f.spacer(6);
        let (btxt, fg, bg, bdr) = if d.badge_on {
            ("RUST", theme.green, theme.green_bg, theme.green_bdr)
        } else {
            ("OFF", theme.amber, theme.amber_bg, theme.amber_bdr)
        };
        if f.badge("badge_top", btxt, fg, bg, bdr, true) {
            d.badge_on = !d.badge_on;
            f.toast(if d.badge_on { "State active" } else { "State paused" }, 1600);
        }
        f.spacer(8);
        f.tabs("main_tabs", &TABS, &mut d.active_tab);
        if f.right_button("btn_open_modal", "Modal", BtnStyle::Normal) {
            d.show_modal = true;
        }
    });

    frame.body("content", 26, 12, 10, |f| match d.active_tab {
        0 => draw_tab_inputs(f, d),
        1 => (pop_anchor, tip_rect) = draw_tab_buttons(f, d),
        2 => draw_tab_text(f, d),
        3 => draw_tab_data(f, d),
        _ => draw_tab_draw(f, d),
    });

    frame.statusbar("statusbar", 26, |f| {
        let status = kfmt!(
            "Tab: focus  R-click: menu  Ctrl+Q: quit  Gain: {:.0}%  Clicks: {}  List: #{}",
            (d.gain * 100.0) as f64,
            d.btn_clicks,
            d.list.selected_idx + 1
        );
        f.label("status_text", status.as_str(), theme.text_sec);
    });

    if d.active_tab == 1 {
        if frame
            .popover("info_pop", pop_anchor, 250, 128, d.pop_open, |f| {
                f.label("pop_t", "Deferred Popover", theme.accent);
                f.label("pop_b", "Supports nested dropdowns.", theme.text_sec);
                f.dropdown("pop_dd", "Preset", &POP_OPTS, &mut d.pop_dd_idx, &mut d.pop_dd_open);
                if f.button("btn_pop_close", "Dismiss", BtnStyle::Primary) {
                    d.pop_open = false;
                }
            })
            .dismissed
        {
            d.pop_open = false;
        }
        if tip_rect.w > 0 && !d.pop_open && !d.menu.open {
            frame.tooltip(tip_rect, "Triggers a kbit toast (400ms hover)");
        }
    }

    d.menu = frame.context_menu("ctx_menu", d.menu, 196, |f| {
        if f.context_menu_item("Trigger Toast", Some("T"), false) {
            f.toast("Context menu item clicked", 1800);
        }
        if f.context_menu_item("Toggle Top Badge", None, false) {
            d.badge_on = !d.badge_on;
        }
        let _ = f.context_menu_item("Disabled Item", None, true);
        f.context_menu_sep();
        if f.context_menu_item("Reset Inputs", Some("R"), false) {
            d.reset_inputs();
        }
    });

    frame.modal("demo_modal", "Modal Dialog", 360, 170, d.show_modal, |f| {
        f.label("modal_msg", "Background input is isolated while open.", theme.text_pri);
        f.label("modal_hint", "Press Escape or click Close to dismiss.", theme.text_sec);
        f.spacer_flex(30);
        f.row("modal_btns", 28, 8, |f| {
            if f.right_button("btn_modal_close", "Close", BtnStyle::Primary) {
                d.show_modal = false;
            }
        });
    });
}

fn draw_tab_inputs(frame: &mut UiFrame<'_, '_>, d: &mut DemoState) {
    let theme = frame.theme;

    d.split_ratio = frame
        .split_drag("inp_split", false, d.split_ratio, 0.34, 0.68, 12, |f, pane| {
            if pane == 0 {
                f.panel("inp_left", 0, 0, 12, 8, |f| {
                    f.label("hdr_txt_inputs", "TEXT INPUT VARIANTS", theme.text_sec);
                    f.divider();

                    f.form_row("fr_plain", "Plain", 112, |f| {
                        if f.text_input("inp_plain", &mut d.plain_input, 128, Some("Type anything..."), 0).submitted {
                            let msg = kfmt!("Plain submitted: {}", d.plain_input);
                            f.toast(msg.as_str(), 2000);
                        }
                    });
                    f.form_row("fr_prefix", "Prefix", 112, |f| {
                        let opts = TextInputOpts { prefix: Some("https://"), placeholder: Some("host/path"), ..Default::default() };
                        f.text_input_opts("inp_prefix", &mut d.prefixed_input, 128, 0, &opts);
                    });
                    f.form_row("fr_suffix", "Suffix (.png)", 112, |f| {
                        let opts = TextInputOpts { locked_suffix: Some(".png"), placeholder: Some("output-name"), ..Default::default() };
                        if f.text_input_opts("inp_suffix", &mut d.suffix_input, 95, 0, &opts).submitted {
                            let name = if d.suffix_input.is_empty() { "untitled" } else { &d.suffix_input };
                            let msg = kfmt!("Saved: {name}.png");
                            f.toast(msg.as_str(), 2000);
                        }
                    });
                    f.form_row("fr_pw", "Password", 112, |f| {
                        let opts = TextInputOpts { password: true, placeholder: Some("secret"), ..Default::default() };
                        f.text_input_opts("inp_pw", &mut d.secret_input, 64, 0, &opts);
                    });
                    f.form_row("fr_ro", "Read-only", 112, |f| {
                        let opts = TextInputOpts { read_only: true, ..Default::default() };
                        f.text_input_opts("inp_ro", &mut d.readonly_input, 64, 0, &opts);
                    });

                    f.divider();
                    f.label_selectable("lbl_sel", "Selectable label: drag, dbl/triple-click, Ctrl+C", theme.text_sec);
                });
            } else {
                f.panel("inp_right", 0, 0, 8, 3, |f| {
                    f.label("hdr_choice", "RANGE, CHOICE & METERS", theme.text_sec);

                    if f.slider_f("sld_gain", "Float Gain", &mut d.gain, 0.0, 1.0, 0) {
                        d.gain_anim.set(d.gain);
                    }
                    f.row("gain_presets", 24, 4, |f| {
                        for (id, lbl, val) in [("btn_g0", "0%", 0.0), ("btn_g50", "50%", 0.5), ("btn_g100", "100%", 1.0)] {
                            if f.button(id, lbl, BtnStyle::Normal) {
                                d.gain = val;
                            }
                        }
                        if f.right_button("btn_reset_all", "Reset", BtnStyle::Danger) {
                            d.reset_inputs();
                        }
                    });

                    f.slider_i("sld_int", "Int Value", &mut d.int_pct, 0, 100, 0);
                    f.stepper_i("stp_jobs", "Workers", &mut d.workers, 1, 16, 1);

                    d.acc_open = f.accordion("acc_meters", "Meters (accordion)", d.acc_open, |f| {
                        let anim_g = f.anim_step(&mut d.gain_anim, d.gain, 180, Ease::OutCubic);
                        let glbl = kfmt!("Gain ({:.0}%)", (anim_g * 100.0) as f64);
                        f.progress("prog_gain", anim_g, 5, theme.prog_run, Some(glbl.as_str()));

                        let ilbl = kfmt!("Int ({}%)", d.int_pct);
                        f.progress("prog_int", d.int_pct as f32 / 100.0, 5, theme.accent, Some(ilbl.as_str()));

                        let wlbl = kfmt!("Workers ({}/16)", d.workers);
                        f.progress("prog_work", d.workers as f32 / 16.0, 5, theme.prog_done, Some(wlbl.as_str()));
                    });

                    f.divider();
                    f.row("bool_row", 22, 10, |f| {
                        f.toggle("tog_demo", "Toggle", &mut d.toggle_val);
                        f.checkbox("chk_demo", "Check", &mut d.check_val);
                    });
                    f.row("rad_row", 20, 8, |f| {
                        for (i, (id, lbl)) in [("rad_0", "Auto"), ("rad_1", "Fast"), ("rad_2", "Best")].into_iter().enumerate() {
                            f.radio(id, lbl, &mut d.radio_val, i);
                        }
                    });

                    f.pills("inp_pills", &PILLS, &mut d.pill_idx);
                    f.select("inp_select", "Select", &SEL_OPTS, &mut d.select_idx);
                    f.dropdown("inp_dd", "Dropdown", &DD_OPTS, &mut d.dd_idx, &mut d.dd_open);
                });
            }
        })
        .ratio;
}

fn draw_tab_buttons(frame: &mut UiFrame<'_, '_>, d: &mut DemoState) -> (Rect, Rect) {
    let theme = frame.theme;
    let mut pop_anchor = Rect::ZERO;
    let mut tip_rect = Rect::ZERO;

    d.split_ratio = frame
        .split_drag("btn_split", false, d.split_ratio, 0.35, 0.68, 12, |f, pane| {
            if pane == 0 {
                f.panel("btn_left", 0, 0, 12, 8, |f| {
                    f.label("hdr_btns", "ALL 6 BUTTON STYLES", theme.text_sec);
                    f.divider();

                    f.wrap_row("btns_wrap", 6, |f| {
                        if f.button("b_norm", "Normal", BtnStyle::Normal) {
                            d.btn_clicks += 1;
                        }
                        if f.button("b_prim", "Primary", BtnStyle::Primary) {
                            d.btn_clicks += 1;
                        }
                        if f.button(
                            "b_act",
                            if d.active_btn { "Active*" } else { "Active" },
                            if d.active_btn { BtnStyle::Active } else { BtnStyle::Normal },
                        ) {
                            d.active_btn = !d.active_btn;
                            d.btn_clicks += 1;
                        }
                        if f.button("b_dang", "Danger", BtnStyle::Danger) {
                            d.btn_clicks = 0;
                        }
                        let _ = f.button("b_dis", "Disabled", BtnStyle::Disabled);
                        if f.button("b_ghost", "Ghost", BtnStyle::Ghost) {
                            d.btn_clicks += 1;
                        }
                    });

                    let clicks_lbl = kfmt!("Total clicks: {}", d.btn_clicks);
                    f.label_centered("lbl_cnt", clicks_lbl.as_str(), theme.text_sec);
                    f.divider();

                    f.label("hdr_badges", "BADGES & CHIPS", theme.text_sec);
                    f.row("badge_row", 24, 4, |f| {
                        f.badge("bd_ok", "OK", theme.green, theme.green_bg, theme.green_bdr, false);
                        f.badge("bd_warn", "WARN", theme.amber, theme.amber_bg, theme.amber_bdr, false);
                        f.badge("bd_acc", "RUST", theme.accent, theme.pill_act_bg, theme.accent, false);
                    });

                    f.wrap_row("chips_wrap", 6, |f| {
                        for (i, &(cid, lbl)) in CHIPS.iter().enumerate() {
                            if !d.chip_vis[i] {
                                continue;
                            }
                            let out = f.chip(cid, lbl, d.chip_sel[i], true);
                            if out.clicked {
                                d.chip_sel[i] = !d.chip_sel[i];
                            }
                            if out.removed {
                                d.chip_vis[i] = false;
                            }
                        }
                        if d.chip_vis.iter().any(|&v| !v) && f.button("btn_chips_restore", "Restore", BtnStyle::Normal) {
                            d.chip_vis = [true; 4];
                        }
                    });

                    f.divider();
                    f.label("hdr_grid", "GRID LAYOUT (3 COLS + COLSPAN)", theme.text_sec);
                    f.grid("demo_grid", 3, 6, 26, |f, g| {
                        for (span, txt, bg) in [
                            (1, "col 1", theme.sub_bg),
                            (1, "col 2", theme.sub_bg),
                            (1, "col 3", theme.sub_bg),
                            (2, "colspan = 2", theme.pill_act_bg),
                            (1, "col 3", theme.sub_bg),
                        ] {
                            let r = g.cell(span);
                            draw_box_label(f, r, bg, theme.hairline, txt, theme.text_pri);
                        }
                    });
                });
            } else {
                f.panel("btn_right", 0, 0, 12, 8, |f| {
                    f.label("hdr_ov", "OVERLAYS & FEEDBACK (R-CLICK TOO)", theme.text_sec);
                    f.divider();

                    f.row("ov_r1", 26, 6, |f| {
                        if f.button("btn_pop", "Popover", BtnStyle::Primary) {
                            d.pop_open = !d.pop_open;
                        }
                        if let Some(n) = f.find_node("btn_pop") {
                            pop_anchor = n.rect;
                        }
                        if f.button("btn_ctx", "Menu", BtnStyle::Normal)
                            && let Some(n) = f.find_node("btn_ctx")
                        {
                            d.menu.open_at(n.rect.x, n.rect.y + n.rect.h);
                        }
                    });
                    f.row("ov_r2", 26, 6, |f| {
                        if f.button("btn_toast", "Toast", BtnStyle::Normal) {
                            f.toast("Toast notification from kbit", 2200);
                        }
                        if let Some(n) = f.find_node("btn_toast") {
                            tip_rect = n.rect;
                        }
                        if f.button("btn_modal_2", "Modal", BtnStyle::Normal) {
                            d.show_modal = true;
                        }
                    });

                    f.kv_row("kv_ver", "Version", VERSION_STR, theme.accent, false);
                    let wk_lbl = kfmt!("{WIDGET_KIND_COUNT} built-in");
                    f.kv_row("kv_widgets", "Widget Kinds", wk_lbl.as_str(), theme.green, false);
                    f.kv_row("kv_safety", "kbit-core", "forbid(unsafe_code)", theme.green, false);
                    f.divider();

                    f.row("ease_hdr", 26, 8, |f| {
                        f.label("lbl_ease", "EASING", theme.text_sec);
                        if f.right_button("btn_ease_replay", "Replay", BtnStyle::Primary) {
                            d.replay_ease();
                        }
                    });

                    for (idx, (id, name, ease, col)) in EASES.into_iter().enumerate() {
                        let v = f.anim_step(&mut d.ease_anims[idx], d.ease_target, 650, ease);
                        let lbl = kfmt!("{name} ({:.0}%)", (v * 100.0) as f64);
                        f.progress(id, v, 8, col, Some(lbl.as_str()));
                    }
                });
            }
        })
        .ratio;
    (pop_anchor, tip_rect)
}

fn draw_tab_text(frame: &mut UiFrame<'_, '_>, d: &mut DemoState) {
    let theme = frame.theme;

    d.text_split = frame
        .split_drag("txt_split", false, d.text_split, 0.34, 0.66, 12, |f, pane| {
            if pane == 0 {
                f.panel("txt_left", 0, 0, 12, 8, |f| {
                    f.label("hdr_tv", "TEXT_VIEW (READ-ONLY, SELECTABLE)", theme.text_sec);
                    f.text_view("demo_tv", VIEW_DOC, 180, &mut d.view_scroll);
                    f.divider();

                    f.scroll_section("VIRTUALIZED SCROLL_LIST (200 ITEMS)");
                    f.scroll_list("demo_list", &mut d.list, DEMO_LIST_ITEMS, 24, 0, |f, i, item| {
                        let tag = ["[Ready]", "[Queued]", "[Done]"][i % 3];
                        let lbl = kfmt!("Entry #{:03}  {tag}", i + 1);
                        let col = if item.selected { theme.accent } else { theme.text_pri };
                        f.list_item_text(&item, lbl.as_str(), col);
                        if item.clicked {
                            f.toast(lbl.as_str(), 1600);
                        }
                    });
                });
            } else {
                f.panel("txt_right", 0, 0, 12, 8, |f| {
                    let lines = d.notes.bytes().filter(|&b| b == b'\n').count() + 1;
                    f.row("ta_hdr", 28, 6, |f| {
                        let ta_lbl = kfmt!("NOTES ({}B/{}L)", d.notes.len(), lines);
                        f.label("ta_lbl", ta_lbl.as_str(), theme.text_sec);
                        if f.right_button("btn_ta_clear", "Clear", BtnStyle::Normal) {
                            d.notes.clear();
                        }
                    });
                    f.checkbox("chk_wrap", "Word wrap", &mut d.notes_wrap);

                    let ta_opts = TextAreaOpts {
                        placeholder: Some("Multiline notes (Ctrl+Z undo, Ctrl+Shift+Z / Ctrl+Y redo)"),
                        word_wrap: d.notes_wrap,
                        ..Default::default()
                    };
                    f.text_area("demo_ta", &mut d.notes, 1023, 160, &mut d.notes_scroll, &ta_opts);

                    f.divider();
                    f.label("sa_hdr", "2D SCROLL_AREA (AUTO-H + V/H BARS)", theme.text_sec);
                    f.scroll_area("demo_sa", &mut d.sa, 0, 0, 560, 0, |f| {
                        for i in 0..16 {
                            let sid = kfmt!("sa_r_{i}");
                            let slbl = kfmt!(
                                "Row #{:02} — wide horizontal content for testing both scrollbars smoothly",
                                i + 1
                            );
                            let fg = if (i & 1) != 0 { theme.text_sec } else { theme.text_pri };
                            f.label(sid.as_str(), slbl.as_str(), fg);
                        }
                    });
                });
            }
        })
        .ratio;
}

fn draw_tab_data(frame: &mut UiFrame<'_, '_>, d: &mut DemoState) {
    let sc = frame.scale();
    let theme = frame.theme;
    let nrows = BASE_ROWS.len();

    if d.sort.sort_col != d.last_sort.sort_col || d.sort.sort_desc != d.last_sort.sort_desc {
        let sort = d.sort;
        d.row_order.sort_unstable_by(|&a, &b| compare_rows(&BASE_ROWS[a], &BASE_ROWS[b], sort));
        d.last_sort = sort;
    }

    d.data_split = frame
        .split_drag("data_split", true, d.data_split, 0.35, 0.80, 10, |f, pane| {
            if pane == 0 {
                let row_h = 24;
                f.table(
                    "demo_table",
                    &mut d.cols,
                    &mut d.table_scroll,
                    Some(&mut d.table_scroll_x),
                    (nrows as i32) * row_h,
                    Some(&mut d.sort),
                    0,
                    |f, tb| {
                        for (i, &ord) in d.row_order.iter().enumerate() {
                            let tr = &BASE_ROWS[ord];
                            if f.table_row(tb, i, row_h, i == d.selected_row, |f, row| {
                                let sz = kfmt!("{} KB", tr.size_kb);
                                f.cell_text(row.cell(0), tr.name, theme.text_pri);
                                f.cell_text(row.cell(1), sz.as_str(), theme.text_sec);
                                f.cell_text(row.cell(2), tr.layer, theme.accent);
                                f.cell_text(row.cell(3), tr.path, theme.text_dim);
                            }) {
                                d.selected_row = i;
                            }
                        }
                        let nav = f.table_nav(tb, nrows, row_h, &mut d.selected_row);
                        if nav.activated && d.selected_row < nrows {
                            let path = BASE_ROWS[d.row_order[d.selected_row]].path;
                            let msg = kfmt!("Opened {path}");
                            f.toast(msg.as_str(), 1800);
                        }
                    },
                );
            } else {
                f.panel("dnd_panel", 0, 0, 12, 8, |f| {
                    f.label("hdr_dnd", "INTERNAL DND, FILE DROP & CUSTOM WIDGET", theme.text_sec);
                    f.divider();

                    f.row("dnd_row", 32, 10, |f| {
                        let src_r = f.alloc_rect(110, 30);
                        draw_box_label(f, src_r, theme.pill_act_bg, theme.accent, "Drag Me", theme.pill_act_fg);
                        f.dnd_source("demo_dnd_src", src_r, "demo_item", &d.dnd_payload, "Payload");

                        let dst_r = f.alloc_rect(220, 30);
                        f.with_canvas(|c| {
                            draw::rect(c, dst_r, theme.sub_bg);
                            draw::rect_outline(c, dst_r, theme.hairline, sc);
                        });
                        let out = f.dnd_target("demo_dnd_dst", dst_r, "demo_item");
                        if out.dropped {
                            d.dnd_count += 1;
                            f.toast("Internal DnD dropped!", 1600);
                        }
                        let dlbl = kfmt!("Internal target ({})", d.dnd_count);
                        let (dtxt, dfg) = if out.hovered {
                            ("Release to drop", theme.accent)
                        } else {
                            (dlbl.as_str(), theme.text_sec)
                        };
                        let pad = 8 * sc;
                        f.cell_text(Rect::new(dst_r.x + pad, dst_r.y, (dst_r.w - pad * 2).max(0), dst_r.h), dtxt, dfg);

                        let drop_r = f.alloc_rect(0, 30);
                        let mut dropped = String::new();
                        if f.take_drop(drop_r, &mut dropped) {
                            d.last_drop.set(dropped.lines().next().unwrap_or(""));
                            f.toast("External file dropped", 1600);
                        }
                        let ext_buf = kfmt!("Dropped: {}", d.last_drop.as_str());
                        let (etxt, efg) = if d.last_drop.is_empty() {
                            ("Drop OS files here (Wayland DnD)", theme.text_dim)
                        } else {
                            (ext_buf.as_str(), theme.green)
                        };
                        draw_box_label(f, drop_r, theme.sub_bg, theme.hairline, etxt, efg);
                    });

                    f.row("swatch_row", 28, 6, |f| {
                        f.label("swatch_lbl", "register_custom:", theme.text_sec);
                        for (i, &(sid, col)) in SWATCHES.iter().enumerate() {
                            let r = f.alloc_rect(28, 24);
                            let (_, clicked, hovered) = f.register_custom(sid, sid, r, true);
                            if clicked {
                                d.swatch_idx = i;
                            }
                            let sel = d.swatch_idx == i;
                            f.with_canvas(|c| {
                                draw::rect(c, r, col);
                                if sel {
                                    draw::focus_ring(c, r, 0xFFFFFF);
                                } else if hovered {
                                    draw::rect_outline(c, r, theme.text_pri, sc);
                                }
                            });
                        }
                        f.spacer(6);
                        let sw_col = SWATCHES[d.swatch_idx].1;
                        let sw_lbl = kfmt!("Selected #{:06X}", sw_col);
                        f.label("swatch_val", sw_lbl.as_str(), sw_col);
                    });
                });
            }
        })
        .ratio;
}

fn draw_tab_draw(frame: &mut UiFrame<'_, '_>, d: &mut DemoState) {
    let sc = frame.scale();
    let theme = frame.theme;
    let img_xrgb = Image::new(&d.pat_xrgb, 16, 16, 16, ImgFmt::Xrgb8888);
    let img_argb = Image::new(&d.pat_argb, 16, 16, 16, ImgFmt::Argb8888);
    let img_rgba = Image::new(&d.pat_rgba, 16, 16, 16, ImgFmt::Rgba8888);

    d.gfx_split = frame
        .split_drag("gfx_split", false, d.gfx_split, 0.38, 0.72, 12, |f, pane| {
            if pane == 0 {
                f.panel("cv_panel", 0, 0, 10, 6, |f| {
                    f.label("cv_hdr", "CANVAS: drag dot  dbl-click stamp  r-click reset  scroll pan", theme.text_sec);
                    f.canvas("demo_canvas", 0, 0, |f, cs| {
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
                            "local=({},{}) pan=({},{}) stamps={}",
                            cs.local_mx, cs.local_my, d.pan_x, d.pan_y, d.stamp_count
                        );
                        f.with_canvas(|c| {
                            draw::rect(c, cs.rect, theme.sub_bg);
                            let step = 32 * sc;
                            let mut x = cs.rect.x + d.pan_x.rem_euclid(step);
                            while x < cs.rect.x + cs.rect.w {
                                draw::vline(c, x, cs.rect.y, cs.rect.h, theme.row_sep, sc);
                                x += step;
                            }
                            let mut y = cs.rect.y + d.pan_y.rem_euclid(step);
                            while y < cs.rect.y + cs.rect.h {
                                draw::hline(c, cs.rect.x, y, cs.rect.w, theme.row_sep, sc);
                                y += step;
                            }
                            for i in 0..d.stamp_count {
                                draw::circle(c, cs.rect.x + d.stamp_x[i] + d.pan_x, cs.rect.y + d.stamp_y[i] + d.pan_y, 7 * sc, theme.green);
                            }
                            draw::circle(c, cs.rect.x + d.dot_x + d.pan_x, cs.rect.y + d.dot_y + d.pan_y, 10 * sc, theme.accent);
                            draw::rect_outline(c, cs.rect, theme.hairline, sc);
                            draw::text_clipped(c, cs.rect.x + 10 * sc, cs.rect.y + 8 * sc, (cs.rect.w - 20 * sc).max(0), hud.as_str(), theme.text_pri);

                            if cs.rect.w > 120 * sc && cs.rect.h > 80 * sc {
                                let (bx, by) = (cs.rect.x + 12 * sc, cs.rect.y + cs.rect.h - 28 * sc);
                                draw::text(c, bx, by - 16 * sc, "1:1 image()", theme.text_dim);
                                draw::image(c, bx, by, &img_xrgb, 255);
                                draw::image(c, bx + 22, by, &img_argb, 200);
                                draw::image(c, bx + 44, by, &img_rgba, 255);
                            }
                        });
                    });
                });
            } else {
                f.panel("draw_panel", 0, 0, 12, 8, |f| {
                    f.label("hdr_draw", "FONT, TEXT & DRAW PRIMITIVES", theme.text_sec);
                    f.divider();

                    let sr = f.alloc_rect(0, 20);
                    f.with_canvas(|c| {
                        let cx = draw::text_styled(c, sr.x, sr.y, "Bold ", theme.text_pri, TextStyle::BOLD);
                        let cx = draw::text_styled(c, cx, sr.y, "Italic ", theme.accent, TextStyle::ITALIC);
                        let cx = draw::text_styled(c, cx, sr.y, "Under ", theme.green, TextStyle::UNDERLINE);
                        draw::text_styled(c, cx, sr.y, "Strike", theme.amber, TextStyle::STRIKE);
                    });

                    let sel_r = f.alloc_rect(0, 20);
                    f.with_canvas(|c| {
                        draw::text_selected(c, sel_r.x, sel_r.y, "draw::text_selected highlight demo", 6, 19, theme.text_pri, theme.accent, 0x000000);
                    });

                    f.label("glyph_row", "UTF-8: \u{2190}\u{2191}\u{2192}\u{2193} \u{2260} \u{2264} \u{2265} \u{221E} \u{2605}\u{2606} \u{2713}\u{2715} caf\u{00E9}", theme.text_sec);
                    f.divider();

                    f.label("hdr_img", "IMAGE WIDGET (NEAREST / BILINEAR / ALPHA)", theme.text_sec);
                    f.row("img_row", 62, 12, |f| {
                        for (cid, iid, lid, lbl, w, img, bilin, alpha) in [
                            ("img_c0", "img_xrgb", "img_l0", "XRGB near", 76, &img_xrgb, false, 255u8),
                            ("img_c1", "img_argb", "img_l1", "ARGB bilin", 84, &img_argb, true, 255u8),
                            ("img_c2", "img_rgba", "img_l2", "RGBA a=180", 84, &img_rgba, true, 180u8),
                        ] {
                            f.col(cid, w, 0, 0, 2, |f| {
                                f.image(iid, img, 40, 40, bilin, alpha);
                                f.label(lid, lbl, theme.text_dim);
                            });
                        }
                    });
                    f.divider();

                    f.label("hdr_sb", "SCROLLBAR PRIMITIVES (V & H)", theme.text_sec);
                    let sb_r = f.alloc_rect(0, 44);
                    f.with_canvas(|c| {
                        draw::scrollbar(c, Rect::new(sb_r.x, sb_r.y, 10 * sc, sb_r.h), 400, 120, 80, theme.sub_bg, theme.accent);
                        draw::scrollbar_h(
                            c,
                            Rect::new(sb_r.x + 20 * sc, sb_r.y + sb_r.h / 2 - 5 * sc, (sb_r.w - 28 * sc).max(0), 10 * sc),
                            600,
                            180,
                            160,
                            theme.sub_bg,
                            theme.green,
                        );
                    });

                    f.divider();
                    f.kv_row("rt_ver", "kbit", VERSION_STR, theme.accent, false);
                    let nodes_lbl = kfmt!("{}/{}", f.nodes().len(), UI_MAX_NODES);
                    f.kv_row("rt_nodes", "Nodes", nodes_lbl.as_str(), theme.text_pri, false);
                    let scale_lbl = kfmt!("{sc}x (Threads=1)");
                    f.kv_row("rt_scale", "Scale", scale_lbl.as_str(), theme.green, false);
                });
            }
        })
        .ratio;
}
