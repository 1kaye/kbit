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
2. **Zero crates.io dependencies**: depend only on `kbit`/`kbit-core` (via `git = "https://github.com/1kaye/kbit.git"` or local `path`), release profile `opt-level=3`, `lto="fat"`, `codegen-units=1`, `panic="abort"`, `strip="symbols"`.
3. **Noop Wayland listeners**: never install null function pointers in Wayland listener structs; keep `wl.rs` listener slots populated with noops and wire `on_text_preedit`, `on_text_commit`, `on_drop`, `handle_csd_control` (or use `kbit::app::run_app`).
4. **Zero-alloc steady-state frames**: never call `format!`, `.to_string()`, or allocate `Vec`/`String` inside `draw_*`. Use `kfmt!` or stack `IdStr`/`LabelStr`/`ValueStr` (`SmallStr`) with `core::fmt::Write`. Prove it with `tests/zero_alloc_frame.rs`.
5. **`scroll_section` before `scroll_list`**: emit section headers *outside* the clipped virtualized `scroll_list` closure so rows and headers never overlap or fail layout lint.

## Architecture & Testing

- `kbit-core` (`#![forbid(unsafe_code)]`): `Ui`, `UiFrame` (closure-scoped 100% logical-px API with `0` = fill-available: `topbar`, `statusbar`, `body`, `row`, `col`, `hbox`, `panel`, `split`/`split_drag`, `grid`, `scroll_list`, `scroll_area`, `table`, `modal`, `popover`, `context_menu`, `accordion`, `canvas`, `form_row`, `wrap_row`, `right`/`right_button`/`right_badge`, `frame.toast`, value-in/out typed outcomes `InputOutcome`/`ChipOutcome`/`TableNavOutcome`/`DndTargetOutcome`/`SplitOutcome`/`PopoverOutcome`/`MenuState`), `draw`, `font`, `toml`, `print` (`PrintOptions`, `PagePlacement`, `compose_image_pdf`/`compose_jpeg_pdf`), `test_harness` (headless PNG + `assert_clean()`).
- `kbit`: `app` (`AppConfig`, `run_app`), `wl` (`WlWindow`, `ShmBuffer`, `keysym_name`), `loop_ev` (`EventLoop` Mode 1 & Mode 2), `ipc`, `proc_sys`, `picker`, `watch` (`FileWatch`), `print` (`PrintTask`, `cups_available`, `launch_kprint`).
- No `std::thread`, `tokio`, `rayon`, or `async_std` — stay `Threads=1` with `idle=0`.
- Keep pure UI in `src/lib.rs` (zero Wayland imports), thin `run_app` / Wayland wiring in `src/main.rs`.
- Formal safety invariants: `INVARIANTS.md`.
