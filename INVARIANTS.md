# `kbit` Proved Formal Invariants

This document is the formal, code-grounded invariant specification for `kbit` (`v0.5.0`, pure C11, `Threads=1`, zero-malloc per frame). Every invariant below is verified directly against the C implementation in `src/*.c` and backed by deterministic regression and property/fuzz tests in `tests/test_kbit.c` and `tests/test_props.c` (validated under `-O3 -Werror` and AddressSanitizer + UndefinedBehaviorSanitizer).

---

## 1. Memory, Zero-Malloc Per Frame & Raster Bounds

### INV-1.1 — Zero Heap Allocation on Hot Frame Paths
- **Invariant**: No call to `malloc`, `calloc`, `realloc`, `free`, or `strdup` occurs during UI frame construction, layout, text editing, scrolling, rasterization, font rendering, or headless linting/PNG output.
- **Proof (`src/kbit_font.c`, `src/kbit_draw.c`, `src/kbit_ui_*.c`, `src/kbit_test.c:kbit_png_write`)**: Zero dynamic allocation calls exist anywhere in `kbit_font.c`, `kbit_draw.c`, `kbit_ui_core.c`, `kbit_ui_layout.c`, `kbit_ui_widgets.c`, `kbit_ui_scroll.c`, `kbit_ui_text.c`, or `kbit_ui_overlay.c`. All arenas (`g_pop_arena`, `g_undo_arena`, `g_slots`, `g_wcache`, `g_node_ht`, `g_hit`, `ui->nodes[384]`, `ui->stack[24]`) are fixed-size static BSS or inline struct storage. `kbit_png_write` streams row-aligned stored DEFLATE blocks via a fixed stack buffer `uint8_t blk[65540]` (0 B heap).
- **Property Test**: `nm -u` on core objects confirms zero heap symbols; `tests/test_props.c` (`prop_ui_fuzz`, `prop_ui_v3_fuzz`, `prop_ui_v4_fuzz`, `prop_png_dimensions`) under ASan.

### INV-1.2 — Canvas Stride & Pixel Write Containment
- **Invariant**: Every `kbit_draw_*` and `kbit_font_draw_*` primitive is a safe no-op whenever `px == NULL`, `w <= 0`, `h <= 0`, or `stride < w`, and never writes outside `[0, w) × [0, h)` or outside `canvas.clip`.
- **Proof (`src/kbit_draw.c:canvas_ok`, `kbit_canvas_make`, `kbit_canvas_clip`, `kbit_canvas_unclip`, `kbit_draw_rect`, `kbit_draw_circle`, `kbit_draw_rect_outline`, `src/kbit_font.c:draw_builtin_glyph_styled`, `fill_solid_clipped`, `kbit_font_draw_bar`)**: `canvas_ok(c)` enforces `c && c->px && c->w > 0 && c->h > 0 && c->stride >= c->w` at the entry of every draw primitive (`kbit_draw_clear`, `kbit_draw_rect`, `kbit_draw_rect_outline`, `kbit_draw_circle`, `kbit_draw_progress`, `draw_scrollbar_axis`, `canvas_sub`, `kbit_draw_image`, `kbit_draw_image_scaled`). `kbit_canvas_clip` intersects with previous `clip`; `kbit_canvas_unclip` intersects `prev` with `{0, 0, c->w, c->h}`; every fill and raster loop clamps `x ∈ [clip.x, clip.x + clip.w)` and `y ∈ [clip.y, clip.y + clip.h)` in `int64_t` before indexing `px + (size_t)y * (size_t)stride + (size_t)x`. `kbit_font_draw_bar` clips all rectangles via `fill_box_premul` in `int64_t` and returns immediately when `fg_alpha == 0 && bg_alpha == 0`.
- **Property Test**: `tests/test_props.c` (`prop_stride_and_overflow_safety`, `prop_font_bar_bounds`, `prop_image_blit_bounds`), `tests/test_kbit.c` (`test_canvas_clipping`, `test_font_utf8_and_bar`).

### INV-1.3 — Image Blit, Nearest Fixed-Point DDA & Premultiplied Bilinear Safety
- **Invariant**: `kbit_draw_image` and `kbit_draw_image_scaled` never read outside `[0, img->w) × [0, img->h)`, never write outside `clip ∩ [0, c->w) × [0, c->h)`, never divide by zero, and never overflow `uint8_t`/`uint64_t` channels or fixed-point accumulators.
- **Proof (`src/kbit_draw.c:kbit_draw_image`, `bilinear_coord`, `horiz_filter_row`, `vert_blend_tile`, `kbit_draw_image_scaled`)**: Both entry points require `canvas_ok(c)`, `img->w > 0`, `img->h > 0`, `img->stride >= img->w`, `img_fmt_valid(img->fmt)`, and `alpha > 0`, clamping destination bounds in `int64_t`.
  - *Nearest*: `fp0 = floor(start_x * src_w * 2^32 / dst_w)` and `step = floor(src_w * 2^32 / dst_w)` round down; for `0 <= i < cw <= dst_w - start_x`, `(fp0 + i * step) >> 32 <= floor((dst_w - 1) * src_w / dst_w) < src_w`, and `((prod0 % dst_w) << 32) < 2^63` fits in `uint64_t`.
  - *Bilinear*: `bilinear_coord` guarantees `out0, out1 ∈ [0, src_n - 1]` and `out_f ∈ [0, 255]`. In `premul_px`, premultiplied channels satisfy `c_premul <= a <= 255`; convex horizontal and vertical blending (`w0 + w1 = 256`) and global-alpha scaling preserve `vp[c] <= sa`, so `vp[c] + div255(dst[c] * (255 - sa)) <= sa + (255 - sa) = 255` with zero channel wrap.
