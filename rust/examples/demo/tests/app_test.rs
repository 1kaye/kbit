use demo::{DemoState, draw_demo};
use kbit_core::test_harness::TestHarness;
use std::path::PathBuf;

fn assert_clean(t: &TestHarness, ctx: &str) {
    assert!(!t.ui.overflowed(), "UI node/stack overflow at {ctx}");
    let issues = t.lint(32);
    assert!(issues.is_empty(), "lint issues at {ctx}: {issues:?}");
}

#[test]
fn demo_all_tabs_interactions_and_hidpi_lint() {
    let mut t = TestHarness::new(940, 1018, 1).expect("harness init");
    let mut d = DemoState::new();

    for tab in 0..5 {
        d.active_tab = tab;
        t.frame(|f| draw_demo(f, &mut d));
        assert_clean(&t, &format!("940x1018@1x tab {tab}"));
    }

    assert!(t.click("main_tabs_0", |f| draw_demo(f, &mut d)));
    assert_eq!(d.active_tab, 0);

    let prev_gain = d.gain;
    assert!(t.drag("sld_gain", 0.9, 0.5, |f| draw_demo(f, &mut d)));
    assert!(d.gain > prev_gain, "slider did not move: {prev_gain} -> {}", d.gain);
    assert!(
        (d.gain_anim.val - d.gain).abs() < 1e-4,
        "gain_anim did not snap to gain: val={} gain={}",
        d.gain_anim.val,
        d.gain
    );

    assert!(t.click("inp_plain", |f| draw_demo(f, &mut d)));
    t.type_text("!", |f| draw_demo(f, &mut d));
    assert!(d.plain_input.ends_with('!'), "unexpected plain_input: {}", d.plain_input);

    assert!(t.click("btn_open_modal", |f| draw_demo(f, &mut d)));
    assert!(d.show_modal);
    t.frame(|f| draw_demo(f, &mut d));
    assert_clean(&t, "modal open 940x1018@1x");
    assert!(t.click("btn_modal_close", |f| draw_demo(f, &mut d)));
    assert!(!d.show_modal);

    for tab in 0..5 {
        let tid = format!("main_tabs_{tab}");
        assert!(t.click(&tid, |f| draw_demo(f, &mut d)));
        assert_eq!(d.active_tab, tab);
        assert_clean(&t, &format!("clicked tab {tab}"));
    }

    assert!(t.resize(1280, 800, 1));
    for tab in 0..5 {
        d.active_tab = tab;
        t.frame(|f| draw_demo(f, &mut d));
        assert_clean(&t, &format!("1280x800@1x tab {tab}"));
    }

    assert!(t.resize(1880, 2036, 2));
    for tab in 0..5 {
        d.active_tab = tab;
        t.frame(|f| draw_demo(f, &mut d));
        assert_clean(&t, &format!("1880x2036@2x tab {tab}"));
    }

    d.active_tab = 0;
    t.frame(|f| draw_demo(f, &mut d));
    let snap = PathBuf::from(format!("/tmp/demo-test-{}.png", std::process::id()));
    assert!(t.write_png(&snap));
    let meta = std::fs::metadata(&snap).expect("snapshot exists");
    assert!(meta.len() > 0);
    std::fs::remove_file(&snap).expect("cleanup snapshot");
}
