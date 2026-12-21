# kbit

An ultra-low-RAM, single-threaded, pure-C11 native Wayland UI micro-framework — built for fast minimalist Linux desktop apps and AI-agent workflows.

- **Pure C11, `Threads=1`, zero `-pthread`**: No OpenGL, EGL, Mesa, GTK, Qt, Cairo, Pango, GLib, ICU, C++, or `libsystemd` direct linkage.
- **Minimalist pure-black aesthetic**: Ships with crisp 8×16 monospace bitmap rendering (with pluggable `kbit_font_backend_t`, styled text flags, expanded UTF-8 glyphs, byte/x hit-testing, word-wrap, selection highlight, focus rings, and nearest/bilinear image blitting), pixel-sharp layout primitives (draggable splits, grids, interactive canvases, generic 2D `kbit_scroll_area`), sortable/resizable/keyboard-navigable tables with horizontal scroll, wrapped selectable text views, multi-line `kbit_text_area` with zero-malloc Undo/Redo and IME preedit, steppers, chips, accordions, deferred top-layer popovers/context menus/dropdowns/tooltips/DnD ghost/toasts, modals, internal drag-and-drop & file drop, easing animations (`0%` idle CPU), and zero-malloc per-frame immediate-mode widgets (`KBIT_UI_MAX_NODES = 384`, `#ifndef`-overridable).
- **Dual Wayland backend**:
  - **Standard UI Canvas mode**: 2-slot `memfd_create` `XRGB8888` SHM ring, `wp_viewporter`, `wp_fractional_scale_v1`, `wp_cursor_shape_v1` (incl. grab, col/row resize, crosshair, not-allowed), `zxdg_decoration_manager_v1` (with automatic minimal CSD fallback), min/max size hints, `zwp_text_input_v3` IME, native `xdg_popup` helpers, clipboard & primary selection read/write, timestamped multi-click & 2D scroll callbacks, and drag-and-drop.
  - **Zero-CPU-Rasterize Subsurface mode**: Sync `wl_subsurface` + `wp_viewporter` attach-once compositing, lazy `ARGB8888` overlay strips, occlusion-safe `wl_surface_frame`, and `xdg-foreign` export for floating portals.
- **Modular UI & pay-only-for-what-you-use**: UI implementation is split into focused units (`src/kbit_ui_core.c`, `kbit_ui_layout.c`, `kbit_ui_widgets.c`, `kbit_ui_text.c`, `kbit_ui_scroll.c`, `kbit_ui_overlay.c` + `kbit_ui_internal.h`) compiled with `-ffunction-sections -fdata-sections` so apps linking with `-Wl,--gc-sections` pay 0 bytes for unused widgets and system modules (`kbit_proc`, `kbit_picker`, `kbit_ipc`, `kbit_toml`, `kbit_test`).
- **Agent-friendly testing, self-discovery & scaffolding**: Built-in `kbit-info` self-discovery/manifest/doctor CLI, `kbit-new` project scaffolder (generates `AGENTS.md`), `kbit-verify` release gate, headless `kbit_test` runner & `make bench` microbenchmark suite, JSON widget tree & capabilities introspection, layer-aware automatic layout linter, zero-dependency pure-C PNG snapshot writer, formal invariant specification ([INVARIANTS.md](INVARIANTS.md)), and optional `KBIT_INSPECT=1` runtime debug socket (`INFO`, `TREE`, `LINT`, `CLICK`, `MOVE`, `DRAG`, `DBLCLICK`, `RCLICK`, `SCROLL`, `HSCROLL`, `KEY`, `TYPE`, `SNAP`, `QUIT`).

## What's New in v0.5

