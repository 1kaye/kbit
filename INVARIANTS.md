# `kbit` Proved Formal Invariants

This document is the formal, code-grounded invariant specification for `kbit` (`v0.5.0`, pure Rust edition 2024, `#![forbid(unsafe_code)]` core, `Threads=1`, zero-alloc steady-state frames). Every invariant below is verified directly against the Rust implementation in `kbit-core/src/**` and `kbit/src/**` and backed by deterministic regression, property/fuzz, and custom-allocator tests in `kbit-core/tests/parity_and_props.rs`, `kbit-core/tests/zero_alloc_frame.rs`, and crate unit tests (validated via `cargo test --workspace` with Rust debug overflow checks and `./tools/kbit-verify.py`).

---

## 1. Memory, Zero-Malloc Per Frame & Raster Bounds

### INV-1.1 — Zero Heap Allocation on Hot Frame Paths
- **Invariant**: Zero heap allocations (`alloc`, `alloc_zeroed`, `realloc`) occur during steady-state UI frame construction, layout, text editing/undo, scrolling, rasterization, font rendering, or headless linting/PNG output.
- **Proof (`kbit-core/src/font.rs`, `kbit-core/src/draw.rs`, `kbit-core/src/ui/*.rs`, `kbit-core/src/test_harness.rs:png_write`, `kbit-core/src/types.rs:SmallStr`)**: Core rendering (`draw.rs`, `font.rs`) and immediate-mode frame methods (`ui/*.rs`) use stack-allocated `SmallStr` buffers (`IdStr`, `LabelStr`, `ValueStr`, `ToastStr`, `KeyUtf8Str`, `ImeStr`, `DropFilesStr`) and pre-allocated/reused per-`Ui` arenas (`Ui.nodes`, `Ui.stack`, `CoreRuntime`, `TextRuntime`, `OverlayRuntime`). `test_harness::png_write` streams row-aligned stored DEFLATE blocks via a fixed stack buffer `[0u8; 65540]` (0 B heap).
- **Property Test**: `kbit-core/tests/zero_alloc_frame.rs` (`zero_heap_allocations_in_steady_state_frames`, installing a counting `#[global_allocator]` asserting `(allocs, reallocs, bytes) == (0, 0, 0)` across steady-state frames, modal frames, open 24-option scrollable dropdowns, and text edit/undo/redo cycles); `kbit-core/tests/parity_and_props.rs` (`prop_ui_fuzz`, `prop_ui_v3_fuzz`, `prop_ui_v4_fuzz`, `prop_png_dimensions`).

### INV-1.2 — Canvas Stride & Pixel Write Containment
- **Invariant**: Every `draw::*` and `font::draw_*` primitive is a safe no-op whenever `w <= 0`, `h <= 0`, `stride < w`, or `px.len() < (h - 1) * stride + w`, and never writes outside `[0, w) × [0, h)` or outside `canvas.clip`.
- **Proof (`kbit-core/src/types.rs:Canvas::{new,is_valid,clip,unclip}`, `kbit-core/src/draw.rs:{clear,rect,rect_outline,circle,progress,draw_scrollbar_axis,image,image_scaled}`, `kbit-core/src/font.rs:{buf_ok,draw_builtin_glyph_styled,fill_solid_clipped,draw_bar,fill_box_premul}`)**: `Canvas::is_valid()` enforces `w > 0 && h > 0 && stride >= w` and slice length coverage at the entry of every draw primitive. `Canvas::clip` intersects with previous `clip`; `Canvas::unclip` intersects `prev` with `Rect { x: 0, y: 0, w, h }`; every fill and raster loop clamps `x ∈ [clip.x, clip.x + clip.w)` and `y ∈ [clip.y, clip.y + clip.h)` in `i64` before slice indexing (additionally bounds-checked by safe Rust `#![forbid(unsafe_code)]`). `font::draw_bar` clips all rectangles via `fill_box_premul` in `i64` and returns immediately when `fg_alpha == 0 && bg_alpha == 0`.
- **Property Test**: `kbit-core/tests/parity_and_props.rs` (`prop_stride_and_overflow_safety`, `prop_font_bar_bounds`, `prop_image_blit_bounds`, `parity_canvas_clipping`, `parity_font_utf8_and_bar`), `kbit-core/src/draw.rs` (`canvas_clipping_and_clear`, `invalid_stride_and_overflow_safety`), `kbit-core/src/font.rs` (`draw_bar_bounds_and_alpha_noop`).

### INV-1.3 — Image Blit, Nearest Fixed-Point DDA & Premultiplied Bilinear Safety
- **Invariant**: `draw::image` and `draw::image_scaled` never read outside `[0, img.w) × [0, img.h)`, never write outside `clip ∩ [0, c.w) × [0, c.h)`, never divide by zero, and never overflow `u8`/`u64` channels or fixed-point accumulators.
- **Proof (`kbit-core/src/draw.rs:{image,image_scaled,bilinear_coord,horiz_filter_xrgb,vert_blend_xrgb,horiz_filter_alpha,vert_blend_alpha,premul_chunk8,blend_premul_chunk8}`)**: Both entry points require `c.is_valid()`, `img.is_valid()` (`w > 0`, `h > 0`, `stride >= w`, slice bounds), and `alpha > 0`, clamping destination bounds in `i64`.
  - *Nearest*: `fp0 = floor(start_x * src_w * 2^32 / dst_w)` and `step = floor(src_w * 2^32 / dst_w)` round down; for `0 <= i < cw <= dst_w - start_x`, `(fp0 + i * step) >> 32 <= floor((dst_w - 1) * src_w / dst_w) < src_w`, and `((prod0 % dst_w) << 32) < 2^63` fits in `u64`.
  - *Bilinear*: `bilinear_coord` guarantees `out0, out1 ∈ [0, src_n - 1]` and `out_f ∈ [0, 255]`. In `premul_chunk8` / `horiz_filter_alpha`, premultiplied channels satisfy `c_premul <= a <= 255`; convex horizontal and vertical blending (`w0 + w1 = 256`) and global-alpha scaling preserve `vp[c] <= sa`, so `vp[c] + div255(dst[c] * (255 - sa)) <= sa + (255 - sa) = 255` with zero channel wrap.
