use kbit_core::draw;
use kbit_core::test_harness::{lint_with_viewport, png_write};
use kbit_core::types::{
    Anim, BtnStyle, Canvas, Ease, Image, ImgFmt, LintIssue, MOD_CTRL, Rect, ScrollAreaState,
    ScrollState, TableCol, TableSort, TextAreaOpts, TextInputOpts,
};
use kbit_core::{Ui, kfmt};
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::sync::atomic::{AtomicUsize, Ordering};

struct CountingAlloc;

thread_local! {
    static TRACK_THIS_THREAD: Cell<bool> = const { Cell::new(false) };
}

static ALLOC_CALLS: AtomicUsize = AtomicUsize::new(0);
static REALLOC_CALLS: AtomicUsize = AtomicUsize::new(0);
static ALLOC_BYTES: AtomicUsize = AtomicUsize::new(0);

#[inline]
fn record_alloc(size: usize, is_realloc: bool) {
    let tracked = TRACK_THIS_THREAD.try_with(Cell::get).unwrap_or(false);
    if tracked {
        if is_realloc {
            REALLOC_CALLS.fetch_add(1, Ordering::Relaxed);
        } else {
            ALLOC_CALLS.fetch_add(1, Ordering::Relaxed);
        }
        ALLOC_BYTES.fetch_add(size, Ordering::Relaxed);
    }
}

