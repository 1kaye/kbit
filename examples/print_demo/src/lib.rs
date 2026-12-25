#![forbid(unsafe_code)]

use kbit_core::draw;
use kbit_core::print::{
    AlignPreset, ColorMode, DuplexMode, Orientation, PagePlacement, PaperSize, PrintJob,
    PrintOptions, PrintQuality, PrinterInfo, PrinterOption, compose_image_pdf,
    validate_page_ranges,
};
use kbit_core::{
    BtnStyle, Image, ImgFmt, Rect, ScrollAreaState, ScrollState, SmallStr, UiFrame, kfmt,
};

pub const PAT_W: usize = 240;
pub const PAT_H: usize = 180;
pub const EXPORT_PDF_PATH: &str = "/tmp/print_demo_out.pdf";

const TABS: [&str; 2] = ["Layout & Print", "Queue & PPD"];
const QUALITY_LABELS: [&str; 3] = ["Draft", "Normal", "High"];
const PAPER_LABELS: [&str; 8] = [
    "A4", "A5", "A3", "Letter", "Legal", "4R (4x6)", "5R (5x7)", "F4",
];
const ORIENT_LABELS: [&str; 2] = ["Portrait", "Landscape"];
const COLOR_LABELS: [&str; 3] = ["Auto", "Color", "Mono"];
const SIDES_LABELS: [&str; 3] = ["One-Sided", "Long Edge", "Short Edge"];
const MEDIA_LABELS: [&str; 5] = ["Auto", "Plain", "Glossy", "Matte", "Heavy"];
const MEDIA_CUPS: [Option<&str>; 5] = [
    None,
    Some("stationery"),
    Some("photographic-glossy"),
    Some("photographic-matte"),
    Some("stationery-heavyweight"),
];

const NO_PRINTER_LABEL: &str = "(No printer / PDF export only)";
const MAX_PRINTER_CHOICES: usize = 32;
const MAX_PPD_CHOICES: usize = 64;
const DEFAULT_MARGIN_MM: f32 = 10.0;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AppAction {
    PrintNow,
    ExportPdf,
    RefreshPrinters,
    OpenInKprint,
    CancelJob(String),
    QueryPrinterOptions(String),
}

pub struct AppState {
    pub active_tab: usize,
    pub split_ratio: f32,
    pub queue_split: f32,
    pub snap_center: bool,
    pub cups_ready: bool,
    pub busy: bool,

    pub options: PrintOptions,
    pub placement: PagePlacement,
    pub drag_origin: Option<PagePlacement>,
    pub copies_i32: i32,
    pub printer_idx: usize,
    pub quality_idx: usize,
    pub paper_idx: usize,
    pub orient_idx: usize,
    pub color_idx: usize,
    pub sides_idx: usize,
    pub media_idx: usize,

    pub printers: Vec<PrinterInfo>,
    pub ppd_options: Vec<PrinterOption>,
    pub ppd_selected: Vec<usize>,
    pub jobs: Vec<PrintJob>,

    pub opts_scroll: ScrollAreaState,
    pub ppd_scroll: ScrollAreaState,
    pub job_scroll: ScrollState,
    pub open_dd: Option<u16>,

    pub status: SmallStr<128>,
    pub pending_action: Option<AppAction>,

    pat_0: Vec<u32>,
    pat_90: Vec<u32>,
    pat_180: Vec<u32>,
    pat_270: Vec<u32>,
}

impl Default for AppState {
    fn default() -> Self {
        Self::new()
    }
}

impl AppState {
    pub fn new() -> Self {
        let pat_0 = build_test_pattern(PAT_W, PAT_H);
        let pat_90 = rotate_cw_90(&pat_0, PAT_W, PAT_H);
        let pat_180 = rotate_cw_180(&pat_0, PAT_W, PAT_H);
        let pat_270 = rotate_cw_270(&pat_0, PAT_W, PAT_H);

        let options = PrintOptions::default();
        let (pw, ph) = options.paper.dimensions_mm(options.orientation);
        let placement = PagePlacement::from_fit(pw, ph, PAT_W as u32, PAT_H as u32, DEFAULT_MARGIN_MM);

        let mut status = SmallStr::new();
        status.set("Ready — drag image to reposition, scroll to zoom, or export PDF");

        Self {
            active_tab: 0,
            split_ratio: 0.52,
            queue_split: 0.50,
            snap_center: true,
            cups_ready: false,
            busy: false,
            options,
            placement,
            drag_origin: None,
            copies_i32: 1,
            printer_idx: 0,
            quality_idx: 1,
            paper_idx: 0,
            orient_idx: 0,
            color_idx: 0,
            sides_idx: 0,
            media_idx: 0,
            printers: Vec::new(),
            ppd_options: Vec::new(),
            ppd_selected: Vec::new(),
            jobs: Vec::new(),
            opts_scroll: ScrollAreaState::default(),
            ppd_scroll: ScrollAreaState::default(),
            job_scroll: ScrollState::default(),
            open_dd: None,
            status,
            pending_action: None,
            pat_0,
            pat_90,
            pat_180,
            pat_270,
        }
    }

