#!/usr/bin/env python3
import argparse
import os
import re
import sys
from pathlib import Path


def resolve_kbit_root(override: str | None) -> Path:
    if override:
        p = Path(override).resolve()
        if (p / "kbit" / "Cargo.toml").is_file():
            return p
        sys.exit(f"ERROR: invalid --kbit-dir path (missing kbit/Cargo.toml): {p}")
    p = Path(__file__).resolve().parents[1]
    if not (p / "kbit" / "Cargo.toml").is_file():
        sys.exit(f"ERROR: cannot locate kbit/Cargo.toml under {p}")
    return p


def dep_path(dest: Path, target: Path) -> str:
    dest_abs = dest.resolve()
    target_abs = target.resolve()
    try:
        common = os.path.commonpath([str(dest_abs), str(target_abs)])
    except ValueError:
        return str(target_abs)
    if common == os.sep or common == "":
        return str(target_abs)
    return os.path.relpath(target_abs, dest_abs)


def check_dest(dest: Path) -> None:
    if not dest.exists():
        return
    if not dest.is_dir():
        sys.exit(f"ERROR: destination exists and is not a directory: {dest}")
    entries = [e.name for e in dest.iterdir() if e.name != ".git"]
    if entries:
        sys.exit(f"ERROR: refusing to overwrite non-empty directory: {dest} ({entries[0]})")


def write(path: Path, content: str) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(content, encoding="utf-8")


