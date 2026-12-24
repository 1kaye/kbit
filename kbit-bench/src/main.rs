use std::fmt::Write as _;
use std::hint::black_box;
use std::path::PathBuf;
use std::time::Instant;

use kbit_core::types::{
    BtnStyle, Canvas, Image, ImgFmt, LintIssue, Node, Rect, ScrollState, SmallStr, TableCol,
    TableSort, TextAreaOpts, TextStyle,
};
use kbit_core::{Ui, UiFrame, draw, font, test_harness, toml, version_string};

const BENCH_SAMPLES: usize = 9;

#[inline(always)]
fn rng_next(state: &mut u32) -> u32 {
    let mut x = *state;
    x ^= x << 13;
    x ^= x >> 17;
    x ^= x << 5;
    *state = x;
    x
}

fn median_us(samples: &mut [f64; BENCH_SAMPLES]) -> f64 {
    samples.sort_by(|a, b| a.total_cmp(b));
    samples[BENCH_SAMPLES / 2]
}

fn print_row(name: &str, us: f64, metric: &str) {
    println!("  {name:<44} {us:10.3} us   {metric}");
}

fn read_vm_hwm_kib() -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    for line in status.lines() {
        if let Some(rest) = line.strip_prefix("VmHWM:") {
            let num = rest.split_whitespace().next()?;
            return num.parse::<u64>().ok();
        }
    }
    None
}

fn make_img_buf(w: i32, h: i32, fmt: ImgFmt, seed: u32) -> Vec<u32> {
    let n = (w as usize) * (h as usize);
    let mut buf = Vec::with_capacity(n);
    let mut s = seed;
    for i in 0..n {
        let r = rng_next(&mut s) & 0xFF;
        let g = rng_next(&mut s) & 0xFF;
        let b = rng_next(&mut s) & 0xFF;
        let a = if i % 7 == 0 {
            0
        } else if i % 5 == 0 {
            255
        } else {
            rng_next(&mut s) & 0xFF
        };
        let px = match fmt {
            ImgFmt::Xrgb8888 => 0xFF00_0000 | (r << 16) | (g << 8) | b,
            ImgFmt::Argb8888 => (a << 24) | (r << 16) | (g << 8) | b,
            ImgFmt::Rgba8888 => (a << 24) | (b << 16) | (g << 8) | r,
        };
        buf.push(px);
    }
    buf
}

fn make_ascii_doc(target_bytes: usize) -> String {
    const WORDS: &[&str] = &[
        "kbit",
        "wayland",
        "surface",
        "canvas",
        "render",
        "widget",
        "scroll",
        "layout",
        "popover",
        "tooltip",
        "buffer",
        "damage",
        "pixel",
        "monospace",
        "software",
        "fast",
        "compact",
        "zero",
        "malloc",
        "frame",
        "table",
        "column",
    ];
    let mut buf = String::with_capacity(target_bytes + 64);
    let mut s = 0x1234_5678u32;
    let mut col = 0i32;
    while buf.len() < target_bytes {
        let w = WORDS[(rng_next(&mut s) as usize) % WORDS.len()];
        if buf.len() + w.len() + 2 >= target_bytes {
            break;
        }
        buf.push_str(w);
        col += w.len() as i32;
        if col >= 76 {
            buf.push('\n');
            col = 0;
        } else {
            buf.push(' ');
            col += 1;
        }
    }
    buf
}

fn make_utf8_doc(target_bytes: usize) -> String {
    const WORDS: &[&str] = &[
        "café",
        "naïve",
        "résumé",
        "über",
        "alpha→beta",
        "100€",
        "hello",
        "world",
        "λcalc",
        "box─line",
        "piπ",
        "star★",
    ];
    let mut buf = String::with_capacity(target_bytes + 64);
    let mut s = 0x8765_4321u32;
    let mut col = 0i32;
    while buf.len() < target_bytes {
        let w = WORDS[(rng_next(&mut s) as usize) % WORDS.len()];
        if buf.len() + w.len() + 2 >= target_bytes {
            break;
        }
        buf.push_str(w);
        col += 6;
        if col >= 72 {
            buf.push('\n');
            col = 0;
        } else {
            buf.push(' ');
            col += 1;
        }
    }
    buf
}

fn make_toml_doc() -> (String, usize) {
    let mut buf = String::with_capacity(160 * 1024);
    let mut keys = 0usize;
    for s in 0..50 {
        let _ = writeln!(
            buf,
            "# Section {s:02} configuration block for benchmark\n[section_{s:02}]"
        );
        for k in 0..25 {
            if k % 3 == 0 {
                let idx = s * 25 + k;
                let _ = writeln!(
                    buf,
                    "long_key_{k:02} = \"value string with \\\"quotes\\\" and path /usr/local/share/kbit/configs/entry_{idx:04}.toml\" # inline comment"
                );
            } else if k % 3 == 1 {
                let val = (s + 1) * (k + 7) * 13;
                let _ = writeln!(
                    buf,
                    "numeric_setting_{k:02} = {val} # numeric setting comment for parser benchmark"
                );
            } else {
                let b = if ((s + k) & 1) != 0 { "true" } else { "false" };
                let _ = writeln!(
                    buf,
                    "boolean_flag_{k:02} = {b} # boolean toggle comment for parser benchmark"
                );
            }
            keys += 1;
        }
        buf.push('\n');
    }
    (buf, keys)
}