- **Property Test**: `tests/test_props.c` (`prop_image_blit_bounds`), `tests/test_kbit.c` (`test_draw_image_and_scaled`).

### INV-1.4 — Signed Integer Overflow & Non-Finite Float Immunity
- **Invariant**: Extreme coordinates (`INT_MIN..INT_MAX`), dimensions, thicknesses, radii, slider spans, scroll deltas (`NaN`, `±Inf`, `±1e20`), and column widths (`1e9f`, `NaN`, `±Inf`) never trigger C11 signed integer overflow or float-to-int undefined behavior.
- **Proof (`src/kbit_draw.c`, `src/kbit_font.c`, `src/kbit_ui_internal.h:kbit_ui_sc_px`, `src/kbit_ui_widgets.c`, `src/kbit_ui_scroll.c`, `src/kbit_ui_overlay.c`, `src/kbit_test.c`, `src/kbit_proc.c`)**: `kbit_rect_contains` and `rect_intersect_fast` promote `x + w`, `y + h` to `int64_t` and saturate endpoints to `INT_MAX`. `kbit_draw_rect_outline`, `kbit_draw_circle`, `kbit_draw_text*`, `kbit_font_draw_text*`, and `kbit_font_draw_bar` compute spans/bounds in `int64_t`. `kbit_ui_sc_px` computes `(int64_t)logical * scale` clamped to `[INT_MIN/2, INT_MAX/2]`. `kbit_slider_i`/`kbit_slider_f` compute spans in `double`/`int64_t` and reject `!isfinite`. `kbit_ui_apply_wheel` rejects `!isfinite` and clamps `delta ∈ [-1e6, 1e6]`. `table_compute_cols` clamps via `isfinite` and accumulates in `int64_t`. `kbit_test_drag_xy`, `kbit_test_lint`, and `kbit_proc_kill` compute differences and sums in `int64_t`.
- **Property Test**: `tests/test_props.c` (`prop_stride_and_overflow_safety`, `prop_rect_algebra`, `prop_scroll_list_extremes`), `tests/test_kbit.c` (`test_counterexamples_proc_toml_ipc_lint`) under UBSan.

### INV-1.5 — Scrollbar Division & Thumb Containment
- **Invariant**: `kbit_draw_scrollbar` and `kbit_draw_scrollbar_h` never divide by zero, never overflow `max_scroll`, and always keep the thumb strictly within `track`.
- **Proof (`src/kbit_draw.c:draw_scrollbar_axis`)**: Early return on `!canvas_ok(c) || track.w <= 0 || track.h <= 0 || total_px <= view_px || view_px <= 0` guarantees `total_px >= 2` and `1 <= max_s = total_px - view_px <= INT_MAX - 1`. `thm` is computed in `int64_t` and clamped to `[min_thm, span]`; `scroll_px` is clamped to `[0, max_s]`; `off = ((span - thm) * scroll_px) / max_s ∈ [0, span - thm]`, keeping the thumb inside `track`.
- **Property Test**: `tests/test_props.c` (`prop_stride_and_overflow_safety`, `prop_scroll_list_extremes`).

---

## 2. UTF-8, Font Metrics, Wrapping & Text Editing

### INV-2.1 — UTF-8 Decoder Termination & Zero OOB Read
- **Invariant**: `kbit_utf8_next` and `utf8_decode_ptr` never read past NUL or `max_len`, always advance by `1..4` bytes on non-NUL input, and terminate in `<= len` steps.
- **Proof (`src/kbit_font.c:utf8_step_n`, `utf8_decode_ptr`, `kbit_utf8_next`)**: `kbit_utf8_next` returns `0` iff `!p || !*p || !**p`. Every multi-byte branch in `utf8_step_n` checks `max_len >= k` and `(s[j] & 0xC0u) == 0x80u` left-to-right via short-circuit `&&`; since `0x00 & 0xC0u == 0 != 0x80u`, evaluation halts at NUL before reading past it. Non-NUL input always returns `adv ∈ {1, 2, 3, 4}`.
- **Property Test**: `tests/test_props.c` (`prop_utf8_fuzz`), `tests/test_kbit.c` (`test_font_utf8_and_bar`).

