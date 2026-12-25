# kbit

A pure-Rust, zero-crates.io-dependency, single-threaded (`Threads=1`), ultra-low-RAM (~7.6–8.0 MiB live Wayland RSS), pure-software native Wayland UI toolkit — built for fast minimalist Linux desktop apps and AI-agent workflows.

## Core Highlights

- **`#![forbid(unsafe_code)]` core & apps**: The entire `kbit-core` crate and every application (`src/lib.rs` and `src/main.rs`) forbid `unsafe` at compile time. All Wayland and POSIX FFI is strictly isolated inside `kbit`.
- **Zero crates.io dependencies**: Pure Rust (edition 2024) using only `std` and `kbit`/`kbit-core` (`git = "https://github.com/1kaye/kbit.git"` or local path). Release builds default to `opt-level = 3`, `lto = "fat"`, `codegen-units = 1`, `panic = "abort"`, and `strip = "symbols"`. The `kbit` crate enables the `inspect` Cargo feature (`KBIT_INSPECT`) by default; disable it with `default-features = false` (`--no-default-features`) for minimal release builds.
- **Single-threaded (`Threads=1`, `0%` idle CPU)**: Poll-driven `EventLoop` (and `kbit::app::{AppCtx, run_app, run_app_with, default_callbacks}`) with zero background threads — no `std::thread`, `tokio`, `rayon`, or `async_std`.
- **Zero-alloc steady-state frames (`INV-1.1`)**: Steady-state layout, widget interaction, text editing/undo, scrolling, rasterization, and layout linting perform **0 heap allocations**, proved deterministically via a custom `#[global_allocator]` in `kbit-core/tests/zero_alloc_frame.rs` and per-app `tests/zero_alloc_frame.rs`. Stack-allocated `SmallStr` aliases (`IdStr`, `LabelStr`, `ValueStr`, `ToastStr`, `ImeStr`, `DropFilesStr`) and `kfmt!` eliminate frame-time string allocations.
- **Pure-software 34-widget closure-scoped immediate-mode UI**: 100% logical-pixel `UiFrame` API (`0` = fill-available) with closure-scoped containers (`topbar`, `statusbar`, `body`, `row`, `col`, `hbox`, `panel`, `split`/`split_drag`, `grid`, `table`, `accordion`, `canvas` with per-frame `CanvasState::{delta_x, delta_y}`, `popover`, `context_menu`), borrow-clean value-in/value-out `scroll_area`, `scroll_list`, and `modal` (`ModalOutcome` with built-in Escape dismissal), internal-state scrollable `dropdown` (no `&mut open`, arbitrary option count), layout & drop helpers (`form_row`, `wrap_row`, `right`, `right_button`, `right_badge`, `right_label`, `measure_text_w`, `cell_text_right`, `take_drop_str`, strict `kbit_core::decode_uri`), typed outcomes (`InputOutcome`, `ChipOutcome`, `TableNavOutcome`, `DndTargetOutcome`, `SplitOutcome`, `PopoverOutcome`, `ModalOutcome`, `MenuState`, `ListItem`, `TableRow`), crisp 8×16 monospace bitmap font (with pluggable `FontBackend`, styled text flags, UTF-8 hit-testing and wrapping, selection highlight, and focus rings), nearest & premultiplied bilinear image blitting, multi-line `text_area` with zero-alloc circular Undo/Redo, steppers, easing animations (`Anim`/`Ease`), and deferred top-layer overlays (`popover -> context_menu -> dropdown -> tooltip -> dnd ghost -> toast`).
- **Native Wayland protocols & dual presentation modes**:
  - Protocols: `xdg-shell`, `xdg-decoration-unstable-v1` (with automatic minimal CSD fallback via `handle_csd_control`/`handle_csd_resize`), `viewporter`, `fractional-scale-v1`, `cursor-shape-v1`, `primary-selection-unstable-v1`, `text-input-unstable-v3` (dedicated 128 B `ime_commit` & preedit), `xdg-foreign-unstable-v2`, native `xdg_popup`, clipboard, and drag-and-drop.
  - **Mode 1 (Standard SHM UI Canvas)**: 2-slot `memfd_create` `XRGB8888` SHM buffer ring (with busy-slot retirement and zero-damage commit skip) for crisp software-rendered UIs.
  - **Mode 2 (Zero-CPU-Rasterize Subsurface/Viewporter)**: Synchronized `wl_subsurface` + `wp_viewporter` attach-once compositing with lazy `ARGB8888` overlay strips and `xdg-foreign` export for floating portals.