struct ComplexUiState<'a> {
    tab: usize,
    pill: usize,
    tog: [bool; 4],
    chk: [bool; 4],
    radio: usize,
    slider_f: f32,
    slider_i: i32,
    stepper: i32,
    sel_opt: usize,
    pop_open: bool,
    input_buf: String,
    list_st: ScrollState,
    cols: [TableCol<'static>; 4],
    sort: TableSort,
    table_scroll: i32,
    tv_scroll: i32,
    ta_scroll: i32,
    tv_doc: &'a str,
    ta_buf: String,
    ta_cap: usize,
}

impl<'a> ComplexUiState<'a> {
    fn new(tv_doc: &'a str, ta_initial: &str, ta_cap: usize) -> Self {
        let mut input_buf = String::with_capacity(128);
        input_buf.push_str("filter query");
        let mut ta_buf = String::with_capacity(ta_cap);
        ta_buf.push_str(ta_initial);
        Self {
            tab: 0,
            pill: 0,
            tog: [true, false, false, false],
            chk: [false, true, false, false],
            radio: 0,
            slider_f: 0.42,
            slider_i: 50,
            stepper: 4,
            sel_opt: 0,
            pop_open: true,
            input_buf,
            list_st: ScrollState::default(),
            cols: [
                TableCol {
                    label: "ID",
                    width: 70.0,
                    min_width: 50.0,
                    resizable: true,
                    sortable: true,
                },
                TableCol {
                    label: "Name",
                    width: 0.40,
                    min_width: 120.0,
                    resizable: true,
                    sortable: true,
                },
                TableCol {
                    label: "Status",
                    width: 110.0,
                    min_width: 80.0,
                    resizable: false,
                    sortable: true,
                },
                TableCol {
                    label: "Latency",
                    width: 0.0,
                    min_width: 80.0,
                    resizable: false,
                    sortable: true,
                },
            ],
            sort: TableSort {
                sort_col: 0,
                sort_desc: false,
            },
            table_scroll: 0,
            tv_scroll: 0,
            ta_scroll: 0,
            tv_doc,
            ta_buf,
            ta_cap,
        }
    }
}