### INV-2.2 — `kbit_font_wrap_next` Strict Forward Progress & Termination
- **Invariant**: For every `s`, `len`, `max_w`, and `scale`, each `true` return from `kbit_font_wrap_next` strictly increases `*offset_io` (`start < *offset_io <= len`) with `start + *line_len_out <= *offset_io`, terminating in `<= len` calls.
- **Proof (`src/kbit_font.c:kbit_font_wrap_next`, `wrap_emit`, `wrap_break`)**: Returns `false` when `start >= len`. When `max_w <= 0` or `max_chars <= 0`, `*offset_io` advances to `end + 1 > start`, `len > start`, or `start + step > start`. In both built-in and custom-backend loops, `wrap_emit` sets `*offset_io >= lim_nl > start` (or `pos + step > start`), and `wrap_break` advances past whitespace (`skip >= next > start`), back to a word break only when `sp > start` (so `p > sp > start`), or falls back to `cur > start` (reached only when `col >= 1`).
- **Property Test**: `tests/test_props.c` (`prop_font_wrap_and_metrics`), `tests/test_kbit.c` (`test_font_metrics_and_wrap`).

### INV-2.3 — UTF-8 Caret/Buffer Integrity & Single-Line Sanitization
- **Invariant**: Text widget editing, pasting, IME commits, external buffer swaps, and >1024-byte lines never split multi-byte UTF-8 sequences, always maintain NUL termination within `cap`, and never allow `\r` or `\n` inside single-line `kbit_text_input`.
- **Proof (`src/kbit_ui_text.c:utf8_snap_boundary`, `sanitize_text`, `text_insert_utf8`, `draw_slice_with_sel`, `text_sync_focus`, `src/kbit_ui_core.c:ui_copy_utf8_safe`)**:
  - `utf8_snap_boundary` clamps `pos ∈ [0, len]` and backs off continuation bytes `(b & 0xC0u) == 0x80u` on focus restore, pointer hit, key movement, and insertion/deletion.
  - `sanitize_text` strips `\r`/`\n` to `' '` when `!ml`, rejects control chars `< 0x20`, and trims incomplete trailing multi-byte UTF-8 sequences before writing `dst[o] = '\0'`. Single-line `key_utf8` (including `kbit_ui_ime_commit`) passes through `sanitize_text(..., ml=false)`.
  - `draw_slice_with_sel` chunks arbitrary-length lines on UTF-8 boundaries (`take` backs off continuation bytes) with no fixed line truncation.
  - `kbit_ui_utf8_prev_byte`/`next_byte`/`prev_word`/`next_word` strictly decrease/increase `pos` each iteration and terminate in `<= len` steps.
- **Property Test**: `tests/test_props.c` (`prop_utf8_text_invariants`), `tests/test_kbit.c` (`test_counterexamples_utf8_and_font_backend`, `test_text_input_editing_and_clipboard`).

### INV-2.4 — Undo/Redo Circular Arena Memory Safety
- **Invariant**: The 32-node / 32 KB static undo/redo ring never dereferences overwritten arena bytes, never overflows `g_undo_arena`, and always NUL-terminates restored snapshots on valid UTF-8 boundaries.
- **Proof (`src/kbit_ui_text.c:undo_push`, `undo_apply`)**: `undo_push` rejects `len < 0 || len > UNDO_MAX_SNAP (4096)`, so `need = len + 1 <= 4097 <= UNDO_ARENA_SIZE (32768)`. Wrapping `g_undo_head = 0` guarantees every stored range `[off, end) ⊆ [0, 32768]`. Before `memcpy`, every valid node overlapping `[off, end)` (`arena_off < end && arena_off + len + 1 > off`) is invalidated (`valid = false`). `undo_apply` copies out to `g_undo_tmp[4097]` and marks `valid = false` *before* pushing the opposite snapshot, truncating to `cap - 1` on a UTF-8 boundary.
- **Property Test**: `tests/test_kbit.c` (`test_undo_redo_and_persistent_slots`, `test_counterexamples_ui_overlay_input`), `tests/test_props.c` (`prop_utf8_text_invariants`).

### INV-2.5 — Custom Font Backend Uniformity
- **Invariant**: When a custom `kbit_font_backend_t` is installed via `kbit_font_set_backend`, `kbit_draw_text`, `kbit_draw_text_clipped`, `kbit_draw_text_styled`, `kbit_draw_text_styled_clipped`, and `kbit_draw_text_selected` all invoke the custom backend for glyph widths and rasterization.
- **Proof (`src/kbit_draw.c:kbit_draw_text*`, `src/kbit_font.c:kbit_font_draw_text_styled`, `kbit_font_draw_text_clipped`, `kbit_font_draw_glyph`)**: All `kbit_draw_text*` entry points delegate through `kbit_font_draw_text_styled`, `kbit_font_draw_text_clipped`, or `kbit_font_draw_glyph`, each of which dispatches to `g_font_backend->draw_glyph` and `g_font_backend->glyph_w` whenever `g_font_backend != NULL`.
- **Property Test**: `tests/test_kbit.c` (`test_font_backend_styled_and_glyphs`, `test_counterexamples_utf8_and_font_backend`).

---

## 3. Layout, Container, Modal & Overlay Stacks

