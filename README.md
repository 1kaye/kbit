# kbit

An ultra-low-RAM, single-threaded, pure-C11 native Wayland UI micro-framework — built for fast minimalist Linux desktop apps and AI-agent workflows.

- **Pure C11, `Threads=1`, zero `-pthread`**: No OpenGL, EGL, Mesa, GTK, Qt, Cairo, Pango, GLib, ICU, C++, or `libsystemd` direct linkage.
- **Minimalist pure-black aesthetic**: Ships with crisp 8×16 monospace bitmap rendering (with byte/x hit-testing, word-wrap, selection highlight, and focus rings), pixel-sharp layout primitives (draggable splits, grids, interactive canvases), sortable/resizable tables, wrapped selectable text views, steppers, chips, accordions, popovers, context menus, dropdowns, tooltips, modals, draggable scrollbars, sectioned scroll lists, rich single-line text editing (`kbit_text_input_ex` with prefix/locked_suffix/password/read_only), and zero-malloc per-frame immediate-mode widgets (`KBIT_UI_MAX_NODES = 384`, `#ifndef`-overridable).
- **Dual Wayland backend**:
  - **Standard UI Canvas mode**: 2-slot `memfd_create` `XRGB8888` SHM ring, `wp_viewporter`, `wp_fractional_scale_v1`, `wp_cursor_shape_v1` (incl. grab, col/row resize, crosshair, not-allowed), `zxdg_decoration_manager_v1` (with automatic minimal CSD fallback), clipboard & primary selection read/write, timestamped multi-click & 2D scroll callbacks, and drag-and-drop.
  - **Zero-CPU-Rasterize Subsurface mode**: Sync `wl_subsurface` + `wp_viewporter` attach-once compositing, lazy `ARGB8888` overlay strips, occlusion-safe `wl_surface_frame`, and `xdg-foreign` export for floating portals.
- **Modular UI & pay-only-for-what-you-use**: UI implementation is split into focused units (`src/kbit_ui_core.c`, `kbit_ui_layout.c`, `kbit_ui_widgets.c`, `kbit_ui_text.c`, `kbit_ui_scroll.c`, `kbit_ui_overlay.c` + `kbit_ui_internal.h`) compiled with `-ffunction-sections -fdata-sections` so apps linking with `-Wl,--gc-sections` pay 0 bytes for unused widgets and system modules (`kbit_proc`, `kbit_picker`, `kbit_ipc`, `kbit_toml`, `kbit_test`).
- **Agent-friendly testing & scaffolding**: Built-in `kbit-new` project scaffolder, `kbit-verify` release gate, headless `kbit_test` runner (move/drag/right-/middle-/double-/triple-click, hscroll, timer advance, `kbit_test_resize` for HiDPI), JSON widget tree introspection, layer-aware automatic layout linter, zero-dependency pure-C PNG snapshot writer, and optional `KBIT_INSPECT=1` runtime debug socket (`TREE`, `LINT`, `CLICK`, `MOVE`, `DRAG`, `DBLCLICK`, `RCLICK`, `SCROLL`, `HSCROLL`, `KEY`, `TYPE`, `SNAP`, `QUIT`).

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
```

Run the included examples on Wayland:
```bash
./examples/counter
./examples/demo
```

Run the one-command Verification Gate:
```bash
./tools/kbit-verify.sh . ./examples/demo
```

## Installing

```bash
sudo make install
```

This installs:
- `/usr/local/lib/libkbit.a`
- `/usr/local/include/kbit.h` and `/usr/local/include/kbit_wl.h`
- `/usr/local/lib/pkgconfig/kbit.pc` (and symlinks `/usr/lib/pkgconfig/kbit.pc` when present so `pkg-config kbit` works out of the box)
- `/usr/local/bin/kbit-new` and `/usr/local/bin/kbit-verify`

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

For the full API cheat sheet, starter template, widget recipes, and headless testing guide, see [AGENT.md](AGENT.md).
