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
- `--mode bilingual|original|translation` determines which text is shown. Even translation-only mode falls back to the transcript on uncertainty, missing models or timeout.
- `--file` processes audio as quickly as the pipeline permits. `--mic DEVICE` starts recording, including for headless operation. Use Ctrl+C to end CLI capture.
- `--metrics` outputs IDs and routing decisions. `--print-text` explicitly prints transcripts and translations. `--no-partials` skips provisional inference. `--no-overlay` runs without a display.
- `--config PATH` selects the profile. Valid GUI edits and external changes apply live. Save persists GUI edits. CLI settings are read at startup. Use `preview` to check the native renderer without loading any models.

## Processing

Silero VAD tracks 32 ms blocks with six blocks of pre-roll and ends an utterance after 10 quiet blocks (320 ms) or 15 seconds. Fluid transcribes on a dedicated worker. Partial requests are skipped under load and in translation-only mode. With that mode selected a pending translation stays hidden until it succeeds or the worker reports fallback. The translation meter explains when language detection keeps the original. The language policy considers earlier reliable partials and checks the final transcript for conflicting five-word windows. The speech worker starts alongside two translation loaders. Exact short utterances like “Hello!” can be translated directly before neural inference. A warm translation worker handles the remaining final sentences in order. File playback applies backpressure when the queue is full. Live capture keeps its bounded latency policy. Each direction may fail independently. The display keeps the two newest caption IDs, checks their lifetime on every update and uses the remaining TTL for a translation. Stopping or restarting drops the old event channel.

See [model details](../../docs/MODELS.md) and [observed limitations](../../docs/RESULTS.md).