    pub fn set_status(&mut self, msg: &str) {
        self.status.set(msg);
    }

    pub fn take_action(&mut self) -> Option<AppAction> {
        self.pending_action.take()
    }

    pub fn paper_dimensions_mm(&self) -> (f32, f32) {
        self.options.paper.dimensions_mm(self.options.orientation)
    }

    pub fn pattern_image(&self) -> Image<'_> {
        Image::new(&self.pat_0, PAT_W as i32, PAT_H as i32, PAT_W as i32, ImgFmt::Xrgb8888)
    }

    pub fn preview_image(&self) -> Image<'_> {
        match self.placement.normalized_rotation() {
            90 => Image::new(&self.pat_90, PAT_H as i32, PAT_W as i32, PAT_H as i32, ImgFmt::Xrgb8888),
            180 => Image::new(&self.pat_180, PAT_W as i32, PAT_H as i32, PAT_W as i32, ImgFmt::Xrgb8888),
            270 => Image::new(&self.pat_270, PAT_H as i32, PAT_W as i32, PAT_H as i32, ImgFmt::Xrgb8888),
            _ => self.pattern_image(),
        }
    }

    pub fn compose_pdf(&self) -> Vec<u8> {
        let (pw, ph) = self.paper_dimensions_mm();
        compose_image_pdf(pw, ph, self.placement, &self.pattern_image())
    }

    pub fn apply_preset(&mut self, preset: AlignPreset) {
        let (pw, ph) = self.paper_dimensions_mm();
        self.placement
            .apply_preset(preset, pw, ph, PAT_W as u32, PAT_H as u32);
        self.drag_origin = None;
    }

    pub fn rotate_cw(&mut self) {
        let (pw, ph) = self.paper_dimensions_mm();
        self.placement.rotate_cw();
        self.placement.clamp_to_page(pw, ph);
        self.drag_origin = None;
    }

    pub fn reset_layout(&mut self) {
        let (pw, ph) = self.paper_dimensions_mm();
        let margin = if self.options.borderless {
            0.0
        } else {
            DEFAULT_MARGIN_MM
        };
        self.placement = PagePlacement::from_fit(pw, ph, PAT_W as u32, PAT_H as u32, margin);
        self.drag_origin = None;
    }

    pub fn refit_for_paper(&mut self) {
        let rot = self.placement.normalized_rotation();
        let margin = if self.options.borderless {
            0.0
        } else {
            DEFAULT_MARGIN_MM
        };
        let (pw, ph) = self.paper_dimensions_mm();
        self.placement.margin_mm = margin;
        self.placement.rotation_deg = rot;
        self.placement
            .apply_preset(AlignPreset::Fit, pw, ph, PAT_W as u32, PAT_H as u32);
        self.drag_origin = None;
    }

    pub fn set_printers(&mut self, printers: Vec<PrinterInfo>) {
        let prev_name = self.options.printer.clone();
        self.printers = printers;
        if self.printers.is_empty() {
            self.printer_idx = 0;
            self.options.printer.clear();
            self.ppd_options.clear();
            self.ppd_selected.clear();
            self.options.extra_opts.clear();
            return;
        }
        let found = if !prev_name.is_empty() {
            self.printers.iter().position(|p| p.name == prev_name)
        } else {
            None
        };
        let idx = found
            .or_else(|| self.printers.iter().position(|p| p.is_default))
            .unwrap_or(0);
        self.printer_idx = idx;
        self.options.printer.clear();
        self.options.printer.push_str(&self.printers[idx].name);
    }

    pub fn set_ppd_options(&mut self, opts: Vec<PrinterOption>) {
        self.ppd_selected.clear();
        self.ppd_selected.reserve(opts.len());
        for opt in &opts {
            let def_idx = opt
                .choices
                .iter()
                .position(|c| c == &opt.default_val)
                .unwrap_or(0);
            self.ppd_selected.push(def_idx);
        }
        self.ppd_options = opts;
        self.sync_extra_opts();
    }

    pub fn set_jobs(&mut self, jobs: Vec<PrintJob>) {
        self.jobs = jobs;
        if self.jobs.is_empty() {
            self.job_scroll.selected_idx = 0;
        } else if self.job_scroll.selected_idx >= self.jobs.len() {
            self.job_scroll.selected_idx = self.jobs.len() - 1;
        }
    }

    pub fn sync_extra_opts(&mut self) {
        self.options.extra_opts.clear();
        for (opt, &sel) in self.ppd_options.iter().zip(self.ppd_selected.iter()) {
            if let Some(val) = opt.choices.get(sel)
                && val != &opt.default_val
            {
                self.options
                    .extra_opts
                    .push((opt.key.clone(), val.clone()));
            }
        }
    }

    fn selected_printer_name(&self) -> Option<&str> {
        self.printers
            .get(self.printer_idx)
            .map(|p| p.name.as_str())
    }
}

