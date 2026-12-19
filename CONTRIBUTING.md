# Contributing

Keep the renderer independent of the optional GTK4 client and inference engine. The Rust library and C ABI live in `crates/`. The desktop app and CLI share `examples/live-captions/src/`. The SDK packager is in `tools/package/`.

Run the following checks from the workspace root.

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo check --locked -p live-captions --no-default-features
```

Use a private display for synthetic input, lock and monitor tests. Use generated WAVs or a private audio server for capture tests. Never commit model weights, recordings or personal profiles. Update [validation results](docs/RESULTS.md) when changing a backend, inference path or acceptance threshold.
