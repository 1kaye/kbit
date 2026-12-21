# AGENT.md — `kbit` Single-Read Guide for AI Agents

`kbit` (`v0.5.0`) is a pure-C11, single-threaded (`Threads=1`, zero `-pthread`), ultra-low-RAM (~5–15 MB RSS) native Wayland UI micro-framework with built-in headless testing, automatic layout linting, formal invariants, and zero-dependency PNG snapshots.

---

## 0. Agent Self-Discovery & Recognition

Run `kbit-info` (installed to `/usr/local/bin/kbit-info`, or `./tools/kbit-info.sh` in a checkout) before editing or building any `kbit` project:

```bash
kbit-info --detect .       # Detect kbit role, link mode, window mode, version & doc paths (exit 0/1)
kbit-info --json           # Machine-readable RFC 8259 manifest (limits, 34 widget kinds, paths, constraints)
kbit-info --api            # Print Section 3+ API cheat sheet, testing & KBIT_INSPECT guide (--doc for full doc)
kbit-info --invariants     # Print formal invariant proofs from INVARIANTS.md
kbit-info --doctor .       # Audit Makefile flags, header isolation, version sync, AGENTS.md & binary ldd
```

**Installed documentation & discovery paths** (after `sudo make install`):
- `/usr/local/share/kbit/AGENT.md` — query via `pkg-config --variable=agent_doc kbit`
- `/usr/local/share/kbit/INVARIANTS.md` — query via `pkg-config --variable=invariants_doc kbit`
- Project-local `AGENTS.md` — generated automatically in every app created with `kbit-new`

---

## 1. Non-Negotiable Invariants

See [INVARIANTS.md](INVARIANTS.md) (`kbit-info --invariants`) for the complete formally proved invariant specification (`INV-1.1` through `INV-9.1`) and linked regression/property tests.

1. **Zero heavyweight toolkits**: Never link OpenGL, EGL, Mesa, GTK, Qt, Cairo, Pango, GLib, ICU, C++, `libsystemd`, or `-pthread`. Allowed runtime deps for a pure `kbit` app: `wayland-client`, `wayland-cursor`, `xkbcommon`, `libm`, `libc`.
2. **Zero `malloc` per frame**: `kbit_ui_t` uses fixed-size per-frame layout stacks and node tables (`KBIT_UI_MAX_NODES = 384`, `#ifndef`-overridable; `KBIT_UI_MAX_STACK = 24`).
3. **Zero idle CPU**: `kbit_loop_run()` sleeps in `poll()` with exact timer/repeat deadlines (or `-1` when idle) — **0 CPU ticks over 500 ms idle**.
4. **Modular UI & dead-code stripping**: UI lives in focused units (`src/kbit_ui_core.c`, `kbit_ui_layout.c`, `kbit_ui_widgets.c`, `kbit_ui_text.c`, `kbit_ui_scroll.c`, `kbit_ui_overlay.c` + private `kbit_ui_internal.h`). `libkbit.a` is compiled with `-ffunction-sections -fdata-sections`; always link apps with `-Wl,--gc-sections` so unused UI slices and system modules (`kbit_proc`, `kbit_picker`, `kbit_ipc`, `kbit_toml`, `kbit_test`) cost **0 bytes**.
5. **Headless unit tests never link Wayland**: `kbit_ui_*.c`, `kbit_draw.c`, `kbit_font.c`, `kbit_test.c`, `kbit_toml.c`, `kbit_ipc.c`, `kbit_proc.c`, and `kbit_picker.c` have **zero Wayland headers**.