- **Property Test**: `kbit-core/tests/parity_and_props.rs` (`prop_image_blit_bounds`, `parity_draw_image_and_scaled`), `kbit-core/src/draw.rs` (`draw_image_and_scaled_parity`, `image_blit_bounds_fuzz`, `bilinear_all_formats_and_partial_alpha`, `swar_blend_exact_matches_scalar`).

### INV-1.4 — Signed Integer Overflow & Non-Finite Float Immunity
- **Invariant**: Extreme coordinates (`i32::MIN..=i32::MAX`), dimensions, thicknesses, radii, slider spans, scroll deltas (`NaN`, `±Inf`, `±1e20`), and column widths (`1e9f32`, `NaN`, `±Inf`) never trigger signed integer overflow panics or float-to-int edge-case bugs.
- **Proof (`kbit-core/src/draw.rs`, `kbit-core/src/font.rs`, `kbit-core/src/types.rs:Rect`, `kbit-core/src/ui/mod.rs:UiFrame::sc_px`, `kbit-core/src/ui/widgets.rs`, `kbit-core/src/ui/scroll.rs`, `kbit-core/src/ui/overlay.rs`, `kbit-core/src/test_harness.rs`, `kbit/src/proc_sys.rs`)**: `Rect::contains` and `Rect::intersect` promote `x + w`, `y + h` to `i64` and saturate endpoints to `i32::MAX`. `draw::rect_outline`, `draw::circle`, `draw::text*`, `font::draw_text*`, and `font::draw_bar` compute spans/bounds in `i64`. `UiFrame::sc_px` computes `(logical as i64) * (scale as i64)` clamped to `[i32::MIN/2, i32::MAX/2]`. `UiFrame::slider_i`/`slider_f` compute spans in `f64`/`i64` and reject `!is_finite()`. `apply_wheel` rejects `!is_finite()` and clamps `delta ∈ [-1e6, 1e6]`. `table_compute_cols` clamps via `is_finite()` and accumulates in `i64`. `TestHarness::drag_xy`, `lint_with_viewport`, `clamp_to_viewport_geom`, and `kill_and_reap` compute differences and sums in `i64`.
- **Property Test**: `kbit-core/tests/parity_and_props.rs` (`prop_stride_and_overflow_safety`, `prop_rect_algebra`, `prop_scroll_list_extremes`), `kbit-core/src/ui/overlay.rs` (`overlay_geom_extreme_coords_no_overflow`), `kbit-core/src/test_harness.rs` (`linter_edge_cases_scroll_parent_overflow_and_i64_coords`) under debug overflow checks.

### INV-1.5 — Scrollbar Division & Thumb Containment
- **Invariant**: `draw::scrollbar` and `draw::scrollbar_h` never divide by zero, never overflow `max_scroll`, and always keep the thumb strictly within `track`.
- **Proof (`kbit-core/src/draw.rs:draw_scrollbar_axis`)**: Early return on `!c.is_valid() || track.w <= 0 || track.h <= 0 || total_px <= view_px || view_px <= 0` guarantees `total_px >= 2` and `1 <= max_s = total_px - view_px <= i32::MAX - 1`. `thm` is computed in `i64` and clamped to `[min_thm, span]`; `scroll_px` is clamped to `[0, max_s]`; `off = ((span - thm) * scroll_px) / max_s ∈ [0, span - thm]`, keeping the thumb inside `track`.
- **Property Test**: `kbit-core/tests/parity_and_props.rs` (`prop_stride_and_overflow_safety`, `prop_scroll_list_extremes`), `kbit-core/src/draw.rs` (`circle_progress_scrollbar_and_focus_ring`).

---

## 2. UTF-8, Font Metrics, Wrapping & Text Editing

### INV-2.1 — UTF-8 Decoder Termination & Zero OOB Read
- **Invariant**: `font::utf8_next` and `utf8_step_n` never read past the input slice end or NUL byte, always advance by `1..=4` bytes on non-empty/non-NUL input, and terminate in `<= bytes.len()` steps.
- **Proof (`kbit-core/src/font.rs:{utf8_step_n,utf8_next}`)**: `utf8_next` returns `None` iff `bytes.is_empty() || bytes[0] == 0`. Every multi-byte branch in `utf8_step_n` checks `bytes.len() >= k` and `(bytes[j] & 0xC0) == 0x80` left-to-right via short-circuit `&&`; since `0x00 & 0xC0 == 0 != 0x80`, evaluation halts at NUL or slice end. Non-NUL input always returns `adv ∈ {1, 2, 3, 4}`.
- **Property Test**: `kbit-core/tests/parity_and_props.rs` (`prop_utf8_fuzz`, `parity_font_utf8_and_bar`), `kbit-core/src/font.rs` (`utf8_next_fuzz_and_invalid_sequences`).

### INV-2.2 — `font::wrap_next` Strict Forward Progress & Termination
- **Invariant**: For every `s`, `max_w`, and `scale`, each `Some(line_len)` return from `font::wrap_next` strictly increases `*offset` (`start < *offset <= s.len()`) with `start + line_len <= *offset`, terminating in `<= s.len()` calls.
- **Proof (`kbit-core/src/font.rs:{wrap_next,wrap_emit,wrap_break}`)**: Returns `None` when `start >= bytes.len()`. When `max_w <= 0` or `max_chars <= 0`, `*offset` advances to `end + 1 > start`, `bytes.len() > start`, or `start + step > start`. In both built-in and custom-backend loops, `wrap_emit` sets `*offset >= lim_nl > start` (or `pos + step > start`), and `wrap_break` advances past whitespace (`skip >= next > start`), back to a word break only when `sp > start` (so `p > sp > start`), or falls back to `cur > start` (reached only when `col >= 1`).
- **Property Test**: `kbit-core/tests/parity_and_props.rs` (`prop_font_wrap_and_metrics`, `parity_font_metrics_and_wrap`), `kbit-core/src/font.rs` (`wrap_next_hard_word_and_utf8`).

