use counter::{AppState, draw_app};
use kbit_core::test_harness::TestHarness;
use std::path::Path;

fn assert_clean(t: &TestHarness) {
    assert!(!t.ui.overflowed(), "UI node/stack overflow");
    let issues = t.lint(32);
    assert!(issues.is_empty(), "lint issues: {issues:?}");
}

#[test]
fn counter_flow_and_hidpi_lint() {
    let mut t = TestHarness::new(460, 220, 1).expect("harness init");
    let mut st = AppState::new();

    t.frame(|f| draw_app(f, &mut st));
    assert_clean(&t);
    assert_eq!(st.count, 0);
    assert!(!st.dark_badge);

    assert!(t.click("btn_inc", |f| draw_app(f, &mut st)));
    assert_eq!(st.count, 1);
    assert!(t.click("btn_inc", |f| draw_app(f, &mut st)));
    assert_eq!(st.count, 2);
    assert_clean(&t);

    assert!(t.click("btn_dec", |f| draw_app(f, &mut st)));
    assert_eq!(st.count, 1);
    assert_clean(&t);

    assert!(t.click("tog_active", |f| draw_app(f, &mut st)));
    assert!(st.dark_badge);
    assert_clean(&t);

    assert!(t.click("btn_reset", |f| draw_app(f, &mut st)));
    assert_eq!(st.count, 0);
    assert_eq!(t.ui.toast_msg.as_str(), "Counter reset to 0");
    assert_clean(&t);

    assert!(t.click("tog_active", |f| draw_app(f, &mut st)));
    assert!(!st.dark_badge);

    assert!(t.resize(920, 440, 2));
    t.frame(|f| draw_app(f, &mut st));
    assert_clean(&t);

    let snap = Path::new("/tmp/counter_test.png");
    assert!(t.write_png(snap));
    let meta = std::fs::metadata(snap).expect("snapshot exists");
    assert!(meta.len() > 0);
    std::fs::remove_file(snap).expect("cleanup snapshot");
}