**v0.5.0 Verified Footprint, Tests & Benchmarks**:
- **Codebase**: `src/*.c` **9,832 LOC** (**-37.4%**, -5,883 LOC vs v0.4) with zero public API breaks.
- **Tests (`make test` & `make test-asan`)**: **32/32 unit tests** + **15/15 property suites** (`0 [XFAIL]`, normal `-O3 -Werror` and ASan+UBSan).
- **Sizes**: `libkbit.a` **726K** | `examples/counter` **197K** | `examples/demo` **403K** (BSS scratch is lazy zero-pages, untouched unless popover/text_area/undo is used; zero extra dynamic deps beyond `wayland-cursor`, `wayland-client`, `libm`, `xkbcommon`, `libc`, `libffi`).
- **Hot-path speedups (`make bench`)**: `kbit_ui_find_node` **124x**, `kbit_test_lint` **105x**, `kbit_text_view` / `kbit_text_area` **71–75x**, `kbit_ui_mouse_move` **68x**, `kbit_font_draw_text` **7x**, `kbit_png_write` **5.8x**, `kbit_draw_image_scaled` bilinear **4.6–4.9x**, `kbit_toml_parse_str` **3.5x**.

---

## 2. One-Shot Project Scaffold (Recommended)

After `sudo make install`, scaffold a complete standalone app (`AGENTS.md`, `Makefile`, `src/app.[ch]`, `src/main.c`, `tests/test_<app>.c`, `assets/<app>.desktop`, `assets/<app>.svg`, `.gitignore`) in 1 second:

```bash
kbit-new my-app ./my-app
cd ./my-app
kbit-verify . ./my-app
```

Or compile a single-file app directly via `pkg-config`:
```bash
gcc -std=c11 -D_GNU_SOURCE -O3 -Wall -Wextra -Werror -ffunction-sections -fdata-sections \
    app.c $(pkg-config --cflags --libs kbit) -Wl,--gc-sections -o my-app
```

### Minimal Starter Template (~60 LOC)

```c
#include "kbit.h"
#include <stdio.h>

typedef struct {
    kbit_wl_t *wl;
    kbit_ui_t ui;
    kbit_loop_t loop;
    int count;
} app_t;

static void on_key(void *ud, uint32_t sym, uint32_t u32, uint32_t mods, const char *utf8) {
    (void)u32; app_t *a = ud;
    if ((mods & KBIT_MOD_CTRL) && (sym == 'q' || sym == 'Q')) { kbit_loop_quit(&a->loop); return; }
    if (sym == KBIT_KEY_ESCAPE && !kbit_ui_focused_id(&a->ui)[0]) { kbit_loop_quit(&a->loop); return; }
    kbit_ui_key(&a->ui, sym, mods, utf8);
    kbit_loop_mark_dirty(&a->loop);
}
static void on_move(void *ud, int x, int y) { if (kbit_ui_mouse_move(&((app_t *)ud)->ui, x, y)) kbit_loop_mark_dirty(&((app_t *)ud)->loop); }
static void on_btn_time(void *ud, int x, int y, uint32_t b, bool p, uint32_t t_ms) { kbit_ui_mouse_button_time(&((app_t *)ud)->ui, x, y, b, p, t_ms); kbit_loop_mark_dirty(&((app_t *)ud)->loop); }
static void on_leave(void *ud) { kbit_ui_mouse_leave(&((app_t *)ud)->ui); kbit_loop_mark_dirty(&((app_t *)ud)->loop); }
static void on_scroll_xy(void *ud, double dx, double dy, double px, double py) { (void)px;(void)py; kbit_ui_scroll_xy(&((app_t *)ud)->ui, dx, dy); kbit_loop_mark_dirty(&((app_t *)ud)->loop); }
static void on_resize(void *ud, int pw, int ph, int s120, int sc) { (void)pw;(void)ph;(void)s120;(void)sc; kbit_loop_mark_dirty(&((app_t *)ud)->loop); }
static void on_close(void *ud) { kbit_loop_quit(&((app_t *)ud)->loop); }

static void draw(kbit_ui_t *ui, void *ud) {
    app_t *a = ud;
    kbit_ui_handle_csd(ui, a->wl, &a->loop, "My App");

    kbit_topbar_begin(ui, "top", 34);
    kbit_label(ui, "title", "My App", ui->theme.accent);
    kbit_spacer_flex(ui, kbit_measure_button_w(ui, "+1"));
    if (kbit_button(ui, "inc", "+1", KBIT_BTN_PRIMARY)) a->count++;
    kbit_topbar_end(ui);

    kbit_body_begin(ui, "body", 26, 14, 10);
    char s[32]; snprintf(s, sizeof(s), "%d", a->count);
    kbit_kv_row(ui, "cnt", "Count", s, ui->theme.text_pri, false);
    kbit_body_end(ui);

    kbit_statusbar_begin(ui, "status", 26);
    kbit_label(ui, "hint", "Ctrl+Q: quit", ui->theme.text_sec);
    kbit_statusbar_end(ui);
}

int main(void) {
    app_t a = {0};
    kbit_ui_init(&a.ui);
    kbit_wl_config_t cfg = { .app_id = "my-app", .title = "My App", .init_w = 480, .init_h = 260 };
    kbit_wl_callbacks_t cbs = {
        .on_key = on_key, .on_pointer_move = on_move, .on_pointer_button_time = on_btn_time,
        .on_pointer_leave = on_leave, .on_scroll_xy = on_scroll_xy, .on_resize = on_resize, .on_close = on_close
    };
    a.wl = kbit_wl_create(&cfg, &cbs, &a);
    if (!a.wl) return 1;
    kbit_loop_init(&a.loop, a.wl);
    kbit_loop_set_ui(&a.loop, &a.ui, draw, &a);
    kbit_loop_run(&a.loop);
    kbit_loop_free(&a.loop);
    kbit_wl_destroy(a.wl);
    return 0;
}
```

