use kbit_core::print::{
    ColorMode, DuplexMode, Orientation, PagePlacement, PaperSize, PrintJob, PrintQuality,
    PrinterInfo, PrinterOption, PrinterState,
};
use kbit_core::test_harness::TestHarness;
use kbit_core::{KEY_DOWN, KEY_LEFT, KEY_RETURN};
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
    let (pw, ph) = app.paper_dimensions_mm();
    let page_rect = PagePlacement::page_rect_in_canvas(cv, pw, ph, 22);
    let cx = cv.x + cv.w / 2;
    let cy = cv.y + cv.h / 2;
    app.snap_center = false;
    let x_before = app.placement.x_mm;
    let y_before = app.placement.y_mm;
    t.drag_xy(cx, cy, cx + 48, cy + 36, 6, |f| draw_app(f, &mut app));
    let expected_dx_mm = 48.0 * (pw / page_rect.w as f32);
    let expected_dy_mm = 36.0 * (ph / page_rect.h as f32);
    let actual_dx_mm = app.placement.x_mm - x_before;
    let actual_dy_mm = app.placement.y_mm - y_before;
    assert!(
        (actual_dx_mm - expected_dx_mm).abs() < 0.05,
        "drag dx mismatch: got {actual_dx_mm:.3}mm, expected {expected_dx_mm:.3}mm"
    );
    assert!(
        (actual_dy_mm - expected_dy_mm).abs() < 0.05,
        "drag dy mismatch: got {actual_dy_mm:.3}mm, expected {expected_dy_mm:.3}mm"
    );
    assert!(app.drag_origin.is_none());

    let w_before_zoom = app.placement.w_mm;
    assert!(t.scroll(Some("page_canvas"), -2.0, |f| draw_app(f, &mut app)));
    assert!(app.placement.w_mm > w_before_zoom + 1.0);

    assert!(t.dblclick("page_canvas", |f| draw_app(f, &mut app)));
    let (pw, ph) = app.paper_dimensions_mm();
    assert!((app.placement.x_mm - (pw - app.placement.w_mm) * 0.5).abs() < 0.5);
    assert!((app.placement.y_mm - (ph - app.placement.h_mm) * 0.5).abs() < 0.5);

    assert!(t.click("sel_quality", |f| draw_app(f, &mut app)));
    t.key(KEY_DOWN, 0, |f| draw_app(f, &mut app));
    t.key(KEY_RETURN, 0, |f| draw_app(f, &mut app));
    assert_eq!(app.options.quality, PrintQuality::High);

    assert!(t.click("sel_paper", |f| draw_app(f, &mut app)));
    t.key(KEY_DOWN, 0, |f| draw_app(f, &mut app));
    t.key(KEY_RETURN, 0, |f| draw_app(f, &mut app));
    assert_eq!(app.options.paper, PaperSize::A5);

    assert!(t.click("sel_paper", |f| draw_app(f, &mut app)));
    t.key(KEY_DOWN, 0, |f| draw_app(f, &mut app));
    t.key(KEY_RETURN, 0, |f| draw_app(f, &mut app));
    assert_eq!(app.options.paper, PaperSize::A6);

    assert!(t.click("sel_orient", |f| draw_app(f, &mut app)));
    t.key(KEY_DOWN, 0, |f| draw_app(f, &mut app));
    t.key(KEY_RETURN, 0, |f| draw_app(f, &mut app));
    assert_eq!(app.options.orientation, Orientation::Landscape);

    assert!(t.click("sel_color", |f| draw_app(f, &mut app)));
    t.key(KEY_DOWN, 0, |f| draw_app(f, &mut app));
    t.key(KEY_RETURN, 0, |f| draw_app(f, &mut app));
    assert_eq!(app.options.color_mode, ColorMode::Color);

    assert!(t.click("sel_sides", |f| draw_app(f, &mut app)));
    t.key(KEY_DOWN, 0, |f| draw_app(f, &mut app));
    t.key(KEY_RETURN, 0, |f| draw_app(f, &mut app));
    assert_eq!(app.options.sides, DuplexMode::TwoSidedLongEdge);

    assert!(t.click("sel_media", |f| draw_app(f, &mut app)));
    t.key(KEY_DOWN, 0, |f| draw_app(f, &mut app));
    t.key(KEY_RETURN, 0, |f| draw_app(f, &mut app));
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

    t.click_xy(stp.x + stp.w / 2, stp.y + stp.h / 2, |f| {
        draw_app(f, &mut app);
    });
    t.type_text("15", |f| draw_app(f, &mut app));
    t.key(KEY_RETURN, 0, |f| draw_app(f, &mut app));
    assert_eq!(app.options.copies, 15);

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
    t.key(KEY_DOWN, 0, |f| draw_app(f, &mut app));
    t.key(KEY_RETURN, 0, |f| draw_app(f, &mut app));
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

