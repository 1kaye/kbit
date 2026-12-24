# demo

Standalone zero-dependency Rust Wayland UI showcase built on `kbit` (all 5 tabs, all 34 `WidgetKind`s, zero-alloc steady-state frames).

- Framework contract: `../../AGENTS.md`
- Safety invariants: `../../INVARIANTS.md`
- API lookup: `../../tools/kbit-info.py --api [filter]`
- Verify gate: `python3 ../../tools/kbit-verify.py . ./target/release/demo --tabs`
- Keep `#![forbid(unsafe_code)]`, zero crates.io deps, zero heap allocs in `draw_demo`.
- Pure UI in `src/lib.rs` (zero Wayland imports), thin Wayland wiring in `src/main.rs`.
