use kbit_core::decode_uri;
use kbit_core::test_harness::TestHarness;
use kbit_core::types::{KEY_ESCAPE, KEY_RETURN, MemoryClipboard};
use logview::{AppState, Level, classify_line, draw_app};
use std::path::PathBuf;

#[test]
fn classify_and_drop_uri_rules() {
    assert_eq!(classify_line("2026-12-23 ERROR failed"), Level::Error);
    assert_eq!(classify_line("[FATAL] boom"), Level::Error);
    assert_eq!(classify_line("level=CRIT degraded"), Level::Error);
    assert_eq!(classify_line("WARN: slow disk"), Level::Warn);
    assert_eq!(classify_line("INFO started"), Level::Info);
    assert_eq!(classify_line("DEBUG trace on"), Level::Info);
    assert_eq!(classify_line("TRACE ping"), Level::Info);
    assert_eq!(classify_line("plain note"), Level::Other);

    assert!(decode_uri("-").is_none());
    assert!(decode_uri("   \r\n").is_none());
    assert!(decode_uri("file:///tmp/bad%00file.log").is_none());
    assert_eq!(
        decode_uri("file:///tmp/my%20app.log\r\n").as_deref(),
        Some("/tmp/my app.log")
    );
    assert_eq!(
        decode_uri("file://localhost/var/log/test.log").as_deref(),
        Some("/var/log/test.log")
    );
}

#[test]
fn full_flow_drop_clipboard_modal_and_responsive_sizes() {
    let mut t = TestHarness::new(940, 680, 1).expect("harness init");
    let mut st = AppState::new();
    let total_sample = st.lines.len();
    assert!(total_sample >= 40);
    assert!(st.err_count > 0);
    assert!(st.warn_count > 0);
    assert!(st.info_count > 0);

    t.ui.set_clipboard(Some(Box::new(MemoryClipboard::new())));

    t.frame(|f| draw_app(f, &mut st));
    t.assert_clean();

    assert!(t.click("level_pills_1", |f| draw_app(f, &mut st)));
    assert_eq!(st.level_filter, 1);
    assert_eq!(st.filtered.len(), st.err_count);
    t.assert_clean();

    assert!(t.click("level_pills_0", |f| draw_app(f, &mut st)));
    assert_eq!(st.filtered.len(), total_sample);

    assert!(t.click("search_input", |f| draw_app(f, &mut st)));
    t.type_text("db", |f| draw_app(f, &mut st));
    assert!(st.filtered.len() < total_sample);
    assert!(!st.filtered.is_empty());
    t.assert_clean();

    st.query.clear();
    st.rebuild_filter();
    t.frame(|f| draw_app(f, &mut st));

    assert!(t.scroll(Some("log_list"), 4.0, |f| draw_app(f, &mut st)));
    assert!(st.list.scroll_px > 0);
    t.assert_clean();

    assert!(t.click("btn_wrap", |f| draw_app(f, &mut st)));
    assert!(st.wrap);
    t.assert_clean();
    assert!(t.click("btn_wrap", |f| draw_app(f, &mut st)));
    assert!(!st.wrap);

    assert!(t.click("btn_inspect", |f| draw_app(f, &mut st)));
    assert!(st.show_detail);
    t.assert_clean();

    let expected_line = st.selected_text().expect("selected line").to_string();
    assert!(t.click("modal_copy", |f| draw_app(f, &mut st)));
    let mut clip = String::new();
    assert!(t.ui.clipboard_read(&mut clip));
    assert_eq!(clip, expected_line);

    assert!(t.click("modal_close", |f| draw_app(f, &mut st)));
    assert!(!st.show_detail);
    t.assert_clean();

    t.ui.set_focus("log_list");
    t.key(KEY_RETURN, 0, |f| draw_app(f, &mut st));
    assert!(st.show_detail);
    t.key(KEY_ESCAPE, 0, |f| draw_app(f, &mut st));
    assert!(!st.show_detail);
    t.frame(|f| draw_app(f, &mut st));

    assert!(t.click("nav_1", |f| draw_app(f, &mut st)));
    assert_eq!(st.tab, 1);
    t.assert_clean();

    assert!(t.click("nav_0", |f| draw_app(f, &mut st)));
    assert_eq!(st.tab, 0);

    let tmp_path = PathBuf::from(format!("/tmp/logview-drop-{}.log", std::process::id()));
    std::fs::write(
        &tmp_path,
        "2026-12-23 INFO alpha\n2026-12-23 ERROR beta failure\n2026-12-23 WARN gamma\n",
    )
    .expect("write temp log");
    let drop_payload = format!("-\nfile://{}\n", tmp_path.display());
    t.drop_files(300, 300, &drop_payload);
    t.frame(|f| draw_app(f, &mut st));
    assert_eq!(st.lines.len(), 3);
    assert_eq!(st.err_count, 1);
    assert_eq!(st.warn_count, 1);
    assert_eq!(st.info_count, 1);
    assert_eq!(st.source_path, tmp_path.to_string_lossy());
    std::fs::remove_file(&tmp_path).expect("cleanup temp log");

    st.load_sample();
    let sizes = [(940, 1018, 1), (940, 680, 1), (680, 480, 1), (1360, 960, 2)];
    for (w, h, sc) in sizes {
        assert!(t.resize(w, h, sc));
        for tab in 0..2 {
            st.tab = tab;
            t.frame(|f| draw_app(f, &mut st));
            t.assert_clean();
        }
        st.tab = 0;
        st.show_detail = true;
        t.frame(|f| draw_app(f, &mut st));
        t.assert_clean();
        st.show_detail = false;
    }

    assert!(t.resize(940, 680, 1));
    st.tab = 0;
    t.frame(|f| draw_app(f, &mut st));
    let snap = PathBuf::from(format!("/tmp/logview-snap-{}.png", std::process::id()));
    assert!(t.write_png(&snap));
    assert!(std::fs::metadata(&snap).expect("snap meta").len() > 0);
    std::fs::remove_file(&snap).expect("cleanup snap");
}