### INV-2.3 — UTF-8 Caret/Buffer Integrity, Dedicated 128 B IME Commit & Single-Line Sanitization
- **Invariant**: Text widget editing, pasting, IME commits (up to 128 B via dedicated `Ui::ime_commit: ImeStr`), external buffer swaps, and >1024-byte lines never split multi-byte UTF-8 sequences, never lose or truncate multi-byte IME commits to batched `key()` events, always maintain valid UTF-8 within `cap`, and never allow `\r`, `\n`, or Tab-as-space inside single-line `text_input` / `text_input_opts`.
- **Proof (`kbit-core/src/ui/mod.rs:Ui::ime_commit`, `kbit-core/src/ui/core.rs:{Ui::ime_commit,Ui::begin,UiFrame::end}`, `kbit-core/src/ui/text.rs:{utf8_snap_boundary,sanitize_text,text_handle_key_edit,draw_slice_with_sel,utf8_prev_byte,utf8_next_byte,utf8_prev_word,utf8_next_word,text_input,text_input_opts,text_area}`)**:
  - `Ui::ime_commit` stores IME commits in a dedicated 128 B `ImeStr` separate from `key_utf8` (with modal stash/restore via `stash_ime_commit`), so >32 B CJK commits are never truncated and batched key events do not overwrite pending commits.
  - `utf8_snap_boundary` clamps `pos ∈ [0, s.len()]` and backs off continuation bytes `(b & 0xC0) == 0x80` on focus restore, pointer hit, key movement, and insertion/deletion.
  - `text_handle_key_edit` skips `KEY_TAB` / `KEY_ISO_LEFT_TAB` before UTF-8 insertion; `sanitize_text` strips `\r`/`\n` to `' '` when `!ml`, rejects control chars `< 0x20`, and preserves valid UTF-8 within `max_cap`. Single-line `key_utf8` and `Ui::ime_commit` pass through `sanitize_text(..., ml = false)`.
  - `draw_slice_with_sel` chunks arbitrary-length lines on UTF-8 boundaries with no fixed line truncation.
  - `utf8_prev_byte`/`utf8_next_byte`/`utf8_prev_word`/`utf8_next_word` strictly decrease/increase `pos` each iteration and terminate in `<= s.len()` steps.
- **Property Test**: `kbit-core/tests/parity_and_props.rs` (`prop_utf8_text_invariants`, `parity_counterexamples_utf8_and_font_backend`, `parity_text_input_editing_and_clipboard`), `kbit-core/src/ui/text.rs` (`utf8_navigation_and_sanitization_invariants`), `kbit-core/src/ui/core.rs` (`modal_overlay_isolation_ime_and_steady_state_caps`).

### INV-2.4 — Undo/Redo Circular Arena Memory Safety
- **Invariant**: The 32-node (`UNDO_MAX_NODES`) / 32 KB (`UNDO_ARENA_SIZE`) circular undo/redo ring never reads overwritten arena bytes, never overflows the arena buffer, and always restores valid UTF-8 snapshots within `cap`.
- **Proof (`kbit-core/src/ui/text.rs:{undo_push,undo_apply,UNDO_MAX_NODES,UNDO_ARENA_SIZE,UNDO_MAX_SNAP}`)**: `undo_push` rejects `text.len() > UNDO_MAX_SNAP (4096)`, so `need = len + 1 <= 4097 <= UNDO_ARENA_SIZE (32768)`. Wrapping the write head to `0` guarantees every stored range `[off, end) ⊆ [0, 32768]`. Before copying bytes, every valid node overlapping `[off, end)` (`arena_off < end && arena_off + len + 1 > off`) is invalidated (`valid = false`). `undo_apply` copies out to a temporary buffer and marks the node invalid *before* pushing the opposite snapshot, truncating to `cap` on a UTF-8 boundary.
- **Property Test**: `kbit-core/tests/parity_and_props.rs` (`parity_undo_redo_and_persistent_slots`, `parity_counterexamples_ui_overlay_input`, `prop_utf8_text_invariants`), `kbit-core/src/ui/text.rs` (`undo_redo_circular_arena_and_truncation`).

### INV-2.5 — Custom Font Backend Uniformity
- **Invariant**: When a custom `FontBackend` is installed via `font::set_backend`, `draw::text`, `draw::text_clipped`, `draw::text_styled`, `draw::text_styled_clipped`, and `draw::text_selected` all invoke the custom backend for glyph widths and rasterization.
- **Proof (`kbit-core/src/draw.rs:{text,text_clipped,text_styled,text_styled_clipped,text_selected}`, `kbit-core/src/font.rs:{FontBackend,set_backend,with_backend,draw_text_styled,draw_text_clipped,draw_glyph}`)**: All `draw::text*` entry points delegate through `font::draw_text_styled`, `font::draw_text_clipped`, or `font::draw_glyph`, each of which dispatches to `FontBackend::draw_glyph` and `FontBackend::glyph_w` via `font::with_backend` whenever a backend is installed.
- **Property Test**: `kbit-core/tests/parity_and_props.rs` (`parity_font_backend_styled_and_glyphs`, `parity_counterexamples_utf8_and_font_backend`), `kbit-core/src/font.rs` (`custom_font_backend_dispatch`), `kbit-core/src/draw.rs` (`styled_text_and_selected_and_custom_backend`).

---

## 3. Layout, Container, Modal & Overlay Stacks

### INV-3.1 — Bounded Layout Stack & Balanced Overflow Guard
- **Invariant**: `ui.stack.len()` never exceeds `UI_MAX_STACK` (24), and nesting arbitrary numbers of closure-scoped containers (`col`, `hbox`, `panel`, `modal`, `split`/`split_drag`) beyond 24 never over-pops parent containers or corrupts `canvas.clip`.
- **Proof (`kbit-core/src/ui/layout.rs:{push_layout,pop_layout,push_box_px,split,split_drag,split_begin_impl,split_next_internal}`, `kbit-core/src/ui/overlay.rs:{modal,modal_begin_internal,modal_end_internal}`)**: When `ui.stack.len() >= UI_MAX_STACK`, pushing increments `ui.stack_overflow_depth` and returns without touching `ui.stack` or `canvas.clip`. Matching pops (`pop_layout`, `modal_end_internal`) decrement `ui.stack_overflow_depth` while `> 0` before popping `ui.stack` or decrementing `ui.modal_depth`; `split_next_internal` is a no-op while `stack_overflow_depth > 0`.
- **Property Test**: `kbit-core/tests/parity_and_props.rs` (`parity_counterexamples_ui_overlay_input`), `kbit-core/src/ui/layout.rs` (`stack_overflow_guard_preserves_parent_clip`).