### INV-3.1 — Bounded Layout Stack & Balanced Overflow Guard
- **Invariant**: `ui->stack_depth` never exceeds `KBIT_UI_MAX_STACK` (24), and nesting arbitrary numbers of containers (`vbox`, `hbox`, `panel`, `modal`, `split`) beyond 24 never over-pops parent containers or corrupts `ui->canvas.clip`.
- **Proof (`src/kbit_ui_layout.c:kbit_ui_push_layout`, `kbit_ui_pop_layout`, `kbit_ui_push_box`, `split_begin_impl`, `kbit_split_next`, `src/kbit_ui_overlay.c:kbit_modal_begin`, `kbit_modal_end`)**: When `ui->stack_depth >= KBIT_UI_MAX_STACK`, pushing increments `ui->stack_overflow_depth` and returns without touching `ui->stack` or `ui->canvas.clip`. Matching pops (`kbit_ui_pop_layout`, `kbit_modal_end`) decrement `ui->stack_overflow_depth` while `> 0` before popping `ui->stack` or decrementing `ui->modal_depth`; `kbit_split_next` is a no-op while `stack_overflow_depth > 0`.
- **Property Test**: `tests/test_kbit.c` (`test_counterexamples_ui_overlay_input`).

### INV-3.2 — `kbit_scroll_area_begin`/`end` Stack & Clip Symmetry
- **Invariant**: For any `w_px, h_px ∈ [-10..∞)` and `scale >= 1`, `kbit_scroll_area_begin` pushes onto `ui->stack` and clips `ui->canvas` *iff* it returns `true`, and `kbit_scroll_area_end` restores exact `stack_depth` and `canvas.clip` *iff* `st->pushed == true`.
- **Proof (`src/kbit_ui_scroll.c:kbit_scroll_area_begin`, `kbit_scroll_area_end`)**: `kbit_scroll_area_begin` sets `st->pushed = false`, computes `sbl = kbit_ui_sb_rects(...)` first, and returns `false` *before* clipping or calling `kbit_ui_push_layout` whenever `r.w <= 0 || r.h <= 0 || sbl.view.w <= 0 || sbl.view.h <= 0 || ui->stack_depth >= KBIT_UI_MAX_STACK`. `st->pushed = true` is set only after `kbit_ui_push_layout` succeeds. `kbit_scroll_area_end` returns immediately unless `st->pushed`, clears `st->pushed`, pops layout, and unclips `st->prev_clip`.
- **Property Test**: `tests/test_props.c` (`prop_scroll_area_stack_clip` — 1,352 exhaustive cases across `[-10..40] × [-10..40] × {1x, 2x}`).

### INV-3.3 — Bounded Overlay & Popover Redirect Stack
- **Invariant**: `ui->overlay_depth` never exceeds `KBIT_UI_OVERLAY_STACK_MAX` (4), and `g_pop_rec_depth` never exceeds `KBIT_POP_STACK_MAX` (4); excess nested `kbit_popover_begin` calls return `false` without corrupting enclosing canvas/mouse offsets.
- **Proof (`src/kbit_ui_overlay.c:kbit_overlay_push_layer`, `kbit_popover_begin`, `kbit_popover_end`, `kbit_context_menu_begin`)**: `kbit_overlay_push_layer` rejects `ui->overlay_depth >= KBIT_UI_OVERLAY_STACK_MAX`. `kbit_popover_begin` returns `false` before modifying `g_pop_rec`, `ui->canvas`, or mouse coordinates whenever `g_pop_rec_depth >= KBIT_POP_STACK_MAX || ui->overlay_depth >= KBIT_UI_OVERLAY_STACK_MAX || ui->stack_depth >= KBIT_UI_MAX_STACK`. Every `true` return pushes exactly one `g_pop_rec` frame popped by `kbit_popover_end` (and drained in `kbit_overlay_draw_deferred`).
- **Property Test**: `tests/test_kbit.c` (`test_counterexamples_ui_overlay_input`).

### INV-3.4 — Deferred Overlay Z-Order & Anti-Click-Through Isolation
- **Invariant**: Open popovers, context menus, dropdowns, and tooltips paint on top of later-emitted widgets, and jumping the pointer from outside an open overlay onto a background widget overlapped by the overlay never triggers the background widget.
- **Proof (`src/kbit_ui_overlay.c:overlay_record_rect`, `kbit_overlay_draw_deferred`, `src/kbit_ui_core.c:ui_point_hit_visible_layer`)**: Popover scratch buffers, context menus, dropdown menus, and tooltips are buffered and blitted during `kbit_overlay_draw_deferred` in `kbit_ui_end`. Every open overlay records its window-space rect via `overlay_record_rect` into `ui->prev_overlay_rects[0..prev_overlay_count-1]` for the next frame; `ui_point_hit_visible_layer` rejects any hit at `layer <= ui->modal_depth` whose point falls inside any `prev_overlay_rects[i]` (or when `prev_overlay_active || overlay_hit_block`).
- **Property Test**: `tests/test_kbit.c` (`test_overlay_z_order`, `test_deferred_popover_and_nested_dropdown`, `test_counterexamples_ui_overlay_input`).