- **Built-in zero-dep CUPS printing & 1-page PDF 1.4 (`+0` `ldd` deps)**: Pure `#![forbid(unsafe_code)]` print options (`PaperSize::{A4, A5, A6, A3, B5, Letter, Legal, Tabloid, Photo4x6, Photo5x7, F4, Custom}`, `Orientation::{Portrait, Landscape, Auto}`), CUPS parsers/validators, WYSIWYG `PagePlacement` layout math, and single-allocation 1-page PDF 1.4 composition (`compose_image_pdf`, `/DCTDecode` passthrough `compose_jpeg_pdf`) in `kbit_core::print`, paired with non-blocking `EventLoop`-friendly `PrintTask` / `PrintTaskQueue` execution (Architecture 1: embedded custom print UIs) and detached `launch_kprint` handoff to standalone `kprint` (Architecture 2) in `kbit::print`.

## Performance & Footprint

Measured on AMD Ryzen 5 3550H across `N = 7` alternating runs against the previous C11 implementation:

| Metric | Verified Result |
|---|---|
| Microbenchmark geomean (portable release) | **`1.426x`** faster than the previous C11 implementation |
| Microbenchmark geomean (`-C target-cpu=native`) | **`1.453x`** faster than the previous C11 implementation |
| Live Wayland RSS (`VmRSS`) | **~7.6–8.0 MiB** |
| Thread count (`Threads`) | **`1`** (`0%` idle CPU) |
| Runtime shared libraries (`ldd`) | **8** (`wayland-client`, `wayland-cursor`, `xkbcommon`, `libm`, `libc`, `libffi`, `libgcc_s`, dynamic linker) |
| Heavyweight dependencies | **0** — no GPU/OpenGL/Vulkan/EGL/Mesa, GTK, Qt, Cairo, Pango, GLib, ICU, C++, or `tokio` |

Reproduce the microbenchmark suite locally (zero Wayland display required):

```bash
cargo run --release -p kbit-bench
RUSTFLAGS="-C target-cpu=native" cargo run --release -p kbit-bench
```

## System Prerequisites

Build-time tools and Wayland client libraries:
- `rustc` and `cargo` with Rust **edition 2024** support (Rust 1.85+)
- `wayland`, `wayland-protocols` (with `wayland-scanner`), `libxkbcommon`, `pkg-config` (`pkgconf`), and a system C toolchain (`cc`/`ar`, used only by `kbit/build.rs` to compile `wayland-scanner` protocol glue)
- `python3` (for the `tools/` DX CLIs)

Install system packages:

- **Arch Linux**:
  ```bash
  sudo pacman -S wayland wayland-protocols libxkbcommon pkgconf gcc rust
  ```
- **Debian / Ubuntu**:
  ```bash
  sudo apt install libwayland-dev wayland-protocols libxkbcommon-dev pkg-config build-essential
  ```
- **Fedora**:
  ```bash
  sudo dnf install wayland-devel wayland-protocols-devel libxkbcommon-devel pkgconf-pkg-config gcc
  ```

*(Install a Rust 1.85+ toolchain via `rustup` if your distribution ships an older `rustc`.)*

## Repository Layout