---

## 3. API Cheat Sheet (`#include "kbit.h"`)

### Version, Runtime Introspection & Frame Telemetry (v0.5)
- **Version macros & query**: `KBIT_VERSION_MAJOR` (`0`), `KBIT_VERSION_MINOR` (`5`), `KBIT_VERSION_PATCH` (`0`), `KBIT_VERSION_STR` (`"0.5.0"`), `const char *kbit_version_string(void)`.
- **Capabilities JSON (zero-malloc)**: `int kbit_test_capabilities_json(char *buf, size_t cap)` — emits compact JSON with version, language, thread/malloc invariants, compile-time limits (`KBIT_UI_MAX_NODES`, etc.), widget count (`34`), features, and `KBIT_INSPECT` commands; returns bytes written excluding NUL (clamped to `cap - 1`) or `-1` on invalid args.
- **Event-loop frame telemetry (`kbit_loop_t`)**: `loop->last_frame_us` (`int64_t`, monotonic microseconds for the last UI render) and `loop->frame_count` (`uint64_t`, rendered frames counter), also exposed by `KBIT_INSPECT=1` `INFO`.

### Font, Draw, Animation & Input Helpers (v0.3 / v0.4)
- **Font backend & styled text**: `kbit_font_backend_t` (`kbit_font_set_backend`, `kbit_font_get_backend`), `KBIT_TEXT_{NORMAL,BOLD,ITALIC,UNDERLINE,STRIKE}`, `kbit_font_draw_text_styled(buf, bw, bh, stride, x, y, s, fg, scale, style)`, `kbit_draw_text_styled(c, x, y, s, rgb, style)`, `kbit_draw_text_styled_clipped(c, x, y, max_w, s, rgb, style)`, and expanded UTF-8 glyphs.
- **Image blitting**: `kbit_img_fmt_t` (`KBIT_IMG_XRGB8888`, `KBIT_IMG_ARGB8888`, `KBIT_IMG_RGBA8888`), `kbit_image_t`, `kbit_draw_image(c, x, y, img, alpha)`, `kbit_draw_image_scaled(c, dst, img, bilinear, alpha)` (nearest & fixed-point bilinear with alpha).
- **Font measurement & wrapping**: `kbit_font_x_for_byte(s, byte_pos, scale)`, `kbit_font_byte_for_x(s, target_x, scale)`, `kbit_font_wrap_next(s, len, max_w, scale, &offset_io, &line_len_out)`
- **Draw primitives**: `kbit_draw_text_selected(c, x, y, s, sel_start, sel_end, fg, sel_bg, sel_fg)`, `kbit_draw_scrollbar_h(c, track, total_px, view_px, scroll_px, trk, thm)`, `kbit_draw_focus_ring(c, rect, color)`
- **Animations (0% idle CPU)**: `kbit_anim_t`, `kbit_ease_t` (`KBIT_EASE_{LINEAR,OUT_QUAD,IN_OUT_QUAD,OUT_CUBIC}`), `kbit_anim_set(a, val)`, `kbit_anim_step(ui, a, target, duration_ms, ease)`, `kbit_ui_next_timer_ms(ui)`.
- **Overflow diagnostics**: `kbit_ui_overflowed(ui)`, `kbit_ui_overflow_count(ui)` (also checked automatically by `kbit_test_lint`).
- **Pointer, keyboard, DnD, file drop & IME**:
  - `kbit_ui_mouse_move(ui, x, y)` returns `bool` (dirty hint — skip `kbit_loop_mark_dirty` when `false` to save redraws).
  - Timestamped & 2D axis callbacks: `on_pointer_button_time` -> `kbit_ui_mouse_button_time(..., time_ms)` (enables double/triple click); `on_scroll_xy` -> `kbit_ui_scroll_xy(ui, dx, dy)`.
  - Queries & helpers: `kbit_ui_mouse_down/pressed/released(ui, btn)` (multi-button bitmasks), `kbit_ui_click_count(ui)`, `kbit_ui_drag_dx/dy(ui)`, `kbit_ui_shortcut(ui, keysym, mods)`, `kbit_ui_set_time(ui, now_ms)`, `kbit_ui_set_primary_cb(ui, read_cb, write_cb, user)` (auto-wired to `kbit_wl_primary_read`/`write` by `kbit_loop_set_ui`).
  - Internal DnD & external file drops: `kbit_dnd_source(ui, id, r, type, data, size, label)`, `kbit_dnd_target(ui, id, r, accept_type, &data, &size, &hovered)` (ghost drawn deferred), `kbit_ui_drop_files(ui, x, y, uri_or_paths)`, `kbit_ui_take_drop(ui, r, out, cap)`.
  - IME bridge: `kbit_ui_ime_preedit(ui, utf8, c0, c1)`, `kbit_ui_ime_commit(ui, utf8)` (preedit underline & commit inside text inputs and text areas).
  - Cursor shapes (`kbit_cursor_t`): includes `KBIT_CURSOR_GRAB`, `KBIT_CURSOR_COL_RESIZE`, `KBIT_CURSOR_ROW_RESIZE`, `KBIT_CURSOR_CROSSHAIR`, `KBIT_CURSOR_NOT_ALLOWED`.

