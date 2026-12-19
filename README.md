# Subtitle Overlay

Passive Unicode captions for Linux. The Rust library draws text over composited X11 and Wayland applications without taking keyboard focus or occupying the input region. The optional **Subtítulos en vivo** desktop client transcribes speech locally, translates Spanish and English in both directions and displays other transcripts unchanged.

[Guía en español](docs/DESKTOP.md) · [Rust API and C ABI](docs/LIBRARY.md) · [Compatibility](docs/BACKENDS.md) · [Results](docs/RESULTS.md)

## Try the library

```sh
cargo run --locked -p subtitle-overlay --example timed
cargo run --locked -p subtitle-overlay --example basic
cargo run --locked -p subtitle-overlay --example multi_monitor
```

The timed example displays a three-second caption. The basic example replaces it with each input line and clears it on an empty line. Use fonts covering the intended languages. X11 requires compositing and input shape support. Wayland requires Layer Shell or the optional [GNOME Shell 51 extension](integrations/gnome-shell/README.md).

```rust
use std::time::Duration;
use subtitle_overlay::{Caption, Overlay, Result};

fn main() -> Result<()> {
    let overlay = Overlay::new()?;
    overlay.upsert(Caption::new("speech", "¡Hola!").ttl(Duration::from_secs(3)))?;
    std::thread::sleep(Duration::from_secs(4));
    overlay.close()
}
```

Depend on `crates/subtitle-overlay` to embed the renderer. The optional app and model dependencies are separate Cargo packages.

## Desktop application

![GTK4 settings, speech and translation progress](docs/desktop.png)

Use Rust 1.92 or newer, a C toolchain, pkg-config, GTK 4 and libpulse development files. Voice and translation require the native ONNX Runtime shared library. Set `ORT_DYLIB_PATH` to its absolute path or install it as `~/.local/share/subtitle-overlay/libonnxruntime.so`. See [model setup](docs/MODELS.md).

```sh
cargo build --release --locked -p live-captions
target/release/live-captions install
target/release/live-captions gui
```

On first launch choose your microphone and caption mode, then click **Preparar y guardar**. Press **F1** to reopen the guide. The desktop probes the local [Fluid Vulkan installation](docs/MODELS.md#optional-vulkan-speech) on each start and falls back to ONNX on CPU automatically. Speech and both translation directions load concurrently. Short greetings and common replies can take the built-in dictionary path. Translation models and voice activity detection run through ONNX Runtime.

**Vista previa** displays sample text without starting audio. **Preparar modelos** verifies or downloads Fluid Speech Pro, Silero VAD and the selected translation pair. **Guardar** writes the shared TOML profile. External edits reload in the desktop app. **Iniciar micrófono** starts capture explicitly.

See the [CLI and offline usage](examples/live-captions/README.md) and [example TOML](examples/live-captions/config.example.toml). The app uses GTK4 via gtk-rs, StatusNotifierItem via ksni and ONNX Runtime via ort. No separate speech service or interpreter is needed.

## Native SDK

```sh
cargo build --release --locked --workspace --lib --examples
cargo build --release --locked -p live-captions
cargo run --locked -p overlay-package
(cd target/dist && sha256sum --check SHA256SUMS)
```

The archive contains the native library, C header and sample, Rust example binaries, desktop app, docs and notices. The GNOME extension ships separately. Model assets and the shared ONNX runtime are external. For a standalone C host, see [examples/client.c](examples/client.c).

## Development

[Plan](PLAN.md) · [Architecture](docs/ARCHITECTURE.md) · [Rendering](docs/RENDERING.md) · [Validation](docs/VALIDATION.md) · [Contributing](CONTRIBUTING.md) · [MIT](LICENSE) · [Third-party notices](LICENSES.md)