### INV-3.2 — `scroll_area` Stack & Clip Symmetry
- **Invariant**: For any logical `w, h ∈ [-10..∞)` and `scale >= 1`, `UiFrame::scroll_area` pushes onto `ui.stack` and clips `canvas` *iff* its internal setup succeeds, and always restores exact `stack.len()` and `canvas.clip` upon closure exit when `st.pushed == true`.
- **Proof (`kbit-core/src/ui/scroll.rs:{scroll_area,scroll_area_begin_internal,scroll_area_end_internal}`)**: `scroll_area_begin_internal` sets `st.pushed = false`, computes scrollbar rects first, and returns `false` *before* clipping or calling `push_layout` whenever `r.w <= 0 || r.h <= 0 || sbl.view.w <= 0 || sbl.view.h <= 0 || ui.stack.len() >= UI_MAX_STACK`. `st.pushed = true` is set only after `push_layout` succeeds. `scroll_area` invokes the user closure and `scroll_area_end_internal` only on `true`; `scroll_area_end_internal` returns immediately unless `st.pushed`, clears `st.pushed`, pops layout, and unclips `st.prev_clip`.
- **Property Test**: `kbit-core/tests/parity_and_props.rs` (`prop_scroll_area_stack_clip` — exhaustive cases across `[-10..40] × [-10..40] × {1x, 2x}`).

### INV-3.3 — Bounded Overlay & Popover Redirect Stack
- **Invariant**: `ui.overlay_depth` never exceeds `UI_OVERLAY_STACK_MAX` (4), and the popover redirect stack depth never exceeds `POP_STACK_MAX` (4); excess nested `popover` calls return `false` without corrupting enclosing canvas/mouse offsets.
- **Proof (`kbit-core/src/ui/overlay.rs:{overlay_push_layer,popover,popover_begin_internal,popover_end_internal,context_menu,context_menu_begin_internal,POP_STACK_MAX}`)**: `overlay_push_layer` rejects `ui.overlay_depth >= UI_OVERLAY_STACK_MAX`. `popover_begin_internal` returns `false` before modifying redirect state, canvas, or mouse coordinates whenever the redirect stack is at `POP_STACK_MAX`, `ui.overlay_depth >= UI_OVERLAY_STACK_MAX`, or `ui.stack.len() >= UI_MAX_STACK`. Every `true` return pushes exactly one redirect frame popped by `popover_end_internal` when the closure exits (and drained in `overlay_draw_deferred`).
- **Property Test**: `kbit-core/tests/parity_and_props.rs` (`parity_counterexamples_ui_overlay_input`), `kbit-core/src/ui/overlay.rs` (`overlay_layer_stack_bounded`, `nested_popover_stack_capped_and_clean`).

### INV-3.4 — Deferred Overlay Z-Order & Anti-Click-Through Isolation
- **Invariant**: Open popovers, context menus, dropdowns, and tooltips paint on top of later-emitted widgets, and jumping the pointer from outside an open overlay onto a background widget overlapped by the overlay never triggers the background widget.
- **Proof (`kbit-core/src/ui/overlay.rs:{OverlayRuntime::record_rect,overlay_draw_deferred}`, `kbit-core/src/ui/core.rs:{UiFrame::end,point_hit_visible_layer}`)**: Popover scratch buffers, context menus, dropdown menus, and tooltips are buffered and blitted during `overlay_draw_deferred` in `UiFrame::end`. Every open overlay records its window-space rect via `record_rect` into `ui.prev_overlay_rects[0..prev_overlay_count]` for the next frame; `point_hit_visible_layer` rejects any hit at `layer <= ui.modal_depth` whose point falls inside any `prev_overlay_rects[i]` (or when `prev_overlay_active || overlay_hit_block`).
- **Property Test**: `kbit-core/tests/parity_and_props.rs` (`parity_overlay_z_order`, `parity_deferred_popover_and_nested_dropdown`, `parity_counterexamples_ui_overlay_input`), `kbit-core/src/ui/overlay.rs` (`popover_redirect_reuses_arena_and_blits`).

### INV-3.5 — Modal Input Isolation & Horizontal Scroll Restoration
- **Invariant**: While a modal is open, background widgets and background overlays receive no mouse press/release, key, IME commit, horizontal/vertical wheel, or file-drop events, while widgets inside the modal receive all stashed inputs including `scroll_delta_x` and `ime_commit`, and `ModalOutcome` Escape dismissal runs only when no inner widget/overlay consumed `KEY_ESCAPE`.
- **Proof (`kbit-core/src/ui/core.rs:{Ui::begin,UiFrame::end,UiFrame::take_drop,UiFrame::take_drop_str}`, `kbit-core/src/ui/overlay.rs:{modal,modal_begin_internal}`)**: When `ui.prev_modal_active` is true, `Ui::begin` stashes and zeroes `mouse_pressed`, `mouse_pressed_mask`, `mouse_released_mask`, `has_key`, `ime_commit`, `scroll_delta`, and `scroll_delta_x`. `modal_begin_internal` restores all stashed fields before invoking the `modal` closure. `UiFrame::take_drop` / `take_drop_str` check `point_hit_visible_layer` at `modal_depth + overlay_depth`, blocking background targets while a modal is active. `UiFrame::end` merges `stash_mouse_released_mask` if the modal closed mid-frame.
- **Property Test**: `kbit-core/tests/parity_and_props.rs` (`parity_counterexamples_ui_overlay_input`, `parity_ergonomics_modal_and_hidpi_resize`), `kbit-core/src/ui/overlay.rs` (`modal_dims_pixels_and_restores_stashed_inputs`), `kbit-core/src/ui/core.rs` (`modal_overlay_isolation_ime_and_steady_state_caps`).