fn build_test_pattern(w: usize, h: usize) -> Vec<u32> {
    let mut px = vec![0xFFF4_F6F9u32; w * h];
    let bars: [u32; 8] = [
        0xFF06_B6D4,
        0xFFEC_4899,
        0xFFFA_CC15,
        0xFF18_181B,
        0xFFEF_4444,
        0xFF22_C55E,
        0xFF3B_82F6,
        0xFF94_A3B8,
    ];

    for y in 0..h {
        for x in 0..w {
            let mut col = 0xFFF4_F6F9u32;

            if x % 15 == 0 || y % 15 == 0 {
                col = 0xFFD8_E0EA;
            }
            if x % 60 == 0 || y % 60 == 0 {
                col = 0xFF9A_A8BC;
            }

            if (14..42).contains(&y) && x >= 14 && x < w - 14 {
                let idx = (((x - 14) * bars.len()) / (w - 28)).min(bars.len() - 1);
                col = bars[idx];
            }

            if (h - 38..h - 16).contains(&y) && x >= 14 && x < w - 14 {
                let t = ((x - 14) * 255) / (w - 29).max(1);
                let g = (255 - t) as u32;
                let r = t as u32;
                let b = if y < h - 27 { 220 } else { g };
                col = 0xFF00_0000 | (r << 16) | (g << 8) | b;
            }

            let dx = x as i32 - (w as i32 / 2);
            let dy = y as i32 - (h as i32 / 2);
            let dist2 = dx * dx + dy * dy;
            if (dist2 - 34 * 34).abs() < 80 || (dist2 - 18 * 18).abs() < 45 {
                col = 0xFF1E_293B;
            }
            if (dx.abs() <= 1 && dy.abs() <= 42) || (dy.abs() <= 1 && dx.abs() <= 42) {
                col = 0xFF3B_82F6;
            }
            if dist2 <= 25 {
                col = 0xFFEF_4444;
            }

            let in_tl = (x < 12 && y < 3) || (x < 3 && y < 12);
            let in_tr = (x >= w - 12 && y < 3) || (x >= w - 3 && y < 12);
            let in_bl = (x < 12 && y >= h - 3) || (x < 3 && y >= h - 12);
            let in_br = (x >= w - 12 && y >= h - 3) || (x >= w - 3 && y >= h - 12);
            if in_tl {
                col = 0xFFEF_4444;
            } else if in_tr {
                col = 0xFF22_C55E;
            } else if in_bl {
                col = 0xFF3B_82F6;
            } else if in_br {
                col = 0xFFF5_9E0B;
            } else if x < 2 || y < 2 || x >= w - 2 || y >= h - 2 {
                col = 0xFF1E_293B;
            }

            px[y * w + x] = col;
        }
    }
    px
}

fn rotate_cw_90(src: &[u32], w: usize, h: usize) -> Vec<u32> {
    let mut dst = vec![0u32; w * h];
    for ny in 0..w {
        for nx in 0..h {
            let sx = ny;
            let sy = h - 1 - nx;
            dst[ny * h + nx] = src[sy * w + sx];
        }
    }
    dst
}

fn rotate_cw_180(src: &[u32], w: usize, h: usize) -> Vec<u32> {
    let mut dst = vec![0u32; w * h];
    for ny in 0..h {
        for nx in 0..w {
            dst[ny * w + nx] = src[(h - 1 - ny) * w + (w - 1 - nx)];
        }
    }
    dst
}

fn rotate_cw_270(src: &[u32], w: usize, h: usize) -> Vec<u32> {
    let mut dst = vec![0u32; w * h];
    for ny in 0..w {
        for nx in 0..h {
            let sx = w - 1 - ny;
            let sy = nx;
            dst[ny * h + nx] = src[sy * w + sx];
        }
    }
    dst
}

