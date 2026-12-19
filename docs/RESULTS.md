# Validation report

The desktop client migrated to Rust and ONNX Runtime. These checks were performed on CachyOS x86-64, AMD BC-250, Rust 1.100.1, GTK 4.24 and ONNX Runtime 1.32.0. The ONNX sessions used the CPU. The [earlier validation report](https://github.com/nglmercer/subtitle-overlay/blob/9f40066/docs/RESULTS.md) covers a different speech pipeline. Its one-hour concurrent measurements, microphone run and translation review cannot establish performance or quality for the current application.

## Current client

| Check | Observation |
| --- | --- |
| Model inventory | All six original translation weight files matched their published SHA-256 values. Tiny, Small and Base passed offline verification. A partial cache fetched the missing vocabulary and configuration, then verified offline |
| Inference | Fluid Speech Pro INT8 and Silero VAD ran through ort. The six exported Marian FP32 pairs of encoder and decoder graphs loaded and returned text in the expected destination language for an illustrative sentence each. The outputs differed across models. Translation fidelity requires a larger review |
| Speech replay | A synthetic 16 kHz WAV with three separated utterances produced Spanish → English, English → Spanish and French original. Decoding the three languages as one uninterrupted clip had distorted the French portion |
| Desktop | GTK settings, Ctrl+S, Alt+P, a changed model and a changed foreground color passed on private Xvfb with xcompmgr and on headless Sway. On X11 an invalid external edit kept the previous valid values |
| Audio | A private PulseAudio null sink supplied synthetic speech to the X11 client through its microphone interface. The screen showed bilingual text, model timings and a live font-size change. Stop released the capture source. No physical microphone was opened for these checks |
| Tray | A Rust test created a private D-Bus watcher, verified registration and activation, and checked the four menu entries. This does not establish compatibility with every desktop panel |
| Renderer | Fixed-font snapshots and the workspace tests passed. The native rendering crates are unchanged from the [previous platform tests](BACKENDS.md) |

### Language decisions

A separate test played 60 labelled files from the earlier Fluid evaluation set, six each in English, Spanish, French, German, Italian, Portuguese, Polish, Dutch, Russian and Czech. It ran one Fluid transcription per file and then the Rust routing policy. Eight of the twelve English and Spanish files selected the correct translation direction, four were withheld and none of the 48 files in the other languages triggered a translation. The acceptance rate on target-language files was 66.7%. This check used file-level decisions without partial history, microphone capture, VAD segmentation or translation quality scoring.

### Performance limits

Single-pass tests of three synthetic phrases with partials and translation disabled measured the following elapsed inference times in milliseconds. Other applications may have been active.

| Encoder threads | Spanish | English | French |
| ---: | ---: | ---: | ---: |
| 1 | 5016 | 4727 | 4694 |
| 2 | 3232 | 2909 | 2820 |
| 4 | 2456 | 2304 | 2087 |
| 6 | 2122 | 2234 | 2011 |

The default caps the encoder at six threads. These three measurements per setting exclude capture, segmentation, translation and rendering. They are insufficient for p95 reporting. CPU recognition still exceeds the provisional latency target. Frequent partial decoding increases work. Disable advances on slower machines. The client has no simultaneous-speaker separation.

## Reproduce

Run the [workspace checks](../CONTRIBUTING.md) first. The pixel comparison requires the exact DejaVu Sans, Noto Color Emoji and Noto Sans CJK JP files listed in the test. The tray test requires dbus-run-session.

```sh
cargo test --locked -p overlay-text pixel_snapshots -- --ignored
cargo test --locked -p live-captions private_panel -- --ignored
target/release/live-captions verify --model tiny
target/release/live-captions --file fixture.wav --metrics --no-overlay
```

To assert both engines report progress, both target languages translate and the last utterance stays original, supply a mono 16 kHz WAV containing a clear sentence each in Spanish, English and French, in that order, separated by silence. Use an absolute path.

```sh
CAPTIONS_WAV=/path/to/fixture.wav cargo test --release --locked -p live-captions --test replay -- --ignored
```

For the optional language test, use a private folder containing a JSON array in `manifest.json` with relative WAV paths under `file` and ISO language codes under `lang`. Include at least one target language. Models and audio are external.

```sh
FLUID_EVAL_DIR=/path/to/labelled-clips cargo test --release --locked -p live-captions labelled -- --ignored --nocapture
```

See [validation criteria](VALIDATION.md) for further tests. Current gaps include sustained ONNX load, physical pen and touch, microphone hardware with this client, accessibility beyond keyboard shortcuts and labels, and display presentation timing.
