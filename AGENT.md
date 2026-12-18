# AGENT.md — `kbit` Single-Read Guide for AI Agents

`kbit` is a pure-C11, single-threaded (`Threads=1`, zero `-pthread`), ultra-low-RAM (~5–15 MB RSS) native Wayland UI micro-framework with built-in headless testing, automatic layout linting, and zero-dependency PNG snapshots.

---

## 1. Non-Negotiable Invariants

1. **Zero heavyweight toolkits**: Never link OpenGL, EGL, Mesa, GTK, Qt, Cairo, Pango, GLib, ICU, C++, `libsystemd`, or `-pthread`. Allowed runtime deps for a pure `kbit` app: `wayland-client`, `wayland-cursor`, `xkbcommon`, `libm`, `libc`.
2. **Zero `malloc` per frame**: `kbit_ui_t` uses fixed-size per-frame layout stacks and node tables (`KBIT_UI_MAX_NODES = 256`, `KBIT_UI_MAX_STACK = 24`).
3. **Zero idle CPU**: `kbit_loop_run()` sleeps in `poll()` with exact timer/repeat deadlines (or `-1` when idle) — **0 CPU ticks over 400+ ms idle**.
4. **Dead-code stripping**: `libkbit.a` is compiled with `-ffunction-sections -fdata-sections`. Always link apps with `-Wl,--gc-sections` so unused modules (`kbit_proc`, `kbit_picker`, `kbit_ipc`, `kbit_toml`, `kbit_test`) cost **0 bytes**.
5. **Headless unit tests never link Wayland**: `kbit_ui.c`, `kbit_draw.c`, `kbit_font.c`, `kbit_test.c`, `kbit_toml.c`, `kbit_ipc.c`, `kbit_proc.c`, and `kbit_picker.c` have **zero Wayland headers**.

---

## 2. Minimal Starter Template (~60 LOC)

```c
#include "kbit.h"
#include <stdio.h>
#include <string.h>

typedef struct {
    kbit_wl_t *wl;
    kbit_ui_t ui;
    kbit_loop_t loop;
    int count;
} app_t;

static void on_key(void *ud, uint32_t sym, uint32_t u32, uint32_t mods, const char *utf8) {
    (void)u32; app_t *a = ud;
    if (sym == KBIT_KEY_ESCAPE) { kbit_loop_quit(&a->loop); return; }
    kbit_ui_key(&a->ui, sym, mods, utf8);
    kbit_loop_mark_dirty(&a->loop);
}
static void on_move(void *ud, int x, int y) { kbit_ui_mouse_move(&((app_t *)ud)->ui, x, y); kbit_loop_mark_dirty(&((app_t *)ud)->loop); }
static void on_btn(void *ud, int x, int y, uint32_t b, bool p) { kbit_ui_mouse_button(&((app_t *)ud)->ui, x, y, b, p); kbit_loop_mark_dirty(&((app_t *)ud)->loop); }
static void on_leave(void *ud) { kbit_ui_mouse_leave(&((app_t *)ud)->ui); kbit_loop_mark_dirty(&((app_t *)ud)->loop); }
static void on_resize(void *ud, int pw, int ph, int s120, int sc) { (void)pw;(void)ph;(void)s120;(void)sc; kbit_loop_mark_dirty(&((app_t *)ud)->loop); }
static void on_close(void *ud) { kbit_loop_quit(&((app_t *)ud)->loop); }

static void draw(kbit_ui_t *ui, void *ud) {
    app_t *a = ud;
    kbit_topbar_begin(ui, "top", 32);
    kbit_label(ui, "title", "My App", ui->theme.accent);
    kbit_topbar_end(ui);

    kbit_vbox_begin(ui, "body", 0, 0, 14, 10);
    char s[32]; snprintf(s, sizeof(s), "Count: %d", a->count);
    kbit_label(ui, "cnt", s, ui->theme.text_pri);
    if (kbit_button(ui, "inc", "+1", KBIT_BTN_PRIMARY)) a->count++;
    kbit_vbox_end(ui);
}

int main(void) {
    app_t a = {0};
    kbit_ui_init(&a.ui);
    kbit_wl_config_t cfg = { .app_id = "my-app", .title = "My App", .init_w = 480, .init_h = 260 };
    kbit_wl_callbacks_t cbs = { .on_key = on_key, .on_pointer_move = on_move, .on_pointer_button = on_btn, .on_pointer_leave = on_leave, .on_resize = on_resize, .on_close = on_close };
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

Compile:
```bash
gcc -std=c11 -D_GNU_SOURCE -O3 -Wall -Wextra -ffunction-sections -fdata-sections \
    app.c $(pkg-config --cflags --libs kbit) -Wl,--gc-sections -o my-app