fn draw_dashed_rect(c: &mut kbit_core::Canvas<'_>, r: Rect, rgb: u32, sc: i32) {
    if r.w <= 2 * sc || r.h <= 2 * sc {
        return;
    }
    let dash = (6 * sc).max(2);
    let step = dash * 2;
    let mut x = r.x;
    while x < r.x + r.w {
        let len = dash.min(r.x + r.w - x);
        draw::hline(c, x, r.y, len, rgb, sc);
        draw::hline(c, x, r.y + r.h - sc, len, rgb, sc);
        x += step;
    }
    let mut y = r.y;
    while y < r.y + r.h {
        let len = dash.min(r.y + r.h - y);
        draw::vline(c, r.x, y, len, rgb, sc);
        draw::vline(c, r.x + r.w - sc, y, len, rgb, sc);
        y += step;
    }
}

pub fn draw_app(frame: &mut UiFrame<'_, '_>, app: &mut AppState) {
    let theme = frame.theme;

    frame.topbar("tb", 38, |f| {
        f.label("app_title", "print_demo", theme.accent);
        f.spacer(8);
        f.tabs("main_tabs", &TABS, &mut app.active_tab);

        let badge_txt = if app.busy {
            kfmt!("CUPS Busy...")
        } else if !app.printers.is_empty() {
            kfmt!("CUPS: {} printer(s)", app.printers.len())
        } else if app.cups_ready {
            kfmt!("CUPS: No printers")
        } else {
            kfmt!("PDF Export Mode")
        };
        let (bfg, bbg, bbdr) = if app.busy {
            (theme.amber, theme.amber_bg, theme.amber)
        } else if !app.printers.is_empty() {
            (theme.green, theme.green_bg, theme.green)
        } else {
            (theme.text_sec, theme.pill_bg, theme.pill_bdr)
        };
        if f.right_badge("cups_badge", badge_txt.as_str(), bfg, bbg, bbdr, true) {
            app.pending_action = Some(AppAction::RefreshPrinters);
        }
    });

    frame.body("body", 26, 8, 8, |f| {
        if app.active_tab == 0 {
            draw_tab_layout_print(f, app);
        } else {
            draw_tab_queue_ppd(f, app);
        }
    });

    frame.statusbar("sb", 26, |f| {
        f.label("sb_status", app.status.as_str(), theme.text_sec);
        let (pw, ph) = app.paper_dimensions_mm();
        let summary = kfmt!(
            "{} {:.0}x{:.0}mm | {}x {} | rot {}°",
            app.options.paper.label(),
            pw,
            ph,
            app.options.copies,
            app.options.quality.label(),
            app.placement.normalized_rotation()
        );
        let tail_w = f.measure_badge_w(summary.as_str()) + 8;
        f.right(tail_w, |f| {
            f.label("sb_summary", summary.as_str(), theme.text_dim);
        });
    });

    frame.toast_draw();
}

fn draw_tab_layout_print(frame: &mut UiFrame<'_, '_>, app: &mut AppState) {
    app.split_ratio = frame
        .split_drag("main_split", false, app.split_ratio, 0.42, 0.68, 10, |f, pane| {
            if pane == 0 {
                draw_canvas_pane(f, app);
            } else {
                draw_options_pane(f, app);
            }
        })
        .ratio;
}