### INV-3.6 — Per-UI Lifecycle Isolation (`ui_gen`)
- **Invariant**: Calling `Ui::new()` or `ui.reset()` (or interleaving multiple `Ui` instances) never leaks node-hash, hit-cache, focus-cache, undo history, text-slot, wrap-cache, table `scroll_x`, overlay, or stepper state across instances or resets.
- **Proof (`kbit-core/src/ui/core.rs:{Ui::new,Ui::reset}`, `kbit-core/src/ui/mod.rs:Ui`)**: All runtime caches (`core_rt`, `text_rt`, `overlay_rt`) are owned directly inside each `Ui` instance with zero shared global mutable UI state. `Ui::new` and `Ui::reset` assign a monotonically increasing non-zero `ui.ui_gen` and reset all per-`Ui` runtime caches cleanly.
- **Property Test**: `kbit-core/tests/parity_and_props.rs` (`parity_counterexamples_ui_overlay_input`).

### INV-3.7 — Node Overflow Reporting & Layout Hygiene
- **Invariant**: Emitting `> UI_MAX_NODES` (384) nodes never writes past capacity, increments `ui.node_overflow_count`, sets `ui.overflowed() == true`, and causes `test_harness::lint` / `lint_with_viewport` to report `node_overflow`.
- **Proof (`kbit-core/src/ui/core.rs:{add_node,Ui::overflowed,Ui::overflow_count}`, `kbit-core/src/test_harness.rs:{lint_with_viewport,record_overflow}`)**: `add_node` checks `if self.ui.nodes.len() >= UI_MAX_NODES { self.ui.node_overflow_count += 1; return None; }` before pushing; `lint_with_viewport` checks `ui.overflowed()` and calls `record_overflow` to emit a `LintKind::Oob` issue with `id_a = "node_overflow"`.
- **Property Test**: `kbit-core/tests/parity_and_props.rs` (`parity_overflow_and_lint`), `kbit-core/src/test_harness.rs` (`linter_edge_cases_scroll_parent_overflow_and_i64_coords`).

---

## 4. Input, Focus, Shortcuts, Drag & Drop State Machines

### INV-4.1 — Modular 32-bit Multi-Click Timing & Overflow-Free Distance
- **Invariant**: Multi-click detection handles 32-bit millisecond timestamp wraparound across `u32::MAX -> 0` accurately (`dt <= 400ms`) and computes pointer displacement in `i64` with zero signed overflow.
- **Proof (`kbit-core/src/ui/core.rs:{mouse_button_i64,mouse_button_time}`, `kbit-core/src/test_harness.rs:TestHarness::{dblclick_xy,tripleclick_xy}`)**: Timestamp delta uses unsigned modular subtraction `(t_ms as u32).wrapping_sub(self.last_click_ms as u32)`; `dx = x as i64 - self.last_click_x as i64` and `dy = y as i64 - self.last_click_y as i64` avoid `i32::MIN` negation overflow.
- **Property Test**: `kbit-core/tests/parity_and_props.rs` (`parity_counterexamples_ui_overlay_input`, `parity_historical_regressions_section_a`).

### INV-4.2 — Chorded Button Release, Dynamic Scrollbar Hide & Leave Cleanup
- **Invariant**: Releasing `BTN_LEFT` while another mouse button remains held clears `active_id`, `text_dragging`, `scroll_drag_id`, and `resize_id`; dynamically hiding a dragged scrollbar clears `scroll_drag_id`; `Ui::mouse_leave` clears `dnd_active`; unhandled `Ui::drop_files` expire at `UiFrame::end`.
- **Proof (`kbit-core/src/ui/core.rs:{UiFrame::end,Ui::mouse_leave,clear_dnd,clear_drags}`, `kbit-core/src/ui/scroll.rs:scrollbar_interact`)**: `UiFrame::end` checks `left_rel || !left_down` independently of `mouse_down_mask != 0` to clear left-button drag state and resets `ui.has_drop_files = false`. `scrollbar_interact` clears `ui.scroll_drag_id` whenever `total_px <= view_px` or the left drag button is released. `Ui::mouse_leave` calls `clear_dnd()`.
- **Property Test**: `kbit-core/tests/parity_and_props.rs` (`parity_counterexamples_ui_overlay_input`, `parity_input_dirty_leave_multiclick_shortcut`).

### INV-4.3 — Focus Cycling, `prev_focus_kind` Shortcut Protection & Safe State Borrowing
- **Invariant**: `cycle_focus` stays within the topmost active layer (`modal_depth + overlay_depth`) and never lands on `WidgetKind::ListItem`. `Ui::shortcut` never steals unmodified keys or `Ctrl+A/C/X/V/U/W/Z/Y` from focused `TextInput`, `TextArea`, or `Stepper` (even when `shortcut` runs early in a frame before the focused widget is re-emitted), and blocks bare shortcuts while overlays are open. Safe Rust `&mut Ui` / `&mut UiFrame` references under `#![forbid(unsafe_code)]` rule out null-UI dereferences at compile time.
- **Proof (`kbit-core/src/ui/core.rs:{Ui::begin,UiFrame::end,add_node,cycle_focus,Ui::shortcut,is_text_edit_ctrl_key}`, `kbit-core/src/lib.rs`)**: `cycle_focus` filters `nd.layer == top_layer && nd.kind != WidgetKind::ListItem`. `Ui::begin` snapshots `core_rt.prev_focus_kind` before `nodes.clear()`, and `add_node` / focus setters / `UiFrame::end` keep it updated. `Ui::shortcut` resolves `find_node(&self.focus_id).map(|n| n.kind).or(self.core_rt.prev_focus_kind)`, guards bare shortcuts when overlays are active, protects `TextInput`/`TextArea` and `Stepper` (both inline edit mode and non-editing numeric/navigation stepper keys), and blocks `is_text_edit_ctrl_key` (including `'z'`/`'y'`). Non-null mutable references are enforced statically by Rust across `kbit-core`.
- **Property Test**: `kbit-core/tests/parity_and_props.rs` (`parity_historical_regressions_section_a`, `parity_counterexamples_ui_overlay_input`), `kbit-core/src/ui/core.rs` (`focus_cycling_skips_list_items_and_respects_layer`, `shortcut_protects_focused_text_input`).

