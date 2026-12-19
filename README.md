# Subtitle Overlay

Passive Unicode captions for Linux. The Rust library draws text over composited X11 and Wayland applications without taking keyboard focus or occupying the input region. The optional **Live Captions** desktop client transcribes speech locally, translates Spanish and English in both directions and displays other transcripts unchanged.

[Guía en español](docs/DESKTOP.md) · [Rust API and C ABI](docs/LIBRARY.md) · [Compatibility](docs/BACKENDS.md) · [Results](docs/RESULTS.md) · [Performance](docs/PERFORMANCE.md)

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

![GTK4 settings, speech and translation progress](docs/desktop-en.png)

Use Rust 1.92 or newer, a C toolchain, pkg-config, GTK 4 and libpulse development files. Voice and translation require the native ONNX Runtime shared library. Set `ORT_DYLIB_PATH` to its absolute path or install it as `~/.local/share/subtitle-overlay/libonnxruntime.so`. See [model setup](docs/MODELS.md).

```sh
cargo build --release --locked -p live-captions
target/release/live-captions install
target/release/live-captions gui
```

1. In **Guide**, click **Choose input** to select a microphone, caption mode and translation model. Return with **F1**. **Prepare & save** checks ONNX Runtime, verifies local files, downloads missing or damaged models and saves the profile on success. Recording stays off.
2. Use **Display** to place captions and **Text style** to change fonts and colors. **Test overlay** (**Alt+P**) shows a sample on the desktop without opening the microphone.
3. Choose **Auto**, **EN** or **ES** in the sidebar. The window and tray change language immediately, independently of speech detection. **Save changes** (**Ctrl+S**) keeps the choice. External edits to the TOML profile reload automatically.
4. Click **Start microphone** when ready. The two meters track recognition and translation separately. **Ctrl+1** through **Ctrl+4** open Voice, Display, Text style and Models. After changing translator size, use **Models → Prepare models** with the microphone off.

The desktop tries the local [Fluid Vulkan installation](docs/MODELS.md#optional-vulkan-speech) first and falls back to ONNX on CPU automatically. After you start the microphone, audio segmentation runs while speech and both translation directions load. Stopping releases the microphone. The desktop keeps compatible models in memory for 20 seconds for quick restarts. Short greetings and common replies can use the built-in dictionary. Translation models and voice activity detection run through ONNX Runtime.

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