```text
.
├── Cargo.toml                 # Workspace root (kbit-core, kbit, kbit-bench) & release profile
├── kbit-core/                 # #![forbid(unsafe_code)] UI, draw, font, toml, print, test_harness + parity/zero-alloc tests
├── kbit/                      # Native Wayland (wl, ShmBuffer), EventLoop (loop_ev), app runner, ipc, proc_sys, picker, watch, print
├── kbit-bench/                # Zero-Wayland microbenchmark suite
├── examples/
│   ├── counter/               # Minimal stateful counter app (AppConfig + run_app)
│   ├── demo/                  # Full 34-widget showcase, overlays, tables, text_area, DnD, popovers
│   ├── sysmon/                # Live Linux system monitor with charts, tables, timers, PNG snapshot
│   ├── logview/               # High-throughput log viewer with virtualized scroll list & file picker
│   └── print_demo/            # WYSIWYG page canvas, CUPS options/queue, 1-page PDF 1.4 export & launch_kprint
├── tools/
│   ├── kbit-info.py           # Live JSON manifest, --api extractor, --detect, --doctor, --invariants
│   ├── kbit-new.py            # Zero-dep, zero-alloc Rust app scaffolder
│   └── kbit-verify.py         # Single-command build, test, doctor, ldd, RSS & live inspect gate
├── AGENTS.md                  # Compact agent contract & 5 critical rules
└── INVARIANTS.md              # Formally proved invariants (INV-1.1..INV-9.1)
```

## Quickstart

### Build & Test the Workspace

```bash
cargo test --workspace
cargo run --release -p kbit-bench
```

### Run & Test the 5 Standalone Examples

Each example is a self-contained crate with its own headless integration tests (`tests/app_test.rs`) and zero-alloc frame proof (`tests/zero_alloc_frame.rs`):

```bash
# Run headless tests + zero-alloc proofs
cargo test --manifest-path examples/counter/Cargo.toml
cargo test --manifest-path examples/demo/Cargo.toml
cargo test --manifest-path examples/sysmon/Cargo.toml
cargo test --manifest-path examples/logview/Cargo.toml
cargo test --manifest-path examples/print_demo/Cargo.toml

# Launch on Wayland
cargo run --release --manifest-path examples/counter/Cargo.toml
cargo run --release --manifest-path examples/demo/Cargo.toml
cargo run --release --manifest-path examples/sysmon/Cargo.toml
cargo run --release --manifest-path examples/logview/Cargo.toml
cargo run --release --manifest-path examples/print_demo/Cargo.toml
```

### Scaffold, Inspect & Verify a New App

```bash
# 1. Inspect toolkit manifest, APIs, invariants, or audit hygiene
./tools/kbit-info.py --json
./tools/kbit-info.py --api slider
./tools/kbit-info.py --invariants
./tools/kbit-info.py --doctor .

# 2. Scaffold a clean zero-dep, zero-alloc app
./tools/kbit-new.py myapp ./myapp

# 3. Build, test, and run the full verification gate (doctor + cargo test + zero-alloc + ldd + live Wayland RSS/idle/lint)
cargo build --release --manifest-path ./myapp/Cargo.toml
./tools/kbit-verify.py ./myapp ./myapp/target/release/myapp
# Headless / CI environments without a Wayland compositor:
./tools/kbit-verify.py ./myapp ./myapp/target/release/myapp --skip-live
```

## Minimal Example

Add `kbit` from GitHub in `Cargo.toml`:

```toml
[dependencies]
kbit = { git = "https://github.com/1kaye/kbit.git" }
kbit-core = { git = "https://github.com/1kaye/kbit.git" }
```

Keep pure UI logic in `src/lib.rs` (zero Wayland imports, easily headless-tested) and thin Wayland wiring in `src/main.rs`:

```rust
// src/lib.rs
#![forbid(unsafe_code)]

use kbit_core::kfmt;
use kbit_core::types::BtnStyle;
use kbit_core::ui::UiFrame;

#[derive(Default)]
pub struct AppState {
    pub count: i32,
}

pub fn draw_app(frame: &mut UiFrame<'_, '_>, app: &mut AppState) {
    let theme = frame.theme;

    frame.topbar("topbar", 34, |f| {
        f.label("brand", "kbit counter", theme.accent);
    });

    frame.body("body", 24, 16, 12, |f| {
        let count_lbl = kfmt!("Count: {}", app.count);
        f.label("count_lbl", count_lbl.as_str(), theme.text_pri);

        f.row("controls", 32, 8, |f| {
            if f.button("btn_dec", "- Decrement", BtnStyle::Normal) {
                app.count -= 1;
            }
            if f.button("btn_inc", "+ Increment", BtnStyle::Primary) {
                app.count += 1;
            }
            if f.right_button("btn_reset", "Reset", BtnStyle::Danger) {
                app.count = 0;
                f.toast("Counter reset to 0", 2000);
            }
        });
    });
}
```