---

## 5. Scroll Lists, Dropdowns, Steppers & Animation

### INV-5.1 — Virtualized Scroll List Index & Scroll Bounds
- **Invariant**: For `item_count ∈ [0, i32::MAX/2]` and arbitrary logical `item_h` / `scroll_px`, `0 <= visible_first <= visible_last <= item_count`, `scroll_px >= 0`, and non-navigation keys never alter `scroll_px`.
- **Proof (`kbit-core/src/ui/scroll.rs:{scroll_list,scroll_list_begin_internal,list_nav,list_nav_impl}`)**: Total height `(st.item_count as i64) * ih` and `vf`/`vl` are computed in `i64` and clamped to `[0, st.item_count]`. Selection-into-view adjustment runs *only* when `list_nav` returns `true` for a navigation key.
- **Property Test**: `kbit-core/tests/parity_and_props.rs` (`prop_scroll_list_extremes`, `parity_scroll_list_overflow_and_tab_focus`), `kbit-core/src/ui/scroll.rs` (`list_nav_clamps_and_activates`).

### INV-5.2 — Scrollable Dropdown Bounds & Stepper/Tooltip Idle-Loop Wakeup
- **Invariant**: `UiFrame::dropdown` manages open/scroll/keyboard state internally in `OverlayRuntime` (auto-closing sibling dropdowns and clipped anchors) and supports arbitrary `options.len()` while bounding each deferred popup window to `DD_MAX_ROWS` (10) / `DD_VISIBLE_MAX` (16) stack slots with zero heap allocation. Holding mouse down on `UiFrame::stepper_i` `+`/`-` or hovering a `tooltip` target schedules `ui.next_timer_ms > 0` so an idle `EventLoop::run` wakes on time.
- **Proof (`kbit-core/src/ui/overlay.rs:{dropdown,tooltip,DD_MAX_ROWS,DD_VISIBLE_MAX,TOOLTIP_DELAY_MS}`, `kbit-core/src/ui/widgets.rs:stepper_i`, `kbit-core/src/ui/core.rs:schedule_timer`)**: `dropdown` clamps `vis_rows = count.min(DD_MAX_ROWS).min(DD_VISIBLE_MAX).min(max_fit)` and copies only the visible slice into fixed `DefDd.opts: [LabelStr; DD_VISIBLE_MAX]`, with wheel and Up/Down/PgUp/PgDn/Home/End scrolling over all `options.len()`. `stepper_i` calls `schedule_timer(...)` on press (400 ms) and while held (remaining ms to next 80 ms tick); `tooltip` calls `schedule_timer(...)` for the remaining `400 ms` delay while hovered.
- **Property Test**: `kbit-core/tests/parity_and_props.rs` (`parity_counterexamples_ui_overlay_input`), `kbit-core/src/ui/overlay.rs` (`dropdown_supports_arbitrary_option_count`), `kbit-core/tests/zero_alloc_frame.rs` (`zero_heap_allocations_in_steady_state_frames`).

---

## 6. OS Utilities: Subprocess, IPC, File Picker, TOML & PNG

### INV-6.1 — Subprocess & Picker Child FD Relocation & Re-Spawn Reaping
- **Invariant**: `Subprocess::spawn` and `Picker::open` deliver stdout cleanly even if parent FD 0, 1, or 2 was closed (`pfd[1] <= 2`), and re-spawning an active `Subprocess` reaps and closes the prior child/pipe without leaking FDs or zombies.
- **Proof (`kbit/src/proc_sys.rs:{Subprocess::spawn,Subprocess::kill,kill_and_reap}`, `kbit/src/picker.rs:Picker::open`)**: In the child process, if `wfd <= 2`, `fcntl(wfd, F_DUPFD_CLOEXEC, 3)` relocates `wfd >= 3` before `/dev/null` and `dup2(wfd, STDOUT_FILENO)`, guaranteeing `dup2` is never a `dup2(1, 1)` no-op that preserves `FD_CLOEXEC` and never clobbers `wfd`. `Subprocess::spawn` invokes `kill_and_reap` and closes any prior pipe before spawning a replacement process, and `Drop` cleans up on destruction.
- **Property Test**: `kbit/src/proc_sys.rs` (`spawn_read_kill_and_respawn`, `spawn_with_stdio_closed_relocates_pipe`).

### INV-6.2 — IPC Server & Client Buffer, FD & Signal Safety
- **Invariant**: `IpcServer` closes excess connections above `IPC_MAX_CLIENTS` (4), bounds every client read buffer to `IPC_BUF_SIZE` (16384), retries `EINTR` on `accept4`/`read`/`connect`/`send`, and guarantees trailing `\n` delivery in `ipc::send_line`.
- **Proof (`kbit/src/ipc.rs:{IpcServer::accept,IpcServer::read_client,send_line,send_all}`)**: Excess FDs are immediately closed when no slot is free; `read_client` disconnects when the client buffer is full and reads at most the remaining capacity; `send_line` loops `connect()` on `EINTR` and transmits both payload and trailing `\n` via `send_all(..., MSG_NOSIGNAL)`.
- **Property Test**: `kbit/src/ipc.rs` (`ipc_roundtrip_and_permissions`, `ipc_socket_path_valid`).