fn draw_complex_ui(f: &mut UiFrame<'_, '_>, st: &mut ComplexUiState<'_>) {
    const TABS: &[&str] = &["Overview", "Metrics", "Logs", "Settings"];
    const PILLS: &[&str] = &["All", "Active", "Errors"];
    const OPTS: &[&str] = &["Fast", "Balanced", "Thorough"];

    let theme = f.theme;
    let pop_anchor = Rect::new(1260, 4, 90, 28);

    f.topbar("topbar", 36, |f| {
        f.label("title", "kbit benchmark scene", theme.text_pri);
        f.tabs("tabs", TABS, &mut st.tab);
        f.spacer_flex(180);
        let _ = f.text_input("search", &mut st.input_buf, 128, Some("Search..."), 120);
        f.button("btn_pop", "Menu", BtnStyle::Primary);
    });

    f.body("body", 26, 8, 8, |f| {
        f.split(
            "main_split",
            false,
            0.32,
            8,
            |f| {
                let mut id_buf = SmallStr::<32>::new();
                let mut lbl_buf = SmallStr::<48>::new();
                f.col("left_col", 0, 0, 4, 6, |f| {
                    f.pills("pills", PILLS, &mut st.pill);
                    for (i, tog) in st.tog.iter_mut().enumerate() {
                        id_buf.clear();
                        lbl_buf.clear();
                        let _ = write!(id_buf, "tog_{i}");
                        let _ = write!(lbl_buf, "Toggle {i}");
                        f.toggle(id_buf.as_str(), lbl_buf.as_str(), tog);
                    }
                    for (i, chk) in st.chk.iter_mut().enumerate() {
                        id_buf.clear();
                        lbl_buf.clear();
                        let _ = write!(id_buf, "chk_{i}");
                        let _ = write!(lbl_buf, "Option {i}");
                        f.checkbox(id_buf.as_str(), lbl_buf.as_str(), chk);
                    }
                    f.row("rad_row", 24, 8, |f| {
                        f.radio("rad_0", "A", &mut st.radio, 0);
                        f.radio("rad_1", "B", &mut st.radio, 1);
                        f.radio("rad_2", "C", &mut st.radio, 2);
                    });
                    f.slider_f("sld_f", "Gain", &mut st.slider_f, 0.0, 1.0, 160);
                    f.slider_i("sld_i", "Limit", &mut st.slider_i, 0, 100, 160);
                    f.stepper_i("stp_i", "Threads", &mut st.stepper, 1, 16, 1);
                    f.select("sel_m", "Mode", OPTS, &mut st.sel_opt);
                    f.progress("prog", 0.68, 14, theme.prog_run, Some("68%"));
                    f.divider();

                    f.scroll_list("list", &mut st.list_st, 80, 22, 0, |f, i, item| {
                        lbl_buf.clear();
                        let _ = write!(lbl_buf, "List item #{i:03} - status ok");
                        f.list_item_text(&item, lbl_buf.as_str(), theme.text_pri);
                    });
                });
            },
            |f| {
                let mut id_buf = SmallStr::<32>::new();
                let mut lbl_buf = SmallStr::<48>::new();
                let mut val_buf = SmallStr::<24>::new();
                f.col("right_col", 0, 0, 4, 6, |f| {
                    f.row("act_row", 26, 6, |f| {
                        for i in 0..8 {
                            id_buf.clear();
                            lbl_buf.clear();
                            let _ = write!(id_buf, "act_{i}");
                            let _ = write!(lbl_buf, "Action {i}");
                            f.button(
                                id_buf.as_str(),
                                lbl_buf.as_str(),
                                if i == 0 {
                                    BtnStyle::Primary
                                } else {
                                    BtnStyle::Normal
                                },
                            );
                        }
                    });
                    f.row("chip_row", 24, 6, |f| {
                        for i in 0..10 {
                            id_buf.clear();
                            lbl_buf.clear();
                            let _ = write!(id_buf, "chp_{i}");
                            let _ = write!(lbl_buf, "tag-{i:02}");
                            let _ = f.chip(id_buf.as_str(), lbl_buf.as_str(), (i % 3) == 0, false);
                        }
                    });
                    f.row("kv_row_grp", 66, 8, |f| {
                        let mut col_id = SmallStr::<16>::new();
                        for c in 0..3 {
                            col_id.clear();
                            let _ = write!(col_id, "kvc_{c}");
                            f.col(col_id.as_str(), 280, 0, 2, 2, |f| {
                                for k in 0..3 {
                                    id_buf.clear();
                                    lbl_buf.clear();
                                    val_buf.clear();
                                    let _ = write!(id_buf, "kv_{c}_{k}");
                                    let _ = write!(lbl_buf, "Metric {c}.{k}");
                                    let ms = (c + 1) * (k + 2);
                                    let _ = write!(val_buf, "{ms} ms");
                                    f.kv_row(
                                        id_buf.as_str(),
                                        lbl_buf.as_str(),
                                        val_buf.as_str(),
                                        theme.text_pri,
                                        true,
                                    );
                                }
                            });
                        }
                    });

                    f.table(
                        "tbl",
                        &mut st.cols,
                        &mut st.table_scroll,
                        None,
                        40 * 22,
                        Some(&mut st.sort),
                        210,
                        |f, tb| {
                            let mut c0 = SmallStr::<16>::new();
                            let mut c1 = SmallStr::<32>::new();
                            let mut c3 = SmallStr::<16>::new();
                            for r in 0..14usize {
                                f.table_row(tb, r, 22, r == 2, |f, row| {
                                    c0.clear();
                                    c1.clear();
                                    c3.clear();
                                    let _ = write!(c0, "#{r:03}");
                                    let _ = write!(c1, "worker-node-{r:02}");
                                    let c2 = if r % 3 == 0 { "OK" } else { "RUN" };
                                    let _ = write!(c3, "{}.{}ms", 1 + (r % 5), r % 10);

                                    f.cell_text(row.cell(0), c0.as_str(), theme.text_sec);
                                    f.cell_text(row.cell(1), c1.as_str(), theme.text_pri);
                                    f.cell_text(row.cell(2), c2, theme.green);
                                    f.cell_text(row.cell(3), c3.as_str(), theme.text_sec);
                                });
                            }
                        },
                    );

                    f.text_view("tv_doc", st.tv_doc, 180, &mut st.tv_scroll);
                    let ta_opts = TextAreaOpts {
                        placeholder: Some("Notes..."),
                        word_wrap: true,
                        ..TextAreaOpts::default()
                    };
                    f.text_area(
                        "ta_doc",
                        &mut st.ta_buf,
                        st.ta_cap,
                        180,
                        &mut st.ta_scroll,
                        &ta_opts,
                    );
                });
            },
        );
    });

    f.statusbar("status", 26, |f| {
        f.badge(
            "b_ok",
            "READY",
            theme.green,
            theme.green_bg,
            theme.green_bdr,
            false,
        );
        f.label("st_msg", "1440x900 headless benchmark", theme.text_sec);
    });

    let _ = f.popover("pop_menu", pop_anchor, 180, 120, &mut st.pop_open, |f| {
        f.button("pop_b1", "Refresh", BtnStyle::Normal);
        f.button("pop_b2", "Export", BtnStyle::Normal);
        f.button("pop_b3", "Reset", BtnStyle::Danger);
    });
}

