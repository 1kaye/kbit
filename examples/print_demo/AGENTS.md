# print_demo

Standalone zero-dependency Rust Wayland printing showcase built on `kbit` demonstrating both Architecture 1 (embedded WYSIWYG page canvas + full CUPS print options + PDF 1.4 composition + non-blocking `PrintTask`) and Architecture 2 (one-click `launch_kprint`).

- Framework contract: `../../AGENTS.md`
- Safety invariants: `../../INVARIANTS.md`
- API lookup: `../../tools/kbit-info.py --api print` and `--api UiFrame`
- Verify gate: `python3 ../../tools/kbit-verify.py . ./target/release/print_demo --tabs --idle-ms 500`
- Keep `#![forbid(unsafe_code)]`, zero crates.io deps, zero heap allocs in `draw_app`.
- Pure UI in `src/lib.rs` (zero Wayland/OS imports), thin `EventLoop` + `PrintTask` wiring in `src/main.rs`.
