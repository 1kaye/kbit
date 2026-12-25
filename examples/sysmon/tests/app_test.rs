use kbit_core::KEY_ESCAPE;
use kbit_core::test_harness::TestHarness;
use sysmon::{SysmonState, Telemetry, draw_app};

fn assert_clean(t: &TestHarness, ctx: &str) {
    assert!(!t.ui.overflowed(), "UI node/stack overflow at {ctx}");
    let issues = t.lint(16);
    assert!(issues.is_empty(), "lint issues at {ctx}: {issues:?}");
}

#[test]
fn ui_all_tabs_and_modal_lint_clean_across_sizes_and_hidpi() {
    let mut tel = Telemetry::new();
    tel.sample();
    tel.sample();
    let mut app = SysmonState::new(tel);

    for scale in [1, 2] {
        for (w, h) in [(940, 1018), (940, 680), (680, 480)] {
            let mut th = TestHarness::new(w * scale, h * scale, scale).expect("harness init");
            for tab in 0..3 {
                app.active_tab = tab;
                app.detail = None;
                th.frame(|f| draw_app(f, &mut app));
                assert_clean(&th, &format!("{w}x{h}@{scale}x tab={tab}"));
            }

            app.active_tab = 1;
            app.open_selected_detail();
            assert!(app.detail.is_some(), "expected selected process detail");
            th.frame(|f| draw_app(f, &mut app));
            assert_clean(&th, &format!("{w}x{h}@{scale}x modal"));
            app.detail = None;
        }
    }
}

#[test]
fn interactive_controls_and_tab_navigation() {
    let mut tel = Telemetry::new();
    tel.sample();
    tel.sample();
    let mut app = SysmonState::new(tel);
    let mut th = TestHarness::new(940, 680, 1).expect("harness init");

    th.frame(|f| draw_app(f, &mut app));
    assert_clean(&th, "init");

    assert!(th.click("live_badge", |f| draw_app(f, &mut app)));
    assert!(app.paused);
    assert!(th.click("btn_pause", |f| draw_app(f, &mut app)));
    assert!(!app.paused);

    assert!(th.click("btn_reset_hist", |f| draw_app(f, &mut app)));
    assert_eq!(app.tel.history.len, 0);

    assert!(th.click("main_tabs_1", |f| draw_app(f, &mut app)));
    assert_eq!(app.active_tab, 1);
    assert_clean(&th, "tab=1");

    assert!(th.click("btn_inspect", |f| draw_app(f, &mut app)));
    assert!(app.detail.is_some());
    assert_clean(&th, "modal_open");
    assert!(th.click("btn_md_close", |f| draw_app(f, &mut app)));
    assert!(app.detail.is_none());

    assert!(th.click("btn_inspect", |f| draw_app(f, &mut app)));
    assert!(app.detail.is_some());
    th.key(KEY_ESCAPE, 0, |f| draw_app(f, &mut app));
    assert!(app.detail.is_none());

    assert!(th.click("main_tabs_2", |f| draw_app(f, &mut app)));
    assert_eq!(app.active_tab, 2);
    assert_clean(&th, "tab=2");
}