#[allow(unsafe_code)]
unsafe impl GlobalAlloc for CountingAlloc {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        record_alloc(layout.size(), false);
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        record_alloc(layout.size(), false);
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        record_alloc(new_size, true);
        unsafe { System.realloc(ptr, layout, new_size) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static GLOBAL_ALLOC: CountingAlloc = CountingAlloc;

fn reset_counters() {
    ALLOC_CALLS.store(0, Ordering::SeqCst);
    REALLOC_CALLS.store(0, Ordering::SeqCst);
    ALLOC_BYTES.store(0, Ordering::SeqCst);
}

fn begin_tracking() {
    reset_counters();
    TRACK_THIS_THREAD.with(|c| c.set(true));
}

fn end_tracking() -> (usize, usize, usize) {
    TRACK_THIS_THREAD.with(|c| c.set(false));
    (
        ALLOC_CALLS.load(Ordering::SeqCst),
        REALLOC_CALLS.load(Ordering::SeqCst),
        ALLOC_BYTES.load(Ordering::SeqCst),
    )
}

struct SceneState {
    tab: usize,
    pill: usize,
    sel: usize,
    dd_idx: usize,
    tog: bool,
    chk: bool,
    rad: usize,
    sf: f32,
    si: i32,
    step: i32,
    acc_open: bool,
    pop_open: bool,
    ctx_open: bool,
    ctx_x: i32,
    ctx_y: i32,
    modal_open: bool,
    split_ratio: f32,
    list_st: ScrollState,
    area_st: ScrollAreaState,
    tbl_scroll: i32,
    tbl_scroll_x: i32,
    tbl_sort: TableSort,
    tbl_cols: [TableCol<'static>; 3],
    tv_scroll: i32,
    ta_scroll: i32,
    input_buf: String,
    area_buf: String,
    anim: Anim,
    img_px: [u32; 16],
}

impl SceneState {
    fn new() -> Self {
        let mut input_buf = String::with_capacity(256);
        input_buf.push_str("steady state text input");
        let mut area_buf = String::with_capacity(512);
        area_buf.push_str("line one\nline two with utf8 café\nline three");
        let mut anim = Anim::default();
        anim.set(0.25);
        Self {
            tab: 0,
            pill: 1,
            sel: 0,
            dd_idx: 0,
            tog: true,
            chk: false,
            rad: 1,
            sf: 0.4,
            si: 42,
            step: 5,
            acc_open: true,
            pop_open: true,
            ctx_open: true,
            ctx_x: 200,
            ctx_y: 120,
            modal_open: false,
            split_ratio: 0.5,
            list_st: ScrollState::default(),
            area_st: ScrollAreaState::default(),
            tbl_scroll: 0,
            tbl_scroll_x: 0,
            tbl_sort: TableSort {
                sort_col: 0,
                sort_desc: false,
            },
            tbl_cols: [
                TableCol {
                    label: "Name",
                    width: 110.0,
                    min_width: 40.0,
                    resizable: true,
                    sortable: true,
                },
                TableCol {
                    label: "Value",
                    width: 80.0,
                    min_width: 40.0,
                    resizable: true,
                    sortable: true,
                },
                TableCol {
                    label: "Notes",
                    width: 0.0,
                    min_width: 40.0,
                    resizable: false,
                    sortable: false,
                },
            ],
            tv_scroll: 0,
            ta_scroll: 0,
            input_buf,
            area_buf,
            anim,
            img_px: [0xFF33_6699; 16],
        }
    }
}

const DD_OPTS: [&str; 24] = [
    "Opt 00", "Opt 01", "Opt 02", "Opt 03", "Opt 04", "Opt 05", "Opt 06", "Opt 07", "Opt 08",
    "Opt 09", "Opt 10", "Opt 11", "Opt 12", "Opt 13", "Opt 14", "Opt 15", "Opt 16", "Opt 17",
    "Opt 18", "Opt 19", "Opt 20", "Opt 21", "Opt 22", "Opt 23",
];

fn draw_complex_scene(
    ui: &mut Ui,
    px: &mut [u32],
    w: i32,
    h: i32,
    now_ms: i64,
    st: &mut SceneState,
) {
    let canvas = Canvas::new(px, w, h, w, 1);
    ui.frame(canvas, now_ms, |f| {
        let th = f.ui.theme;
        let _ = f.ui.anim_step(&mut st.anim, 1.0, 200, Ease::OutQuad);

        f.topbar("tb", 36, |f| {
            let _ = f.tabs("tabs", &["Main", "Data", "Text"], &mut st.tab);
            let tail = f.measure_badge_w("LIVE") + 8 + f.measure_button_w("Run");
            f.right(tail, |f| {
                let _ = f.badge("bdg", "LIVE", th.accent, th.bg, th.hairline, false);
                let _ = f.button("tb_btn", "Run", BtnStyle::Primary);
            });
        });

        f.body("body", 28, 8, 6, |f| {
            st.split_ratio = f
                .split_drag("sp", false, st.split_ratio, 0.25, 0.75, 6, |f, pane| {
                    if pane == 0 {
                        f.col("left", 0, 0, 0, 4, |f| {
                            f.label("lbl", "Dashboard", th.text_pri);
                            let _ = f.label_selectable("sel_lbl", "Copyable summary text", th.text_dim);
                            let _ = f.pills("pills", &["A", "B", "C"], &mut st.pill);
                            let _ = f.toggle("tog", "Enable", &mut st.tog);
                            let _ = f.checkbox("chk", "Confirm", &mut st.chk);
                            let _ = f.radio("rad1", "Opt 1", &mut st.rad, 1);
                            let _ = f.radio("rad2", "Opt 2", &mut st.rad, 2);
                            let _ = f.slider_f("sf", "Gain", &mut st.sf, 0.0, 1.0, 140);
                            let _ = f.slider_i("si", "Count", &mut st.si, 0, 100, 140);
                            f.progress("pg", st.sf, 10, th.prog_run, Some("40%"));
                            let _ = f.stepper_i("step", "Step", &mut st.step, 0, 10, 1);
                            f.wrap_row("chips_wrap", 4, |f| {
                                let _ = f.chip("chip", "Tag", true, true);
                                let _ = f.chip("chip2", "Fast", false, false);
                            });
                            f.form_row("fr_mode", "Mode", 64, |f| {
                                let _ = f.select("sel", "", &["Fast", "Accurate"], &mut st.sel);
                            });
                            let _ = f.kv_row("kv", "Status", "Ready", th.text_pri, false);
                            let _ = f.dropdown("dd", "Choice", &DD_OPTS, &mut st.dd_idx);

                            st.acc_open = f.accordion("acc", "Section", st.acc_open, |f| {
                                f.label("acc_l", "Nested label", th.text_pri);
                            });

                            let img = Image {
                                px: &st.img_px,
                                w: 4,
                                h: 4,
                                stride: 4,
                                fmt: ImgFmt::Xrgb8888,
                            };
                            f.image("thumb", &img, 24, 16, true, 200);

                            f.grid("grid", 2, 4, 24, |f, g| {
                                let c0 = g.cell(1);
                                let c1 = g.cell(1);
                                f.with_canvas(|c| {
                                    draw::image(c, c0.x, c0.y, &img, 255);
                                    draw::image_scaled(c, c1, &img, true, 200);
                                });
                            });

                            f.canvas("cv", 160, 48, |f, cs| {
                                f.with_canvas(|c| {
                                    draw::rect(c, cs.rect, 0x20_24_2C);
                                    draw::circle(c, cs.rect.x + 24, cs.rect.y + 24, 12, th.accent);
                                });
                            });
                        });
                    } else {
                        f.col("right", 0, 0, 0, 6, |f| {
                            let opts_in = TextInputOpts {
                                placeholder: Some("Type..."),
                                ..TextInputOpts::default()
                            };
                            let _ = f.text_input_opts("ti", &mut st.input_buf, 200, 260, &opts_in);
                            let opts_ta = TextAreaOpts {
                                placeholder: Some("Notes..."),
                                ..TextAreaOpts::default()
                            };
                            let _ = f.text_area(
                                "ta",
                                &mut st.area_buf,
                                400,
                                72,
                                &mut st.ta_scroll,
                                &opts_ta,
                            );
                            let _ = f.text_view(
                                "tv",
                                "Read-only wrapped text view with enough words to trigger wrapping across lines.",
                                56,
                                &mut st.tv_scroll,
                            );

                            st.list_st =
                                f.scroll_list("slist", st.list_st, 10, 24, 90, |f, idx, item| {
                                    let lbl = kfmt!("Row {idx}");
                                    f.list_item_text(&item, lbl.as_str(), th.text_pri);
                                });

                            st.area_st = f.scroll_area("sa", st.area_st, 0, 64, 0, 0, |f| {
                                f.label("sa_l0", "Area item 0", th.text_pri);
                                f.label("sa_l1", "Area item 1", th.text_pri);
                                f.label("sa_l2", "Area item 2", th.text_pri);
                            });

                            f.table(
                                "tbl",
                                &mut st.tbl_cols,
                                &mut st.tbl_scroll,
                                Some(&mut st.tbl_scroll_x),
                                160,
                                Some(&mut st.tbl_sort),
                                90,
                                |f, tb| {
                                    for r in 0..4usize {
                                        f.table_row(tb, r, 24, r == 0, |f, row| {
                                            f.cell_text(row.cell(0), "Row", th.text_pri);
                                        });
                                    }
                                },
                            );
                        });
                    }
                })
                .ratio;
        });

        f.statusbar("sb", 28, |f| {
            f.label("sb_l", "Zero-alloc steady state", th.text_dim);
            let _ = f.right_badge("sb_ok", "OK", th.green, th.green_bg, th.green_bdr, false);
        });

        let anchor = Rect {
            x: 20,
            y: 44,
            w: 80,
            h: 24,
        };
        if f.popover("pop", anchor, 140, 80, st.pop_open, |f| {
            let _ = f.button("pop_btn", "Inside", BtnStyle::Normal);
        })
        .dismissed
        {
            st.pop_open = false;
        }
        let next_ctx = f.context_menu(
            "ctx",
            kbit_core::MenuState {
                open: st.ctx_open,
                ax: st.ctx_x,
                ay: st.ctx_y,
            },
            140,
            |f| {
                let _ = f.context_menu_item("Copy", Some("Ctrl+C"), false);
                f.context_menu_sep();
                let _ = f.context_menu_item("Paste", Some("Ctrl+V"), false);
            },
        );
        st.ctx_open = next_ctx.open;
        st.ctx_x = next_ctx.ax;
        st.ctx_y = next_ctx.ay;
        f.tooltip(anchor, "Tooltip text");

        let _ = f.modal("mod", "Modal", 240, 120, st.modal_open, |f| {
            let _ = f.button("mod_ok", "OK", BtnStyle::Primary);
        });
    });
}

#[test]
fn zero_heap_allocations_in_steady_state_frames() {
    let w = 960;
    let h = 720;
    let mut px = vec![0u32; (w * h) as usize];
    let mut ui = Ui::new();
    let mut st = SceneState::new();
    let mut issues: Vec<LintIssue> = Vec::with_capacity(64);

    ui.set_time(1000);
    ui.toast("Hello steady state", 60_000);
    draw_complex_scene(&mut ui, &mut px, w, h, 1000, &mut st);
    ui.set_focus("dd");
    ui.key(kbit_core::KEY_SPACE, 0, " ");
    for warm in 1..4 {
        let t = 1000 + warm * 16;
        ui.mouse_move(100 + warm as i32 * 5, 100);
        draw_complex_scene(&mut ui, &mut px, w, h, t, &mut st);
        lint_with_viewport(&ui, w, h, &mut issues, 64);
    }
    assert!(ui.find_node("dd_menu").is_some());

    st.modal_open = true;
    draw_complex_scene(&mut ui, &mut px, w, h, 1080, &mut st);
    st.modal_open = false;
    draw_complex_scene(&mut ui, &mut px, w, h, 1096, &mut st);

    let png_path = std::env::temp_dir().join("kbit_zero_alloc_warmup.png");
    assert!(png_write(&png_path, &px, w, h, w));
    let _ = std::fs::remove_file(&png_path);

    begin_tracking();
    for step in 0..20i64 {
        let t = 2000 + step * 16;
        let _ = ui.mouse_move(40 + (step as i32) * 10, 60 + (step as i32) * 4);
        let _ = ui.shortcut(0x0073, MOD_CTRL);
        draw_complex_scene(&mut ui, &mut px, w, h, t, &mut st);
        lint_with_viewport(&ui, w, h, &mut issues, 64);
    }
    let (allocs, reallocs, bytes) = end_tracking();
    assert_eq!(
        (allocs, reallocs, bytes),
        (0, 0, 0),
        "INV-1.1 violated: steady-state frames performed heap allocations (allocs={allocs}, reallocs={reallocs}, bytes={bytes})"
    );

    st.modal_open = true;
    begin_tracking();
    for step in 0..5i64 {
        draw_complex_scene(&mut ui, &mut px, w, h, 3000 + step * 16, &mut st);
        lint_with_viewport(&ui, w, h, &mut issues, 64);
    }
    let (m_allocs, m_reallocs, m_bytes) = end_tracking();
    assert_eq!(
        (m_allocs, m_reallocs, m_bytes),
        (0, 0, 0),
        "INV-1.1 violated during modal steady-state frames (allocs={m_allocs}, reallocs={m_reallocs}, bytes={m_bytes})"
    );

    st.modal_open = false;
    st.pop_open = false;
    st.ctx_open = false;
    ui.key(kbit_core::KEY_ESCAPE, 0, "");
    draw_complex_scene(&mut ui, &mut px, w, h, 3480, &mut st);
    ui.set_focus("ti");
    ui.key(b'x' as u32, 0, "x");
    draw_complex_scene(&mut ui, &mut px, w, h, 3500, &mut st);
    ui.key(0xFF08, 0, "");
    draw_complex_scene(&mut ui, &mut px, w, h, 3510, &mut st);
    ui.key(0x007A, MOD_CTRL, "");
    draw_complex_scene(&mut ui, &mut px, w, h, 3520, &mut st);
    ui.key(0x0079, MOD_CTRL, "");
    draw_complex_scene(&mut ui, &mut px, w, h, 3540, &mut st);

    begin_tracking();
    for step in 0..8i64 {
        let t = 4000 + step * 40;
        ui.key(b'a' as u32, 0, "a");
        draw_complex_scene(&mut ui, &mut px, w, h, t, &mut st);
        ui.key(0x007A, MOD_CTRL, "");
        draw_complex_scene(&mut ui, &mut px, w, h, t + 10, &mut st);
        ui.key(0x0079, MOD_CTRL, "");
        draw_complex_scene(&mut ui, &mut px, w, h, t + 20, &mut st);
        ui.key(0xFF08, 0, "");
        draw_complex_scene(&mut ui, &mut px, w, h, t + 30, &mut st);
    }
    let (e_allocs, e_reallocs, e_bytes) = end_tracking();
    assert_eq!(
        (e_allocs, e_reallocs, e_bytes),
        (0, 0, 0),
        "INV-1.1 violated during steady-state text editing/undo (allocs={e_allocs}, reallocs={e_reallocs}, bytes={e_bytes})"
    );

    begin_tracking();
    let probe: Vec<u8> = std::hint::black_box(Vec::with_capacity(64));
    let (p_allocs, _, p_bytes) = end_tracking();
    drop(probe);
    assert!(p_allocs >= 1 && p_bytes >= 64);
}