fn draw_canvas_pane(frame: &mut UiFrame<'_, '_>, app: &mut AppState) {
    let sc = frame.scale();
    let theme = frame.theme;

    frame.panel("preview_panel", 0, 0, 8, 6, |f| {
        f.row("align_bar", 28, 6, |f| {
            if f.button("btn_fit", "Fit", BtnStyle::Normal) {
                app.apply_preset(AlignPreset::Fit);
                app.set_status("Applied Fit preset");
            }
            if f.button("btn_fill", "Fill", BtnStyle::Normal) {
                app.apply_preset(AlignPreset::Fill);
                app.set_status("Applied Fill preset");
            }
            if f.button("btn_center", "Center", BtnStyle::Normal) {
                app.apply_preset(AlignPreset::Center);
                app.set_status("Centered image on page");
            }
            if f.button("btn_rot", "Rot 90°", BtnStyle::Normal) {
                app.rotate_cw();
                let mut msg = SmallStr::<128>::new();
                let txt = kfmt!("Rotated image to {}°", app.placement.normalized_rotation());
                msg.set(txt.as_str());
                app.status = msg;
            }
            if f.button("btn_reset", "Reset", BtnStyle::Ghost) {
                app.reset_layout();
                app.set_status("Reset placement to Fit");
            }
            f.spacer(4);
            f.checkbox("chk_snap", "Snap", &mut app.snap_center);
        });

        f.canvas("page_canvas", 0, 0, |f, cs| {
            let (paper_w, paper_h) = app.paper_dimensions_mm();
            let pad = 22 * sc;
            let page_rect = PagePlacement::page_rect_in_canvas(cs.rect, paper_w, paper_h, pad);

            if cs.clicked {
                app.drag_origin = Some(app.placement);
            }
            if cs.dragging {
                if let Some(origin) = app.drag_origin {
                    if cs.drag_dx != 0 || cs.drag_dy != 0 {
                        let mut next = origin;
                        next.drag_by_screen_px(
                            cs.drag_dx,
                            cs.drag_dy,
                            page_rect,
                            paper_w,
                            paper_h,
                            app.snap_center,
                        );
                        app.placement = next;
                    } else {
                        app.placement = origin;
                    }
                }
            } else {
                app.drag_origin = None;
            }
            if cs.scroll_y != 0.0 {
                let steps = (-cs.scroll_y as f32).clamp(-6.0, 6.0);
                let factor = 1.10_f32.powf(steps);
                app.placement.zoom_around_center(factor, paper_w, paper_h);
                if cs.dragging {
                    app.drag_origin = None;
                }
            }
            if cs.double_clicked {
                app.apply_preset(AlignPreset::Center);
                app.set_status("Centered image on page (double-click)");
            }

            let img_rect = app.placement.placement_to_screen(page_rect, paper_w, paper_h);
            let preview_img = app.preview_image();
            let margin_mm = if app.options.borderless {
                0.0
            } else {
                app.placement.margin_mm
            };
            let cx_err = (app.placement.x_mm - (paper_w - app.placement.w_mm) * 0.5).abs();
            let cy_err = (app.placement.y_mm - (paper_h - app.placement.h_mm) * 0.5).abs();
            let snapped_x = app.snap_center && cx_err <= 0.5;
            let snapped_y = app.snap_center && cy_err <= 0.5;

            let hud_top = kfmt!(
                "{} {} ({:.0}x{:.0}mm)  pos=({:.1},{:.1})  size={:.1}x{:.1}mm",
                app.options.paper.label(),
                app.options.orientation.label(),
                paper_w,
                paper_h,
                app.placement.x_mm,
                app.placement.y_mm,
                app.placement.w_mm,
                app.placement.h_mm
            );

            f.with_canvas(|c| {
                draw::rect(c, cs.rect, theme.sub_bg);
                draw::rect_outline(c, cs.rect, theme.hairline, sc);

                if !page_rect.is_empty() {
                    let shadow = Rect::new(
                        page_rect.x + 4 * sc,
                        page_rect.y + 4 * sc,
                        page_rect.w,
                        page_rect.h,
                    );
                    draw::rect(c, shadow, 0x09090D);
                    draw::rect(c, page_rect, 0xFFFFFF);

                    let prev = c.clip(page_rect);
                    if !img_rect.is_empty() {
                        draw::image_scaled(c, img_rect, &preview_img, true, 255);
                        let img_bdr = if cs.dragging {
                            theme.accent
                        } else {
                            0x475569
                        };
                        draw::rect_outline(c, img_rect, img_bdr, sc);
                    }

                    if margin_mm > 0.0 {
                        let mx = ((margin_mm / paper_w) * page_rect.w as f32).round() as i32;
                        let my = ((margin_mm / paper_h) * page_rect.h as f32).round() as i32;
                        let mrect = Rect::new(
                            page_rect.x + mx,
                            page_rect.y + my,
                            (page_rect.w - mx * 2).max(0),
                            (page_rect.h - my * 2).max(0),
                        );
                        draw_dashed_rect(c, mrect, 0x93C5FD, sc);
                    }

                    if snapped_x {
                        let mid_x = page_rect.x + page_rect.w / 2;
                        draw::vline(c, mid_x, page_rect.y, 10 * sc, theme.accent, sc);
                        draw::vline(
                            c,
                            mid_x,
                            page_rect.y + page_rect.h - 10 * sc,
                            10 * sc,
                            theme.accent,
                            sc,
                        );
                    }
                    if snapped_y {
                        let mid_y = page_rect.y + page_rect.h / 2;
                        draw::hline(c, page_rect.x, mid_y, 10 * sc, theme.accent, sc);
                        draw::hline(
                            c,
                            page_rect.x + page_rect.w - 10 * sc,
                            mid_y,
                            10 * sc,
                            theme.accent,
                            sc,
                        );
                    }
                    c.unclip(prev);

                    draw::rect_outline(c, page_rect, 0x94A3B8, sc);
                }

                let text_w = (cs.rect.w - 16 * sc).max(0);
                draw::text_clipped(
                    c,
                    cs.rect.x + 8 * sc,
                    cs.rect.y + 4 * sc,
                    text_w,
                    hud_top.as_str(),
                    theme.text_sec,
                );
                if cs.rect.h > 44 * sc {
                    draw::text_clipped(
                        c,
                        cs.rect.x + 8 * sc,
                        cs.rect.y + cs.rect.h - 16 * sc,
                        text_w,
                        "Drag: move | Scroll: zoom | Double-click: center",
                        theme.text_dim,
                    );
                }
            });
        });
    });
}

