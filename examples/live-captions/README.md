# Live Captions CLI

[Desktop installation](../../docs/INSTALL.md) · [Guía de escritorio](../../docs/DESKTOP.md) · [Model files](../../docs/MODELS.md) · [Example TOML](config.example.toml)

The Rust client accepts mono 16 kHz PCM16 WAV files or live microphone and system audio. It draws native captions or emits events without opening a display. Audio processing runs locally.

## Build

Use the [desktop build](../../docs/INSTALL.md#build-from-source) for the GUI and CLI together. To omit GTK and the tray, build with the following command from the workspace root. The CLI still links to libpulse.

```sh
cargo build --release --locked -p live-captions --no-default-features
```

Use `bin=target/release/live-captions` in a checkout or `bin=./bin/live-captions` in the extracted Linux archive. The examples below use a source checkout.

## Verify a translation without recording

`prepare` installs [ONNX Runtime](../../docs/MODELS.md#runtime-and-storage) automatically on Linux x86-64 with glibc. The initial Tiny setup downloads about 1.36 GB from an empty cache.

```sh
bin=target/release/live-captions
"$bin" prepare --model tiny --mode bilingual
"$bin" verify --model tiny --mode bilingual
"$bin" translate es-en "Buenos días a todos." --model tiny
"$bin" translate en-es "Good morning, everyone." --model tiny
```

`prepare` fetches missing or damaged files. `verify` checks them offline. Both can generate the local translation graphs. Use `--mode original` for speech alone. The `translate` command uses the selected neural model and an explicit direction. Automatic detection and short-phrase matching belong to the speech pipeline.

## Noise reduction

RNNoise runs by default on microphone and WAV input. Try FastEnhancer Nano for a lightweight ONNX filter or Large for noisy rooms and echo. Select Off if your microphone already suppresses noise or quiet speech is being missed. The desktop offers these choices under Voice. Stop capture and prepare the models when selecting Nano or Large for the first time.

```sh
"$bin" prepare --mode original --noise-reduction nano
"$bin" --mic default --mode original --noise-reduction nano
```

Silero checks the filtered signal and requires two consecutive 32 ms speech blocks to start a caption. The recognizer receives the original audio, including the pre-roll. All filters buffer one extra 32 ms block. Off keeps speech detection active.

## System and application audio

```sh
"$bin" --source system
"$bin" --source both --mic default --system default
"$bin" --source system --file sample.wav --diarize --no-overlay --print-text
```

Use `pactl list short sources` to find a `*.monitor` for `--system`. With PipeWire utilities installed the client prefers native sink capture. To target an active playback stream, find its `object.serial` under `Stream/Output/Audio` in `pw-dump` and pass `--system app:1234` with that serial. Application serials last for the lifetime of the stream. If the stream closes, select its new serial.

The [sample profile](config.example.toml) includes source labels, thresholds and speaker settings. [Prepare the speaker model](../../docs/MODELS.md#remote-speakers) before using `--diarize`. A single WAV uses the remote path when the saved source is both. Use `--source mic` to override that choice.

## Replay a file or start the microphone

```sh
"$bin" preview
"$bin" --file sample.wav --no-partials --metrics --no-overlay
"$bin" --file sample.wav --speech-device cpu --mode translation
```

`preview` displays a static sample without loading models. File playback runs as fast as inference allows. To start live recording deliberately, run `"$bin" --mic default --mode bilingual`. Replace `default` with a name from `pactl list short sources`. Stop CLI recording with **Ctrl+C**.

| Option | Effect |
| --- | --- |
| `--config PATH` | Read an alternate TOML profile at startup |
| `--models PATH` | Override the model root for this CLI invocation |
| `--model tiny`, `small` or `base` | Choose the matching ES → EN and EN → ES weights |
| `--mode bilingual`, `original` or `translation` | Show both, just the original or the translation with fallback |
| `--speech-device cpu` or `vulkan` | Force CPU or attempt the native Vulkan worker with automatic CPU fallback |
| `--noise-reduction rnnoise`, `nano`, `large` or `off` | Filter the signal used for speech detection |
| `--no-partials` | Skip provisional recognition |
| `--no-overlay` | Run without a display |
| `--metrics` | Emit line-delimited JSON events on stdout |
| `--print-text` | Print transcripts and translations to stdout |

### Event stream

For machine-readable output, keep `--print-text` off and read stdout separately from stderr. Status messages on stderr follow the interface language. JSON keys and command flags stay the same. A partial event can share its ID with the final. Translation may arrive after a newer original.

```jsonl
{"engine":"speech","progress":null}
{"engine":"translation","progress":1.0}
{"final":true,"id":1,"route":"es-en"}
{"id":1,"translated":true}
{"final":true,"id":2,"route":null}
```

A null progress value means work is underway without a fraction. A null route on a final means that no translation was requested. The `translated` event confirms delivery. A selected route alone cannot confirm that the translation arrived before expiry.

## Profiles and live updates

The default profile is `$XDG_CONFIG_HOME/subtitle-overlay/config.toml`, usually `~/.config/subtitle-overlay/config.toml`. CLI runs read it once. Launch `"$bin" gui --config PATH` to use another profile in the desktop build. In the GUI, save changes with **Ctrl+S**. Valid external edits reload automatically and can replace unsaved form changes.

| Setting | Values and defaults |
| --- | --- |
| `language` | `system`, `en` or `es`. The interface language is independent of the spoken language |
| `partial_ms` | 200–5000 ms, default 1800. Ignored when partials are disabled or only translations are visible |
| `ttl_ms` | Fixed duration, 300–60000 ms, default 5000. Translation uses the remaining lifetime |
| `dynamic_duration` | Default false. When enabled, allow 15 characters per second for the visible text, using the longer text in bilingual mode. Translation-only timing begins on display |
| `min_duration_ms`, `max_duration_ms` | Automatic reading time limits, default 2000 and 8000 ms. Both accept 300–60000 ms, with minimum ≤ maximum |
| `backend` | `auto`, `x11`, `wayland` or `gnome`. See [platform selection](../../docs/BACKENDS.md) |
| `monitor` | `all` or an exact output name |
| `models` | Absolute directory or a path starting with `~/` |

See [all profile fields](config.example.toml). Automatic UI language selection checks `LANGUAGE`, `LC_ALL`, `LC_MESSAGES` and `LANG` in order. It uses the first supported language in the first nonempty value and falls back to English.

## Processing

1. Silero VAD reads 32 ms blocks, keeps six blocks of pre-roll and ends a phrase after ten quiet blocks or a 15-second cap. Segmentation starts while speech and translation models load.
2. Fluid uses a compatible [Vulkan installation](../../docs/MODELS.md#optional-vulkan-speech) or ONNX on CPU. The two-slot queue skips partial work under load. Translation-only mode waits for a final.
3. Whole-phrase matches can bypass Marian. Otherwise the language policy checks the final transcript and earlier partial evidence. Other languages and uncertain phrases retain their original text.
4. A translation worker processes final requests in order. Files wait for queue space. Live capture can fall back to the original when overloaded. The display keeps the newest two IDs. A late translation cannot extend the lifetime.

For local tuning, set `FLUID_THREADS` for the CPU speech encoder or `CAPTIONS_MT_THREADS` for each translation session. Both accept 1–12. Default caps are six for speech, three for Tiny and four for Small and Base. See the [performance report](../../docs/PERFORMANCE.md) for measurements, reproduction commands and known recognition errors.