### INV-6.3 — Strict URI Decoding, Portal Signal Re-Subscription & Graceful Cancel
- **Invariant**: `kbit_core::decode_uri` (used by `kbit::picker::decode_uri` and DnD consumers) strictly rejects embedded `%00` / NUL bytes, `"-"`, malformed (`%GG`) or truncated (`%`, `%2`) percent-encodings, and invalid `file://` authorities, producing only valid UTF-8 paths. Portal child writes retry `EINTR`/short writes (`write_all_eintr`), re-subscribe `match_signal` if `actual_req_path != req_path`, pass `--multiple --separate-output` to `kdialog` when `opts.multiple` is set, and `Picker::cancel` polls `waitpid(WNOHANG)` up to 50 ms after closing `pipe_fd` before sending `SIGTERM`.
- **Proof (`kbit-core/src/lib.rs:decode_uri`, `kbit/src/picker.rs:{decode_uri,Picker::cancel,write_all_eintr,on_portal_response,run_portal,run_fallback_picker}`)**: `kbit_core::decode_uri` requires `p.len() >= 3` and two valid hex nibbles for every `%` escape inside `file://` URIs, rejects `0x00` bytes and `"-"`, and validates UTF-8 via `String::from_utf8`. Portal/fallback child I/O uses `write_all_eintr` and explicit argument arrays.
- **Property Test**: `kbit-core/src/lib.rs` (`decode_uri_strict_inv_6_3`), `kbit/src/picker.rs` (`picker_uri_decode_cases`, `picker_uri_rejects_embedded_nul`, `picker_uri_rejects_malformed_and_truncated_percent_escapes`, `picker_cancel_allows_pollhup_graceful_exit`, `picker_uri_fuzz_invariants`).

### INV-6.4 — TOML Parser, Escaper, Bootstrap & Hex Parser Safety
- **Invariant**: `toml::parse_str` never reads past slice bounds; `toml::escape_into_buf` never overflows `out` and always reports truncation via `None`; `toml::bootstrap` validates parent/target paths, checks all write/flush errors, and removes partial files on failure; `toml::parse_hex_rgb`/`parse_hex_byte` validate exact hex digit counts with no OOB reads.
- **Proof (`kbit-core/src/toml.rs:{parse_str,bootstrap,escape,escape_into_buf,parse_hex_n,parse_hex_rgb,parse_hex_byte}`)**: All scans operate on bounded Rust byte slices `&[u8]` under `#![forbid(unsafe_code)]`. `bootstrap` checks write/flush errors and unlinks partial files on failure. `parse_hex_n` requires `bytes.len() >= n` and validates every byte as ASCII hex.
- **Property Test**: `kbit-core/tests/parity_and_props.rs` (`prop_toml_fuzz`, `parity_toml_and_helpers`), `kbit-core/src/toml.rs` (`parse_sections_keys_quotes_escapes_comments_arrays`, `scalar_and_hex_parsers`, `escape_and_buf_bounds`, `bootstrap_parse_file_and_paths`, `fuzz_arbitrary_toml_never_panics`).

### INV-6.5 — Pure-Rust PNG Writer Exact Zlib Framing & Checksums
- **Invariant**: `test_harness::png_write` and `encode_png` reject invalid dimensions (`∉ [1, 16384]`) or `stride_px < w`, and write exact valid PNG/zlib framing matching `IDAT` length, CRC-32, and Adler-32 without heap allocation in `png_write` or integer overflow.
- **Proof (`kbit-core/src/test_harness.rs:{png_write,encode_png,png_crc32,png_adler32}`)**: `row_bytes = 1 + 3 * w <= 49153`, `rows_per_blk = 65535 / row_bytes >= 1`, so `chunk = nrows * row_bytes <= 65535` fits inside `blk: [u8; 65540]` (`5 + chunk <= 65540`). Max `zlib_bytes` for `16384×16384` is checked against `u32::MAX`. Adler-32 reduces modulo `65521` every `<= 5552` bytes (preventing 32-bit overflow since `65520 + 5552 * 255 < 2^32` and `s2 < 2^32`).
- **Property Test**: `kbit-core/tests/parity_and_props.rs` (`prop_png_dimensions`, `parity_ui_widgets_and_png`), `kbit-core/src/test_harness.rs` (`png_encode_write_and_checksums`, `png_stride_padding`).

---

## 7. Event Loop & Live Introspection (`KBIT_INSPECT=1`)