### Layout Containers (`w <= 0` or `h <= 0` fills remaining parent space)
- `kbit_topbar_begin(ui, id, h_log)` / `kbit_topbar_end(ui)`
- `kbit_statusbar_begin(ui, id, h_log)` / `kbit_statusbar_end(ui)` (pinned to canvas bottom)
- `kbit_body_begin(ui, id, reserve_bottom_log, pad_log, gap_log)` / `kbit_body_end(ui)` (fills remaining height above statusbar, all logical units)
- `kbit_row_begin(ui, id, h_log, gap_log)` / `kbit_row_end(ui)` (logical-height horizontal row)
- `kbit_vbox_begin(ui, id, w_px, h_px, pad_log, gap_log)` / `kbit_vbox_end(ui)`
- `kbit_hbox_begin(ui, id, w_px, h_px, pad_log, gap_log)` / `kbit_hbox_end(ui)`
- `kbit_panel_begin(ui, id, w_px, h_px, pad_log, gap_log, bg_rgb, bdr_rgb)` / `kbit_panel_end(ui)`
- `kbit_split_begin(ui, id, vertical, ratio, gap_log)` or draggable `kbit_split_begin_drag(ui, id, vertical, &ratio, min_frac, max_frac, gap_log)` -> `kbit_split_next(ui)` -> `kbit_split_end(ui)`
- `kbit_grid_begin(ui, id, &grid, cols, gap_log, row_h_log)` -> `kbit_grid_cell(ui, &grid, colspan)` -> `kbit_grid_end(ui, &grid)`
- `kbit_canvas_begin(ui, id, w, h, &state)` / `kbit_canvas_end(ui)` (interactive custom surface with `local_mx/my`, `drag_dx/dy`, `hovered/pressed/dragging/clicked/right_clicked/double_clicked`, `scroll_x/y`)
- `kbit_spacer(ui, size_log)`, `kbit_spacer_flex(ui, reserve_tail_px)` (right/bottom align!)
- `kbit_measure_button_w(ui, label)`, `kbit_measure_badge_w(ui, text)` (exact physical width for `kbit_spacer_flex`)
- `kbit_divider(ui)`
- Escape hatch for dense custom rows: `kbit_alloc_rect(ui, w_px, h_px)` + `kbit_register_custom(ui, id, label, rect, interactive, &clicked, &hovered)`