- **Performance breakthroughs & `make bench`**: Hot-path algorithmic and raster optimizations deliver up to **124x** speedups — `kbit_ui_find_node` **124x**, `kbit_test_lint` **105x**, `kbit_text_view` / `kbit_text_area` **71–75x**, `kbit_ui_mouse_move` **68x**, `kbit_font_draw_text` **7x**, `kbit_png_write` **5.8x**, `kbit_draw_image_scaled` bilinear **4.6–4.9x**, and `kbit_toml_parse_str` **3.5x** — backed by a zero-Wayland `make bench` microbenchmark suite (`tests/bench_kbit.c`).
- **-37.4% code reduction with zero API breaks**: Consolidated `src/*.c` from **15,715 → 9,832 LOC** (**-5,883 LOC**) while maintaining 100% public API compatibility and zero extra dynamic dependencies.
- **Formal invariant proofs & regression suite**: Added [INVARIANTS.md](INVARIANTS.md) proving invariants (`INV-1.1`–`INV-9.1`) across raster bounds, UTF-8/text, layout/overlay stacks, input, OS utilities, event loop, and Wayland protocol; fixed **24 counterexamples** and turned every historical bug into a property/regression test (**32/32** unit tests + **15/15** property suites pass under `-O3 -Werror` and ASan+UBSan, `0 [XFAIL]`).
- **Agent Self-Discovery & Runtime Introspection**:
  - New `kbit-info` CLI (`--version`, `--detect`, `--json`, `--api`, `--doc`, `--invariants`, `--doctor`), auto-generated project-local `AGENTS.md` from `kbit-new`, installed `/usr/local/share/kbit/{AGENT.md,INVARIANTS.md}`, and `pkg-config` doc variables (`agent_doc`, `invariants_doc`, `docdir`, `tools_dir`).
  - Header & runtime APIs: `KBIT_VERSION_{MAJOR,MINOR,PATCH,STR}`, `kbit_version_string()`, `kbit_test_capabilities_json(buf, cap)`, `kbit_loop_t.{last_frame_us,frame_count}`, and `KBIT_INSPECT=1` `INFO` command (also audited post-idle by `kbit-verify`).

## Footprint & Verification

| Release | `src/*.c` LOC | Unit + Property Suites | `libkbit.a` | `examples/counter` | `examples/demo` | Extra Dynamic Deps |
|---|---:|---|---:|---:|---:|---|
| **v0.5.0** | **9,832 (-37.4%)** | **32/32 + 15/15** (normal + ASan/UBSan) | **726K** | **197K** | **403K** | **0** |
| v0.4.0 | 15,715 | 27/27 + 11/11 | 695K | 163K | 352K | 0 |
| v0.3.0 | — | 16/16 + 9/9 | 516K | 142K | 253K | 0 |

*(Runtime dynamic libs for `examples/demo`: `wayland-cursor`, `wayland-client`, `m`, `xkbcommon`, `c`, `ffi`; BSS scratch is lazy zero-pages untouched unless popover/text_area/undo is used.)*

## What's New in v0.4

- **Wayland shell, IME & popups**: `kbit_wl_set_min_size` / `kbit_wl_set_max_size`, `zwp_text_input_v3` IME (`on_text_commit`, `on_text_preedit`, `kbit_wl_text_input_enable`), and native `xdg_popup` helpers (`kbit_wl_popup_{create,pixels,present,resize,destroy}`).
- **Font backend, styled text & images**: `kbit_font_backend_t` (`kbit_font_{set,get}_backend`), `KBIT_TEXT_{NORMAL,BOLD,ITALIC,UNDERLINE,STRIKE}`, `kbit_font_draw_text_styled`, `kbit_draw_text_styled{,_clipped}`, expanded UTF-8 glyphs, `kbit_image_t` / `kbit_img_fmt_t` (`XRGB8888`, `ARGB8888`, `RGBA8888`), and `kbit_draw_image` / `kbit_draw_image_scaled` (nearest & fixed-point bilinear with alpha).
- **2D scroll & nested deferred overlays**: `kbit_scroll_area_t` (`kbit_scroll_area_{begin,end}` with auto-height), nested overlay stack (`KBIT_UI_OVERLAY_STACK_MAX = 4`), and deferred top-layer draw order (`popover -> context_menu -> dropdown -> tooltip -> dnd ghost -> toast`).
- **Text editing & table upgrades**: Per-widget persistent text state slots, zero-malloc Undo/Redo ring (`Ctrl+Z`/`Ctrl+Shift+Z`/`Ctrl+Y`), IME preedit underline & commit (`kbit_ui_ime_{preedit,commit}`), multi-line `kbit_text_area` (`kbit_text_area_opts_t`), `kbit_table_set_scroll_x`, and `kbit_table_nav`.
- **DnD, animations & diagnostics**: `kbit_dnd_source` / `kbit_dnd_target` with ghost rendering, `kbit_ui_drop_files` / `kbit_ui_take_drop`, `kbit_anim_t` (`kbit_anim_{set,step}`, `kbit_ease_t`, 0% idle CPU via `kbit_ui_next_timer_ms`), `kbit_ui_overflowed` / `kbit_ui_overflow_count` (flagged by `kbit_test_lint`), and `kbit_test_{drop_files,ime_preedit,ime_commit}`.
- **Verified footprint & tests (`a1edcf1`)**: **27/27** unit tests and **11/11** property suites pass under `-O3` and ASan+UBSan (`0 [XFAIL]`); `libkbit.a` **695K**, `examples/counter` **163K**, `examples/demo` **352K** (BSS scratch is lazy zero-pages, untouched unless popover/text_area/undo is used), zero extra dynamic deps (`wayland-cursor`, `wayland-client`, `m`, `xkbcommon`, `c`, `ffi`).