fn draw_options_pane(frame: &mut UiFrame<'_, '_>, app: &mut AppState) {
    let theme = frame.theme;
    let ranges_ok = validate_page_ranges(&app.options.page_ranges).is_ok();

    frame.panel("opts_panel", 0, 0, 10, 6, |f| {
        f.label("opts_hdr", "PRINT OPTIONS (CUPS & PDF)", theme.text_sec);
        f.divider();

        let sa_h = (f.remaining_h() - 74).max(80);
        let mut need_refit = false;
        f.scroll_area("opts_scroll", &mut app.opts_scroll, 0, sa_h, 0, 0, |f| {
            let mut p_buf: [&str; MAX_PRINTER_CHOICES] = [""; MAX_PRINTER_CHOICES];
            let p_cnt = if app.printers.is_empty() {
                p_buf[0] = NO_PRINTER_LABEL;
                1
            } else {
                let n = app.printers.len().min(MAX_PRINTER_CHOICES);
                for (i, p) in app.printers.iter().take(n).enumerate() {
                    p_buf[i] = p.name.as_str();
                }
                n
            };
            let run_dd = |f: &mut UiFrame<'_, '_>,
                              slot: u16,
                              id: &str,
                              label: &str,
                              opts: &[&str],
                              idx: &mut usize,
                              open_dd: &mut Option<u16>|
             -> bool {
                let mut open = *open_dd == Some(slot);
                let changed = f.dropdown(id, label, opts, idx, &mut open);
                if open {
                    *open_dd = Some(slot);
                } else if *open_dd == Some(slot) {
                    *open_dd = None;
                }
                changed
            };

            if run_dd(
                f,
                1,
                "sel_printer",
                "Printer",
                &p_buf[..p_cnt],
                &mut app.printer_idx,
                &mut app.open_dd,
            ) && let Some(p) = app.printers.get(app.printer_idx)
            {
                app.options.printer.clear();
                app.options.printer.push_str(&p.name);
                app.pending_action = Some(AppAction::QueryPrinterOptions(p.name.clone()));
            }
            f.spacer(5);

            if f.stepper_i("stp_copies", "Copies", &mut app.copies_i32, 1, 99, 1) {
                app.options.copies = app.copies_i32.clamp(1, 99) as u32;
            }
            f.spacer(5);

            if run_dd(
                f,
                2,
                "sel_quality",
                "Quality",
                &QUALITY_LABELS,
                &mut app.quality_idx,
                &mut app.open_dd,
            ) {
                app.options.quality = PrintQuality::ALL[app.quality_idx.min(2)];
            }
            f.spacer(5);

            if run_dd(
                f,
                3,
                "sel_paper",
                "Paper",
                &PAPER_LABELS,
                &mut app.paper_idx,
                &mut app.open_dd,
            ) {
                app.options.paper = PaperSize::ALL_PRESETS[app.paper_idx.min(7)];
                need_refit = true;
            }
            f.spacer(5);

            if run_dd(
                f,
                4,
                "sel_orient",
                "Orient",
                &ORIENT_LABELS,
                &mut app.orient_idx,
                &mut app.open_dd,
            ) {
                app.options.orientation = Orientation::ALL[app.orient_idx.min(1)];
                need_refit = true;
            }
            f.spacer(5);

            if run_dd(
                f,
                5,
                "sel_color",
                "Color",
                &COLOR_LABELS,
                &mut app.color_idx,
                &mut app.open_dd,
            ) {
                app.options.color_mode = ColorMode::ALL[app.color_idx.min(2)];
            }
            f.spacer(5);

            if run_dd(
                f,
                6,
                "sel_sides",
                "Sides",
                &SIDES_LABELS,
                &mut app.sides_idx,
                &mut app.open_dd,
            ) {
                app.options.sides = DuplexMode::ALL[app.sides_idx.min(2)];
            }
            f.spacer(5);

            if run_dd(
                f,
                7,
                "sel_media",
                "Media",
                &MEDIA_LABELS,
                &mut app.media_idx,
                &mut app.open_dd,
            ) {
                app.options.media_type = MEDIA_CUPS[app.media_idx.min(4)].map(str::to_string);
            }
            f.spacer(5);

            f.form_row("row_pages", "Pages", 76, |f| {
                let _ = f.text_input(
                    "inp_pages",
                    &mut app.options.page_ranges,
                    64,
                    Some("All (e.g. 1 or 1-3)"),
                    0,
                );
            });
            if !ranges_ok {
                f.label("lbl_pages_err", "Invalid range (use e.g. 1,3-5)", theme.red);
            }
            f.spacer(5);

            f.row("flags_row", 24, 12, |f| {
                f.checkbox("chk_fit", "Fit page", &mut app.options.fit_to_page);
                if f.checkbox("chk_borderless", "Borderless", &mut app.options.borderless) {
                    app.placement.margin_mm = if app.options.borderless {
                        0.0
                    } else {
                        DEFAULT_MARGIN_MM
                    };
                }
                f.checkbox("chk_collate", "Collate", &mut app.options.collate);
            });
        });
        if need_refit {
            app.refit_for_paper();
        }

        f.divider();

        f.row("act_row_1", 28, 6, |f| {
            let can_print = !app.printers.is_empty() && ranges_ok && !app.busy;
            let print_style = if can_print {
                BtnStyle::Primary
            } else {
                BtnStyle::Disabled
            };
            if f.button("btn_print", "Print Now", print_style) && can_print {
                app.pending_action = Some(AppAction::PrintNow);
            }
            if f.button("btn_export_pdf", "Export PDF", BtnStyle::Normal) {
                app.pending_action = Some(AppAction::ExportPdf);
            }
        });

        f.row("act_row_2", 28, 6, |f| {
            if f.button("btn_open_kprint", "Open in kprint", BtnStyle::Normal) {
                app.pending_action = Some(AppAction::OpenInKprint);
            }
            if f.button("btn_refresh", "Refresh CUPS", BtnStyle::Ghost) {
                app.pending_action = Some(AppAction::RefreshPrinters);
            }
        });
    });
}

