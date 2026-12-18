# Subtitle Overlay

A native Linux text-overlay library for X11 and Wayland, with an advanced example that displays live speech captions and automatically translates Spanish and English.

The Rust workspace includes X11 and Wayland backends, a C shared library, a GNOME Shell 51 extension and a live caption client. See [validation results](docs/RESULTS.md) for tested configurations and release gates.

## Desktop app for Linux

[Guía en español](docs/DESKTOP.md) · [Example configuration](examples/live-captions/config.example.toml)

The optional Qt 6 app includes a Linux tray menu, a microphone selector, a live type sample, a native desktop preview and saved settings. Opening the window leaves the microphone off. After building the library, install the GUI dependencies and launch it from the project root.

```sh
cargo build --locked --release -p overlay-ffi
python3 -m venv .venv
.venv/bin/pip install -r examples/live-captions/requirements-gui.txt
.venv/bin/python examples/live-captions/live-captions-gui
```

![Linux desktop controls](docs/desktop.png)

Use **Vista previa** to test the desktop overlay. Follow the [speech engine setup](examples/live-captions/README.md) before starting the microphone. **Guardar** writes the preferences used by the desktop app and CLI. The overlay library has no Qt dependency.

## Run the overlay

Use a recent stable Rust toolchain and fonts for the languages you intend to display. On X11 enable a compositor. On Wayland use a compositor exposing Layer Shell or install the [GNOME extension](integrations/gnome-shell/README.md).

```sh
cargo run --locked --release -p subtitle-overlay --example timed
cargo run --locked --release -p subtitle-overlay --example basic
cargo run --locked --release -p subtitle-overlay --example multi_monitor
```

The timed example displays two lines for three seconds. The basic example reads stdin until EOF. Each line replaces the previous one, and an empty line clears it.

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

For a Rust application, depend on the package in `crates/subtitle-overlay`. The default Cargo features are `x11`, `wayland` and `gnome`. The library owns its event thread. Keep a handle alive for as long as you want the text visible.

For microphone transcription, follow [live captions setup](examples/live-captions/README.md). With the model files and dependencies installed, start the CLI from the repository root.

```sh
.venv/bin/python examples/live-captions/live-captions --mic default --mode bilingual
```

## Native SDK

```sh
cargo build --locked --release -p overlay-ffi
cc -Iinclude examples/client.c -Ltarget/release -lsubtitle_overlay_ffi -o target/client
LD_LIBRARY_PATH=target/release target/client
python3 scripts/package.py
```

The package command builds a Linux archive, a Shell extension ZIP and SHA-256 checksums in `target/dist`. The archive includes the native library, header, Rust example executables, Python example, documentation and dependency notices. Install Python dependencies separately and set `SUBTITLE_MODELS` to the model cache. [C ABI](include/subtitle_overlay.h)

## Project goals

- Place antialiased Unicode text over desktop applications on transparent surfaces.
- Guarantee empty input regions and avoid keyboard focus, grabs, desktop reservations and taskbar entries.
- Provide one Rust API and a versioned C ABI, independent of UI toolkits and speech engines.
- Support multilingual live captions using [Fluid Captions](https://github.com/nglmercer/fluid-captions-obs), with local bidirectional ES/EN translation via [ES–EN Translate](https://github.com/nglmercer/es-en-translate).
- Preserve the original transcript for any other recognized language and for uncertain language classifications.

## Documentation

| Document | Purpose |
| --- | --- |
| [PLAN.md](PLAN.md) | Implementation phases, dependencies and completion gates |
| [Architecture](docs/ARCHITECTURE.md) | Components, lifecycle, threading and dependency boundaries |
| [Library specification](docs/LIBRARY.md) | Rust and C APIs, text model and errors |
| [Platform backends](docs/BACKENDS.md) | X11, Wayland, GNOME and compatibility |
| [Rendering](docs/RENDERING.md) | Typography, composition, scaling and performance |
| [Live captions example](examples/live-captions/README.md) | Audio, ASR, translation, routing and user experience |
| [Model integration](docs/MODELS.md) | Existing projects, exact artifacts and inference contracts |
| [Validation](docs/VALIDATION.md) | Integration, safety, latency and accuracy tests |
| [Contributing](CONTRIBUTING.md) | Development and evidence requirements |
| [MIT License](LICENSE) | Project source code |
| [Third-party notices](LICENSES.md) | Dependency attribution and model terms |

The core library accepts plain text from any application. Model runtimes and microphone handling belong to the example application. The example supports both translation directions and can operate locally after models have been downloaded.

## Workspace

Rust crates: overlay-core, overlay-text, overlay-x11, overlay-wayland, subtitle-overlay and overlay-ffi. Optional integration: GNOME Shell extension. Examples: static text, timed captions, multi-monitor and live-captions.
