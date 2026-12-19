# Live captions

The Rust client links directly to subtitle-overlay. Audio capture uses libpulse, including PipeWire's PulseAudio server. File input accepts 16 kHz mono PCM16 WAV. The app tries [Vulkan](../../docs/MODELS.md#optional-vulkan-speech) on a local native Fluid installation, then falls back to ONNX Runtime on CPU.

## Build

Use the [desktop setup](../../README.md#desktop-application). For a CLI-only build, use `cargo build --release --locked -p live-captions --no-default-features`. The CLI-only binary still requires libpulse. Run the following from the workspace root.

```sh
bin=target/release/live-captions
"$bin" prepare --model tiny
"$bin" verify --model tiny
"$bin" translate es-en "Buenos días a todos."
"$bin" translate en-es "Good morning, everyone."
"$bin" --file sample.wav --metrics --no-overlay
"$bin" --mic default --mode bilingual
```

- `prepare` fetches missing or damaged files after checking their manifest entries. `verify` works offline. Both generate the encoder and decoder graphs locally. Use `--mode original` to prepare just speech. After upgrading, run `prepare` with translation enabled once to add the fastText language detector. Older caches keep working with more conservative detection.
- `--speech-device cpu|vulkan` overrides the speech backend for a CLI run. GTK always selects automatically.
- `--model tiny|small|base` chooses a pair. Each preset has separate ES → EN and EN → ES weights. `--models PATH` overrides the model root for a CLI invocation.
- `--mode bilingual|original|translation` determines which text is shown. Translation-only mode shows the original for uncertain languages or an unavailable translator. The lifetime starts at recognition, so a translation that takes longer than `ttl_ms` can expire before it appears.
- `--file` processes audio as quickly as the pipeline permits. `--mic DEVICE` starts recording, including for headless operation. Use Ctrl+C to end CLI capture.
- `--metrics` outputs IDs and routing decisions. `--print-text` explicitly prints transcripts and translations. `--no-partials` skips provisional inference. `--no-overlay` runs without a display.
- The sidebar’s **Auto**, **EN** and **ES** buttons set `language = "system"`, `"en"` or `"es"` in the saved profile. This controls app labels, tray menus, CLI help and diagnostics. Speech recognition, translation routing, CLI flags and JSON keys stay the same. Auto uses the first nonempty value of `LANGUAGE`, `LC_ALL`, `LC_MESSAGES` and `LANG`, taking the first supported language in a colon-separated list and falling back to English. System dialogs and third-party errors can still use their own locale.
- `--config PATH` selects the profile. Valid GUI edits and external changes apply live. **Save changes** (Ctrl+S) persists GUI edits. CLI settings are read at startup. Use `preview` to check the native renderer without loading any models.

## Processing

Silero VAD tracks 32 ms blocks with six blocks of pre-roll and ends an utterance after 10 quiet blocks (320 ms) or 15 seconds. Fluid transcribes on a dedicated worker. Partial requests are skipped under load and in translation-only mode. With that mode selected a pending translation stays hidden until it succeeds or the worker reports fallback. The translation meter explains when language detection keeps the original. The language policy considers earlier reliable partials and checks the final transcript for conflicting five-word windows. Segmentation, speech recognition setup and both translation loaders start together. Up to two segments can wait for speech recognition. The desktop can reuse the initialized models for 20 seconds after a session ends. Each session opens its own audio source and creates fresh VAD state. Exact short utterances like “Hello!” can be translated directly before neural inference. A warm translation worker handles the remaining final sentences in order. File playback applies backpressure when the queue is full. Live capture keeps its bounded latency policy. Each direction may fail independently. The display keeps the two newest caption IDs, checks their lifetime on every update and uses the remaining TTL for a translation. Stopping or restarting drops the old event channel.

For local tuning, set `FLUID_THREADS` for the CPU speech encoder or `CAPTIONS_MT_THREADS` for each translation session. Both accept 1–12. Default caps are six for speech, three for Tiny and four for Small and Base. The [performance report](../../docs/PERFORMANCE.md) includes replay and thread benchmarks.

See [model details](../../docs/MODELS.md) and [observed limitations](../../docs/RESULTS.md).