fn draw_tab_queue_ppd(frame: &mut UiFrame<'_, '_>, app: &mut AppState) {
    app.queue_split = frame
        .split_drag("queue_split", false, app.queue_split, 0.36, 0.64, 10, |f, pane| {
            if pane == 0 {
                draw_ppd_pane(f, app);
            } else {
                draw_queue_pane(f, app);
            }
        })
        .ratio;
}

fn ppd_choice_window<'a>(
    choices: &'a [String],
    selected: usize,
    buf: &mut [&'a str; MAX_PPD_CHOICES],
) -> (usize, usize, usize) {
    let total = choices.len();
    if total == 0 {
        return (0, 0, 0);
    }
    let cur = selected.min(total - 1);
    if total <= MAX_PPD_CHOICES {
        for (j, ch) in choices.iter().enumerate() {
            buf[j] = ch.as_str();
        }
        (total, 0, cur)
    } else {
        let half = MAX_PPD_CHOICES / 2;
        let start = (cur + (total - half)) % total;
        for (j, slot) in buf.iter_mut().enumerate() {
            *slot = choices[(start + j) % total].as_str();
        }
        (MAX_PPD_CHOICES, start, half)
    }
}

fn contiguous_int_range(choices: &[String]) -> Option<(i32, i32)> {
    if choices.len() <= 16 {
        return None;
    }
    let first = choices.first()?.parse::<i32>().ok()?;
    let last = choices.last()?.parse::<i32>().ok()?;
    if last <= first || (last - first) as usize + 1 != choices.len() {
        return None;
    }
    for (idx, s) in choices.iter().enumerate() {
        if s.parse::<i32>().ok()? != first + idx as i32 {
            return None;
        }
    }
    Some((first, last))
}