### INV-3.5 — Modal Input Isolation & Horizontal Scroll Restoration
- **Invariant**: While a modal is open, background widgets and background overlays receive no mouse press/release, key, horizontal/vertical wheel, or file-drop events, while widgets inside the modal receive all stashed inputs including `scroll_delta_x`.
- **Proof (`src/kbit_ui_core.c:kbit_ui_begin`, `kbit_ui_end`, `kbit_ui_take_drop`, `src/kbit_ui_overlay.c:kbit_modal_begin`)**: When `ui->prev_modal_active` is true, `kbit_ui_begin` stashes and zeroes `mouse_pressed`, `mouse_pressed_mask`, `mouse_released_mask`, `has_key`, `scroll_delta`, and `scroll_delta_x`. `kbit_modal_begin` restores all six fields. `kbit_ui_take_drop` checks `ui_point_hit_visible_layer` at `modal_depth + overlay_depth`, blocking background targets while a modal is active. `kbit_ui_end` merges `stash_mouse_released_mask` if the modal closed mid-frame.
- **Property Test**: `tests/test_kbit.c` (`test_counterexamples_ui_overlay_input`, `test_ergonomics_modal_and_hidpi_resize`).

### INV-3.6 — Per-UI Lifecycle Isolation (`ui_gen`)
- **Invariant**: Re-initializing `kbit_ui_init(&ui)` at the same memory address (or interleaving multiple `kbit_ui_t` instances) never leaks static node-hash, hit-cache, focus-cache, undo history, text-slot, wrap-cache, table `scroll_x`, overlay, or stepper state.
- **Proof (`src/kbit_ui_core.c:kbit_ui_init`, `src/kbit_ui_overlay.c:kbit_overlay_reset`, `src/kbit_ui_text.c:kbit_ui_text_reset`, `src/kbit_ui_scroll.c:tsx_gc`)**: `kbit_ui_init` assigns a monotonically increasing non-zero `ui->ui_gen`, clears `g_node_ht`/`g_focus_cache`/`g_hit` when owned by `ui`, and calls `kbit_overlay_reset(ui)` and `kbit_ui_text_reset(ui)`. All static caches key entries by `(ui, ui->ui_gen)`.
- **Property Test**: `tests/test_kbit.c` (`test_counterexamples_ui_overlay_input`).

### INV-3.7 — Node Overflow Reporting & Layout Hygiene
- **Invariant**: Emitting `> KBIT_UI_MAX_NODES` (384) nodes never writes past `ui->nodes[383]`, increments `ui->node_overflow_count`, sets `kbit_ui_overflowed(ui) == true`, and causes `kbit_test_lint` to report `node_overflow`.
- **Proof (`src/kbit_ui_core.c:ui_add_node_hashed`, `src/kbit_test.c:kbit_test_lint`)**: `if (ui->node_count >= KBIT_UI_MAX_NODES) { ui->node_overflow_count++; return -1; }` bounds array indexing; `kbit_test_lint` checks `kbit_ui_overflowed(ui)` and emits a `KBIT_LINT_OOB` issue with `id_a = "node_overflow"`.
- **Property Test**: `tests/test_kbit.c` (`test_overflow_and_lint`).

---

## 4. Input, Focus, Shortcuts, Drag & Drop State Machines

### INV-4.1 — Modular 32-bit Multi-Click Timing & Overflow-Free Distance
- **Invariant**: Multi-click detection handles 32-bit millisecond timestamp wraparound across `UINT32_MAX -> 0` accurately (`dt <= 400ms`) and computes pointer displacement in `int64_t` with zero signed overflow.
- **Proof (`src/kbit_ui_core.c:ui_mouse_button_i64`, `src/kbit_test.c:test_clicks_xy`)**: `uint32_t dt = (uint32_t)t_ms - (uint32_t)ui->last_click_ms;` uses unsigned modular subtraction; `dx = (int64_t)x - ui->last_click_x` and `dy = (int64_t)y - ui->last_click_y` avoid `INT_MIN` negation UB.
- **Property Test**: `tests/test_kbit.c` (`test_counterexamples_ui_overlay_input`, `test_historical_regressions_section_a`).

### INV-4.2 — Chorded Button Release, Dynamic Scrollbar Hide & Leave Cleanup
- **Invariant**: Releasing `KBIT_BTN_LEFT` while another mouse button remains held clears `active_id`, `text_dragging`, `scroll_drag_id`, and `resize_id`; dynamically hiding a dragged scrollbar clears `scroll_drag_id`; `kbit_ui_mouse_leave` clears `dnd_active`; unhandled `kbit_ui_drop_files` expire at `kbit_ui_end`.
- **Proof (`src/kbit_ui_core.c:kbit_ui_end`, `kbit_ui_mouse_leave`, `src/kbit_ui_scroll.c:kbit_ui_scrollbar_interact`, `left_drag_held`, `src/kbit_ui_text.c:text_pointer_interact`)**: `kbit_ui_end` checks `left_rel || !left_down` independently of `mouse_down_mask != 0` to clear left-button drag state and resets `ui->has_drop_files = false`. `kbit_ui_scrollbar_interact` clears `ui->scroll_drag_id` whenever `total_px <= view_px` or `!left_drag_held(ui)`. `kbit_ui_mouse_leave` calls `ui_clear_dnd(ui)`.
- **Property Test**: `tests/test_kbit.c` (`test_counterexamples_ui_overlay_input`, `test_input_dirty_leave_multiclick_shortcut`).