### Widgets (Every widget takes a stable string `id` for focus, testing & linting)
- `kbit_label(ui, id, text, color_rgb)` (`0` uses `theme.text_pri`), `kbit_label_centered(ui, id, text, color_rgb)`, `kbit_label_selectable(ui, id, text, color_rgb)` (drag-select + primary/clipboard copy)
- `kbit_text_view(ui, id, text, h_px, &scroll_px)` (wrapped, scrollable, selectable multi-line read-only viewer)
- `kbit_text_area(ui, id, buf, cap, h_px, &scroll_px, &opts)` -> `bool edited` (`kbit_text_area_opts_t`: `placeholder`, `read_only`, `auto_focus`, `word_wrap`; persistent per-widget state slots, zero-malloc Undo/Redo ring `Ctrl+Z`/`Ctrl+Shift+Z`/`Ctrl+Y`, IME preedit underline & commit)
- `kbit_badge(ui, id, text, fg, bg, bdr, clickable)` -> `bool clicked`
- `kbit_button(ui, id, label, KBIT_BTN_NORMAL|PRIMARY|ACTIVE|DANGER|DISABLED|GHOST)` -> `bool clicked`
- `kbit_toggle(ui, id, label, &bool_val)` -> `bool changed`
- `kbit_checkbox(ui, id, label, &bool_val)` -> `bool changed`
- `kbit_radio(ui, id, label, &int_val, option_val)` -> `bool changed`
- `kbit_stepper_i(ui, id, label, &int_val, min_v, max_v, step)` -> `bool changed`
- `kbit_chip(ui, id, label, selected, removable, &removed_out)` -> `bool clicked`
- `kbit_accordion_begin(ui, id, title, &open)` / `kbit_accordion_end(ui)`
- `kbit_tabs(ui, id, labels, count, &active_idx)` -> `bool changed` (node IDs: `<id>_0`, `<id>_1`, ...)
- `kbit_pills(ui, id, labels, count, &active_idx)` -> `bool changed` (node IDs: `<id>_0`, `<id>_1`, ...)
- `kbit_select(ui, id, label, options, count, &idx)` -> `bool changed` (compact click / Left / Right cycle selector)
- `kbit_dropdown(ui, id, label, options, count, &idx, &open)` -> `bool changed` (floating menu overlay)
- `kbit_kv_row(ui, id, key, val, val_color, clickable)` -> `bool clicked` (key-value inspector/settings row)
- `kbit_slider_f(ui, id, label, &float_val, min, max, width_log)` -> `bool changed`
- `kbit_slider_i(ui, id, label, &int_val, min, max, width_log)` -> `bool changed`
- `kbit_progress(ui, id, frac_0_to_1, height_log, fill_rgb, label_or_null)`
- `kbit_text_input(ui, id, buf, cap, placeholder, width_log, &submitted)` -> `bool edited`
- `kbit_text_input_ex(ui, id, buf, cap, width_log, &opts)` -> `bool edited` (`kbit_text_input_opts_t`: `placeholder`, `prefix`, `locked_suffix`, `select_all_on_focus`, `password`, `read_only`, `auto_focus`, `out_submitted`)
  - Built-in editing: click/drag-to-select, `Return`/`KP_Enter` submit, `Esc` blur, `Left`/`Right`/`Home`/`End`, `Ctrl+Left`/`Ctrl+Right` word jump, `Ctrl+W` delete word, `Ctrl+U` clear, `Ctrl+A` select all, `Ctrl+Z`/`Ctrl+Shift+Z`/`Ctrl+Y` zero-malloc Undo/Redo ring, persistent per-widget state slots, IME preedit underline & commit, `Ctrl+C`/`Ctrl+V` clipboard + primary selection (auto-wired by `kbit_loop_set_ui`, or mockable via `kbit_ui_set_clipboard` / `kbit_ui_set_primary_cb`).
