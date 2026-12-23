# sysmon

Zero-dependency Rust Wayland system monitor built on `kbit`.

- Framework contract: `../../AGENTS.md`
- API lookup: `../../tools/kbit-rs-info.py --api [filter]`
- Verify gate: `../../tools/kbit-rs-verify.py . ./target/release/sysmon --tabs`
- Keep `#![forbid(unsafe_code)]`, zero crates.io deps, zero heap allocs in `draw_app`.
- Put `/proc` telemetry, ring buffer, `SysmonState`, and pure UI in `src/lib.rs` (zero Wayland imports).
- Put Wayland window, dynamic refresh timer (`0.5s`/`1s`/`2s`, paused = 0 timer wakeups), and snapshot capture in `src/main.rs`.