```

---

## 3. API Cheat Sheet (`#include "kbit.h"`)

### Layout Containers (`w <= 0` or `h <= 0` fills remaining parent space)
- `kbit_vbox_begin(ui, id, w, h, pad_log, gap_log)` / `kbit_vbox_end(ui)`
- `kbit_hbox_begin(ui, id, w, h, pad_log, gap_log)` / `kbit_hbox_end(ui)`
- `kbit_topbar_begin(ui, id, h_log)` / `kbit_topbar_end(ui)`
- `kbit_statusbar_begin(ui, id, h_log)` / `kbit_statusbar_end(ui)` (pinned to canvas bottom)
- `kbit_panel_begin(ui, id, w, h, pad_log, gap_log, bg_rgb, bdr_rgb)` / `kbit_panel_end(ui)`
- `kbit_split_begin(ui, id, vertical, ratio, gap_log)` -> `kbit_split_next(ui)` -> `kbit_split_end(ui)`
- `kbit_spacer(ui, size_log)`, `kbit_divider(ui)`
- Escape hatch for dense custom rows: `kbit_alloc_rect(ui, w, h)` + `kbit_register_custom(ui, id, label, rect, interactive, &clicked, &hovered)`

### Widgets (Every widget takes a stable string `id` for focus, testing & linting)
- `kbit_label(ui, id, text, color_rgb)` (`0` uses `theme.text_pri`)
- `kbit_badge(ui, id, text, fg, bg, bdr, clickable)` -> `bool clicked`
- `kbit_button(ui, id, label, KBIT_BTN_NORMAL|PRIMARY|ACTIVE|DANGER|DISABLED|GHOST)` -> `bool clicked`
- `kbit_toggle(ui, id, label, &bool_val)` -> `bool changed`
- `kbit_checkbox(ui, id, label, &bool_val)` -> `bool changed`
- `kbit_radio(ui, id, label, &int_val, option_val)` -> `bool changed`
- `kbit_tabs(ui, id, labels, count, &active_idx)` -> `bool changed` (node IDs: `<id>_0`, `<id>_1`, ...)
- `kbit_pills(ui, id, labels, count, &active_idx)` -> `bool changed` (node IDs: `<id>_0`, `<id>_1`, ...)
- `kbit_slider_f(ui, id, label, &float_val, min, max, width_log)` -> `bool changed`
- `kbit_slider_i(ui, id, label, &int_val, min, max, width_log)` -> `bool changed`
- `kbit_progress(ui, id, frac_0_to_1, height_log, fill_rgb, label_or_null)`
- `kbit_text_input(ui, id, buf, cap, placeholder, width_log, &submitted)` -> `bool edited`
- Virtualized scroll list (`O(visible)`):
  ```c
  kbit_scroll_list_begin(ui, "list", &st, total_count, 28, 0);
  for (int i = st.visible_first; i < st.visible_last; i++) {
      kbit_rect_t rr; bool clicked, hovered;
      if (kbit_scroll_list_item(ui, &st, i, id, label, &rr, &clicked, &hovered)) {
          kbit_draw_text_clipped(&ui->canvas, rr.x + 10, rr.y + 6, rr.w - 20, label, ui->theme.text_pri);
      }
  }
  kbit_scroll_list_end(ui, &st);
  ```
- `kbit_toast_show(ui, msg, duration_ms, ui->now_ms)` (auto-rendered on top in `kbit_ui_end`)
- `kbit_csd_titlebar(ui, title, maximized)` -> `KBIT_CSD_NONE|MOVE|MAXIMIZE|MINIMIZE|CLOSE` (draw only when `kbit_wl_uses_csd(wl)`)