fn draw_dense_buttons(f: &mut UiFrame<'_, '_>, count: i32) {
    f.col("root_dense", 0, 0, 4, 2, |f| {
        let per_row = 10;
        let rows = (count + per_row - 1) / per_row;
        let mut idx = 0;
        let mut rid = SmallStr::<24>::new();
        let mut bid = SmallStr::<24>::new();
        let mut lbl = SmallStr::<24>::new();
        for r in 0..rows {
            if idx >= count {
                break;
            }
            rid.clear();
            let _ = write!(rid, "r_{r}");
            f.row(rid.as_str(), 24, 4, |f| {
                for _c in 0..per_row {
                    if idx >= count {
                        break;
                    }
                    bid.clear();
                    lbl.clear();
                    let _ = write!(bid, "btn_{idx:03}");
                    let _ = write!(lbl, "B{idx:03}");
                    f.button(bid.as_str(), lbl.as_str(), BtnStyle::Normal);
                    idx += 1;
                }
            });
        }
    });
}

macro_rules! run_bench {
    ($warmup:expr, $reps:expr, $body:block) => {{
        let mut samples = [0.0f64; BENCH_SAMPLES];
        for _ in 0..($warmup) {
            $body
        }
        for sample in &mut samples {
            let t0 = Instant::now();
            for _ in 0..($reps) {
                $body
            }
            let elapsed_ns = t0.elapsed().as_nanos() as f64;
            *sample = elapsed_ns / (1000.0 * ($reps) as f64);
        }
        median_us(&mut samples)
    }};
}

