# Advanced example — live multilingual captions

A standalone Linux application that reads a microphone, transcribes with Fluid Speech Pro, identifies languages, translates Spanish to English or English to Spanish, and renders live captions using the native overlay library. All inference is local after installation. OBS is optional.

## Linux desktop controls

See the [illustrated guide in Spanish](../../docs/DESKTOP.md). For the GUI, install `requirements-gui.txt` in place of `requirements.txt` in the setup below. Launch with `.venv/bin/python examples/live-captions/live-captions-gui`. The tray can open settings, preview text, start or stop capture, and exit. Use **Salir** to stop and quit when the tray is available. Closing the settings window keeps a tray session running.

The GUI saves [TOML preferences](config.example.toml) under `$XDG_CONFIG_HOME/subtitle-overlay/config.toml`, typically `~/.config/subtitle-overlay/config.toml`. Use `--config PATH` with either entry point to select a profile. Explicit CLI options override that profile for one invocation. Use `--no-config` on the CLI to skip it. External connections, input files and capture activation are session-only.

A saved monitor name follows the connector when it returns with a different display ID. The GUI shows a notice if the monitor disappears while capture continues. The overlay can reconnect after a brief compositor restart when its endpoint remains available. See [the library contract](../../docs/LIBRARY.md#output-identity-and-recovery). A desktop logout may terminate the entire application.

The microphone session retries an interrupted source. After three consecutive attempts without receiving any audio, it stops and asks you to check the device. File replay errors stop immediately. A missing, unverified or stalled translation model leaves the original visible.

## Setup from a source checkout

Use Python 3.11 or newer, FFmpeg with PulseAudio support for microphone input, and a working native overlay backend. The managed engine requires Bun and Fluid Captions. For an existing engine, skip its local build and use `--engine`.

Run these steps from the subtitle-overlay repository root.

```sh
cargo build --locked --release -p overlay-ffi
python3 -m venv .venv
.venv/bin/pip install -r examples/live-captions/requirements.txt
.venv/bin/python examples/live-captions/models.py tiny
.venv/bin/python examples/live-captions/models.py tiny --offline
```

The download command retrieves both translation directions under `models/ctranslate2`. It verifies the pinned checksums before publishing each directory. Use `small` or `base` for the other presets. To use another cache, set `SUBTITLE_MODELS` or pass `--models` to both the download tool and the client. Original mode needs only the websockets package and an engine.

To prepare a managed engine in a separate directory, follow the upstream [build prerequisites](https://github.com/nglmercer/fluid-captions-obs/tree/bd9e189579d4d79d70672850a2a3f7487bd04370/fluid-captions). With a fresh clone, run the following in a separate shell.

```sh
git clone https://github.com/nglmercer/fluid-captions-obs.git
cd fluid-captions-obs
git checkout bd9e189579d4d79d70672850a2a3f7487bd04370
cd fluid-captions
bun install --frozen-lockfile
bun run setup:parakeet
bun run fetch:models
```

Set `FLUID_DIR` to the absolute path of the prepared `fluid-captions` directory. Its default is `~/.local/share/fluid-captions`. The client launches the engine on a private loopback port and shuts it down on exit. The default input for a managed engine is the microphone. Pass `--file` to replay a recording. With `--engine ws://127.0.0.1:8765/events --source mic` the client listens to an existing source. Add an explicit `--mic` or `--file` and an unused source name to feed an external engine. Use Ctrl+C to stop.

## User experience

Start with the default microphone and select the monitor and display mode. In bilingual mode the source transcript occupies the first row and the translation the second. Translation-only mode displays the translated ES/EN text when available and the source text while pending or for unsupported/uncertain languages. Original-only mode never starts translation. For example:

| Spoken language | Original | Translation row |
| --- | --- | --- |
| Spanish | Hola, ¿cómo estás? | Hello, how are you? |
| English | I am working today. | Hoy estoy trabajando. |
| Portuguese | Hoje está um dia bonito. | omitted |
| French | Bonjour, tout le monde. | omitted |
| Unknown or ambiguous | Transcript as received | omitted |

Examples are illustrative, not model outputs. No keyboard/mouse interaction occurs on the overlay. Controls are in the CLI and the separate Qt settings window.

## Pipeline

```mermaid
flowchart LR
    A[Microphone] --> B[PCM mono 16 kHz]
    B --> C[Fluid Caption Engine]
    C --> D[Original partial / final]
    D --> E[Renderer]
    D --> F[Language policy]
    F -->|ES| G[ES to EN]
    F -->|EN| H[EN to ES]
    F -->|Other or uncertain| E
    G --> I[Revision-aware bilingual state]
    H --> I
    I --> E
```

### Audio and service integration

FFmpeg captures from PulseAudio or PipeWire-Pulse, downmixes and resamples to float32 little-endian mono at 16 kHz. An asynchronous reader feeds a bounded pipe. Send continuous frames to Fluid Captions WebSocket /audio?source=mic; receive /events before feeding audio. Report capture overruns and restart source generation after material gaps. Never request audio merely to initialize the overlay library.

Prefer connecting to an existing loopback engine; alternatively supervise a pinned Fluid Captions engine using Bun and its setup scripts. Check /health, hello protocol version 1 and source events. A managed engine is owned only by the example process; don't stop an externally supplied engine. Use a dedicated source ID or filter a user-selected source. On reconnect create a new connection generation and clear stale partial captions.

### Language routing

Fluid Speech Pro internally recognizes language to transcribe but does not export a reliable language identifier through its existing ABI. Fluid Captions uses ELD on recognized words. Keep allowedLangs=null in multilingual mode so other languages can win. Do not set --langs es,en for this use case. Translation destinations are ES and EN only. Classify by full-text and multi-language spans, and require calibrated evidence for reliable ES/EN. An ES/EN-only secondary classifier may refine an already bilingual candidate; it must never override an unknown or third-language decision. Do not interpret langConf as a calibrated probability (mixed segments report language share). See docs/MODELS.md for detector limitations and qualification work.

| Routing decision | Action |
| --- | --- |
| reliable ES | ES → EN |
| reliable EN | EN → ES |
| reliable other | original only |
| und, short ambiguous, conflicting evidence, or unreliable | original only |
| mixed, all spans reliable | original only with protocol v1. Per-span translation needs additional evidence |
| mixed with uncertain boundaries | original only for unsafe spans or entire segment |

For mixed output label each translated span with its destination language if necessary; keep the original row intact. A Spanish target row and an English target row may contain different spans depending on source direction; default mixed display shows the translated/preserved sequence in spoken order. Translation requires real validated test cases for mixed sentences and should initially be disabled for mixed segments until reliable span confidence is available.

### Partials, finals and ordering

Maintain keyed caption records (connection generation, source, segment ID); assign increasing revisions locally for changed events. Display original partial updates immediately. Default translation submits finals only; optional experimental stable-prefix translation waits for sustained stable words and suppresses frequent updates. Final replaces partial, duplicate finals are idempotent, and late partials cannot overwrite a final. Submit jobs with key, revision, source hash, direction and target. Apply only if all match current state and TTL is still valid. A late result may update its own still-visible row; it cannot replace newer captions. Clear and hide cancel pending visual updates. Expired jobs are dropped. Use a bounded latest-work scheduler with per-direction warm workers and a deadline; maintain final ordering and never block the capture path. On ASR loss, keep final rows until expiry and clear partials. When MT fails, show original and emit an asynchronous status.

## CLI

```sh
.venv/bin/python examples/live-captions/live-captions --mic default --mode bilingual --model tiny --backend auto --monitor all
.venv/bin/python examples/live-captions/live-captions --engine ws://127.0.0.1:8765/events --source mic --mode translation
.venv/bin/python examples/live-captions/live-captions --file ./fixture.wav --mode bilingual --model small
```

Options include --mode original|translation|bilingual, --model tiny|small|base, --engine URL, --source, --mic/--file, --backend auto|x11|wayland|gnome, --monitor, --font-size, --margin, --ttl-ms, --partials, --translate-stable-prefix (experimental), --metrics. Device permission is obtained through the normal system mechanism. No transcript or raw audio is persisted by default.

## Completion criteria

Demonstrate speech in Spanish then English followed by another supported language, mixed and ambiguous inputs, both translation directions, original preservation on translation outage, immediate partials, correct reconnect behavior and no event interception. Verify with real microphone and deterministic recordings, on X11 and a supported Wayland compositor. See [validation](../../docs/VALIDATION.md).
