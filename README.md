# Subtitle Overlay

[Download for Linux](https://github.com/nglmercer/subtitle-overlay/releases/latest) · [Guía en español](docs/DESKTOP.md) · [Rust and C API](docs/LIBRARY.md) · [Desktop compatibility](docs/BACKENDS.md)

Display captions over other Linux applications while clicks, scrolling and keyboard focus stay with the application underneath. Use the **Rust library** to display your own text, or run **Live Captions** to transcribe microphone or system audio and translate Spanish and English locally.

![A Spanish subtitle with its English translation over an audio waveform in a fullscreen Wayland player](docs/wayland.png)

*Live Captions on Sway. The player draws the waveform of a synthetic Spanish recording. The separate overlay draws the two lines of text.*

## Start here

| I want to… | First step |
| --- | --- |
| See a caption without downloading models | Run `./bin/timed` from the [Linux archive](docs/INSTALL.md) |
| Translate live audio | [Install Live Captions](docs/INSTALL.md) and follow [Quick setup](#desktop-application) |
| Process a WAV or collect timing events | Use the [command line](examples/live-captions/README.md) |
| Show captions from my own program | [Embed the renderer](#try-the-library) or [link the C library](docs/LIBRARY.md#c-abi-v1) |
| Use GNOME Wayland | Install the [GNOME Shell 51 extension](integrations/gnome-shell/README.md) |

X11 needs a compositor and input shapes. Wayland needs Layer Shell or the GNOME adapter. Fullscreen and screen recording behavior depends on the compositor. See the [tested environments](docs/BACKENDS.md#compatibility-matrix).

## Desktop application

![Live Captions showing the original Spanish sentence and its English translation with independent speech and translation times](docs/desktop-en.png)

The GTK4 desktop app has English and Spanish controls. **Auto**, **EN** and **ES** change the interface. Speech detection stays automatic.

1. Open **Guide → Choose input**. Select **Microphone**, **System or app audio**, or **Microphone + system or app**, then choose the caption mode and translation size. Start with Tiny for low latency.
2. Press **F1**, then **Prepare & save**. This installs ONNX Runtime and verifies the models. Tiny needs about 1.36 GB of models. For CLI setup run `./bin/live-captions prepare` from the SDK. The microphone stays off.
3. Choose the monitor and position in **Display**, then the font and colors in **Text style**. **Alt+P** tests the overlay without recording. Save with **Ctrl+S**.
4. Click **Start capture**. Pause between sentences. **Stop capture** releases the inputs. With a compatible tray, closing the window can leave capture running. **Ctrl+Q** quits.

**Output or application** lists the default output, active PipeWire playback streams and PulseAudio monitors. To caption a single app, start playback, click **Refresh applications** and select its name. If the app recreates its stream, refresh and select it again. In combined mode, **You** and **Remote** have independent caption lines. Enable **Identify remote speakers** before preparation to download the optional 26.5 MB model. See [speaker labels and enrollment](docs/MODELS.md#remote-speakers).

Open **Speakers** (Ctrl+5) to edit, clone or remove styles. Assign a source or speaker, set position, size and separate original and translation colors, and hide prefixes globally or per voice. **Recognition** (Ctrl+6) offers single-presenter, conversation and group presets. After preparing the speaker model, stop capture and record five seconds of one consenting speaker to recognize their name across sessions.

<details>
<summary>View setup, display and typography controls</summary>

![Quick setup with input, local models and placement checks](docs/setup-en.png)

| Display and position | Text style |
| --- | --- |
| [![Display settings](docs/display-en.png)](docs/display-en.png) | [![Text style settings](docs/style-en.png)](docs/style-en.png) |

</details>

**Translation only** waits for a completed phrase. Other languages, ambiguous phrases and unavailable translations can retain the original. A local dictionary handles common short replies. Speech recognition can still miss or reverse words, so use **Both languages** to check the transcript.

Audio and inference stay on the device. The app uses a compatible local Fluid Vulkan installation when available and falls back to CPU. Translation uses ONNX Runtime on CPU. After stopping capture, the app keeps compatible models in memory for 20 seconds for a faster restart.

[Model setup and sizes](docs/MODELS.md) · [Profile example](examples/live-captions/config.example.toml) · [Benchmarks and known errors](docs/PERFORMANCE.md)

## Try the library

The renderer accepts UTF-8 captions without GTK, a microphone or any speech models. From a source checkout, try a timed caption, interactive input or output selection.

```sh
cargo run --locked -p subtitle-overlay --example timed
cargo run --locked -p subtitle-overlay --example basic
cargo run --locked -p subtitle-overlay --example multi_monitor
```

In `basic`, type a line to replace the caption, an empty line to clear it and Ctrl+D to close. To embed the library, add the [dependency](docs/LIBRARY.md) and keep the handle alive while the text is visible.

```rust
use std::time::Duration;
use subtitle_overlay::{Caption, Overlay, Result};

fn main() -> Result<()> {
    let overlay = Overlay::new()?;
    let caption = Caption::new("greeting", "¡Hola!\nHello!").ttl(Duration::from_secs(3));
    overlay.upsert(caption)?;
    std::thread::sleep(Duration::from_secs(4));
    overlay.close()
}
```

## Native SDK

From a checkout with the [build dependencies](docs/INSTALL.md#build-from-source), build the library, examples and GTK client before packaging.

```sh
cargo build --release --locked --workspace --lib --examples
cargo build --release --locked -p live-captions
cargo run --locked -p overlay-package
(cd target/dist && sha256sum --check SHA256SUMS)
```

The archive includes the desktop app, three examples, C shared library, header, [C client](examples/client.c), docs and notices. The GNOME extension is a separate ZIP. The packager includes the pinned ONNX Runtime when available. `live-captions prepare` installs the runtime and downloads missing models.

## Project documentation

| Topic | Read |
| --- | --- |
| Design and integration | [Architecture](docs/ARCHITECTURE.md) · [Rendering](docs/RENDERING.md) · [Platform backends](docs/BACKENDS.md) |
| Testing | [Validation checklist](docs/VALIDATION.md) · [Results](docs/RESULTS.md) · [Performance](docs/PERFORMANCE.md) |
| Development | [Roadmap](PLAN.md) · [Contributing](CONTRIBUTING.md) · [MIT license](LICENSE) · [Third-party notices](LICENSES.md) |
