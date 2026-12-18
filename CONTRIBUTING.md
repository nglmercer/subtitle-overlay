# Contributing

The native library lives in the Cargo workspace and the speech example uses Python. Read PLAN.md and the linked specifications before implementing a phase. Use Rust stable (record minimum supported version once dependencies are selected), Cargo workspace, rustfmt and clippy. Keep backend dependencies feature-gated; keep native API calls behind platform modules.

Run cargo fmt --check, cargo clippy --workspace --all-targets, cargo test --workspace and feature-specific builds. Use a nested compositor or virtual X server for destructive/topology/input tests; run real desktop tests as a separate evidence step. Record compositor, backend, GPU, model revision, clocks and commands with results. Follow docs/VALIDATION.md. Update the status only from test evidence.

Keep downloaded weights, locally recorded audio, credentials, generated binaries and machine-specific configuration out of Git. Document new dependencies and license/attribution requirements as they are added.