## What's New in v0.3

- **Interactive pointer & selection**: `on_pointer_button_time`, `on_scroll_xy`, dirty-returning `kbit_ui_mouse_move`, multi-click & multi-button bitmasks, `kbit_ui_shortcut`, `kbit_ui_set_time`, 5 new cursor shapes, and Wayland primary selection (`kbit_wl_primary_{read,write}`, `kbit_ui_set_primary_cb`).
- **Text & font helpers**: `kbit_font_x_for_byte`, `kbit_font_byte_for_x`, `kbit_font_wrap_next`, `kbit_draw_text_selected`, `kbit_draw_scrollbar_h`, `kbit_draw_focus_ring`, `kbit_text_input_ex` (`prefix`, `locked_suffix`, `password`, `read_only`, `auto_focus`, `out_submitted`), `kbit_label_selectable`, and wrapped scrollable `kbit_text_view`.
- **Layout, tables & scroll**: `kbit_split_begin_drag`, `kbit_grid_*`, interactive `kbit_canvas_*`, draggable scrollbar thumbs/track clicks/fractional wheel in `kbit_scroll_list_*`, `kbit_scroll_section`, and sortable/resizable `kbit_table_*`.
- **Widgets & overlays**: `kbit_stepper_i`, `kbit_chip`, `kbit_accordion_*`, `kbit_popover_*`, `kbit_context_menu_*`, `kbit_dropdown`, and hover `kbit_tooltip`.
- **Verified footprint & tests (`d3a773c`)**: **16/16** unit tests and **9/9** property suites pass under `-O3` and ASan+UBSan (`0 [XFAIL]`); `libkbit.a` **516K**, `examples/counter` **142K**, `examples/demo` **253K**, zero extra dynamic dependencies.

## Dependencies

Build-time:
- C11 compiler (`gcc` or `clang`), `make`, `pkg-config`
- `wayland`, `wayland-protocols`, `libxkbcommon`

Runtime (for pure `kbit` UI apps — ~8 shared libraries total):
- `wayland-client`, `wayland-cursor`, `xkbcommon`, `libm`, `libc`

On Arch Linux:
```bash
sudo pacman -S gcc make pkgconf wayland wayland-protocols libxkbcommon
```

## Building & Testing

```bash
make
make test
make test-asan
make bench
```

Run the included examples on Wayland:
```bash
./examples/counter
./examples/demo
```

Run project diagnostics & the one-command Verification Gate:
```bash
./tools/kbit-info.sh --doctor .
./tools/kbit-verify.sh . ./examples/demo
```

## Installing

```bash
sudo make install
```

This installs:
- `/usr/local/lib/libkbit.a`
- `/usr/local/include/kbit.h` and `/usr/local/include/kbit_wl.h`
- `/usr/local/lib/pkgconfig/kbit.pc` (and symlinks `/usr/lib/pkgconfig/kbit.pc` when present; exports `agent_doc`, `invariants_doc`, `docdir`, and `tools_dir`)
- `/usr/local/bin/kbit-new`, `/usr/local/bin/kbit-verify`, and `/usr/local/bin/kbit-info`
- `/usr/local/share/kbit/AGENT.md` and `/usr/local/share/kbit/INVARIANTS.md`

Uninstall with:
```bash
sudo make uninstall
```

## Creating a New App

Scaffold a complete project in 1 second:
```bash
kbit-new myapp ./myapp
cd ./myapp
make CFLAGS="-O3 -pipe -Werror"
make test && make test-asan
kbit-verify . ./myapp
```

Or compile a single-file app via `pkg-config`:
```bash
gcc -std=c11 -D_GNU_SOURCE -O3 -Wall -Wextra -ffunction-sections -fdata-sections \
    main.c $(pkg-config --cflags --libs kbit) -Wl,--gc-sections -o myapp
```

Or link against a local checkout (`KBIT_DIR ?= ../kbit`):
```makefile
CFLAGS  += -I$(KBIT_DIR)/include -ffunction-sections -fdata-sections
LDFLAGS += -Wl,--gc-sections
LIBS    += $(KBIT_DIR)/libkbit.a $(shell pkg-config --libs wayland-client wayland-cursor xkbcommon) -lm
```

For the full API cheat sheet, self-discovery commands, starter template, widget recipes, and headless testing guide, see [AGENT.md](AGENT.md). For formally proved invariants and regression/property test coverage, see [INVARIANTS.md](INVARIANTS.md).
