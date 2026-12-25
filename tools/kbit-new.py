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

use kbit_core::{{decode_uri, kfmt}};
use kbit_core::types::{{BtnStyle, InputOutcome, LabelStr, Rect, ScrollState}};
use kbit_core::ui::UiFrame;

pub const ITEM_COUNT: usize = 48;
const TABS: [&str; 3] = ["Overview", "List", "Settings"];

pub struct AppState {{
    pub tab: usize,
    pub count: i32,
    pub enabled: bool,
    pub gain: f32,
    pub search: String,
    pub filtered: Vec<usize>,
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
            filtered: (0..ITEM_COUNT).collect(),
            list: ScrollState::default(),
            show_modal: false,
            dropped: String::with_capacity(128),
            status_note: LabelStr::from_str_trunc("Ready"),
        }}
    }}

    pub fn rebuild_filter(&mut self) {{
        self.filtered.clear();
        let mut lbl = LabelStr::new();
        for i in 0..ITEM_COUNT {{
            let txt = kfmt!(&mut lbl, "Entry #{{:02}}", i + 1);
            if eq_ignore_ascii_contains(txt, self.search.as_str()) {{
                self.filtered.push(i);
            }}
        }}
        self.list.scroll_px = 0;
        if self.list.selected_idx >= self.filtered.len() {{
            self.list.selected_idx = 0;
        }}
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
    let meta = frame.canvas_meta();
    if let Some(raw_drop) = frame.take_drop_str(Rect::new(0, 0, meta.w, meta.h)) {{
        app.dropped.clear();
        if let Some(first) = raw_drop.as_str().lines().find(|l| !l.trim().is_empty()) {{
            if let Some(decoded) = decode_uri(first) {{
                app.dropped.push_str(&decoded);
            }} else {{
                app.dropped.push_str(first.trim());
            }}
        }}
        app.status_note.set("File dropped");
    }}

    frame.topbar("topbar", 34, |f| {{
        f.label("brand", "{app}", t.accent);
        let badge_txt = if app.enabled {{ "ACTIVE" }} else {{ "PAUSED" }};
        let _ = f.right_badge(
            "status_badge",
            badge_txt,
            if app.enabled {{ t.green }} else {{ t.text_sec }},
            if app.enabled {{ t.green_bg }} else {{ t.pill_bg }},
            if app.enabled {{ t.green_bdr }} else {{ t.pill_bdr }},
            false,
        );
    }});

    frame.body("body", 24, 16, 10, |f| {{
        f.tabs("nav", &TABS, &mut app.tab);
        f.divider();

        match app.tab {{
            0 => draw_overview(f, app),
            1 => draw_list(f, app),
            _ => draw_settings(f, app),
        }}
    }});

    let mut keep_modal = app.show_modal;
    let modal = frame.modal("confirm_modal", "Confirm Reset", 340, 150, app.show_modal, |f| {{
        f.label("modal_msg", "Reset counter to zero?", t.text_pri);
        f.spacer(6);
        f.row("modal_btns", 30, 8, |f| {{
            if f.button("modal_cancel", "Cancel", BtnStyle::Normal) {{
                keep_modal = false;
            }}
            if f.right_button("modal_ok", "Reset", BtnStyle::Danger) {{
                app.count = 0;
                keep_modal = false;
                app.status_note.set("Counter reset");
                f.toast("Counter reset to 0", 1800);
            }}
        }});
    }});
    app.show_modal = modal.open && keep_modal;

    frame.statusbar("status", 24, |f| {{
        let hint = kfmt!(
            "{{}} | count={{}} | gain={{:.2}}",
            app.status_note.as_str(),
            app.count,
            app.gain
        );
        f.label("hint", hint.as_str(), t.text_sec);
        let items_info = kfmt!("{{}}/{{}} items", app.filtered.len(), ITEM_COUNT);
        if f.remaining_w() >= f.measure_text_w(items_info.as_str()) + 12 {{
            f.right_label("items_info", items_info.as_str(), t.text_sec);
        }}
    }});
}}

