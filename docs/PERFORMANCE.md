# Live Captions performance

[Capture and idle CPU](#desktop-capture-and-idle-cpu) · [Startup](#fresh-processes) · [Translation](#translation) · [Short speech](#short-speech-and-language-routing) · [Reproduce](#reproduce)

## Choosing settings

- Start with **Tiny**. The warmed ES → EN and EN → ES medians here were 97 and 102 ms. Accuracy depends on the sentence. See the [original engine comparison](RESULTS.md#translation-engines) for earlier paired examples.
- For fewer recognition passes, turn off **Show words as I speak**. Translation-only mode already skips partial transcripts.
- If the first translated line disappears, allow more display time before changing model size. The five-second lifetime includes the wait for translation.
- Compare cold and warm runs separately. Opening the audio input, loading a model and displaying a translated caption are three different measurements.

Measurements on CachyOS x86-64, AMD BC-250, RADV GFX1013 and ONNX Runtime 1.32.0. The baseline is the release build of [`3d00f66`](https://github.com/nglmercer/subtitle-overlay/commit/3d00f66). The updated build is [`80b8307`](https://github.com/nglmercer/subtitle-overlay/commit/80b8307). Both builds used the same local model files. The desktop preferred Fluid GGUF on Vulkan. The CPU path used Fluid INT8 ONNX. Translation used Marian FP32 ONNX on CPU in both cases. All tests used files or a private PulseAudio source. No physical microphone was used.

## Desktop capture and idle CPU

| Private X11 session, Tiny, translation only | Baseline | Updated |
| --- | ---: | ---: |
| Start click to first PulseAudio recording stream | 4564 ms | 264 ms |
| Second start to recording stream | 3061 ms | 115 ms |
| Parent CPU ticks during four seconds of silence | 405 | 11 |
| Same Vulkan worker on restart | No | Yes |

These are single observations. The GUI test used Xvfb, GTK Cairo and a private 16 kHz mono null sink. A script clicked Start and polled the recording stream every 40 ms. The first clip played as soon as the stream opened. The UI showed “¿Me escuchas?” for “Can you hear me?” and “Can you hear me?” for “¿Me escuchan?” after restarting. Both stops closed the stream. The reused GPU process exited after the 20-second cache window. Timing the recording stream measures when the app can receive audio. Displaying a caption still requires speech recognition and an utterance boundary.

In a separate failure test, the private Vulkan subprocess was terminated after the first caption. The existing recording stream stayed open. The next utterance, “¿Me escuchan?”, appeared as “Can you hear me?” with Fluid CPU and the dictionary. The speech meter showed 3254 ms including the CPU model load. Stopping and restarting capture launched a new Vulkan worker and the next English clip appeared in Spanish. An independent headless Sway run checked saving, external language and model edits, live reload and overlay preview.

The parent consumed about 101% then 2.75% of one logical CPU while listening in silence. These percentages use user plus system ticks from `/proc/PID/stat` at 100 Hz and exclude the GPU subprocess and sound server. A separate test processed 64 silent blocks at 32 ms intervals with identical voice decisions.

| Silero threads | Thread spinning | Median µs per block | p95 µs | CPU ticks in 2.048 s |
| ---: | --- | ---: | ---: | ---: |
| 2 | on | 371 | 431 | 204 |
| 1 | on | 383 | 519 | 2 |
| 2 | off | 390 | 602 | 3 |
| 1 | off | 464 | 550 | 3 |

One thread has ample time for each block. The desktop keeps initialized speech and translation models for 20 seconds after capture stops, trading temporary memory use for quick restart. Each capture gets fresh audio, VAD, queues and caption state. The CPU restart test observed both models ready within the first millisecond on reuse, with identical captions across initial, reused and fresh sessions. The CLI releases models on exit.

## Fresh processes

The release test alternated the baseline and updated executables, reversing their order after each pair. Each run started a new process with an isolated profile and replayed the same 18-second Spanish, English and French file with Tiny in translation-only mode as fast as possible. It required the requested speech backend, both translation directions ready, the three expected routes and two translated IDs. Values below are the medians of seven runs in milliseconds since process launch. The filesystem cache was left intact.

| Speech backend | Build | Speech ready | Translation pair ready | Both ready | First translated event | Process exit |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| CPU | Baseline | 1982 | 704 | 1982 | 3137 | 4550 |
| CPU | Updated | 2057 | 680 | 2057 | 3040 | 4423 |
| Vulkan | Baseline | 1956 | 689 | 1956 | 2403 | 2717 |
| Vulkan | Updated | 1888 | 669 | 1888 | 2257 | 2527 |

CPU speech readiness was 75 ms slower in this set even as its first caption arrived 97 ms earlier. In a separate three-run batch the first Vulkan translation went from 2990 to 3245 ms. Launch costs varied with machine load. The clear desktop benefit is accepting audio during startup and reusing engines on a quick restart. These file timings are unsuitable for predicting microphone-to-screen latency.

Additional release replays used the same file in all three display modes. Original only skipped translator initialization and emitted no translations. Bilingual with Small and translation only with Base each delivered the two expected translated IDs and retained the French original. In the Base run the speech worker completed all three segments before the translation pair was ready. The queued translations still arrived before the default five-second lifetime expired.

## Translation

Each direction warmed three fixed sentences and then translated each three times. Each cell is the median of nine calls in milliseconds including tokenization. All 18 combinations of preset, direction and input retained the exact baseline text. This comparison measures output stability on those prompts.

| Preset | ES → EN before | ES → EN after | EN → ES before | EN → ES after |
| --- | ---: | ---: | ---: | ---: |
| Tiny | 140 | 97 | 129 | 102 |
| Small | 174 | 151 | 178 | 131 |
| Base | 436 | 256 | 438 | 271 |

The decoder borrows tensor inputs, reuses position tables, retains selected attention histories in a packed buffer and avoids cloning the history for rejected candidates. Tests compare parent selection, ties, scores, completed paths and cache contents against a copying implementation. Beam width, blocked trigrams, FP32 weights and length limits stay unchanged. Tokenizer loading overlaps ONNX setup. The two directions load concurrently, but each direction creates its encoder and decoder sequentially to limit peak memory.

### Runtime options

This earlier sweep isolated thread and ONNX session settings before the final decoder changes. The three prompts per configuration and direction produced matching output across the nine settings. Times are warm medians in milliseconds. Each pair is ES → EN followed by EN → ES.

| Options | Tiny | Small | Base |
| --- | ---: | ---: | ---: |
| 2 threads, reference | 145 / 150 | 160 / 173 | 433 / 442 |
| 1 thread | 221 / 227 | 279 / 272 | 727 / 715 |
| 3 threads | 107 / 136 | 220 / 143 | 355 / 339 |
| 4 threads | 130 / 170 | 129 / 127 | 278 / 280 |
| 6 threads | 120 / 122 | 264 / 120 | 323 / 329 |
| 2 threads, spinning off | 164 / 162 | 168 / 175 | 426 / 425 |
| 2 threads, memory pattern off | 126 / 143 | 181 / 170 | 422 / 438 |
| 2 threads, weight prepacking off | 220 / 226 | 309 / 261 | 680 / 643 |
| 2 threads, repeat reference | 132 / 142 | 175 / 173 | 382 / 408 |

The defaults cap Tiny at three threads and Small and Base at four, subject to available parallelism. More threads often helped only one direction. Disabling weight prepacking let Tiny ES → EN load in 332 ms versus 549 ms in the repeat reference, but its warm median rose from 132 to 220 ms. Prepacking stays enabled. Load times varied, including a slower single Base ES → EN open of 4437 ms versus 3230 ms in the baseline.

For the CPU speech encoder, five timed warm transcriptions of one 4.783-second Spanish clip produced medians of 748, 1252, 834, 685, 1352 and 695 ms at 6, 2, 4, 8, 12 and 6 threads respectively. The default cap stays at six to leave capacity for translation. On different hardware, compare `FLUID_THREADS` and `CAPTIONS_MT_THREADS` locally.

## Short speech and language routing

The dictionary contains 333 indexed directional keys and two shared expressions that require separate Spanish evidence. It matches entire final transcripts. Case, apostrophes, accents, whitespace, sentence punctuation, mixed language evidence and conflicting partials have dedicated tests. The dictionary bypasses neural translation on a hit.

The [synthetic fixture](../examples/live-captions/tests/short.tsv) includes 12 intended translations and 12 ambiguous, shared or other-language clips. Each run yielded 24 sequential final captions. The score checks routes and delivery separately from translation quality.

| Backend | Build | Correct ES/EN route and delivery | Correctly held original | Dictionary hits |
| --- | --- | ---: | ---: | ---: |
| CPU | Baseline | 10/12 | 9/12 | 8 |
| CPU | Updated | 10/12 | 10/12 | 10 |
| Vulkan | Baseline | 10/12 | 10/12 | 7 |
| Vulkan | Updated | 10/12 | 10/12 | 10 |

Both updated runs missed “Te escucho” and “Hasta mañana” and translated Portuguese “De nada” and Italian “Grazie mille” after speech recognition errors. In another case, Vulkan transcribed “I can hear you” as “I can't hear you”. That counted as a correct direction despite reversing the meaning. Adding guessed corrections for those transcripts risks turning genuine speech into the wrong message.

An exploratory Vulkan pass trimmed each clip around samples with absolute amplitude above 0.005 and varied the leading and trailing silence in milliseconds. The pairs tested were 192/320, 64/160, 128/192, 256/480, 384/640, 512/800, 1024/1024 and 0/0. Removing all margins left five empty transcripts. This probe bypassed live VAD. The app retains its six-block pre-roll and ten-block quiet endpoint.

The updated language policy also ran on the two [previously evaluated groups](RESULTS.md#language-decisions) of 60 recordings. Both Fluid INT8 ONNX on CPU and Fluid GGUF on Vulkan routed 24/24 Spanish and English files correctly and left all 96 files in eight other languages untranslated. That file-level probe excludes segmentation, speech partials and translation. These samples cannot establish accuracy for a new speaker.

The CPU file-level check accepts a directory with a `manifest.json` array of objects containing `file` (a WAV filename) and `lang` (the expected two-letter language code). Run it separately for each labelled group.

```sh
SUBTITLE_MODELS="$PWD/models" FLUID_EVAL_DIR=/absolute/path/to/group \
  cargo test --release --locked -p live-captions --bin live-captions engine::evaluation::labelled -- --ignored --nocapture
```

## Reproduce

From the repository root, prepare the [pinned models and runtime](MODELS.md) first. All benchmarks are opt-in. The matrix needs all three presets. To compare versions, set `CAPTIONS_BASELINE` to an absolute path to the previous release binary. Otherwise only the current binary runs. Use `CAPTIONS_DEVICES=cpu` for machines without the optional native Vulkan installation.

```sh
export SUBTITLE_MODELS="$PWD/models"
export CAPTIONS_DEVICES=cpu,vulkan
export CAPTIONS_WAV=/absolute/path/to/separated-es-en-fr.wav

cargo test --release --locked -p live-captions --test replay -- --ignored --test-threads=1
CAPTIONS_RUNS=7 cargo test --release --locked -p live-captions --test latency -- --ignored --nocapture
cargo test --release --locked -p live-captions --bin live-captions restart_translation_only -- --ignored --nocapture
cargo test --release --locked -p live-captions --bin live-captions vad_cadence -- --ignored --nocapture
cargo test --release --locked -p live-captions --bin live-captions translation_matrix -- --ignored --nocapture

for preset in tiny small base; do
  for route in es-en en-es; do
    CAPTIONS_PRESET="$preset" CAPTIONS_ROUTE="$route" \
      cargo test --release --locked -p live-captions --bin live-captions bench::tuning -- --ignored --nocapture
  done
done

for threads in 6 2 4 8 12 6; do
  FLUID_THREADS="$threads" CAPTIONS_SPEECH_ONLY=1 CAPTIONS_WAV=/absolute/path/to/single-es.wav \
    cargo test --release --locked -p live-captions --bin live-captions bench::benchmark -- --ignored --nocapture
done

cargo test --release --locked -p live-captions --test short -- --ignored --nocapture
```

The replay, restart and latency tests expect three clearly separated utterances in that order, with one final caption per utterance, as mono PCM16 at 16 kHz. For a CPU-only replay, use the exact filter `-- --ignored --exact replay` on the first command. The latency test accepts an odd `CAPTIONS_RUNS` count and a `CAPTIONS_PRESET`. The short test generates its own WAV in a temporary directory using eSpeak NG and SoX. It checks ordering and delivery, reports routing mistakes per clip and counts direct dictionary translations. Different synthesizer versions and voices may change recognition. Model files, native libraries, WAVs and measured test binaries remain outside version control.
