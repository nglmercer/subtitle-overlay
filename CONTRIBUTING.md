# Contributing

The renderer is independent of the GTK4 client and inference engines. Read the [architecture](docs/ARCHITECTURE.md) and [build instructions](docs/INSTALL.md#build-from-source) before making a change.

| Change | Start in | Verify with |
| --- | --- | --- |
| Caption API or C ABI | `crates/subtitle-overlay`, `crates/overlay-ffi`, `include/` | [Rust and C examples](docs/LIBRARY.md) |
| Text, layout or display backend | `crates/overlay-*` | [Pixel and input checks](docs/VALIDATION.md) |
| Recognition, routing or translation | `examples/live-captions/src` | [Speech and translation benchmarks](docs/PERFORMANCE.md#reproduce) |
| GTK controls, language or tray | `examples/live-captions/src/desktop`, `form.rs`, `i18n.rs`, `tray.rs` | [Isolated form and tray tests](docs/RESULTS.md#reproduce) |
| GNOME adapter or packaging | `integrations/gnome-shell`, `tools/package` | [GNOME test](integrations/gnome-shell/README.md#test) and [SDK build](README.md#native-sdk) |

## Local checks

Run from the workspace root. Tests requiring a live display, runtime, model files or pinned fonts are opt-in.

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo clippy --locked -p live-captions --no-default-features --all-targets -- -D warnings
cargo test --workspace --locked
cargo check --locked -p live-captions --no-default-features
```

## Review checklist

- Use an isolated display for synthetic input, lock and monitor tests. Check focus and delivery at both a glyph and a transparent pixel.
- Use generated WAVs or an isolated audio server. Keep weights, recordings, personal profiles, transcript logs and private desktop information out of commits.
- For a dictionary change, cover both directions, punctuation, ambiguous phrases and a mixed-language rejection. Keep shared expressions out of automatic single-language shortcuts.
- When changing inference or a backend, record the exact hardware, build, model and test inputs in the [results](docs/RESULTS.md). Distinguish routing correctness from transcript and translation quality.
- For a release, build the [native SDK](README.md#native-sdk), check `SHA256SUMS`, extract it in a clean directory and run the packaged timed example and C client. Check that the archive contains the current documentation and notices.