### INV-4.3 — Focus Cycling, Text-Editor Shortcut Protection & NULL-UI Safety
- **Invariant**: `kbit_ui_cycle_focus` stays within the topmost active layer (`modal_depth + overlay_depth`) and never lands on `KBIT_W_LIST_ITEM`. `kbit_ui_shortcut` never steals unmodified printable keys or `Ctrl+A/C/X/V/U/W/Z/Y` from focused `KBIT_W_TEXT_INPUT` or `KBIT_W_TEXT_AREA`. Passing `ui == NULL` to any public widget/layout/overlay function returns safely without dereferencing `NULL`.
- **Proof (`src/kbit_ui_core.c:kbit_ui_cycle_focus`, `kbit_ui_shortcut`, `ui_is_text_edit_ctrl_key`, `src/kbit_ui_widgets.c`, `src/kbit_ui_layout.c`, `src/kbit_ui_overlay.c`)**: `kbit_ui_cycle_focus` filters `nd->layer == top_layer && nd->kind != KBIT_W_LIST_ITEM`. `kbit_ui_shortcut` checks `fn->kind == KBIT_W_TEXT_INPUT || fn->kind == KBIT_W_TEXT_AREA` and blocks `ui_is_text_edit_ctrl_key` (including `'z'`/`'y'`). Every public widget function begins with `if (!ui) return ...;`.
- **Property Test**: `tests/test_kbit.c` (`test_historical_regressions_section_a`, `test_counterexamples_ui_overlay_input`).

---

## 5. Scroll Lists, Dropdowns, Steppers & Animation

### INV-5.1 — Virtualized Scroll List Index & Scroll Bounds
- **Invariant**: For `item_count ∈ [0, INT_MAX/2]` and arbitrary `item_h_log` / `scroll_px`, `0 <= visible_first <= visible_last <= item_count`, `scroll_px >= 0`, and non-navigation keys never alter `scroll_px`.
- **Proof (`src/kbit_ui_scroll.c:kbit_scroll_list_begin`, `kbit_ui_list_nav`)**: Total height `(int64_t)st->item_count * ih` and `vf`/`vl` are computed in `int64_t` and clamped to `[0, st->item_count]`. `scroll_sel_into_view` is called *only* when `kbit_ui_list_nav` returns `true` for a navigation key.
- **Property Test**: `tests/test_props.c` (`prop_scroll_list_extremes`), `tests/test_kbit.c` (`test_scroll_list_overflow_and_tab_focus`).

### INV-5.2 — Dropdown Clamping & Stepper Idle-Loop Wakeup
- **Invariant**: `kbit_dropdown` clamps navigable and rendered options to `KBIT_DD_MAX_OPTS` (64), preventing keyboard selection of undrawn indices. Holding mouse down on `kbit_stepper_i` `+`/`-` schedules `ui->next_timer_ms > 0` so an idle `kbit_loop_run` wakes for auto-repeat.
- **Proof (`src/kbit_ui_overlay.c:kbit_dropdown`, `src/kbit_ui_widgets.c:kbit_stepper_i`, `ui_schedule_timer`)**: `kbit_dropdown` clamps `if (count > KBIT_DD_MAX_OPTS) count = KBIT_DD_MAX_OPTS;` before all rendering and keyboard navigation. `kbit_stepper_i` calls `ui_schedule_timer(ui, ...)` on press (400 ms) and while held (remaining ms to next 80 ms tick).
- **Property Test**: `tests/test_kbit.c` (`test_counterexamples_ui_overlay_input`).

---

## 6. OS Utilities: Subprocess, IPC, File Picker, TOML & PNG

### INV-6.1 — Subprocess & Picker Child FD Relocation & Re-Spawn Reaping
- **Invariant**: `kbit_proc_spawn` and `kbit_picker_open` deliver stdout cleanly even if parent FD 0, 1, or 2 was closed (`pfd[1] <= 2`), and re-spawning an active `kbit_proc_t` reaps and closes the prior child/pipe without leaking FDs or zombies.
- **Proof (`src/kbit_proc.c:kbit_proc_spawn`, `src/kbit_picker.c:kbit_picker_open`)**: In the child process, if `wfd <= 2`, `fcntl(wfd, F_DUPFD_CLOEXEC, 3)` relocates `wfd >= 3` before `/dev/null` and `dup2(wfd, STDOUT_FILENO)`, guaranteeing `dup2` is never a `dup2(1,1)` no-op that preserves `FD_CLOEXEC` and never clobbers `wfd`. `kbit_proc_spawn` tracks live handles in `g_procs[32]` and closes/kills/reaps any existing entry for `p` before re-spawning.
- **Property Test**: `tests/test_kbit.c` (`test_counterexamples_proc_toml_ipc_lint`, `test_proc_spawn_and_kill`).

