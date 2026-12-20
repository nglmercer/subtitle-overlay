# Validation report

For the latest measurements against `3d00f66`, see [startup, CPU use, translation and short speech](PERFORMANCE.md). The tables below record earlier stages on the same host.

The desktop client migrated to Rust and ONNX Runtime. These checks were performed on CachyOS x86-64, AMD BC-250, Rust 1.100.1, GTK 4.24 and ONNX Runtime 1.32.0. The ONNX sessions used the CPU. The [earlier validation report](https://github.com/nglmercer/subtitle-overlay/blob/9f40066/docs/RESULTS.md) covers a different speech pipeline. Its one-hour concurrent measurements, microphone run and translation review cannot establish performance or quality for the current application.

## Release checks for v0.2.0

On the AMD BC-250 host, the locked Rust 1.100.1 release build ran FastEnhancer Nano with Silero and Fluid on CPU. The inputs came from [nnnoiseless at the pinned revision](https://github.com/nglmercer/nnnoiseless/tree/34818a7e25b6e8dc53ba9fcc5c710ec3918af32e/web/public). FFmpeg converted them to 16 kHz mono PCM16 WAV.

- The first four seconds of `audio/es-mx.wav` produced two final captions with partials disabled.
- Three seconds each of the desk, road, laptop and shower recordings, concatenated in that order, produced no captions.
- The workspace suite passed 32 tests. Separate checks covered Nano and Large stream alignment and the English and Spanish GTK form.

These short replays check that the feature works. They do not measure false-positive rates or live microphone quality.

## Release checks for v0.1.0

| Check | Scope and result |
| --- | --- |
| Build | Rust formatting, Clippy with warnings denied and 28 default workspace tests passed. The 15 opt-in tests require separate runs |
| Display | English and Spanish settings and the native overlay were captured with isolated displays. The [Wayland screenshot](wayland.png) uses a fullscreen player on Sway with synthetic Spanish speech |
| Translation | All 18 fixed translation outputs matched the previous ONNX build. See [warm timings](PERFORMANCE.md#translation) |
| Routing | Both speech backends routed 24 ES/EN recordings and held 96 other-language recordings. Four of 24 short synthetic clips still had routing or delivery errors on each backend |
| Recovery | A private Vulkan worker was stopped during capture. CPU retried the next utterance, the audio stream stayed open, and a new session returned to Vulkan |
| Distribution | The Linux archive targets x86-64. The binaries reference GLIBC_2.43. See [installation](INSTALL.md) for the source build and external dependencies |

These checks used files and a private sound server. They do not establish recognition quality on a particular microphone. See the [test checklist](VALIDATION.md) for pending hardware and long-session work.

## Earlier client checks

| Check | Observation |
| --- | --- |
| Model inventory | All six original translation weight files matched their published SHA-256 values. Tiny, Small and Base passed offline verification. A partial cache fetched the missing vocabulary and configuration, then verified offline |
| Inference | Fluid Speech Pro INT8 and Silero VAD ran through ort. The six exported Marian FP32 pairs of encoder and decoder graphs loaded and returned text in the expected destination language for an illustrative sentence each. The outputs differed across models. Translation fidelity requires a larger review |
| Speech replay | A synthetic 16 kHz WAV with three separated utterances produced Spanish → English, English → Spanish and French original. Decoding the three languages as one uninterrupted clip had distorted the French portion |
| Desktop | GTK settings, Ctrl+S, Alt+P, a changed model and a changed foreground color passed on private Xvfb with xcompmgr and on headless Sway. On X11 a mode change updated the sample before saving, Ctrl+S persisted it and an invalid external edit kept the previous valid values |
| Audio | A private PulseAudio null sink supplied synthetic speech to the X11 client through its microphone interface. Changing Tiny to Small, mode, interval and font size kept the same PulseAudio source-output ID. Stop released the capture source. In a separate Breeze Dark run, restarting Vulkan capture in the same GTK process displayed just the translations for Spanish and English and the original for French. The negative slider size warnings did not recur. No physical microphone was opened for these checks |
| Tray | A Rust test created a private D-Bus watcher, verified registration and activation, and checked the four menu entries. This does not establish compatibility with every desktop panel |
| Renderer | Fixed-font snapshots and the workspace tests passed. The native rendering crates are unchanged from the [previous platform tests](BACKENDS.md) |

### Desktop redesign and review

- In a fresh X11 profile, **Prepare & save** verified installed models. Reopening showed Voice with capture off. Switching to Spanish preserved the selected section. With an invalid color, switching language kept the draft and saving left the profile intact.
- On a private PulseAudio source, the release app kept the same capture ID when switching from Spanish to English on Display and back through an external profile edit. Restarting capture in the same process used Vulkan. Separate CPU, Vulkan and unavailable-GPU replays passed. These tests used synthetic audio.
- On headless Sway, the English guide opened, Ctrl+3 selected Text style, Ctrl+S wrote the profile, and an external language, model and color edit reloaded in Spanish. Alt+P showed the native overlay. A private D-Bus watcher read both sets of tray labels and the active microphone action.
- Review found two ways to lose state. Changing language could discard a pending edit, and saving could overwrite a rejected external profile. The form is now validated before switching and saving compares the file with the last accepted version. Typed speech events also keep startup, listening and reconnection independent of translated messages.
- A very short caption lifetime can expire before the translation arrives. The Display hint explains this constraint. Some Xvfb runs using GTK's Cairo renderer logged a GDK frame timing warning during interaction. The functional checks still passed.

### Concurrent loading and short captions

A local harness started a fresh release process for each run, measured wall time through the second ready event (Fluid and both Tiny directions), and timed the first ES → EN result. The same 18-second synthetic ES/EN/FR WAV ran in translation-only mode without an overlay. Each backend ran in the order previous, concurrent, concurrent, previous, previous, concurrent. Values below are medians in milliseconds. The previous binary was built at `247a9ff`.

| Backend | Both ready before | Both ready now | First translation before | First translation now | Whole file before | Whole file now |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Vulkan | 3433 | 2385 | 3672 | 2845 | 4097 | 3239 |
| CPU | 3839 | 2392 | 4260 | 3580 | 5041 | 5113 |

The improvement was concentrated in startup. The CPU file total varied and did not improve in this small sample. File replay runs faster than real time, so these figures cannot predict microphone latency. Running three loaders at once can increase peak memory. The decoder now builds attention histories only for retained, unfinished candidates. The voice activity detector reuses its sample-rate input.

A second 16 kHz replay contained twelve short, separated eSpeak NG utterances. Nine used the dictionary. French and Portuguese stayed original. Fluid heard the Spanish “Adiós” as “I'm yours” and routed it toward Spanish. The phrase list cannot repair that ASR error. On the labelled corpus below, adding the dictionary retained 24 correct ES/EN directions and zero translations among the other 96 recordings with Vulkan.

### Language decisions

The original whatlang policy and the fastText policy were evaluated on the same two groups of 60 labelled recordings using the native Fluid Vulkan recognizer. Each group contained six files each in English, Spanish, French, German, Italian, Portuguese, Polish, Dutch, Russian and Czech. One Fluid transcription per file fed the Rust routing policy.

| Group | Correct ES/EN with whatlang | Correct ES/EN with fastText | Other languages translated by either policy |
| --- | ---: | ---: | ---: |
| Samples | 6/12 | 12/12 | 0/48 |
| Holdout | 8/12 | 12/12 | 0/48 |
| Combined | 14/24 | 24/24 | 0/96 |

Coverage on target languages increased from 58.3% to 100% on this small set. Both sets had been evaluated previously. These are file-level decisions without partial history, real-time VAD segmentation, microphone capture or translation quality scoring. Zero false positives in this sample does not guarantee the same behavior on new speech.

### Translation engines

The [original client](https://github.com/nglmercer/subtitle-overlay/tree/9f40066/examples/live-captions) used CTranslate2. For this comparison a local Rust harness called native CTranslate2 4.9.4 through ct2rs-sys 0.12 with the original INT8 artifacts. The application uses ONNX Runtime 1.32.0 with FP32 weights. Quantization, decoding and runtime all differ. This comparison represents those deployments. CTranslate2 is only a benchmark reference.

Each engine ran separately on CPU. For each model and direction the test warmed three fixed sentences, then timed three passes in order, one sentence per call. Each cell below is the median of nine calls in milliseconds, including SentencePiece encoding and decoding. Both used two CPU threads, beam width two, a 128-token limit, blocked repeated trigrams, source EOS and the same Base prefixes. Audio, rendering, graph initialization and loading are excluded. The baseline used the translator at `a4b1eb0`. The updated graphs batch both beams and cache attention projections.

| Model and direction | CTranslate2 INT8 | ONNX before | ONNX cached |
| --- | ---: | ---: | ---: |
| Tiny ES → EN | 137 | 279 | 136 |
| Tiny EN → ES | 139 | 315 | 140 |
| Small ES → EN | 144 | 350 | 176 |
| Small EN → ES | 144 | 362 | 179 |
| Base ES → EN | 370 | 958 | 451 |
| Base EN → ES | 317 | 1036 | 433 |

<details>
<summary>Individual warm translation times in milliseconds</summary>

Each row follows the sentence order in the Rust benchmark, repeated three times.

| Implementation | Model and direction | Times |
| --- | --- | --- |
| CTranslate2 | tiny es-en | 214, 147, 137, 231, 115, 106, 170, 112, 116 |
| CTranslate2 | tiny en-es | 176, 185, 139, 154, 117, 105, 150, 109, 108 |
| CTranslate2 | small es-en | 231, 162, 123, 205, 133, 117, 218, 144, 121 |
| CTranslate2 | small en-es | 162, 144, 144, 173, 138, 128, 156, 129, 150 |
| CTranslate2 | base es-en | 448, 425, 370, 502, 322, 279, 436, 325, 282 |
| CTranslate2 | base en-es | 327, 296, 278, 329, 298, 317, 395, 618, 313 |
| ONNX before | tiny es-en | 503, 279, 196, 490, 272, 197, 499, 279, 217 |
| ONNX before | tiny en-es | 467, 303, 315, 446, 321, 292, 485, 299, 275 |
| ONNX before | small es-en | 631, 350, 264, 627, 344, 270, 687, 379, 263 |
| ONNX before | small en-es | 402, 354, 291, 396, 362, 295, 410, 366, 304 |
| ONNX before | base es-en | 1564, 1020, 958, 1586, 927, 865, 1550, 948, 884 |
| ONNX before | base en-es | 1108, 1036, 858, 1088, 1033, 796, 1124, 1207, 853 |
| ONNX cached | tiny es-en | 231, 133, 109, 224, 136, 103, 220, 137, 99 |
| ONNX cached | tiny en-es | 189, 141, 134, 193, 135, 135, 194, 140, 135 |
| ONNX cached | small es-en | 268, 176, 144, 296, 190, 156, 274, 171, 146 |
| ONNX cached | small en-es | 199, 179, 161, 187, 193, 165, 186, 178, 154 |
| ONNX cached | base es-en | 659, 451, 384, 626, 515, 432, 595, 416, 381 |
| ONNX cached | base en-es | 437, 433, 375, 435, 428, 374, 434, 440, 378 |

</details>

The 1 ms gaps for Tiny are below the observed run-to-run variation. CTranslate2 had lower medians on Small and Base. The updated ONNX application opened one direction in 707/766 ms for Tiny, 724/692 ms for Small and 2131/2113 ms for Base (ES → EN first). The corresponding CTranslate2 opens took 199/186, 181/180 and 424/400 ms. These were single observations with uncontrolled filesystem cache. The ONNX open included verification and graph generation or refresh. The CTranslate2 harness opened prepared models without rechecking hashes.

The updated and baseline ONNX outputs matched on all 18 model/sentence combinations. CTranslate2 and ONNX agreed on 14 of 18, including all six Tiny cases. For “I didn't catch the last part. Could you repeat it?”, Small returned “No entendí la última parte. ¿Podrías repetirla?” with CTranslate2 and “No me di cuenta de la última parte. ¿Podrías repetirla?” with ONNX. The former more directly describes a comprehension problem. The examples are too small for a general translation-quality ranking.

### Speech latency

The Rust benchmark reads a 4.783 s synthetic Spanish clip once, warms the loaded model and times five transcriptions on CPU. Fluid used six encoder threads and one joint thread. The new path requests INT8 arithmetic for both graphs while reusing the original quantized weights. The two runs below used the same executable and changed only `FLUID_REFERENCE`. No capture, VAD, display or translation time is included.

| Graphs | Median | Sorted samples in ms |
| --- | ---: | --- |
| Reference | 2650 ms | 2416, 2525, 2650, 2985, 3044 |
| Accelerated | 767 ms | 753, 762, 767, 831, 1007 |

Compilers and other applications were active on this machine. A separate early reference run measured 1612 ms, and the accelerated path reached 1487 ms during concurrent evaluation. The measurements show variation under load and cannot establish a fixed speedup or microphone-to-display latency. The live endpoint now waits for 320 ms of quiet instead of 416 ms. Shorter pauses may split a sentence.

### Vulkan and CPU fallback

On the AMD BC-250 with Mesa RADV GFX1013, the installed ONNX Runtime exposed only the CPU provider. A Rust probe calling the same parakeet.cpp ABI 11 and Fluid Q8_0 GGUF checkpoint on both devices measured 741 ms on CPU and 119 ms on Vulkan0 (median of five warm calls, 4.783 s Spanish clip). The transcripts matched. Device selection was verified from the backend response. This comparison isolates the device within the GGUF implementation.

The integrated test alternated Vulkan and CPU for three runs each. It processed an 18.005 s ES/EN/FR file as fast as possible with Tiny, no partials and no overlay. The VAD and translator used ONNX Runtime in both cases. Here the CPU recognizer uses ONNX and the GPU recognizer uses GGUF, so these results include differences in model representation and runtime. All three transcripts and both translations agreed on the sample.

| Recognition backend | Median ASR per phrase, 9 observations | Median total file time, 3 runs |
| --- | ---: | ---: |
| CPU ONNX | 917 ms | 5604 ms |
| Vulkan GGUF | 208 ms | 5097 ms |

A separate file-level check called the native Vulkan recognizer directly on the 120 recordings described above, including files longer than the live segment cap. With the original whatlang policy it reproduced the CPU totals in both groups, with no incorrect directions. This is a routing comparison only. It does not establish text equivalence across the corpus.

The file totals include process startup, model preparation and translation. They do not measure latency after live speech ends. In an earlier five-run CPU-only comparison of the application builds, median ASR fell from 2111 to 894 ms per phrase and total file time fell from 7940 to 5743 ms. Other system workloads varied between runs.

A second test pointed the worker to a missing installation and verified CPU recognition. Terminating only the worker after Vulkan readiness also triggered CPU retry. The first retried phrase took 4070 ms including CPU startup. Both expected translations arrived and French stayed original.

### Historical thread sweep

Before acceleration, single-pass tests of three synthetic phrases with partials and translation disabled measured the following elapsed inference times in milliseconds. Other applications may have been active.

| Encoder threads | Spanish | English | French |
| ---: | ---: | ---: | ---: |
| 1 | 5016 | 4727 | 4694 |
| 2 | 3232 | 2909 | 2820 |
| 4 | 2456 | 2304 | 2087 |
| 6 | 2122 | 2234 | 2011 |

The default caps the encoder at six threads. These three measurements per setting exclude capture, segmentation, translation and rendering. They are insufficient for p95 reporting. The full pipeline needs a new p95 latency measurement. Frequent partial decoding increases work. Disable advances on slower machines.

## System audio and remote speakers

On the AMD BC-250, playback of a 16 kHz speech WAV through the default Bluetooth sink produced two Spanish finals with English translations through the dictionary and Marian. A second run used two temporary virtual sinks. The microphone path consumed one monitor while PipeWire captured the other sink. The live overlay accepted IDs 2, 1 and 4 with Remote, You and Remote prefixes. A separate per-application test linked the recorder to the playback stream by PipeWire serial.

In an alternating replay of two recorded voices, the Spanish recording produced two speech segments per turn and the English recording produced one. Native PipeWire and PulseAudio monitor capture both yielded 1, 1, 2, 1, 1, 2. A separate process loaded the enrolled Spanish reference by name. These checks reused recordings. A clipped “Ask” previously created a spurious third cluster. With bounded sample history and short-turn continuity, a release replay of the longer version yielded 1, 1, 2, 2 twice. This small replay does not measure accuracy across unseen voices. Simultaneous speech within one segment receives one label, typically the dominant voice in the excerpt. The client cannot separate overlapping voices in the same input.

In a separate GTK test the registration form recorded five seconds from a virtual output playing the Spanish WAV. A new process using that saved profile labeled both Spanish segments with the registered name. The test reused the recording and did not measure generalization to a different conversation.

### Speaker extraction and inference

Warm release medians in milliseconds on the BC-250, one warm-up and five measured calls per stage. Each WAV represents a single closed segment. Fluid uses the entire Spanish fixture. Tiny translates the harness's fixed sentences independently. RTF divides speaker extraction time by the full input duration.

| Segment | ERes2Net CPU | Speaker RTF | Fluid CPU | Tiny ES → EN | Tiny EN → ES |
| --- | ---: | ---: | ---: | ---: | ---: |
| 2 s | 55.84 | 0.0279 | 323 | 165 | 133 |
| 4 s | 77.06 | 0.0193 | 585 | 203 | 143 |

Full four-second speaker inference took 146–162 ms in initial runs. The final worker uses one centered excerpt of up to two seconds per closed segment. Across the two final runs extraction ranged from 53.32 to 80.66 ms. The benchmark includes filterbank generation and normalization. Prepare the optional model with `target/release/live-captions prepare --source system --diarize` to include this stage in `bench::benchmark`.

### Capture latency

Four repetitions of the same WAV played into a virtual microphone with CPU ASR, original-only mode and partials disabled measured playback launch through final overlay submission. The existing release binary took 2898, 2856, 2944 and 2931 ms. The modified client took 3039, 2969, 2956 and 2921 ms. The median increased by 48 ms, below the 150 ms budget. This includes the spoken phrase and endpoint delay. Physical microphone and display scanout latency were outside this measurement.

## Reproduce

Run the [workspace checks](../CONTRIBUTING.md) first. The pixel comparison requires the exact DejaVu Sans, Noto Color Emoji and Noto Sans CJK JP files listed in the test. The tray test requires dbus-run-session. The localized form test below uses a private X11 display with Xvfb.

```sh
cargo test --locked -p overlay-text pixel_snapshots -- --ignored
cargo test --locked -p live-captions private_panel -- --ignored
GDK_BACKEND=x11 GTK_A11Y=none GSK_RENDERER=cairo xvfb-run -a cargo test --locked -p live-captions --bin live-captions localized_form_roundtrip -- --ignored --test-threads=1
target/release/live-captions verify --model tiny
target/release/live-captions --file fixture.wav --metrics --no-overlay
```

To assert both engines report progress, both target languages translate and the last utterance stays original, supply a mono 16 kHz WAV containing a clear sentence each in Spanish, English and French, in that order, separated by silence. Use an absolute path. The full set of three checks requires the optional Vulkan installation. For the CPU replay alone append `--exact replay`.

```sh
cargo test --locked -p live-captions --bin live-captions spoken_phrases -- --ignored
CAPTIONS_WAV=/path/to/fixture.wav cargo test --release --locked -p live-captions --bin live-captions restart_translation_only -- --ignored
CAPTIONS_WAV=/path/to/fixture.wav cargo test --release --locked -p live-captions --test replay -- --ignored --test-threads=1
```

The [Rust benchmarks](https://github.com/nglmercer/subtitle-overlay/blob/main/examples/live-captions/src/bench.rs) use fixed translation prompts and discard transcribed text. Prepare all three presets before running the translation matrix. Use the same single-utterance mono PCM16 WAV for both speech runs.

```sh
cargo test --release --locked -p live-captions --bin live-captions bench::translation_matrix -- --ignored --nocapture
export CAPTIONS_WAV=/path/to/spanish-16k.wav
FLUID_REFERENCE=1 cargo test --release --locked -p live-captions --bin live-captions bench::benchmark -- --ignored --nocapture
cargo test --release --locked -p live-captions --bin live-captions bench::benchmark -- --ignored --nocapture
```

For the optional language test, use a private folder containing a JSON array in `manifest.json` with relative WAV paths under `file` and ISO language codes under `lang`. Include at least one target language. Models and audio are external.

```sh
FLUID_EVAL_DIR=/path/to/labelled-clips cargo test --release --locked -p live-captions labelled -- --ignored --nocapture
```

See [validation criteria](VALIDATION.md) for further tests. Current gaps include sustained ONNX load, physical pen and touch, microphone hardware with this client, accessibility beyond keyboard shortcuts and labels, and display presentation timing.