def main() -> int:
    ap = argparse.ArgumentParser(prog="kbit-new", description="Scaffold a zero-dep Rust kbit Wayland app")
    ap.add_argument("app_name")
    ap.add_argument("dest_dir")
    ap.add_argument("--kbit-dir", help="Path to kbit repository root")
    ap.add_argument("--local", action="store_true", help="Use local path deps instead of GitHub git deps")
    args = ap.parse_args()

    app = args.app_name
    if not re.fullmatch(r"[a-z][a-z0-9_-]*", app):
        sys.exit("ERROR: app_name must match [a-z][a-z0-9_-]*")
    lib_ident = app.replace("-", "_")

    kbit_root = resolve_kbit_root(args.kbit_dir)
    dest = Path(args.dest_dir).resolve()
    check_dest(dest)
    dest.mkdir(parents=True, exist_ok=True)

    kbit_path = dep_path(dest, kbit_root / "kbit")
    core_path = dep_path(dest, kbit_root / "kbit-core")
    tools_dir = kbit_root / "tools"
    agents_ref = kbit_root / "AGENTS.md"

    write(
        dest / ".gitignore",
        "/target\n",
    )

    if args.local:
        kbit_dep = f'kbit = {{ path = "{kbit_path}" }}'
        core_dep = f'kbit-core = {{ path = "{core_path}" }}'
    else:
        kbit_dep = 'kbit = { git = "https://github.com/1kaye/kbit.git" }'
        core_dep = 'kbit-core = { git = "https://github.com/1kaye/kbit.git" }'

    write(
        dest / "Cargo.toml",
        f"""[package]
name = "{app}"
version = "0.1.0"
edition = "2024"

[lib]
name = "{lib_ident}"
path = "src/lib.rs"

[[bin]]
name = "{app}"
path = "src/main.rs"

[dependencies]
{kbit_dep}
{core_dep}

[profile.release]
opt-level = 3
lto = "fat"
codegen-units = 1
panic = "abort"
strip = "symbols"
""",
    )

    write(
        dest / "src" / "lib.rs",
        f"""#![forbid(unsafe_code)]

use core::fmt::Write as _;
use kbit_core::draw;
use kbit_core::types::{{
    BtnStyle, FONT_H, IdStr, LabelStr, Rect, ScrollState,
}};
use kbit_core::ui::UiFrame;

pub const ITEM_COUNT: i32 = 48;
const TABS: [&str; 3] = ["Overview", "List", "Settings"];

pub struct AppState {{
    pub tab: usize,
    pub count: i32,
    pub enabled: bool,
    pub gain: f32,
    pub search: String,
    pub list: ScrollState,
    pub show_modal: bool,
    pub dropped: String,
    pub status_note: LabelStr,
}}

impl Default for AppState {{
    fn default() -> Self {{
        Self::new()
    }}
}}

impl AppState {{
    pub fn new() -> Self {{
        Self {{
            tab: 0,
            count: 0,
            enabled: true,
            gain: 0.5,
            search: String::with_capacity(64),
            list: ScrollState::default(),
            show_modal: false,
            dropped: String::with_capacity(128),
            status_note: LabelStr::from_str_trunc("Ready"),
        }}
    }}

    pub fn set_dropped(&mut self, paths: &str) {{
        self.dropped.clear();
        let take = paths.len().min(self.dropped.capacity());
        let mut end = take;
        while end > 0 && !paths.is_char_boundary(end) {{
            end -= 1;
        }}
        self.dropped.push_str(&paths[..end]);
        self.status_note.set("File dropped");
    }}
}}

fn eq_ignore_ascii_contains(hay: &str, needle: &str) -> bool {{
    if needle.is_empty() {{
        return true;
    }}
    let hb = hay.as_bytes();
    let nb = needle.as_bytes();
    if nb.len() > hb.len() {{
        return false;
    }}
    hb.windows(nb.len()).any(|w| w.eq_ignore_ascii_case(nb))
}}

pub fn draw_app(frame: &mut UiFrame<'_, '_>, app: &mut AppState) {{
    let t = frame.theme;
    let sc = frame.scale();

    frame.topbar_begin("topbar", 34);
    frame.label("brand", "{app}", t.accent);
    let badge_txt = if app.enabled {{ "ACTIVE" }} else {{ "PAUSED" }};
    let badge_w = frame.measure_badge_w(badge_txt);
    frame.spacer_flex(badge_w);
    frame.badge(
        "status_badge",
        badge_txt,
        if app.enabled {{ t.green }} else {{ t.text_sec }},
        if app.enabled {{ t.green_bg }} else {{ t.pill_bg }},
        if app.enabled {{ t.green_bdr }} else {{ t.pill_bdr }},
        false,
    );
    frame.topbar_end();

    frame.body_begin("body", 24, 16, 10);
    frame.tabs("nav", &TABS, &mut app.tab);
    frame.divider();

    match app.tab {{
        0 => draw_overview(frame, app),
        1 => draw_list(frame, app, sc),
        _ => draw_settings(frame, app),
    }}

    frame.body_end();

    if app.show_modal {{
        frame.modal_begin("confirm_modal", "Confirm Reset", 340, 150);
        frame.label("modal_msg", "Reset counter to zero?", t.text_pri);
        frame.spacer(6);
        frame.row_begin("modal_btns", 30, 8);
        if frame.button("modal_cancel", "Cancel", BtnStyle::Normal) {{
            app.show_modal = false;
        }}
        if frame.button("modal_ok", "Reset", BtnStyle::Danger) {{
            app.count = 0;
            app.show_modal = false;
            app.status_note.set("Counter reset");
            let now = frame.now_ms;
            frame.toast_show("Counter reset to 0", 1800, now);
        }}
        frame.row_end();
        frame.modal_end();
    }}

    frame.statusbar_begin("status", 24);
    let mut hint = LabelStr::new();
    let _ = write!(hint, "{{}} | count={{}} | gain={{:.2}}", app.status_note.as_str(), app.count, app.gain);
    frame.label("hint", hint.as_str(), t.text_sec);
    frame.statusbar_end();
}}

fn draw_overview(frame: &mut UiFrame<'_, '_>, app: &mut AppState) {{
    let t = frame.theme;
    let mut count_lbl = LabelStr::new();
    let _ = write!(count_lbl, "Count: {{}}", app.count);
    frame.label("count_lbl", count_lbl.as_str(), t.text_pri);

    frame.row_begin("actions", 32, 8);
    if frame.button("btn_dec", "- Dec", BtnStyle::Normal) {{
        app.count -= 1;
        app.status_note.set("Decremented");
    }}
    if frame.button("btn_inc", "+ Inc", BtnStyle::Primary) {{
        app.count += 1;
        app.status_note.set("Incremented");
    }}
    if frame.button("btn_modal", "Reset...", BtnStyle::Danger) {{
        app.show_modal = true;
    }}
    frame.row_end();

    frame.toggle("tog_enabled", "Enable live updates", &mut app.enabled);
    frame.slider_f("sld_gain", "Gain", &mut app.gain, 0.0, 1.0, 260);
    if frame.button("btn_toast", "Show toast", BtnStyle::Ghost) {{
        let now = frame.now_ms;
        frame.toast_show("Zero-alloc frame active", 1800, now);
    }}
}}

fn draw_list(frame: &mut UiFrame<'_, '_>, app: &mut AppState, sc: i32) {{
    let t = frame.theme;
    frame.text_input("search_input", &mut app.search, 64, Some("Filter items..."), 240, None);
    frame.scroll_section("ITEMS");

    let mut matched = 0i32;
    let mut lbl = LabelStr::new();
    for i in 0..ITEM_COUNT {{
        lbl.clear();
        let _ = write!(lbl, "Entry #{{:02}}", i + 1);
        if eq_ignore_ascii_contains(lbl.as_str(), app.search.as_str()) {{
            matched += 1;
        }}
    }}

    frame.scroll_list_begin("item_list", &mut app.list, matched, 24, 0);
    let mut id = IdStr::new();
    let mut vis_idx = 0i32;
    for i in 0..ITEM_COUNT {{
        lbl.clear();
        let _ = write!(lbl, "Entry #{{:02}}", i + 1);
        if !eq_ignore_ascii_contains(lbl.as_str(), app.search.as_str()) {{
            continue;
        }}
        if vis_idx >= app.list.visible_first && vis_idx < app.list.visible_last {{
            id.clear();
            let _ = write!(id, "li_{{vis_idx}}");
            let mut rr = Rect::ZERO;
            let (mut clicked, mut hovered) = (false, false);
            if frame.scroll_list_item(
                &mut app.list,
                vis_idx,
                id.as_str(),
                lbl.as_str(),
                Some(&mut rr),
                Some(&mut clicked),
                Some(&mut hovered),
            ) {{
                let ty = rr.y + (rr.h - FONT_H * sc) / 2;
                let col = if app.list.selected_idx == vis_idx {{
                    t.accent
                }} else {{
                    t.text_pri
                }};
                frame.with_canvas(|c| {{
                    draw::text_clipped(c, rr.x + 10 * sc, ty, (rr.w - 20 * sc).max(0), lbl.as_str(), col);
                }});
                if clicked {{
                    app.status_note = lbl;
                    let now = frame.now_ms;
                    frame.toast_show(lbl.as_str(), 1500, now);
                }}
            }}
        }}
        vis_idx += 1;
    }}
    frame.scroll_list_end(&mut app.list);
}}

fn draw_settings(frame: &mut UiFrame<'_, '_>, app: &mut AppState) {{
    let t = frame.theme;
    frame.label("settings_hdr", "Runtime Preferences", t.text_pri);
    frame.toggle("set_enabled", "Active mode", &mut app.enabled);
    frame.slider_f("set_gain", "Default gain", &mut app.gain, 0.0, 1.0, 260);
    if !app.dropped.is_empty() {{
        let mut msg = LabelStr::new();
        msg.push_str("Last drop: ");
        msg.push_str(&app.dropped);
        frame.label("drop_lbl", msg.as_str(), t.text_sec);
    }}
}}
""",
    )

    write(
        dest / "src" / "main.rs",
        f"""#![forbid(unsafe_code)]

use {lib_ident}::{{AppState, draw_app}};
use kbit::loop_ev::{{EventLoop, LoopControl, handle_csd_control}};
use kbit::wl::{{WlCallbacks, WlConfig, WlWindow}};
use kbit::{{KEY_ESCAPE, MOD_CTRL, Ui}};
use std::cell::RefCell;
use std::process::ExitCode;
use std::rc::Rc;

fn main() -> ExitCode {{
    let ui = Rc::new(RefCell::new(Ui::new()));
    let ctrl = LoopControl::new();
    let state = Rc::new(RefCell::new(AppState::new()));

    let cfg = WlConfig {{
        app_id: "{app}".to_string(),
        title: "{app}".to_string(),
        init_w: 680,
        init_h: 440,
        min_w: 420,
        min_h: 280,
        enable_dnd: true,
        enable_clipboard: true,
        ..WlConfig::default()
    }};

    let cbs = WlCallbacks {{
        on_key: Some({{
            let ui = ui.clone();
            let ctrl = ctrl.clone();
            let state = state.clone();
            Box::new(move |sym, _utf32, mods, utf8| {{
                let mut app = state.borrow_mut();
                if sym == KEY_ESCAPE && app.show_modal {{
                    app.show_modal = false;
                    ctrl.mark_dirty();
                    return;
                }}
                let mut u = ui.borrow_mut();
                if (mods & MOD_CTRL) != 0 && (sym == b'q' as u32 || sym == b'Q' as u32) {{
                    ctrl.quit();
                    return;
                }}
                if sym == KEY_ESCAPE && u.focused_id().is_empty() {{
                    ctrl.quit();
                    return;
                }}
                u.key(sym, mods, utf8);
                ctrl.mark_dirty();
            }})
        }}),
        on_pointer_move: Some({{
            let ui = ui.clone();
            let ctrl = ctrl.clone();
            Box::new(move |x, y| {{
                if ui.borrow_mut().mouse_move(x, y) {{
                    ctrl.mark_dirty();
                }}
            }})
        }}),
        on_pointer_button_time: Some({{
            let ui = ui.clone();
            let ctrl = ctrl.clone();
            Box::new(move |x, y, btn, pressed, time_ms| {{
                ui.borrow_mut().mouse_button_time(x, y, btn, pressed, time_ms);
                ctrl.mark_dirty();
            }})
        }}),
        on_pointer_leave: Some({{
            let ui = ui.clone();
            let ctrl = ctrl.clone();
            Box::new(move || {{
                ui.borrow_mut().mouse_leave();
                ctrl.mark_dirty();
            }})
        }}),
        on_scroll_xy: Some({{
            let ui = ui.clone();
            let ctrl = ctrl.clone();
            Box::new(move |dx, dy, _px, _py| {{
                ui.borrow_mut().scroll_xy(dx, dy);
                ctrl.mark_dirty();
            }})
        }}),
        on_text_preedit: Some({{
            let ui = ui.clone();
            let ctrl = ctrl.clone();
            Box::new(move |utf8, c0, c1| {{
                ui.borrow_mut().ime_preedit(utf8, c0, c1);
                ctrl.mark_dirty();
            }})
        }}),
        on_text_commit: Some({{
            let ui = ui.clone();
            let ctrl = ctrl.clone();
            Box::new(move |utf8| {{
                ui.borrow_mut().ime_commit(utf8);
                ctrl.mark_dirty();
            }})
        }}),
        on_drop: Some({{
            let ui = ui.clone();
            let ctrl = ctrl.clone();
            let state = state.clone();
            Box::new(move |bytes| {{
                if let Ok(s) = std::str::from_utf8(bytes) {{
                    let mut u = ui.borrow_mut();
                    let (x, y) = (u.mouse_x, u.mouse_y);
                    u.drop_files(x, y, s);
                    state.borrow_mut().set_dropped(s);
                    ctrl.mark_dirty();
                }}
            }})
        }}),
        on_resize: Some({{
            let ctrl = ctrl.clone();
            Box::new(move |_pw, _ph, _s120, _sc| ctrl.mark_dirty())
        }}),
        on_close: Some({{
            let ctrl = ctrl.clone();
            Box::new(move || ctrl.quit())
        }}),
        ..WlCallbacks::default()
    }};

    let Some(wl) = WlWindow::create(&cfg, cbs) else {{
        eprintln!("{app}: failed to connect to Wayland display");
        return ExitCode::FAILURE;
    }};
    let wl = Rc::new(RefCell::new(wl));

    let mut ev_loop = EventLoop::with_shared(Some(wl.clone()), ctrl.clone());
    ev_loop.set_ui_shared(
        ui,
        Box::new(move |frame| {{
            handle_csd_control(frame, &mut wl.borrow_mut(), &ctrl, "{app}");
            let mut app = state.borrow_mut();
            draw_app(frame, &mut app);
        }}),
    );
    ev_loop.run();
    ExitCode::SUCCESS
}}
""",
    )

    write(
        dest / "tests" / "app_test.rs",
        f"""use {lib_ident}::{{AppState, draw_app}};
use kbit_core::test_harness::TestHarness;
use std::path::PathBuf;

fn assert_clean(t: &TestHarness) {{
    assert!(!t.ui.overflowed(), "UI node/stack overflow");
    let issues = t.lint(32);
    assert!(issues.is_empty(), "lint issues: {{issues:?}}");
}}

#[test]
fn app_flow_and_hidpi_lint() {{
    let mut t = TestHarness::new(680, 440, 1).expect("harness init");
    let mut st = AppState::new();

    t.frame(|f| draw_app(f, &mut st));
    assert_clean(&t);

    assert!(t.click("btn_inc", |f| draw_app(f, &mut st)));
    assert_eq!(st.count, 1);

    assert!(t.click("tog_enabled", |f| draw_app(f, &mut st)));
    assert!(!st.enabled);

    let prev_gain = st.gain;
    assert!(t.drag("sld_gain", 0.9, 0.5, |f| draw_app(f, &mut st)));
    assert!(st.gain > prev_gain, "gain did not sync: {{prev_gain}} -> {{}}", st.gain);

    assert!(t.click("btn_modal", |f| draw_app(f, &mut st)));
    assert!(st.show_modal);
    assert_clean(&t);
    assert!(t.click("modal_ok", |f| draw_app(f, &mut st)));
    assert!(!st.show_modal);
    assert_eq!(st.count, 0);

    assert!(t.click("nav_1", |f| draw_app(f, &mut st)));
    assert_eq!(st.tab, 1);
    assert_clean(&t);

    assert!(t.click("search_input", |f| draw_app(f, &mut st)));
    t.type_text("0", |f| draw_app(f, &mut st));
    assert_eq!(st.search, "0");
    t.scroll(Some("item_list"), 2.0, |f| draw_app(f, &mut st));
    assert_clean(&t);

    assert!(t.click("nav_2", |f| draw_app(f, &mut st)));
    assert_eq!(st.tab, 2);
    assert_clean(&t);

    assert!(t.resize(1360, 880, 2));
    for tab in 0..3 {{
        st.tab = tab;
        t.frame(|f| draw_app(f, &mut st));
        assert_clean(&t);
    }}

    st.tab = 0;
    t.frame(|f| draw_app(f, &mut st));
    let snap = PathBuf::from(format!("/tmp/{app}-test-{{}}.png", std::process::id()));
    assert!(t.write_png(&snap));
    let meta = std::fs::metadata(&snap).expect("snapshot exists");
    assert!(meta.len() > 0);
    std::fs::remove_file(&snap).expect("cleanup snapshot");
}}
""",
    )

    write(
        dest / "tests" / "zero_alloc_frame.rs",
        f"""use {lib_ident}::{{AppState, draw_app}};
use kbit_core::test_harness::TestHarness;
use std::alloc::{{GlobalAlloc, Layout, System}};
use std::sync::atomic::{{AtomicBool, AtomicUsize, Ordering}};

struct CountingAlloc;

static TRACKING: AtomicBool = AtomicBool::new(false);
static ALLOCS: AtomicUsize = AtomicUsize::new(0);
static REALLOCS: AtomicUsize = AtomicUsize::new(0);
static BYTES: AtomicUsize = AtomicUsize::new(0);

#[global_allocator]
static GLOBAL: CountingAlloc = CountingAlloc;

#[allow(unsafe_code)]
unsafe impl GlobalAlloc for CountingAlloc {{
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {{
        if TRACKING.load(Ordering::Relaxed) {{
            ALLOCS.fetch_add(1, Ordering::Relaxed);
            BYTES.fetch_add(layout.size(), Ordering::Relaxed);
        }}
        unsafe {{ System.alloc(layout) }}
    }}

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {{
        unsafe {{ System.dealloc(ptr, layout) }}
    }}

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {{
        if TRACKING.load(Ordering::Relaxed) {{
            REALLOCS.fetch_add(1, Ordering::Relaxed);
            BYTES.fetch_add(new_size, Ordering::Relaxed);
        }}
        unsafe {{ System.realloc(ptr, layout, new_size) }}
    }}
}}

#[test]
fn steady_state_frames_zero_alloc() {{
    let mut t = TestHarness::new(680, 440, 1).expect("harness init");
    let mut st = AppState::new();

    for tab in 0..3 {{
        st.tab = tab;
        for _ in 0..3 {{
            t.frame(|f| draw_app(f, &mut st));
        }}
    }}

    ALLOCS.store(0, Ordering::Relaxed);
    REALLOCS.store(0, Ordering::Relaxed);
    BYTES.store(0, Ordering::Relaxed);
    TRACKING.store(true, Ordering::SeqCst);

    for i in 0..20 {{
        st.tab = i % 3;
        t.frame(|f| draw_app(f, &mut st));
    }}

    TRACKING.store(false, Ordering::SeqCst);
    let allocs = ALLOCS.load(Ordering::Relaxed);
    let reallocs = REALLOCS.load(Ordering::Relaxed);
    let bytes = BYTES.load(Ordering::Relaxed);
    assert_eq!(allocs, 0, "expected 0 allocs, got {{allocs}}");
    assert_eq!(reallocs, 0, "expected 0 reallocs, got {{reallocs}}");
    assert_eq!(bytes, 0, "expected 0 bytes, got {{bytes}}");
}}
""",
    )

    write(
        dest / "AGENTS.md",
        f"""# {app}

Zero-dependency Rust Wayland app built on `kbit`.

- Framework contract: `{agents_ref}`
- API lookup: `{tools_dir}/kbit-info.py --api [filter]`
- Verify gate: `{tools_dir}/kbit-verify.py . ./target/release/{app} --tabs`
- Keep `#![forbid(unsafe_code)]`, zero crates.io deps, zero heap allocs in `draw_app`.
- Put pure UI in `src/lib.rs`, Wayland wiring in `src/main.rs`.
""",
    )

    write(
        dest / "assets" / f"{app}.desktop",
        f"""[Desktop Entry]
Type=Application
Name={app}
Comment=Lightweight native Wayland application built with kbit
Exec={app}
Icon={app}
Terminal=false
Categories=Utility;
StartupWMClass={app}
""",
    )

    write(
        dest / "assets" / f"{app}.svg",
        """<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64">
  <defs>
    <linearGradient id="bg" x1="0" y1="0" x2="1" y2="1">
      <stop offset="0%" stop-color="#141414"/>
      <stop offset="100%" stop-color="#000000"/>
    </linearGradient>
  </defs>
  <rect x="2" y="2" width="60" height="60" rx="12" fill="url(#bg)" stroke="#2E2E2E" stroke-width="2"/>
  <rect x="14" y="16" width="36" height="8" rx="2" fill="#E6E6E6"/>
  <rect x="14" y="30" width="22" height="6" rx="2" fill="#6EC87A"/>
  <rect x="14" y="42" width="30" height="6" rx="2" fill="#787878"/>
</svg>
""",
    )

    print(f"Scaffolded kbit app '{app}' at {dest}")
    print(f"Next: {tools_dir}/kbit-verify.py {dest} {dest}/target/release/{app} --tabs")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
