use kbit_core::print::{
    ColorMode, DuplexMode, Orientation, PaperSize, PrintJob, PrintQuality, PrinterInfo,
    PrinterOption, PrinterState,
};
use kbit_core::test_harness::TestHarness;
use print_demo::{AppAction, AppState, draw_app};
use std::path::PathBuf;

fn seed_mock_cups(app: &mut AppState) {
    app.cups_ready = true;
    app.set_printers(vec![
        PrinterInfo {
            name: "Canon_G3010".to_string(),
            state: PrinterState::Idle,
            is_default: true,
            info: "is idle. enabled".to_string(),
        },
        PrinterInfo {
            name: "PDF_Virtual".to_string(),
            state: PrinterState::Idle,
            is_default: false,
            info: "is idle. enabled".to_string(),
        },
    ]);
    app.set_ppd_options(vec![
        PrinterOption {
            key: "ColorModel".to_string(),
            label: "Color Model".to_string(),
            default_val: "RGB".to_string(),
            choices: vec!["RGB".to_string(), "Gray".to_string(), "CMYK".to_string()],
        },
        PrinterOption {
            key: "InputSlot".to_string(),
            label: "Media Source".to_string(),
            default_val: "Rear".to_string(),
            choices: vec!["Rear".to_string(), "Cassette".to_string()],
        },
    ]);
    app.set_jobs(vec![
        PrintJob {
            id: "Canon_G3010-42".to_string(),
            printer: "Canon_G3010".to_string(),
            title: "calibration_sheet.pdf".to_string(),
            state: "active".to_string(),
            size_bytes: 148_480,
        },
        PrintJob {
            id: "Canon_G3010-43".to_string(),
            printer: "Canon_G3010".to_string(),
            title: "invoice_2026.pdf".to_string(),
            state: "1st".to_string(),
            size_bytes: 64_512,
        },
    ]);
}