- Generic 2D scroll container: `kbit_scroll_area_begin(ui, id, &sa, w_px, h_px, content_w, content_h)` / `kbit_scroll_area_end(ui, &sa)` (`content_h <= 0` enables auto-height).
- Virtualized scroll list (`O(visible)`, `int64_t` overflow-safe, draggable scrollbar thumb + track click + fractional wheel, `Tab`-focusable with Up/Down/PgUp/PgDn/Home/End) + `kbit_scroll_section(ui, title)`:
  ```c
  kbit_scroll_list_begin(ui, "list", &st, total_count, 28, 0);
  kbit_scroll_section(ui, "Items"); /* optional section header */
  for (int i = st.visible_first; i < st.visible_last; i++) {
      kbit_rect_t rr; bool clicked, hovered;
      if (kbit_scroll_list_item(ui, &st, i, id, label, &rr, &clicked, &hovered)) {
          kbit_draw_text_clipped(&ui->canvas, rr.x + 10, rr.y + 6, rr.w - 20, label, ui->theme.text_pri);
      }
  }
  kbit_scroll_list_end(ui, &st);
  ```
- Sortable, resizable data table (`kbit_table_col_t`, `kbit_table_sort_t`, `kbit_table_t`):
  ```c
  if (kbit_table_begin(ui, "tbl", &tb, cols, ncols, &scroll, content_h, &sort, h_px)) {
      for (int r = 0; r < nrows; r++) {
          bool clicked = false;
          if (kbit_table_row_begin(ui, &tb, r, 24, r == sel, &clicked)) {
              kbit_rect_t c0 = kbit_table_cell(ui, &tb, 0);
              kbit_draw_text_clipped(&ui->canvas, c0.x + 6, c0.y + 4, c0.w - 12, name, ui->theme.text_pri);
              kbit_table_row_end(ui, &tb);
          }
      }
      kbit_table_end(ui, &tb);
  }
  ```
  - Optional horizontal scroll & keyboard navigation: `kbit_table_set_scroll_x(&tb, &scroll_x)` (safe before or after `kbit_table_begin`), `kbit_table_nav(ui, &tb, row_count, row_h_px, &sel_row, &activated)`.
- Overlays (nested stack `KBIT_UI_OVERLAY_STACK_MAX = 4`, `layer = 1`, zero false-positive overlap lint; deferred top-layer draw order in `kbit_ui_end`: **popover -> context_menu -> dropdown -> tooltip -> dnd ghost -> toast**):
  - `kbit_modal_begin(ui, id, title, w_log, h_log)` / `kbit_modal_end(ui)` (dims backdrop, isolates background pointer/key input)
  - `kbit_popover_begin(ui, id, anchor_rect, w_log, h_log, &open)` / `kbit_popover_end(ui)`
  - `kbit_context_menu_begin(ui, id, &open, &ax, &ay, w_log)` -> `kbit_context_menu_item(ui, label, shortcut, disabled)` / `kbit_context_menu_sep(ui)` -> `kbit_context_menu_end(ui)`
  - `kbit_tooltip(ui, target_rect, text)` (hover-delayed floating label)
- `kbit_toast_show(ui, msg, duration_ms, ui->now_ms)` (auto-rendered on top in `kbit_ui_end`)
- `kbit_ui_handle_csd(ui, wl, loop, title)` (one-line CSD titlebar + action dispatch; safe no-op when `wl == NULL` in headless tests or when compositor uses SSD). Low-level primitive: `kbit_csd_titlebar(ui, title, maximized)`.

