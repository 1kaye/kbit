# kbit Agent Contract

Zero-dependency, single-threaded (`Threads=1`), pure-software native Wayland UI toolkit.

## DX Tools (`tools/`)

- `./tools/kbit-info.py --json` — live manifest (version, limits, 34 widgets, enums, release profile)
- `./tools/kbit-info.py --api [filter]` — compact signature extractor (e.g. `--api slider`, `--api table`)
- `./tools/kbit-info.py --detect <dir>` — check crate usage, edition, deps, release flags
- `./tools/kbit-info.py --doctor <dir>` — static hygiene audit
- `./tools/kbit-info.py --invariants` — path and headings of `INVARIANTS.md`
- `./tools/kbit-new.py <app> <dest>` — scaffold clean zero-dep, zero-alloc app + tests + assets
- `./tools/kbit-verify.py <dir> <bin> [--tabs] [--idle-ms 500] [--skip-live]` — full verify gate

## 5 Critical Rules

1. **Zero `unsafe` in apps**: put `#![forbid(unsafe_code)]` at the top of `src/lib.rs` and `src/main.rs`. All Wayland FFI stays inside `kbit`.
2. **Zero crates.io dependencies**: depend only on `kbit`/`kbit-core` (via `git = "https://github.com/1kaye/kbit.git"` or local `path`), release profile `opt-level=3`, `lto="fat"`, `codegen-units=1`, `panic="abort"`, `strip="symbols"`. `kbit` defaults to the `inspect` Cargo feature (`KBIT_INSPECT`); pass `default-features = false` / `--no-default-features` for minimal release builds.
3. **Noop Wayland listeners**: never install null function pointers in Wayland listener structs; keep `wl.rs` listener slots populated with noops and wire `on_text_preedit`, `on_text_commit`, `on_drop`, `handle_csd_control`/`handle_csd_resize` (or use `kbit::app::{run_app, run_app_with, default_callbacks}`).
4. **Zero-alloc steady-state frames**: never call `format!`, `.to_string()`, or allocate `Vec`/`String` inside `draw_*`. Use `kfmt!` or stack `IdStr`/`LabelStr`/`ValueStr`/`ImeStr`/`DropFilesStr` (`SmallStr`) with `core::fmt::Write`. Prove it with `tests/zero_alloc_frame.rs`.
5. **`scroll_section` before `scroll_list`**: emit section headers *outside* the clipped virtualized `scroll_list` closure so rows and headers never overlap or fail layout lint.

## Architecture & Testing

- `kbit-core` (`#![forbid(unsafe_code)]`): `Ui` (dedicated 128 B `ime_commit`), `UiFrame` (closure-scoped 100% logical-px API with `0` = fill-available: `topbar`, `statusbar`, `body`, `row`, `col`, `hbox`, `panel`, `split`/`split_drag`, `grid`, borrow-clean value-in/out `scroll_list`/`scroll_area`/`modal` (`ModalOutcome`), internal-state scrollable `dropdown` (no `&mut open`), `table`, `popover`, `context_menu`, `accordion`, `canvas` (`CanvasState::{delta_x, delta_y}`), `form_row`, `wrap_row`, `right`/`right_button`/`right_badge`/`right_label`, `measure_text_w`, `cell_text_right`, `take_drop_str`, `frame.toast`, typed outcomes `InputOutcome`/`ChipOutcome`/`TableNavOutcome`/`DndTargetOutcome`/`SplitOutcome`/`PopoverOutcome`/`ModalOutcome`/`MenuState`), `decode_uri`, `draw`, `font`, `toml`, `print` (`PrintOptions`, `PaperSize::{A6, B5, Tabloid}`, `Orientation::Auto`, `PagePlacement`, `compose_image_pdf`/`compose_jpeg_pdf`), `test_harness` (`TestHarness::new_logical`, headless PNG + `assert_clean()`).
- `kbit`: `app` (`AppConfig`, `AppCtx`, `run_app`, `run_app_with`, `default_callbacks`), `wl` (`WlWindow`, `ShmBuffer`, `keysym_name`, `csd_resize_edge`/`csd_resize_cursor`), `loop_ev` (`EventLoop` Mode 1 & Mode 2, `FdLoop`, `handle_csd_control`/`handle_csd_resize`; `KBIT_INSPECT` gated by default feature `inspect`), `ipc`, `proc_sys`, `picker`, `watch` (`FileWatch`), `print` (`PrintTask`, `PrintTaskQueue`, `cups_available`, `launch_kprint`).
- No `std::thread`, `tokio`, `rayon`, or `async_std` — stay `Threads=1` with `idle=0`.
- Keep pure UI in `src/lib.rs` (zero Wayland imports), thin `run_app` / `run_app_with` / Wayland wiring in `src/main.rs`.
- Formal safety invariants: `INVARIANTS.md`.