### INV-6.2 — IPC Server & Client Buffer, FD & Signal Safety
- **Invariant**: `kbit_ipc_server_*` closes excess connections above `KBIT_IPC_MAX_CLIENTS`, preserves `>= 1` NUL byte in every client read buffer, retries `EINTR` on `accept4`/`read`/`connect`/`send`, and guarantees trailing `\n` delivery in `kbit_ipc_send_line`.
- **Proof (`src/kbit_ipc.c:kbit_ipc_server_accept`, `kbit_ipc_server_read_client`, `kbit_ipc_send_line`, `send_all`)**: Excess FDs are immediately `close()`d when no slot is free; `read_client` disconnects when `c->len + 1 >= sizeof(c->buf)` and reads at most `sizeof(c->buf) - 1 - c->len`; `kbit_ipc_send_line` loops `connect()` on `EINTR` and transmits both payload and trailing `\n` via `send_all(..., MSG_NOSIGNAL)`.
- **Property Test**: `tests/test_kbit.c` (`test_ipc_roundtrip`).

### INV-6.3 — Picker URI Decoding, Portal Signal Re-Subscription & Fallback Flags
- **Invariant**: `kbit_picker_decode_uri` never writes past `cap - 1`, rejects `%00` and `"-"`, rejects truncated paths, and always NUL-terminates on success. Portal child writes retry `EINTR`/short writes (`write_all_eintr`), re-subscribe `match_signal` if `actual_req_path != req_path`, and pass `--multiple --separate-output` to `kdialog` when `opts->multiple` is set.
- **Proof (`src/kbit_picker.c:kbit_picker_decode_uri`, `write_all_eintr`, `on_portal_response`, `run_portal_picker`, `run_fallback_picker`)**: Direct bounds checks `o + 1 < cap`, `if (ch == 0) return false`, `if (p < end) return false`, and `out[o] = '\0'`.
- **Property Test**: `tests/test_props.c` (`prop_picker_uri_fuzz`), `tests/test_kbit.c` (`test_picker_uri_decode`).

### INV-6.4 — TOML Parser, Escaper, Bootstrap & Hex Parser Safety
- **Invariant**: `kbit_toml_parse_str` never reads past `data + len`; `kbit_toml_escape` always NUL-terminates `out` (for `out && cap > 0`) even when returning `false`; `kbit_toml_bootstrap` rejects oversized paths (`>= 4096`), checks all `fwrite`/`fclose` errors, and unlinks partial files on failure; `kbit_parse_hex_rgb`/`byte` never read past NUL.
- **Proof (`src/kbit_toml.c:kbit_toml_parse_str`, `kbit_toml_bootstrap`, `kbit_toml_escape`, `parse_hex_n`)**: All line scans bound `memchr` by `(size_t)(end - p)`. `kbit_toml_escape` sets `out[0] = '\0'` on entry and `out[o] = '\0'` before every `return false`. `kbit_toml_bootstrap` checks `dn <= 0 || (size_t)dn >= sizeof(dir)` and `if (!ok) unlink(user_path)`. `parse_hex_n` validates `isxdigit(s[i])` at each byte (`isxdigit('\0') == 0`).
- **Property Test**: `tests/test_props.c` (`prop_toml_fuzz`), `tests/test_kbit.c` (`test_toml_and_helpers`, `test_counterexamples_proc_toml_ipc_lint`).

### INV-6.5 — Pure-C PNG Writer Exact Zlib Framing & Checksums
- **Invariant**: `kbit_png_write` rejects invalid dimensions (`∉ [1, 16384]`) or `stride_px < w`, writes exact valid PNG/zlib framing matching `IDAT` length, CRC-32, and Adler-32 without heap allocation or integer overflow.
- **Proof (`src/kbit_test.c:kbit_png_write`, `png_crc32`, `png_adler32`)**: `row_bytes = 1 + 3*w <= 49153`, `rows_per_blk = 65535 / row_bytes >= 1`, so `chunk = nrows * row_bytes <= 65535` fits inside `blk[65540]` (`5 + chunk <= 65540`). Max `zlib_bytes` for `16384×16384` is `< UINT32_MAX` and verified `<= UINT32_MAX`. Adler-32 reduces modulo `65521` every `<= 5552` bytes (preventing 32-bit overflow since `65520 + 5552*255 < 2^32` and `s2 < 2^32`).
- **Property Test**: `tests/test_props.c` (`prop_png_dimensions`), `tests/test_kbit.c` (`test_ui_widgets_and_png`).

---

## 7. Event Loop & Live Introspection (`KBIT_INSPECT=1`)

### INV-7.1 — Safe Bounded JSON Formatting & Non-Blocking Inspect I/O
- **Invariant**: `KBIT_INSPECT=1` `LINT` and `INFO` commands never overflow stack buffers, always emit valid escaped JSON, and silent/stalled inspect clients never block the event loop beyond 250 ms.
- **Proof (`src/kbit_loop.c:jb_fmt`, `jb_esc`, `inspect_send_info`, `inspect_send_lint`, `read_inspect_cmd`, `write_all_fd`)**: `jb_fmt` clamps against `j->cap - j->pos` and sets `j->trunc = true` without advancing past `j->cap - 1`. `inspect_send_lint` reserves 4 bytes for `"]}\n\0"` and rolls back `jb.pos = saved` if any issue truncates. `accept4` sets `SOCK_NONBLOCK | SOCK_CLOEXEC`, and both `read_inspect_cmd` and `write_all_fd` enforce a 250 ms `CLOCK_MONOTONIC` deadline with `poll()` + `EINTR` retry and `MSG_NOSIGNAL`.
- **Property Test**: `tests/test_kbit.c` (`test_counterexamples_proc_toml_ipc_lint`, `test_version_and_capabilities`).