### Systems Modules
- **Event Loop (`kbit_loop_*`)**: `watch_fd` / `unwatch_fd` / `clear_fds` (up to 192 dynamic fds), `add_timer` / `cancel_timer`, `set_sigchld`, `set_ui` (auto-wires Wayland clipboard & primary selection into `kbit_ui_t`), `mark_dirty`, `quit`, `step`, `run` (handles `SIGTERM`/`SIGINT`/`SIGCHLD` and ignores `SIGPIPE`); tracks `last_frame_us` and `frame_count`.
- **Subprocess (`kbit_proc_*`)**: `spawn(p, argv, merge_stderr, cwd)` (`setsid`, `PR_SET_PDEATHSIG(SIGTERM)`, `SIGCHLD`/`SIGPIPE` reset), `read`, `poll_exit`, `kill(p, grace_ms)` (process-group `SIGTERM` -> `SIGKILL` + reap).
- **Portal Picker (`kbit_picker_*`)**: `open(&pk, &opts)` / `open_dir` / `open_files` (child-only `dlopen(libsystemd/libelogind/libbasu)`, zero parent RSS/ldd bloat, parent-exit auto-cancel, zenity/kdialog fallback), `poll`, `cancel`, `decode_uri`.
- **IPC (`kbit_ipc_*`)**: `socket_path`, `server_init` (mode `0600`), `server_accept`, `server_read_client` (non-blocking line reassembly), `send_line`, `server_close`.
- **TOML & Config (`kbit_toml_*`)**: `parse_str`, `parse_file` (streaming `fread`, works on `<(...)`), `bootstrap` (`fopen(..., "wx")`), `escape`, `kbit_config_path(app, file, out, cap)`, `kbit_expand_tilde`, `kbit_mkdir_p`, `kbit_parse_{bool,int,double,hex_rgb,hex_byte}`.
- **Wayland Backend (`kbit_wl_*`)**:
  - Mode 1: standard 2-slot `XRGB8888` memfd SHM canvas (`kbit_wl_begin_frame` / `kbit_wl_end_frame`), min/max size hints (`kbit_wl_set_min_size`, `kbit_wl_set_max_size`), clipboard & primary selection read/write (`kbit_wl_clipboard_{read,write}`, `kbit_wl_primary_{read,write}`), DnD, fractional scaling, `cursor-shape-v1` (13 shapes incl. grab/col-resize/row-resize/crosshair/not-allowed), SSD + CSD fallback.
  - IME (`zwp_text_input_v3`): callbacks `on_text_commit`, `on_text_preedit` + `kbit_wl_text_input_enable(wl, enable, x, y, w, h)`.
  - Native `xdg_popup` helpers: `kbit_wl_popup_create(wl, ax, ay, aw, ah, w, h)`, `kbit_wl_popup_pixels(p, &w, &h, &stride_px, &ui_scale)`, `kbit_wl_popup_present(p)`, `kbit_wl_popup_resize(p, w, h)`, `kbit_wl_popup_destroy(p)`.
  - Mode 2: zero-CPU-rasterize subsurface + viewporter + lazy `ARGB8888` overlays + `xdg-foreign` (`kbit_wl_sub_set_bg`, `kbit_wl_sub_present`, `kbit_wl_sub_begin_overlay`, `kbit_wl_sub_commit_overlay`, `kbit_wl_sub_hide_overlay`, `kbit_wl_sub_begin_cpu`, `kbit_wl_sub_end_cpu`, `kbit_wl_export_toplevel`).
  - Note: `wlr-layer-shell` is currently not bundled (deferred to keep protocol footprint strictly freedesktop `wayland-protocols`).

---

## 4. Agent-First Headless Testing, Linting & Visual Inspection

Every `kbit` UI can be tested **without a Wayland display** in milliseconds:

```c
kbit_test_t t;
kbit_test_init(&t, 800, 500, 1);
kbit_test_frame(&t, draw_ui, &state);

// 1. Automatic layer-aware layout lint (OOB, overlap, zero-size, duplicate IDs, clipped labels)
kbit_lint_issue_t issues[16];
assert(kbit_test_lint(&t.ui, issues, 16) == 0);

// 2. Drive widgets directly by stable ID
assert(kbit_test_click(&t, "btn_primary", draw_ui, &state));
assert(kbit_test_drag(&t, "sld_gain", 0.8f, 0.5f, draw_ui, &state));
assert(kbit_test_click(&t, "txt_search", draw_ui, &state));
kbit_test_type(&t, "query", draw_ui, &state);
kbit_test_key(&t, KBIT_KEY_RETURN, 0, draw_ui, &state);

// 3. Test responsive / 2x HiDPI layout
assert(kbit_test_resize(&t, 1600, 1000, 2));
kbit_test_frame(&t, draw_ui, &state);
assert(kbit_test_lint(&t.ui, issues, 16) == 0);

// 4. Export deterministic JSON widget tree & zero-dep PNG snapshot
char json[16384];
kbit_test_tree_json(&t.ui, json, sizeof(json));
kbit_png_write("/tmp/screen.png", t.px, t.w, t.h, t.w);
kbit_test_free(&t);
```

Additional headless helpers (v0.3–v0.5): `kbit_test_move`, `kbit_test_mouse_down`, `kbit_test_mouse_up`, `kbit_test_rclick`, `kbit_test_rclick_xy`, `kbit_test_mclick_xy`, `kbit_test_dblclick`, `kbit_test_dblclick_xy`, `kbit_test_tripleclick_xy`, `kbit_test_hscroll`, `kbit_test_advance_ms` (for tooltip/multi-click/anim timers), `kbit_test_drop_files`, `kbit_test_ime_preedit`, `kbit_test_ime_commit`, `kbit_test_capabilities_json`. `kbit_test_lint` also flags `KBIT_UI_MAX_NODES` overflow (`id_a = "node_overflow"`). Run `make bench` to execute the headless microbenchmark suite (`tests/bench_kbit.c`, zero Wayland deps).

### Live Runtime Inspection (`KBIT_INSPECT=1`)
Run any `kbit` app with `KBIT_INSPECT=1 ./my-app` to expose `$XDG_RUNTIME_DIR/kbit-inspect-<pid>.sock` (mode `0600`; **zero overhead when unset**). Send one-line commands via `nc -U` or `socat`:
- `INFO` -> JSON runtime telemetry (`version`, `pid`, `width`/`height`, `logical_width`/`logical_height`, `scale_120`, `scale`, `uses_csd`, `node_count`, `max_nodes`, `node_overflow_count`, `focus_id`, `modal_depth`, `overlay_depth`, `wants_redraw`, `frame_count`, `last_frame_us`)
- `TREE` -> JSON widget tree
- `LINT` -> JSON layout lint report (`{"count":0,"issues":[]}`)
- `CLICK <widget_id>` or `CLICK <x> <y>`
- `MOVE <widget_id>` or `MOVE <x> <y>`
- `DRAG <x0> <y0> <x1> <y1> [steps]`
- `DBLCLICK <widget_id>` or `DBLCLICK <x> <y>`
- `RCLICK <widget_id>` or `RCLICK <x> <y>`
- `SCROLL <widget_id> <delta>` or `SCROLL <x> <y> <delta>`
- `HSCROLL <widget_id> <dx> <dy>` or `HSCROLL <x> <y> <dx> <dy>`
- `KEY <hex_keysym> [hex_mods]`
- `TYPE <utf8_text>` (dispatches per UTF-8 codepoint)
- `SNAP <path.png>` -> renders & writes PNG snapshot
- `QUIT` -> clean exit

---

## 5. Verification Gate

Run `kbit-info --doctor .` and `kbit-verify <app_dir> [binary]` (or `./tools/kbit-verify.sh`) before finishing any `kbit` app. `kbit-verify` enforces:
1. `make clean && make CFLAGS="-O3 -pipe -Werror"` (0 warnings)
2. `make test` & `make test-asan` (0 ASan/UBSan/LSan errors, 0 `[XFAIL]`)
3. Static hygiene (zero `-pthread`, zero Wayland/XKB headers in `tests/*.c`), `ldd` audit (zero forbidden libraries), and `desktop-file-validate` / `rsvg-convert` on `assets/*`
4. Live Wayland check (`Threads=1`, low `VmRSS`, **0 idle CPU ticks over 500 ms**, post-idle `KBIT_INSPECT=1` `INFO` overflow & `LINT` checks, 0 stderr bytes, clean `SIGTERM` exit).