fn draw_overview(frame: &mut UiFrame<'_, '_>, app: &mut AppState) {{
    let t = frame.theme;
    frame.panel("overview_card", 0, 0, 12, 10, |f| {{
        let count_lbl = kfmt!("Count: {{}}", app.count);
        f.label("count_lbl", count_lbl.as_str(), t.text_pri);

        f.row("actions", 32, 8, |f| {{
            if f.button("btn_dec", "- Dec", BtnStyle::Normal) {{
                app.count -= 1;
                app.status_note.set("Decremented");
            }}
            if f.button("btn_inc", "+ Inc", BtnStyle::Primary) {{
                app.count += 1;
                app.status_note.set("Incremented");
            }}
            if f.right_button("btn_modal", "Reset...", BtnStyle::Danger) {{
                app.show_modal = true;
            }}
        }});

        f.toggle("tog_enabled", "Enable live updates", &mut app.enabled);
        f.slider_f("sld_gain", "Gain", &mut app.gain, 0.0, 1.0, 260);
        if f.button("btn_toast", "Show toast", BtnStyle::Ghost) {{
            f.toast("Zero-alloc frame active", 1800);
        }}
    }});
}}

fn draw_list(frame: &mut UiFrame<'_, '_>, app: &mut AppState) {{
    let t = frame.theme;
    frame.form_row("filter_row", "Filter", 64, |f| {{
        let out: InputOutcome =
            f.text_input("search_input", &mut app.search, 64, Some("Filter items..."), 240);
        if out.changed {{
            app.rebuild_filter();
        }}
        if out.submitted {{
            app.status_note.set("Filter applied");
            f.toast("Filter applied", 1500);
        }}
    }});
    frame.scroll_section("ITEMS");

    let mut lbl = LabelStr::new();
    app.list = frame.scroll_list(
        "item_list",
        app.list,
        app.filtered.len(),
        24,
        0,
        |f, vis_idx, item| {{
            let entry_idx = app.filtered[vis_idx];
            let txt = kfmt!(&mut lbl, "Entry #{{:02}}", entry_idx + 1);
            let col = if item.selected {{ t.accent }} else {{ t.text_pri }};
            f.list_item_text(&item, txt, col);
            if item.clicked {{
                app.status_note = lbl;
                f.toast(lbl.as_str(), 1500);
            }}
        }},
    );
}}

fn draw_settings(frame: &mut UiFrame<'_, '_>, app: &mut AppState) {{
    let t = frame.theme;
    frame.panel("settings_card", 0, 0, 12, 10, |f| {{
        f.label("settings_hdr", "Runtime Preferences", t.text_pri);
        f.form_row("set_mode_row", "Active mode", 110, |f| {{
            f.toggle("set_enabled", "Enabled", &mut app.enabled);
        }});
        f.slider_f("set_gain", "Default gain", &mut app.gain, 0.0, 1.0, 260);
        if !app.dropped.is_empty() {{
            let msg = kfmt!("Last drop: {{}}", app.dropped.as_str());
            f.label("drop_lbl", msg.as_str(), t.text_sec);
        }}
    }});
}}
""",
    )

    write(
        dest / "src" / "main.rs",
        f"""#![forbid(unsafe_code)]

use {lib_ident}::{{AppState, draw_app}};
use kbit::app::{{AppConfig, run_app}};
use std::process::ExitCode;

fn main() -> ExitCode {{
    let cfg = AppConfig {{
        app_id: "{app}".to_string(),
        title: "{app}".to_string(),
        init_w: 680,
        init_h: 440,
        min_w: 420,
        min_h: 280,
        enable_dnd: true,
        enable_clipboard: true,
        ..AppConfig::default()
    }};
    run_app(cfg, AppState::new(), draw_app)
}}
""",
    )

    write(
        dest / "tests" / "app_test.rs",
        f"""use {lib_ident}::{{AppState, draw_app}};
use kbit_core::test_harness::TestHarness;
use kbit_core::types::{{KEY_ESCAPE, KEY_RETURN}};
use std::path::PathBuf;