#[test]
fn print_demo_tabs_hidpi_interactions_and_pdf() {
    let mut t = TestHarness::new(1080, 700, 1).expect("harness init");
    let mut app = AppState::new();

    for tab in 0..2 {
        app.active_tab = tab;
        t.frame(|f| draw_app(f, &mut app));
        t.assert_clean();
    }

    seed_mock_cups(&mut app);

    for tab in 0..2 {
        app.active_tab = tab;
        t.frame(|f| draw_app(f, &mut app));
        t.assert_clean();
    }

    app.active_tab = 0;
    t.frame(|f| draw_app(f, &mut app));
    t.assert_clean();

    let (snap_path, cleanup) = match std::env::var("PRINT_DEMO_SNAP_PATH") {
        Ok(p) if !p.is_empty() => (PathBuf::from(p), false),
        _ => (
            PathBuf::from(format!("/tmp/print_demo_test_{}.png", std::process::id())),
            true,
        ),
    };
    assert!(t.write_png(&snap_path), "failed to write screenshot");
    let meta = std::fs::metadata(&snap_path).expect("screenshot metadata");
    assert!(meta.len() > 1000);
    if cleanup {
        std::fs::remove_file(&snap_path).expect("cleanup screenshot");
    }

    let orig_w = app.placement.w_mm;
    assert!(t.click("btn_fill", |f| draw_app(f, &mut app)));
    assert!(app.placement.w_mm > orig_w);

    assert!(t.click("btn_fit", |f| draw_app(f, &mut app)));
    assert!((app.placement.w_mm - orig_w).abs() < 0.2);

    assert!(t.click("btn_rot", |f| draw_app(f, &mut app)));
    assert_eq!(app.placement.normalized_rotation(), 90);
    assert!(t.click("btn_reset", |f| draw_app(f, &mut app)));
    assert_eq!(app.placement.normalized_rotation(), 0);

    let cv = t.find("page_canvas").expect("page_canvas").rect;
    let cx = cv.x + cv.w / 2;
    let cy = cv.y + cv.h / 2;
    app.snap_center = false;
    let x_before = app.placement.x_mm;
    let y_before = app.placement.y_mm;
    t.drag_xy(cx, cy, cx + 48, cy + 36, 6, |f| draw_app(f, &mut app));
    assert!(app.placement.x_mm > x_before + 1.0);
    assert!(app.placement.y_mm > y_before + 1.0);

    let w_before_zoom = app.placement.w_mm;
    assert!(t.scroll(Some("page_canvas"), -2.0, |f| draw_app(f, &mut app)));
    assert!(app.placement.w_mm > w_before_zoom + 1.0);

    assert!(t.dblclick("page_canvas", |f| draw_app(f, &mut app)));
    let (pw, ph) = app.paper_dimensions_mm();
    assert!((app.placement.x_mm - (pw - app.placement.w_mm) * 0.5).abs() < 0.5);
    assert!((app.placement.y_mm - (ph - app.placement.h_mm) * 0.5).abs() < 0.5);

    assert!(t.click("sel_quality", |f| draw_app(f, &mut app)));
    assert_eq!(app.options.quality, PrintQuality::High);

    assert!(t.click("sel_paper", |f| draw_app(f, &mut app)));
    assert_eq!(app.options.paper, PaperSize::A5);

    assert!(t.click("sel_orient", |f| draw_app(f, &mut app)));
    assert_eq!(app.options.orientation, Orientation::Landscape);

    assert!(t.click("sel_color", |f| draw_app(f, &mut app)));
    assert_eq!(app.options.color_mode, ColorMode::Color);

    assert!(t.click("sel_sides", |f| draw_app(f, &mut app)));
    assert_eq!(app.options.sides, DuplexMode::TwoSidedLongEdge);

    assert!(t.click("sel_media", |f| draw_app(f, &mut app)));
    assert_eq!(app.options.media_type.as_deref(), Some("stationery"));

    assert!(t.click("chk_fit", |f| draw_app(f, &mut app)));
    assert!(app.options.fit_to_page);
    assert!(t.click("chk_borderless", |f| draw_app(f, &mut app)));
    assert!(app.options.borderless);
    assert_eq!(app.placement.margin_mm, 0.0);
    assert!(t.click("chk_collate", |f| draw_app(f, &mut app)));
    assert!(!app.options.collate);

    let stp = t.find("stp_copies").expect("stp_copies").rect;
    t.click_xy(stp.x + stp.w - 6, stp.y + stp.h / 2, |f| {
        draw_app(f, &mut app);
    });
    assert_eq!(app.options.copies, 2);

    assert!(t.click("inp_pages", |f| draw_app(f, &mut app)));
    t.type_text("1-2", |f| draw_app(f, &mut app));
    assert_eq!(app.options.page_ranges, "1-2");
    assert!(app.options.validate().is_ok());

    assert!(t.click("btn_export_pdf", |f| draw_app(f, &mut app)));
    assert_eq!(app.take_action(), Some(AppAction::ExportPdf));

    assert!(t.click("btn_open_kprint", |f| draw_app(f, &mut app)));
    assert_eq!(app.take_action(), Some(AppAction::OpenInKprint));

    assert!(t.click("btn_print", |f| draw_app(f, &mut app)));
    assert_eq!(app.take_action(), Some(AppAction::PrintNow));

    assert!(t.click("main_tabs_1", |f| draw_app(f, &mut app)));
    assert_eq!(app.active_tab, 1);
    t.assert_clean();

    assert!(t.click("ppd_opt_0", |f| draw_app(f, &mut app)));
    assert_eq!(
        app.options.extra_opts,
        vec![("ColorModel".to_string(), "Gray".to_string())]
    );

    assert!(t.click("btn_cancel_job", |f| draw_app(f, &mut app)));
    assert_eq!(
        app.take_action(),
        Some(AppAction::CancelJob("Canon_G3010-42".to_string()))
    );

    let pdf = app.compose_pdf();
    assert!(pdf.starts_with(b"%PDF-1.4\n"), "missing PDF 1.4 header");
    assert!(
        pdf.windows(b"%%EOF".len()).any(|w| w == b"%%EOF"),
        "missing %%EOF trailer"
    );

    assert!(t.resize(940, 680, 1));
    for tab in 0..2 {
        app.active_tab = tab;
        t.frame(|f| draw_app(f, &mut app));
        t.assert_clean();
    }

    assert!(t.resize(2160, 1400, 2));
    for tab in 0..2 {
        app.active_tab = tab;
        t.frame(|f| draw_app(f, &mut app));
        t.assert_clean();
    }
}