#[test]
fn ppd_options_windowed_over_64_choices() {
    let mut t = TestHarness::new(1080, 700, 1).expect("harness init");
    let mut app = AppState::new();
    app.cups_ready = true;
    app.set_printers(vec![PrinterInfo {
        name: "EPSON_L3210_Series".to_string(),
        state: PrinterState::Idle,
        is_default: true,
        info: "is idle. enabled".to_string(),
    }]);
    let scale_choices: Vec<String> = (10..=400).map(|v| v.to_string()).collect();
    assert_eq!(scale_choices.len(), 391);
    assert_eq!(scale_choices[90], "100");
    let media_choices: Vec<String> = (0..24).map(|i| format!("Media_{i:02}")).collect();
    app.set_ppd_options(vec![
        PrinterOption {
            key: "ScaleRatio".to_string(),
            label: "Scale Ratio".to_string(),
            default_val: "100".to_string(),
            choices: scale_choices,
        },
        PrinterOption {
            key: "MediaChoice".to_string(),
            label: "Media Choice".to_string(),
            default_val: "Media_00".to_string(),
            choices: media_choices,
        },
    ]);
    assert_eq!(app.ppd_selected, vec![90, 0]);
    assert!(app.options.extra_opts.is_empty());

    app.active_tab = 1;
    t.frame(|f| draw_app(f, &mut app));
    t.assert_clean();
    assert_eq!(t.find("ppd_opt_0").expect("ppd_opt_0").value.as_str(), "100");

    let stp = t.find("ppd_opt_0").expect("ppd_opt_0").rect;
    t.click_xy(stp.x + stp.w - 6, stp.y + stp.h / 2, |f| {
        draw_app(f, &mut app);
    });
    assert_eq!(app.ppd_selected[0], 91);
    assert_eq!(t.find("ppd_opt_0").expect("ppd_opt_0").value.as_str(), "101");
    assert_eq!(
        app.options.extra_opts,
        vec![("ScaleRatio".to_string(), "101".to_string())]
    );

    t.key(KEY_LEFT, 0, |f| draw_app(f, &mut app));
    assert_eq!(app.ppd_selected[0], 90);
    assert_eq!(t.find("ppd_opt_0").expect("ppd_opt_0").value.as_str(), "100");
    assert!(app.options.extra_opts.is_empty());

    t.click_xy(stp.x + stp.w / 2, stp.y + stp.h / 2, |f| {
        draw_app(f, &mut app);
    });
    t.type_text("250", |f| draw_app(f, &mut app));
    t.key(KEY_RETURN, 0, |f| draw_app(f, &mut app));
    assert_eq!(app.ppd_selected[0], 240);
    assert_eq!(t.find("ppd_opt_0").expect("ppd_opt_0").value.as_str(), "250");
    assert_eq!(
        app.options.extra_opts,
        vec![("ScaleRatio".to_string(), "250".to_string())]
    );

    assert!(t.click("ppd_opt_1", |f| draw_app(f, &mut app)));
    for _ in 0..14 {
        t.key(KEY_DOWN, 0, |f| draw_app(f, &mut app));
    }
    t.key(KEY_RETURN, 0, |f| draw_app(f, &mut app));
    assert_eq!(app.ppd_selected[1], 14);
    assert_eq!(
        app.options.extra_opts,
        vec![
            ("ScaleRatio".to_string(), "250".to_string()),
            ("MediaChoice".to_string(), "Media_14".to_string()),
        ]
    );
    t.assert_clean();
}