### INV-7.2 — Event Loop FD Watch, Timer Overflow & `SNAP` Canvas Safety
- **Invariant**: `kbit_loop_step` never invokes a callback for an FD unwatched by an earlier callback in the same tick; `kbit_loop_add_timer` wraps timer IDs `INT_MAX -> 1` and saturates `due_ms` against `INT64_MAX`; `SNAP` restores `loop->ui->canvas` after freeing its temporary pixel buffer.
- **Proof (`src/kbit_loop.c:fd_is_watched`, `kbit_loop_step`, `kbit_loop_add_timer`, `sat_add_i64`, `handle_inspect_client`)**: Before calling `snap[i].cb`, `kbit_loop_step` verifies `fd_is_watched(loop, &snap[i])`. Timer deadlines use `sat_add_i64`; ID wraps `(id == INT_MAX) ? 1 : id + 1`. `SNAP` saves `kbit_canvas_t saved = loop->ui->canvas` before rendering and restores it right after `free(tmp)`.

---

## 8. Native Wayland Protocol (`src/kbit_wl.c`)

### INV-8.1 — Zero `unconfigured_buffer` Protocol Errors
- **Invariant**: Neither toplevel nor popup surfaces ever attach or commit an SHM buffer before receiving and acknowledging their initial `xdg_surface.configure`.
- **Proof (`src/kbit_wl.c:parent_begin_shm`, `kbit_wl_sub_set_bg`, `kbit_wl_sub_present`, `popup_commit_shm`, `popup_xdg_surf_configure`)**: All toplevel presentation paths require `wl->configured == true` (set only in `xdg_surf_configure` after `xdg_surface_ack_configure`). `popup_commit_shm` requires `p->configured == true` (set only in `popup_xdg_surf_configure` after `xdg_surface_ack_configure`) and verifies `s->w == p->phys_w && s->h == p->phys_h` so compositor-constrained popups never commit a mismatched buffer.

### INV-8.2 — Busy SHM Buffer Protection, Non-Blocking Selection & Safe Viewporter Fixed-Point
- **Invariant**: Compositor-busy SHM buffers (toplevel, subsurface, and 2-slot popup) are never destroyed while `busy == true`; clipboard/primary sends never block indefinitely on stalled peers; self-owned clipboard/primary reads never split UTF-8; `kbit_wl_sub_present` rejects `buf_w/h > 8388607` or non-finite `src_*`; `ti_done` ignores stale IME events after disable/leave.
- **Proof (`src/kbit_wl.c:shm_free_pair`, `shm_reclaim_mismatched`, `buf_release`, `kbit_wl_popup_resize`, `write_all_nosigpipe`, `utf8_trunc_len`, `sel_read_common`, `clamp_fx`, `kbit_wl_sub_present`, `ti_done`, `kbit_wl_create`)**: Busy mismatched buffers set `destroy_on_release = true` and are freed in `buf_release`. `write_all_nosigpipe` sets `O_NONBLOCK` and bounds `poll(POLLOUT)` to `KBIT_WL_SEND_TIMEOUT_MS` (200 ms) with `SIGPIPE` ignored. `sel_read_common` and `read_pipe_bounded` trim trailing incomplete UTF-8 via `utf8_trunc_len`. `kbit_wl_sub_present` guards `buf_w/h <= KBIT_WL_FIXED_MAX_INT (8388607)` and `isfinite(src_*)`. `ti_done` returns early if `!wl->ti_sent_enabled || !wl->ti_surface`. `kbit_wl_create` NULL-checks every Wayland object creation and cleans up via `kbit_wl_destroy`.

---

## 9. Agent Self-Discovery & Toolchain Hygiene

### INV-9.1 — Single Source of Truth for Version, Capabilities & Static Linking
- **Invariant**: `KBIT_VERSION_STR` in `include/kbit.h` is the sole version source of truth propagated into `kbit_version_string()`, `kbit_test_capabilities_json()`, `kbit.pc`, and `tools/kbit-info.sh`; `kbit.pc` declares direct `Requires: wayland-client wayland-cursor xkbcommon` and `Libs: -L${libdir} -lkbit -lm` for static linking without `--static`.
- **Proof (`include/kbit.h`, `Makefile`, `kbit.pc.in`, `src/kbit_test.c:kbit_test_capabilities_json`, `tools/kbit-info.sh`)**: `Makefile` extracts `KBIT_VERSION` via `sed` from `include/kbit.h` and substitutes `@VERSION@` into `kbit.pc`. `_Static_assert` in `src/kbit_test.c` enforces `k_widget_names[]` length equals `KBIT_W_DND_TARGET + 1` (34).
- **Property Test**: `tests/test_kbit.c` (`test_version_and_capabilities`, `test_historical_regressions_section_a`), `./tools/kbit-info.sh --doctor .`.
