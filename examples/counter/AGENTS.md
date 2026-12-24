# counter

Zero-dependency Rust Wayland counter app built on `kbit`.

- Framework contract: `../../AGENTS.md`
- Safety invariants: `../../INVARIANTS.md`
- API lookup: `../../tools/kbit-info.py --api [filter]`
- Verify gate: `../../tools/kbit-verify.py . ./target/release/counter --skip-live`
- Keep `#![forbid(unsafe_code)]`, zero crates.io deps, zero heap allocs in `draw_app`.
- Put pure UI in `src/lib.rs`, Wayland wiring in `src/main.rs`.