fn run_rss_probe(mode: &str) {
    let (w, h, draw_px) = match mode {
        "1440x900-draw" => (1440, 900, true),
        "640x480-draw" => (640, 480, true),
        "1440x900-null" => (1440, 900, false),
        _ => {
            eprintln!("unknown rss-probe mode: {mode}");
            std::process::exit(2);
        }
    };
    let mut ui = Box::new(Ui::new());
    let mut fb = if draw_px {
        vec![0u32; (w as usize) * (h as usize)]
    } else {
        Vec::new()
    };
    let mut id = SmallStr::<24>::new();
    let mut lbl = SmallStr::<24>::new();
    let mut sink = 0u64;
    for frame in 0..10 {
        let canvas = Canvas::new(&mut fb, w, h, w, 1);
        let mut f = ui.begin(canvas, 1000 + frame * 16);
        let theme = f.theme;
        f.topbar("top", 32, |f| {
            f.label("title", "rss probe", theme.text_pri);
        });
        f.body("body", 24, 8, 6, |f| {
            for i in 0..16 {
                id.clear();
                lbl.clear();
                let _ = write!(id, "b_{i}");
                let _ = write!(lbl, "Btn {i}");
                f.button(id.as_str(), lbl.as_str(), BtnStyle::Normal);
            }
        });
        f.statusbar("st", 24, |f| {
            f.label("st_l", "ok", theme.text_sec);
        });
        f.end();
        sink ^= ui.nodes.len() as u64;
    }
    if draw_px {
        sink ^= fb[0] as u64;
    }
    black_box(sink);
    println!(
        "mode={} nodes={} vm_hwm_kib={}",
        mode,
        ui.nodes.len(),
        read_vm_hwm_kib().unwrap_or(0)
    );
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() >= 3 && args[1] == "--rss-probe" {
        run_rss_probe(&args[2]);
        return;
    }
    if args.len() >= 3 && args[1] == "--dump-png" {
        let png_px = make_img_buf(800, 600, ImgFmt::Xrgb8888, 0x9999);
        let ok = test_harness::png_write(std::path::Path::new(&args[2]), &png_px, 800, 600, 800);
        assert!(ok, "png_write failed");
        return;
    }

    println!(
        "kbit v{} benchmark suite (sizeof(Node)={}, sizeof(Ui)={})",
        version_string(),
        std::mem::size_of::<Node>(),
        std::mem::size_of::<Ui>()
    );
    println!("================================================================================");

    const W: i32 = 1920;
    const H: i32 = 1080;
    let mut fb = vec![0u32; (W as usize) * (H as usize)];
    let mut canvas = Canvas::new(&mut fb, W, H, W, 1);
    let mut sink: u64 = 0;

    println!("[1. Raster]");
    {
        let us = run_bench!(5, 20, {
            draw::clear(&mut canvas, 0x10141A);
            black_box(&canvas.px[0]);
        });
        sink ^= (canvas.px[0] ^ canvas.px[(W as usize) * (H as usize) - 1]) as u64;
        let mbps = ((W as f64) * (H as f64) * 4.0 / (1024.0 * 1024.0)) / (us * 1e-6);
        let metric = format!("{mbps:8.1} MiB/s | {:7.0} fps", 1e6 / us);
        print_row("kbit_draw_clear (1920x1080)", us, &metric);
    }

    let mut rects = [Rect::ZERO; 100];
    let mut rseed = 0xCAFE_BABEu32;
    let mut rect_pixels = 0u64;
    for rect in &mut rects {
        let rw = 16 + (rng_next(&mut rseed) % 480) as i32;
        let rh = 12 + (rng_next(&mut rseed) % 360) as i32;
        let rx = (rng_next(&mut rseed) % (W + 60) as u32) as i32 - 30;
        let ry = (rng_next(&mut rseed) % (H + 60) as u32) as i32 - 30;
        *rect = Rect::new(rx, ry, rw, rh);
        let cl = rect.intersect(canvas.clip);
        rect_pixels += (cl.w as u64) * (cl.h as u64);
    }
    assert_eq!(rect_pixels, 3_726_260, "rect clipped pixels mismatch");

    {
        let us = run_bench!(5, 15, {
            for (i, &r) in rects.iter().enumerate() {
                draw::rect(&mut canvas, r, 0x204060u32 + (i as u32) * 0x010203u32);
            }
            black_box(&canvas.px[1000]);
        });
        sink ^= canvas.px[1000] as u64;
        let mbps = ((rect_pixels as f64) * 4.0 / (1024.0 * 1024.0)) / (us * 1e-6);
        let metric = format!("{mbps:8.1} MiB/s | {:7.0} fps", 1e6 / us);
        print_row("kbit_draw_rect (100 mixed)", us, &metric);
    }

    {
        let us = run_bench!(5, 60, {
            for &r in &rects {
                draw::rect_outline(&mut canvas, r, 0x80A0C0, 2);
            }
            black_box(&canvas.px[2000]);
        });
        sink ^= canvas.px[2000] as u64;
        let metric = format!("{:7.0} fps", 1e6 / us);
        print_row("kbit_draw_rect_outline (100 mixed, t=2)", us, &metric);
    }

    const IW: i32 = 640;
    const IH: i32 = 480;
    let img_xrgb_px = make_img_buf(IW, IH, ImgFmt::Xrgb8888, 0x1111);
    let img_argb_px = make_img_buf(IW, IH, ImgFmt::Argb8888, 0x2222);
    let img_rgba_px = make_img_buf(IW, IH, ImgFmt::Rgba8888, 0x3333);
    let img_xrgb = Image::new(&img_xrgb_px, IW, IH, IW, ImgFmt::Xrgb8888);
    let img_argb = Image::new(&img_argb_px, IW, IH, IW, ImgFmt::Argb8888);
    let img_rgba = Image::new(&img_rgba_px, IW, IH, IW, ImgFmt::Rgba8888);
    let img_mib = (IW as f64) * (IH as f64) * 4.0 / (1024.0 * 1024.0);

    {
        let cases: [(&str, &Image<'_>, u8, usize); 6] = [
            ("kbit_draw_image 640x480 XRGB a=255", &img_xrgb, 255, 80),
            ("kbit_draw_image 640x480 XRGB a=180", &img_xrgb, 180, 20),
            ("kbit_draw_image 640x480 ARGB a=255", &img_argb, 255, 15),
            ("kbit_draw_image 640x480 ARGB a=180", &img_argb, 180, 15),
            ("kbit_draw_image 640x480 RGBA a=255", &img_rgba, 255, 15),
            ("kbit_draw_image 640x480 RGBA a=180", &img_rgba, 180, 15),
        ];
        for (name, img, alpha, reps) in cases {
            let us = run_bench!(3, reps, {
                draw::image(&mut canvas, 120, 80, img, alpha);
                black_box(&canvas.px[(80 * W + 120) as usize]);
            });
            sink ^= canvas.px[(80 * W + 120) as usize] as u64;
            let metric = format!("{:8.1} MiB/s", img_mib / (us * 1e-6));
            print_row(name, us, &metric);
        }
    }

    {
        let dst = Rect::new(80, 40, 1280, 960);
        let dst_mib = (dst.w as f64) * (dst.h as f64) * 4.0 / (1024.0 * 1024.0);
        let cases: [(&str, &Image<'_>, bool, usize); 4] = [
            ("kbit_draw_image_scaled XRGB nearest", &img_xrgb, false, 10),
            ("kbit_draw_image_scaled XRGB bilinear", &img_xrgb, true, 3),
            ("kbit_draw_image_scaled ARGB nearest", &img_argb, false, 5),
            ("kbit_draw_image_scaled ARGB bilinear", &img_argb, true, 2),
        ];
        for (name, img, bilin, reps) in cases {
            let us = run_bench!(2, reps, {
                draw::image_scaled(&mut canvas, dst, img, bilin, 255);
                black_box(&canvas.px[(40 * W + 80) as usize]);
            });
            sink ^= canvas.px[(40 * W + 80) as usize] as u64;
            let metric = format!("{:8.1} MiB/s | {:7.0} fps", dst_mib / (us * 1e-6), 1e6 / us);
            print_row(name, us, &metric);
        }
    }

    println!("[2. Font]");
    let line116 = "The quick brown fox jumps over the lazy dog 0123456789 []{}()<>!@#$%^&*_-+= | kbit pure C11 Wayland software canvas!";
    let line116_len = line116.len();
    assert_eq!(line116_len, 116);

    {
        let us = run_bench!(20, 400, {
            sink = sink.wrapping_add(font::draw_text(
                canvas.px,
                W,
                H,
                W,
                16,
                16,
                black_box(line116),
                0xEAEAEA,
                1,
            ) as u64);
        });
        let metric = format!("{:6.2} Mch/s", (line116_len as f64) / us);
        print_row("kbit_font_draw_text (116ch, 1x)", us, &metric);

        let us = run_bench!(20, 300, {
            sink = sink.wrapping_add(font::draw_text(
                canvas.px,
                W,
                H,
                W,
                16,
                48,
                black_box(line116),
                0xEAEAEA,
                2,
            ) as u64);
        });
        let metric = format!("{:6.2} Mch/s", (line116_len as f64) / us);
        print_row("kbit_font_draw_text (116ch, 2x)", us, &metric);

        canvas.scale = 1;
        let us = run_bench!(20, 400, {
            sink = sink.wrapping_add(draw::text(&mut canvas, 16, 16, black_box(line116), 0xEAEAEA) as u64);
        });
        let metric = format!("{:6.2} Mch/s", (line116_len as f64) / us);
        print_row("kbit_draw_text canvas (116ch, 1x)", us, &metric);

        canvas.scale = 2;
        let us = run_bench!(20, 300, {
            sink = sink.wrapping_add(draw::text(&mut canvas, 16, 48, black_box(line116), 0xEAEAEA) as u64);
        });
        canvas.scale = 1;
        let metric = format!("{:6.2} Mch/s", (line116_len as f64) / us);
        print_row("kbit_draw_text canvas (116ch, 2x)", us, &metric);

        let st_bu = TextStyle::BOLD | TextStyle::UNDERLINE;
        let us = run_bench!(20, 400, {
            sink = sink.wrapping_add(font::draw_text_styled(
                canvas.px,
                W,
                H,
                W,
                16,
                16,
                black_box(line116),
                0xEAEAEA,
                1,
                st_bu,
            ) as u64);
        });
        let metric = format!("{:6.2} Mch/s", (line116_len as f64) / us);
        print_row("kbit_font_draw_text_styled (116ch B+U, 1x)", us, &metric);

        let us = run_bench!(20, 300, {
            sink = sink.wrapping_add(font::draw_text_styled(
                canvas.px,
                W,
                H,
                W,
                16,
                48,
                black_box(line116),
                0xEAEAEA,
                2,
                st_bu,
            ) as u64);
        });
        let metric = format!("{:6.2} Mch/s", (line116_len as f64) / us);
        print_row("kbit_font_draw_text_styled (116ch B+U, 2x)", us, &metric);

        let us = run_bench!(20, 200, {
            for g in 0..128 {
                font::draw_glyph(
                    canvas.px,
                    W,
                    H,
                    W,
                    16 + (g & 63) * 8,
                    16,
                    (33 + (g % 90)) as u32,
                    0xFFFFFF,
                    1,
                );
            }
            black_box(&canvas.px[16 * (W as usize) + 16]);
        });
        let glyph_us = us / 128.0;
        let metric = format!("{:6.2} Mgl/s", 1.0 / glyph_us);
        print_row("kbit_font_draw_glyph (1x)", glyph_us, &metric);

        let us = run_bench!(20, 150, {
            for g in 0..128 {
                font::draw_glyph(
                    canvas.px,
                    W,
                    H,
                    W,
                    16 + (g & 31) * 16,
                    16,
                    (33 + (g % 90)) as u32,
                    0xFFFFFF,
                    2,
                );
            }
            black_box(&canvas.px[16 * (W as usize) + 16]);
        });
        let glyph_us = us / 128.0;
        let metric = format!("{:6.2} Mgl/s", 1.0 / glyph_us);
        print_row("kbit_font_draw_glyph (2x)", glyph_us, &metric);
    }

    let ascii32 = make_ascii_doc(32768);
    let utf8_32 = make_utf8_doc(32768);
    assert_eq!(ascii32.len(), 32763);
    assert_eq!(utf8_32.len(), 32764);
    {
        let mut lines = 0i32;
        let us = run_bench!(10, 100, {
            let mut off = 0usize;
            let mut cnt = 0i32;
            while font::wrap_next(black_box(ascii32.as_str()), 600, 1, &mut off).is_some() {
                cnt += 1;
            }
            lines = cnt;
            sink = sink.wrapping_add(cnt as u64);
        });
        assert_eq!(lines, 819, "ASCII wrap line count mismatch");
        let mbps = ((ascii32.len() as f64) / (1024.0 * 1024.0)) / (us * 1e-6);
        let metric = format!("{mbps:7.1} MiB/s ({lines} lines)");
        print_row("kbit_font_wrap_next (32KB ASCII)", us, &metric);

        let us = run_bench!(10, 100, {
            let mut off = 0usize;
            let mut cnt = 0i32;
            while font::wrap_next(black_box(utf8_32.as_str()), 600, 1, &mut off).is_some() {
                cnt += 1;
            }
            lines = cnt;
            sink = sink.wrapping_add(cnt as u64);
        });
        assert_eq!(lines, 444, "UTF-8 wrap line count mismatch");
        let mbps = ((utf8_32.len() as f64) / (1024.0 * 1024.0)) / (us * 1e-6);
        let metric = format!("{mbps:7.1} MiB/s ({lines} lines)");
        print_row("kbit_font_wrap_next (32KB UTF-8)", us, &metric);
    }

    let ascii4k = make_ascii_doc(4096);
    let utf8_4k = make_utf8_doc(4096);
    assert_eq!(ascii4k.len(), 4092);
    assert_eq!(utf8_4k.len(), 4093);
    {
        let target_byte = (ascii4k.len() - 16) as i32;
        let us = run_bench!(20, 2000, {
            sink = sink.wrapping_add(font::x_for_byte(
                black_box(ascii4k.as_str()),
                black_box(target_byte),
                1,
            ) as u64);
        });
        let metric = format!(
            "{:7.1} MiB/s",
            ((target_byte as f64) / (1024.0 * 1024.0)) / (us * 1e-6)
        );
        print_row("kbit_font_x_for_byte (4KB ASCII)", us, &metric);

        let target_x = ((ascii4k.len() - 16) as i32) * 8;
        let us = run_bench!(20, 2000, {
            sink = sink.wrapping_add(font::byte_for_x(
                black_box(ascii4k.as_str()),
                black_box(target_x),
                1,
            ) as u64);
        });
        let metric = format!(
            "{:7.1} MiB/s",
            ((ascii4k.len() as f64) / (1024.0 * 1024.0)) / (us * 1e-6)
        );
        print_row("kbit_font_byte_for_x (4KB ASCII)", us, &metric);

        let utf8_chars = font::char_count(utf8_4k.as_str());
        assert_eq!(utf8_chars, 3432, "UTF-8 char count mismatch");
        let utf8_tx = (utf8_chars - 8) * 8;
        let us = run_bench!(20, 2000, {
            sink = sink.wrapping_add(font::byte_for_x(
                black_box(utf8_4k.as_str()),
                black_box(utf8_tx),
                1,
            ) as u64);
        });
        let metric = format!("{utf8_chars} chars");
        print_row("kbit_font_byte_for_x (UTF-8 ~2K ch)", us, &metric);
    }

    println!("[3. UI & Lint]");
    let doc16 = make_ascii_doc(16384);
    assert_eq!(doc16.len(), 16378);
    let ta16_cap = 24576usize;
    let mut ta16 = String::with_capacity(ta16_cap);
    ta16.push_str(&doc16);

    let mut ui = Box::new(Ui::new());
    let mut cst = ComplexUiState::new(&doc16, &doc16, ta16_cap);

    const UW: i32 = 1440;
    const UH: i32 = 900;
    let mut ufb = vec![0u32; (UW as usize) * (UH as usize)];
    let mut empty_px: [u32; 0] = [];

    let complex_nodes: usize;
    {
        let us = run_bench!(3, 15, {
            let mut f = ui.begin(Canvas::new(&mut ufb, UW, UH, UW, 1), 1000);
            draw_complex_ui(&mut f, &mut cst);
            f.end();
        });
        complex_nodes = ui.nodes.len();
        assert_eq!(complex_nodes, 93, "complex UI node count mismatch");
        sink ^= (ufb[0] as u64) ^ (complex_nodes as u64);
        let metric = format!("{:7.0} fps ({complex_nodes} nodes)", 1e6 / us);
        print_row("Complex UI frame (1440x900, draw)", us, &metric);

        let us = run_bench!(5, 80, {
            let mut f = ui.begin(Canvas::new(&mut empty_px, UW, UH, UW, 1), 1000);
            draw_complex_ui(&mut f, &mut cst);
            f.end();
        });
        assert_eq!(ui.nodes.len(), 93, "complex UI null node count mismatch");
        let metric = format!("{:7.0} fps ({} nodes)", 1e6 / us, ui.nodes.len());
        print_row("Complex UI frame (1440x900, px=NULL)", us, &metric);
    }

    {
        let mut tv_scr = 0i32;
        let us = run_bench!(5, 100, {
            let mut f = ui.begin(Canvas::new(&mut empty_px, UW, UH, UW, 1), 1000);
            f.col("tv_root", 0, 0, 8, 8, |f| {
                f.text_view("tv16", doc16.as_str(), 400, &mut tv_scr);
            });
            f.end();
        });
        let metric = format!("{:7.0} fps", 1e6 / us);
        print_row("kbit_text_view (16KB doc, px=NULL)", us, &metric);

        let mut ta_scr = 0i32;
        let ta_opts = TextAreaOpts {
            word_wrap: true,
            ..TextAreaOpts::default()
        };
        let us = run_bench!(5, 80, {
            let mut f = ui.begin(Canvas::new(&mut empty_px, UW, UH, UW, 1), 1000);
            f.col("ta_root", 0, 0, 8, 8, |f| {
                f.text_area("ta16", &mut ta16, ta16_cap, 400, &mut ta_scr, &ta_opts);
            });
            f.end();
        });
        let metric = format!("{:7.0} fps", 1e6 / us);
        print_row("kbit_text_area (16KB doc, px=NULL)", us, &metric);

        let us = run_bench!(5, 150, {
            let mut f = ui.begin(Canvas::new(&mut empty_px, UW, UH, UW, 1), 1000);
            draw_dense_buttons(&mut f, 300);
            f.end();
        });
        assert_eq!(ui.nodes.len(), 331, "300x button node count mismatch");
        let metric = format!("{:7.0} fps ({} nodes)", 1e6 / us, ui.nodes.len());
        print_row("300x kbit_button (px=NULL)", us, &metric);
    }

    {
        let mut f = ui.begin(Canvas::new(&mut empty_px, UW, UH, UW, 1), 1000);
        draw_complex_ui(&mut f, &mut cst);
        f.end();
    }
    let complex_nodes = ui.nodes.len();
    assert_eq!(complex_nodes, 93);

    let mut issues: Vec<LintIssue> = Vec::with_capacity(32);
    {
        let mut mx = 100i32;
        let mut my = 100i32;
        let us = run_bench!(50, 5000, {
            mx = (mx + 37) % UW;
            my = (my + 23) % UH;
            sink = sink.wrapping_add(ui.mouse_move(mx, my) as u64);
        });
        let metric = format!("{complex_nodes} nodes");
        print_row("kbit_ui_mouse_move (complex UI)", us, &metric);

        let us = run_bench!(10, 100, {
            sink = sink.wrapping_add(test_harness::lint_into(&ui, &mut issues, 32) as u64);
        });
        let metric = format!("{complex_nodes} nodes");
        print_row("kbit_test_lint (complex UI)", us, &metric);
    }

    {
        let mut f = ui.begin(Canvas::new(&mut empty_px, UW, UH, UW, 1), 1000);
        draw_dense_buttons(&mut f, 305);
        f.end();
    }
    let dense_nodes = ui.nodes.len();
    assert_eq!(dense_nodes, 337, "dense 305 button node count mismatch");

    {
        let mut mx = 50i32;
        let mut my = 50i32;
        let us = run_bench!(50, 2000, {
            mx = (mx + 37) % UW;
            my = (my + 23) % UH;
            sink = sink.wrapping_add(ui.mouse_move(mx, my) as u64);
        });
        let metric = format!("{dense_nodes} nodes");
        print_row("kbit_ui_mouse_move (dense UI)", us, &metric);

        let last_id = ui.nodes[dense_nodes - 1].id;
        let last_id_str = last_id.as_str();
        let us = run_bench!(50, 5000, {
            let n = ui.find_node(black_box(last_id_str));
            sink = sink.wrapping_add(n.is_some() as u64);
        });
        let metric = format!("{dense_nodes} nodes (worst-case)");
        print_row("kbit_ui_find_node (dense UI)", us, &metric);

        let us = run_bench!(3, 15, {
            sink = sink.wrapping_add(test_harness::lint_into(&ui, &mut issues, 32) as u64);
        });
        let metric = format!("{dense_nodes} nodes");
        print_row("kbit_test_lint (dense UI)", us, &metric);
    }

    println!("[4. PNG & TOML]");
    {
        const PW: i32 = 800;
        const PH: i32 = 600;
        let png_px = make_img_buf(PW, PH, ImgFmt::Xrgb8888, 0x9999);
        let png_path = PathBuf::from(format!("/tmp/kbit_bench_rs_{}.png", std::process::id()));
        let us = run_bench!(1, 3, {
            sink = sink.wrapping_add(test_harness::png_write(&png_path, &png_px, PW, PH, PW) as u64);
        });
        let _ = std::fs::remove_file(&png_path);
        let raw_mib = ((1 + PW * 3) * PH) as f64 / (1024.0 * 1024.0);
        let metric = format!("{:7.1} MiB/s | {:6.1} fps", raw_mib / (us * 1e-6), 1e6 / us);
        print_row("kbit_png_write (800x600)", us, &metric);
    }

    {
        let (toml_doc, toml_keys) = make_toml_doc();
        assert_eq!(toml_doc.len(), 112_745, "TOML doc length mismatch");
        assert_eq!(toml_keys, 1250, "TOML key count mismatch");
        let mut acc = 0u64;
        let us = run_bench!(10, 50, {
            toml::parse_str(black_box(toml_doc.as_str()), |sec, key, val| {
                acc = acc.wrapping_add(
                    sec.as_bytes().first().copied().unwrap_or(0) as u64
                        + key.as_bytes().first().copied().unwrap_or(0) as u64
                        + val.as_bytes().first().copied().unwrap_or(0) as u64,
                );
            });
        });
        sink ^= acc;
        let mbps = ((toml_doc.len() as f64) / (1024.0 * 1024.0)) / (us * 1e-6);
        let metric = format!(
            "{mbps:7.1} MiB/s ({:.1}KB, {toml_keys} keys)",
            (toml_doc.len() as f64) / 1024.0
        );
        print_row("kbit_toml_parse_str", us, &metric);
    }

    println!("================================================================================");
    println!("sink=0x{:x}", black_box(sink));
    if let Some(hwm) = read_vm_hwm_kib() {
        println!("peak_rss_kib={hwm}");
    }
}