```rust
// src/main.rs
#![forbid(unsafe_code)]

use kbit::app::{AppConfig, run_app};
use myapp::{AppState, draw_app};
use std::process::ExitCode;

fn main() -> ExitCode {
    let cfg = AppConfig {
        app_id: "myapp".to_string(),
        title: "myapp".to_string(),
        init_w: 460,
        init_h: 220,
        min_w: 320,
        min_h: 180,
        ..AppConfig::default()
    };
    run_app(cfg, AppState::default(), draw_app)
}
```

## Headless Testing & Live Inspection (`KBIT_INSPECT=1`)

### Headless Testing (`TestHarness` & `zero_alloc_frame`)

`kbit_core::test_harness::TestHarness` (`TestHarness::new` / `TestHarness::new_logical`) renders frames into an offscreen pixel buffer with no Wayland display, simulates clicks/drags/scrolls/keys/IME/drops, runs the layer-aware layout linter (`Oob`, `Overlap`, `ZeroSize`, `DupId`, `ClippedLabel`, `node_overflow`), and writes zero-dependency PNG snapshots:

```rust
use kbit_core::test_harness::TestHarness;
use myapp::{AppState, draw_app};
use std::path::Path;

#[test]
fn counter_flow_and_hidpi_lint() {
    let mut t = TestHarness::new(460, 220, 1).expect("harness init");
    let mut st = AppState::default();

    t.frame(|f| draw_app(f, &mut st));
    t.assert_clean();

    assert!(t.click("btn_inc", |f| draw_app(f, &mut st)));
    assert_eq!(st.count, 1);

    assert!(t.resize(920, 440, 2));
    t.frame(|f| draw_app(f, &mut st));
    t.assert_clean();

    assert!(t.write_png(Path::new("/tmp/myapp_test.png")));
}
```

Every scaffolded app and example also ships `tests/zero_alloc_frame.rs`, which installs a counting `#[global_allocator]` to assert `(allocs, reallocs, bytes) == (0, 0, 0)` across steady-state frames.

### Live Runtime Inspection (`KBIT_INSPECT=1`)

Enabled by default via the `inspect` Cargo feature in `kbit` (omit with `default-features = false` / `--no-default-features` in minimal release builds). Launch any `kbit` app with `KBIT_INSPECT=1` to expose a non-blocking per-PID Unix debug socket (`$XDG_RUNTIME_DIR/kbit-inspect-<pid>.sock`) supporting:

- `INFO` — version, limits, viewport, `last_frame_us`, `frame_count`, overflow state
- `TREE` — full JSON widget tree (IDs, kinds, rects, layers, focus)
- `LINT` — live layout lint report
- `CLICK`, `DBLCLICK`, `RCLICK`, `MOVE`, `DRAG`, `SCROLL`, `HSCROLL`, `KEY`, `TYPE` — synthetic input injection by widget ID or pixel coordinates
- `SNAP <path.png>` — offscreen PNG snapshot of the live UI
- `QUIT` — clean shutdown

`./tools/kbit-verify.py` automates this entire live check alongside `Threads=1`, `VmRSS`, post-idle `frame_count`, and `ldd` auditing.

## Documentation

- [AGENTS.md](AGENTS.md) — Compact agent contract, DX CLI quick reference, and the 5 critical rules.
- [INVARIANTS.md](INVARIANTS.md) — Formally proved safety, memory, layout, text, OS utility, and Wayland protocol invariants (`INV-1.1`–`INV-9.1`).