#[test]
fn app_flow_and_hidpi_lint() {{
    let mut t = TestHarness::new(680, 440, 1).expect("harness init");
    let mut st = AppState::new();

    t.frame(|f| draw_app(f, &mut st));
    t.assert_clean();

    assert!(t.click("btn_inc", |f| draw_app(f, &mut st)));
    assert_eq!(st.count, 1);

    assert!(t.click("tog_enabled", |f| draw_app(f, &mut st)));
    assert!(!st.enabled);

    let prev_gain = st.gain;
    assert!(t.drag("sld_gain", 0.9, 0.5, |f| draw_app(f, &mut st)));
    assert!(st.gain > prev_gain, "gain did not sync: {{prev_gain}} -> {{}}", st.gain);

    assert!(t.click("btn_modal", |f| draw_app(f, &mut st)));
    assert!(st.show_modal);
    t.assert_clean();
    t.key(KEY_ESCAPE, 0, |f| draw_app(f, &mut st));
    assert!(!st.show_modal);
    assert_eq!(st.count, 1);

    assert!(t.click("btn_modal", |f| draw_app(f, &mut st)));
    assert!(st.show_modal);
    assert!(t.click("modal_ok", |f| draw_app(f, &mut st)));
    assert!(!st.show_modal);
    assert_eq!(st.count, 0);

    assert!(t.click("nav_1", |f| draw_app(f, &mut st)));
    assert_eq!(st.tab, 1);
    t.assert_clean();

    assert!(t.click("search_input", |f| draw_app(f, &mut st)));
    t.type_text("0", |f| draw_app(f, &mut st));
    assert_eq!(st.search, "0");
    assert_eq!(st.filtered.len(), 13);
    t.key(KEY_RETURN, 0, |f| draw_app(f, &mut st));
    assert_eq!(st.status_note.as_str(), "Filter applied");
    t.scroll(Some("item_list"), 2.0, |f| draw_app(f, &mut st));
    t.assert_clean();

    t.drop_files(20, 20, "file:///tmp/hello%20world.txt\\r\\n");
    t.frame(|f| draw_app(f, &mut st));
    assert_eq!(st.dropped, "/tmp/hello world.txt");

    assert!(t.click("nav_2", |f| draw_app(f, &mut st)));
    assert_eq!(st.tab, 2);
    t.assert_clean();

    assert!(t.resize(1360, 880, 2));
    for tab in 0..3 {{
        st.tab = tab;
        t.frame(|f| draw_app(f, &mut st));
        t.assert_clean();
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
use std::cell::Cell;
use std::sync::atomic::{{AtomicUsize, Ordering}};

struct CountingAlloc;

thread_local! {{
    static TRACK_THIS_THREAD: Cell<bool> = const {{ Cell::new(false) }};
}}

static ALLOCS: AtomicUsize = AtomicUsize::new(0);
static REALLOCS: AtomicUsize = AtomicUsize::new(0);
static BYTES: AtomicUsize = AtomicUsize::new(0);

#[inline]
fn record_alloc(size: usize, is_realloc: bool) {{
    if TRACK_THIS_THREAD.try_with(Cell::get).unwrap_or(false) {{
        if is_realloc {{
            REALLOCS.fetch_add(1, Ordering::Relaxed);
        }} else {{
            ALLOCS.fetch_add(1, Ordering::Relaxed);
        }}
        BYTES.fetch_add(size, Ordering::Relaxed);
    }}
}}

#[global_allocator]
static GLOBAL: CountingAlloc = CountingAlloc;

#[allow(unsafe_code)]
unsafe impl GlobalAlloc for CountingAlloc {{
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {{
        record_alloc(layout.size(), false);
        unsafe {{ System.alloc(layout) }}
    }}

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {{
        record_alloc(layout.size(), false);
        unsafe {{ System.alloc_zeroed(layout) }}
    }}

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {{
        unsafe {{ System.dealloc(ptr, layout) }}
    }}

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {{
        record_alloc(new_size, true);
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
    st.show_modal = true;
    t.frame(|f| draw_app(f, &mut st));
    st.show_modal = false;
    t.frame(|f| draw_app(f, &mut st));

    ALLOCS.store(0, Ordering::SeqCst);
    REALLOCS.store(0, Ordering::SeqCst);
    BYTES.store(0, Ordering::SeqCst);
    TRACK_THIS_THREAD.with(|c| c.set(true));

    for i in 0..20 {{
        st.tab = i % 3;
        st.show_modal = i == 19;
        t.frame(|f| draw_app(f, &mut st));
    }}

    TRACK_THIS_THREAD.with(|c| c.set(false));
    let allocs = ALLOCS.load(Ordering::SeqCst);
    let reallocs = REALLOCS.load(Ordering::SeqCst);
    let bytes = BYTES.load(Ordering::SeqCst);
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
- Keep `#![forbid(unsafe_code)]`, zero crates.io deps, zero heap allocs in `draw_app` (use `kfmt!` / `SmallStr`).
- Use the closure-scoped 100% logical-px `UiFrame` API (`topbar`, `body`, `statusbar`, `row`, `panel`, value-in/out `scroll_list`/`scroll_area`/`modal`, `form_row`, `right_button`, `right_label`, `measure_text_w`, `take_drop_str`, `frame.toast`).
- Put pure UI in `src/lib.rs`, thin `kbit::app::{{run_app, run_app_with}}` wiring in `src/main.rs`.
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