fn draw_ppd_pane(frame: &mut UiFrame<'_, '_>, app: &mut AppState) {
    let theme = frame.theme;

    frame.panel("ppd_panel", 0, 0, 10, 6, |f| {
        f.row("ppd_hdr_row", 28, 8, |f| {
            let hdr = if let Some(name) = app.selected_printer_name() {
                kfmt!("PPD OPTIONS ({name})")
            } else {
                kfmt!("PPD OPTIONS (no printer)")
            };
            f.label("ppd_hdr", hdr.as_str(), theme.text_sec);
            let reload_style = if app.selected_printer_name().is_some() && !app.busy {
                BtnStyle::Normal
            } else {
                BtnStyle::Disabled
            };
            if f.right_button("btn_reload_ppd", "Reload PPD", reload_style)
                && let Some(name) = app.selected_printer_name()
            {
                app.pending_action = Some(AppAction::QueryPrinterOptions(name.to_string()));
            }
        });
        f.divider();

        if app.ppd_options.is_empty() {
            f.label(
                "ppd_empty",
                "No PPD options discovered. Select a CUPS printer or click Refresh.",
                theme.text_dim,
            );
        } else {
            let mut changed = false;
            let opt_count = app.ppd_options.len().min(app.ppd_selected.len());
            f.scroll_area("ppd_scroll", &mut app.ppd_scroll, 0, 0, 0, 0, |f| {
                let mut choice_buf: [&str; MAX_PPD_CHOICES] = [""; MAX_PPD_CHOICES];
                for i in 0..opt_count {
                    let opt = &app.ppd_options[i];
                    let total = opt.choices.len();
                    if total == 0 {
                        continue;
                    }
                    let cur = app.ppd_selected[i].min(total - 1);
                    app.ppd_selected[i] = cur;
                    let sid = kfmt!("ppd_opt_{i}");
                    if let Some((min_v, max_v)) = contiguous_int_range(&opt.choices) {
                        let mut v = min_v + cur as i32;
                        if f.stepper_i(sid.as_str(), opt.label.as_str(), &mut v, min_v, max_v, 1) {
                            app.ppd_selected[i] = (v - min_v) as usize;
                            changed = true;
                        }
                    } else if total <= 16 {
                        for (j, ch) in opt.choices.iter().enumerate() {
                            choice_buf[j] = ch.as_str();
                        }
                        let slot = 100u16 + i as u16;
                        let mut open = app.open_dd == Some(slot);
                        let mut idx = cur;
                        if f.dropdown(sid.as_str(), opt.label.as_str(), &choice_buf[..total], &mut idx, &mut open) {
                            app.ppd_selected[i] = idx;
                            changed = true;
                        }
                        if open {
                            app.open_dd = Some(slot);
                        } else if app.open_dd == Some(slot) {
                            app.open_dd = None;
                        }
                    } else {
                        let (n, start, mut local_idx) =
                            ppd_choice_window(&opt.choices, cur, &mut choice_buf);
                        if f.select(
                            sid.as_str(),
                            opt.label.as_str(),
                            &choice_buf[..n],
                            &mut local_idx,
                        ) {
                            app.ppd_selected[i] = (start + local_idx) % total;
                            changed = true;
                        }
                    }
                    f.spacer(5);
                }
            });
            if changed {
                app.sync_extra_opts();
            }
        }
    });
}

fn draw_queue_pane(frame: &mut UiFrame<'_, '_>, app: &mut AppState) {
    let theme = frame.theme;

    frame.panel("queue_panel", 0, 0, 10, 6, |f| {
        f.row("queue_hdr_row", 28, 6, |f| {
            let hdr = kfmt!("ACTIVE JOBS ({})", app.jobs.len());
            f.label("queue_hdr", hdr.as_str(), theme.text_sec);
            let cancel_w = f.measure_button_w("Cancel Job");
            let refresh_w = f.measure_button_w("Refresh");
            f.right(cancel_w + refresh_w + 6, |f| {
                if f.button("btn_refresh_jobs", "Refresh", BtnStyle::Normal) {
                    app.pending_action = Some(AppAction::RefreshPrinters);
                }
                let has_sel = app.job_scroll.selected_idx < app.jobs.len() && !app.busy;
                let cstyle = if has_sel {
                    BtnStyle::Danger
                } else {
                    BtnStyle::Disabled
                };
                if f.button("btn_cancel_job", "Cancel Job", cstyle)
                    && let Some(job) = app.jobs.get(app.job_scroll.selected_idx)
                {
                    app.pending_action = Some(AppAction::CancelJob(job.id.clone()));
                }
            });
        });
        f.divider();

        f.scroll_section("JOB ID    PRINTER         STATE      SIZE       TITLE");

        if app.jobs.is_empty() {
            f.label("jobs_empty", "Queue is empty (no active CUPS jobs).", theme.text_dim);
        }

        let job_count = app.jobs.len();
        f.scroll_list("job_list", &mut app.job_scroll, job_count, 28, 0, |f, idx, item| {
            if let Some(job) = app.jobs.get(idx) {
                let sz_kb = job.size_bytes.div_ceil(1024);
                let line = kfmt!(
                    "#{:<8} {:<15} {:<10} {:>5} KiB  {}",
                    job.id,
                    job.printer,
                    job.state,
                    sz_kb,
                    job.title
                );
                let fg = if item.selected {
                    theme.accent
                } else {
                    theme.text_pri
                };
                f.list_item_text(&item, line.as_str(), fg);
            }
        });
    });
}
