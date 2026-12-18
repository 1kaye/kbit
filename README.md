# kbit

An ultra-low-RAM, single-threaded, pure-C11 native Wayland UI micro-framework — built for fast minimalist Linux desktop apps and AI-agent workflows.

- **Pure C11, `Threads=1`, zero `-pthread`**: No OpenGL, EGL, Mesa, GTK, Qt, Cairo, Pango, GLib, ICU, C++, or `libsystemd` direct linkage.
- **Minimalist pure-black aesthetic**: Ships with crisp 8×16 monospace bitmap rendering, pixel-sharp layout primitives, modal overlays, key-value rows, compact selectors, full single-line text editing (`Ctrl+A/C/V/U/W`, click-to-caret), and zero-malloc per-frame immediate-mode widgets.
- **Dual Wayland backend**:
  - **Standard UI Canvas mode**: 2-slot `memfd_create` `XRGB8888` SHM ring, `wp_viewporter`, `wp_fractional_scale_v1`, `wp_cursor_shape_v1`, `zxdg_decoration_manager_v1` (with automatic minimal CSD fallback), clipboard read & write, and drag-and-drop.
  - **Zero-CPU-Rasterize Subsurface mode**: Sync `wl_subsurface` + `wp_viewporter` attach-once compositing, lazy `ARGB8888` overlay strips, occlusion-safe `wl_surface_frame`, and `xdg-foreign` export for floating portals.
- **Pay-only-for-what-you-use**: Compiled with `-ffunction-sections -fdata-sections` so apps linking with `-Wl,--gc-sections` pay 0 bytes for unused modules (`kbit_proc`, `kbit_picker`, `kbit_ipc`, `kbit_toml`, `kbit_test`).
- **Agent-friendly testing & scaffolding**: Built-in `kbit-new` project scaffolder, `kbit-verify` release gate, headless `kbit_test` runner (`kbit_test_resize` for HiDPI), JSON widget tree introspection, layer-aware automatic layout linter, zero-dependency pure-C PNG snapshot writer, and optional `KBIT_INSPECT=1` runtime debug socket.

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