### INV-7.1 — Safe Bounded JSON Formatting & Non-Blocking Inspect I/O
- **Invariant**: `KBIT_INSPECT=1` `LINT`, `TREE`, and `INFO` commands (enabled by default via the `inspect` Cargo feature in `kbit/Cargo.toml`, omitted with `--no-default-features`) always emit valid escaped JSON (preserving valid UTF-8 and escaping control characters), and silent/stalled inspect clients never block the event loop beyond 250 ms.
- **Proof (`kbit/src/loop_ev.rs:{json_escape_into,inspect_send_info,inspect_send_lint,read_inspect_cmd,write_all_fd,poll_wait_ms}`)**: `json_escape_into` escapes `"`, `\`, and control bytes `< 0x20` while preserving valid UTF-8. Accepted inspect sockets are `SOCK_NONBLOCK | SOCK_CLOEXEC` (`sys::unix_accept_nonblock`), and both `read_inspect_cmd` and `write_all_fd` enforce a 250 ms monotonic deadline with `poll_wait_ms` + `EINTR` retry and `MSG_NOSIGNAL`.
- **Property Test**: `kbit/src/loop_ev.rs` (`inspect_socket_info_and_quit`, `json_escape_preserves_utf8_and_escapes_control_chars`, `inspect_key_accepts_0x_prefix_and_mods`), `kbit-core/tests/parity_and_props.rs` (`parity_version_and_capabilities`).

### INV-7.2 — Event Loop FD Watch, Timer Overflow & `SNAP` Canvas Safety
- **Invariant**: `EventLoop::step` never invokes a callback for an FD unwatched by an earlier callback in the same tick; `EventLoop::add_timer` wraps timer IDs `i32::MAX -> 1` and saturates `due_ms` against `i64::MAX`; `SNAP` renders into an isolated temporary pixel buffer and never leaves dangling canvas state on `Ui`.
- **Proof (`kbit/src/loop_ev.rs:{EventLoop::watch_fd,EventLoop::unwatch_fd,EventLoop::step,EventLoop::add_timer,EventLoop::handle_inspect_client}`)**: Each registered FD watch is assigned a monotonic `id` (`watch_id`), and `step` re-checks `self.fds.iter_mut().find(|w| w.id == watch_id)` before invoking each callback. Timer deadlines use `now_ms().saturating_add(delay_ms)` and IDs wrap `if id == i32::MAX { 1 } else { id + 1 }`. `SNAP` constructs a scoped `UiFrame` backed by a temporary `Vec<u32>` and drops the frame before writing PNG output.
- **Property Test**: `kbit/src/loop_ev.rs` (`timer_and_fd_watch_dispatch`, `timer_cancel_and_overflow_safe`, `inspect_socket_info_and_quit`).

---

## 8. Native Wayland Protocol (`kbit/src/wl.rs`)

### INV-8.1 — Zero `unconfigured_buffer` Protocol Errors
- **Invariant**: Neither toplevel nor popup surfaces ever attach or commit an SHM buffer before receiving and acknowledging their initial `xdg_surface.configure`.
- **Proof (`kbit/src/wl.rs:{parent_begin_shm_slot,WlWindow::sub_set_bg,WlWindow::sub_present,WlWindow::popup_present,commit_shm_with,cb_xdg_surf_configure,cb_popup_xdg_surf_configure}`)**: All toplevel presentation paths require `wl.configured == true` (set only in `cb_xdg_surf_configure` after `xdg_surface_ack_configure`). `popup_present` / `commit_shm_with` require `p.configured == true` (set only in `cb_popup_xdg_surf_configure` after `xdg_surface_ack_configure`) and verify buffer dimensions match `p.phys_w × p.phys_h` so compositor-constrained popups never commit a mismatched buffer.

### INV-8.2 — Busy SHM Buffer Retirement, Non-Blocking Selection & Safe Viewporter Fixed-Point
- **Invariant**: Compositor-busy SHM buffers (toplevel, subsurface, and 2-slot popup) are never destroyed or overwritten while `busy == true`; clipboard/primary sends never block indefinitely on stalled peers; self-owned clipboard/primary reads never split UTF-8; `WlWindow::sub_present` rejects `buf_w/h > WL_FIXED_MAX_INT` (`8_388_607`) or non-finite `src_*`; `cb_ti_done` ignores stale IME events after disable/leave.
- **Proof (`kbit/src/wl.rs:{retire_busy_slot,sweep_retired_slots,shm_alloc_slot,shm_pick,shm_free_pair,shm_reclaim_mismatched,cb_buf_release,WlWindow::popup_resize,write_all_nosigpipe,utf8_trunc_len,sel_read_common,clamp_fx,WlWindow::sub_present,cb_ti_done,WlWindow::create,destroy_all}`)**: `shm_alloc_slot` immediately refuses any slot with `s.busy == true`. When a busy mismatched slot must be replaced, `retire_busy_slot` marks `destroy_on_release = true` and moves the heap-boxed `Box<ShmSlot>` (preserving the `wl_buffer` listener `user_data` address) into `retired_slots` (capped at `WL_MAX_RETIRED_SLOTS = 16`), where `cb_buf_release` destroys it upon compositor release and `sweep_retired_slots` (or `destroy_all` on teardown) reclaims it. `write_all_nosigpipe` sets `O_NONBLOCK` and bounds `poll(POLLOUT)` to `WL_SEND_TIMEOUT_MS` (200 ms) with `MSG_NOSIGNAL`. `sel_read_common` trims trailing incomplete UTF-8 via `utf8_trunc_len`. `sub_present` guards `c.buf_w <= WL_FIXED_MAX_INT && c.buf_h <= WL_FIXED_MAX_INT` and `is_finite()` on source crop coordinates. `cb_ti_done` returns early if `!wl.ti_sent_enabled || wl.ti_surface.is_null()`. `WlWindow::create` checks every Wayland object creation and cleans up via `destroy_all`.
- **Property Test**: `kbit/src/wl.rs` (`busy_slot_retirement_preserves_stable_address_and_sweeps`, `clamp_and_utf8_trunc_helpers`, `dirty_bbox_matches_naive_reference`, `fallback_cursor_scale_requires_exact_divisibility`, `resolve_configure_size_restores_floating_dims_on_zero_configure`).

---

## 9. Agent Self-Discovery & Toolchain Hygiene

### INV-9.1 — Single Source of Truth for Version, Capabilities & Zero-Dep Release Hygiene
- **Invariant**: `VERSION_STR` (`VERSION_MAJOR`, `VERSION_MINOR`, `VERSION_PATCH`) in `kbit-core/src/lib.rs` is the sole version source of truth propagated into `kbit_core::version_string()`, `test_harness::capabilities_json()`, `KBIT_INSPECT=1` `INFO`, and `tools/kbit-info.py`; `WIDGET_KIND_NAMES` has exact length `WIDGET_KIND_COUNT` (34); `kbit/build.rs` compiles only generated `wayland-scanner` protocol glue and links directly against `wayland-client`, `wayland-cursor`, `xkbcommon`, `m`, and `dl` with zero crates.io dependencies.
- **Proof (`kbit-core/src/lib.rs`, `kbit-core/src/types.rs`, `kbit-core/src/test_harness.rs:capabilities_json`, `kbit/build.rs`, `tools/kbit-info.py`, `tools/kbit-verify.py`)**: `kbit-core/src/types.rs` declares `pub const WIDGET_KIND_NAMES: [&str; WIDGET_KIND_COUNT]` checked at compile time; `tools/kbit-info.py` extracts live constants, limits, widget names, and release profile flags directly from `kbit-core/src/{lib,types}.rs` and `Cargo.toml`; `tools/kbit-info.py --doctor` and `tools/kbit-verify.py` enforce zero crates.io deps, `#![forbid(unsafe_code)]`, `Threads=1`, and optimal release flags.
- **Property Test**: `kbit-core/tests/parity_and_props.rs` (`parity_version_and_capabilities`, `parity_historical_regressions_section_a`), `kbit-core/src/test_harness.rs` (`capabilities_json_fields`), `python3 tools/kbit-info.py --doctor .`, `python3 tools/kbit-info.py --invariants`.
