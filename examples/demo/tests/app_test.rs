use demo::{DemoState, draw_demo};
use kbit_core::KEY_ESCAPE;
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

#[test]
fn demo_default_size_overlays_and_all_34_widgets() {
    let mut t = TestHarness::new(1020, 640, 1).expect("harness init");
    let mut d = DemoState::new();
    let mut seen = [false; kbit_core::WIDGET_KIND_COUNT];

    let record = |t: &TestHarness, seen: &mut [bool; kbit_core::WIDGET_KIND_COUNT]| {
        for n in t.ui.nodes() {
            seen[n.kind as usize] = true;
        }
    };

    for tab in 0..5 {
        d.active_tab = tab;
        t.frame(|f| draw_demo(f, &mut d));
        assert_clean(&t, &format!("1020x640@1x tab {tab}"));
        record(&t, &mut seen);
    }

    d.active_tab = 0;
    t.frame(|f| draw_demo(f, &mut d));
    assert!(t.click("rad_2", |f| draw_demo(f, &mut d)));
    assert_eq!(d.radio_val, 2);

    d.active_tab = 1;
    t.frame(|f| draw_demo(f, &mut d));
    assert!(t.click("chip_0", |f| draw_demo(f, &mut d)));
    assert!(!d.chip_sel[0]);

    assert!(t.click("btn_pop", |f| draw_demo(f, &mut d)));
    assert!(d.pop_open);
    t.frame(|f| draw_demo(f, &mut d));
    assert_clean(&t, "popover open 1020x640@1x");
    record(&t, &mut seen);
    assert!(t.click("btn_pop_close", |f| draw_demo(f, &mut d)));
    assert!(!d.pop_open);

    assert!(t.click("btn_ctx", |f| draw_demo(f, &mut d)));
    assert!(d.menu.open);
    t.frame(|f| draw_demo(f, &mut d));
    record(&t, &mut seen);
    d.menu.close();
    t.frame(|f| draw_demo(f, &mut d));

    assert!(t.click("btn_toast", |f| draw_demo(f, &mut d)));
    t.frame(|f| draw_demo(f, &mut d));
    record(&t, &mut seen);

    let tip_r = t.ui.find_node("btn_toast").expect("btn_toast").rect;
    t.ui.mouse_move(tip_r.x + 4, tip_r.y + 4);
    t.now_ms += 10;
    t.frame(|f| draw_demo(f, &mut d));
    t.now_ms += 500;
    t.frame(|f| draw_demo(f, &mut d));
    record(&t, &mut seen);

    d.show_modal = true;
    t.frame(|f| draw_demo(f, &mut d));
    record(&t, &mut seen);
    t.key(KEY_ESCAPE, 0, |f| draw_demo(f, &mut d));
    assert!(!d.show_modal);

    for (i, &ok) in seen.iter().enumerate() {
        assert!(ok, "missing WidgetKind: {}", kbit_core::WIDGET_KIND_NAMES[i]);
    }
}