### Systems Modules
- **Event Loop (`kbit_loop_*`)**: `watch_fd` / `unwatch_fd` (up to 192 dynamic fds), `add_timer` / `cancel_timer`, `set_sigchld`, `set_ui`, `mark_dirty`, `quit`, `step`, `run`.
- **Subprocess (`kbit_proc_*`)**: `spawn(p, argv, merge_stderr, cwd)` (`setsid`, `PR_SET_PDEATHSIG(SIGTERM)`, `SIGCHLD`/`SIGPIPE` reset), `read`, `poll_exit`, `kill(p, grace_ms)` (process-group `SIGTERM` -> `SIGKILL` + reap).
- **Portal Picker (`kbit_picker_*`)**: `open(&pk, &opts)` / `open_dir` / `open_files` (child-only `dlopen(libsystemd/libelogind/libbasu)`, zero parent RSS/ldd bloat, parent-exit auto-cancel, zenity/kdialog fallback), `poll`, `cancel`, `decode_uri`.
- **IPC (`kbit_ipc_*`)**: `socket_path`, `server_init` (mode `0600`), `server_accept`, `server_read_client` (non-blocking line reassembly), `send_line`, `server_close`.
- **TOML (`kbit_toml_*`)**: `parse_str`, `parse_file` (streaming `fread`, works on `<(...)`), `bootstrap` (`fopen(..., "wx")`), `escape`, `kbit_expand_tilde`, `kbit_mkdir_p`, `kbit_parse_{bool,int,double,hex_rgb,hex_byte}`.
- **Wayland Backend (`kbit_wl_*`)**: Mode 1 standard 2-slot `XRGB8888` memfd SHM canvas (`begin_frame`/`end_frame`) AND Mode 2 zero-CPU-rasterize subsurface + viewporter + lazy `ARGB8888` overlays + xdg-foreign (`sub_set_bg`/`sub_present`/`sub_begin_overlay`/`sub_begin_cpu`/`export_toplevel`).

---

## 4. Agent-First Headless Testing, Linting & Visual Inspection

Every `kbit` UI can be tested **without a Wayland display** in milliseconds:

```c
kbit_test_t t;
kbit_test_init(&t, 800, 500, 1);
kbit_test_frame(&t, draw_ui, &state);

// 1. Automatic layout lint (catches OOB, overlap, zero-size, duplicate IDs, clipped labels)
kbit_lint_issue_t issues[16];
assert(kbit_test_lint(&t.ui, issues, 16) == 0);

// 2. Drive widgets directly by stable ID
assert(kbit_test_click(&t, "btn_primary", draw_ui, &state));
assert(kbit_test_drag(&t, "sld_gain", 0.8f, 0.5f, draw_ui, &state));
assert(kbit_test_click(&t, "txt_search", draw_ui, &state));
kbit_test_type(&t, "query", draw_ui, &state);
kbit_test_key(&t, KBIT_KEY_RETURN, 0, draw_ui, &state);

// 3. Export deterministic JSON widget tree
char json[16384];
kbit_test_tree_json(&t.ui, json, sizeof(json));

// 4. Write zero-dep PNG snapshot for direct visual inspection
kbit_png_write("/tmp/screen.png", t.px, t.w, t.h, t.w);
kbit_test_free(&t);
```

### Live Runtime Inspection (`KBIT_INSPECT=1`)
Run any `kbit` app with `KBIT_INSPECT=1 ./my-app` to expose `$XDG_RUNTIME_DIR/kbit-inspect-<pid>.sock` (mode `0600`; **zero overhead when unset**). Send one-line commands via `nc -U` or `socat`:
- `TREE` -> JSON widget tree
- `CLICK <widget_id>` or `CLICK <x> <y>`
- `KEY <hex_keysym> [hex_mods]`
- `TYPE <utf8_text>`
- `SNAP <path.png>` -> renders & writes PNG snapshot
- `QUIT` -> clean exit

---

## 5. Verification Gate

Run `tools/kbit-verify.sh <app_dir> [binary]` before finishing any `kbit` app. It verifies:
1. `make clean && make CFLAGS="-O3 -pipe -Werror"` (0 warnings)
2. `make test` & `make test-asan` (0 ASan/UBSan/LSan errors, 0 `[XFAIL]`)
3. `ldd` audit (zero forbidden libraries)
4. Live Wayland check (`Threads=1`, low `VmRSS`, **0 idle CPU ticks over 500 ms**, clean `SIGTERM` exit).
