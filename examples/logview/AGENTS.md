# logview

Zero-dependency Rust Wayland log and text file viewer built on `kbit`.

- Framework contract: `../../AGENTS.md`
- Safety invariants: `../../INVARIANTS.md`
- API lookup: `../../tools/kbit-info.py --api [filter]`
- Verify gate: `python3 ../../tools/kbit-verify.py . ./target/release/logview --tabs`
- Keep `#![forbid(unsafe_code)]`, zero crates.io deps, zero heap allocs in `draw_app`.
- Pure UI and log indexing live in `src/lib.rs`; Wayland, CLI, and `Picker` wiring live in `src/main.rs`.
