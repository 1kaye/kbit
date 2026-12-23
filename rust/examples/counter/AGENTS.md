# counter

Zero-dependency Rust Wayland counter app built on `kbit`.

- Framework contract: `../../AGENTS.md`
- API lookup: `../../tools/kbit-rs-info.py --api [filter]`
- Verify gate: `../../tools/kbit-rs-verify.py . ./target/release/counter --skip-live`
- Keep `#![forbid(unsafe_code)]`, zero crates.io deps, zero heap allocs in `draw_app`.
- Put pure UI in `src/lib.rs`, Wayland wiring in `src/main.rs`.
