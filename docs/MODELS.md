# Local inference and model files

[Installation](INSTALL.md) · [Command line](../examples/live-captions/README.md) · [Benchmarks](PERFORMANCE.md) · [Licenses](../LICENSES.md)

## Download sizes

The download estimate comes from the [pinned manifest](../examples/live-captions/models.tsv). Each Marian preset includes both language directions. Installed files are reused. Values are decimal GB and exclude generated graphs, the optional Vulkan installation and ONNX Runtime.

| Selection | Download from an empty folder | What it adds |
| --- | ---: | --- |
| Original only | 0.80 GB | Fluid INT8, vocabulary, configuration and Silero VAD |
| Tiny | 1.36 GB | Speech, language detection and 0.56 GB of translation files |
| Small | 1.43 GB | Speech, language detection and 0.63 GB of translation files |
| Base | 2.67 GB | Speech, language detection and 1.87 GB of translation files |

Start with Tiny. To change presets, prepare the desired pair while the microphone is off. If you use the command line, specify `--mode bilingual` to override a saved original-only profile. No microphone or model download is needed for `preview`.

## Runtime and storage

The desktop and CLI try Vulkan for speech first. Voice activity detection, Marian translation and the CPU recognition fallback run through `ort` on CPU. Build prerequisites and the UI are described in [the project README](../README.md). The native ONNX Runtime library is loaded dynamically. The tested x86-64 host used version 1.32.0 with the bindings' API 28 feature. See [ONNX Runtime releases](https://github.com/microsoft/onnxruntime/releases) for platform builds.

On Linux x86-64 with glibc, **Prepare & save** and the CLI `prepare` command install the pinned runtime before the selected models. From a checkout run

```sh
target/release/live-captions prepare --model tiny --mode bilingual
```

In an unpacked SDK use `./bin/live-captions`. Preparation reuses a valid installed library, then tries the SDK's `lib/libonnxruntime.so`. Otherwise it downloads the [official 1.32.0 Linux x64 archive](https://github.com/microsoft/onnxruntime/releases/download/v1.32.0/onnxruntime-linux-x64-1.32.0.tgz) (13.43 MB). Only the regular file `lib/libonnxruntime.so.1.32.0` is extracted. The client checks its 34,824,680 bytes and SHA-256 against the manifest before atomically replacing `$XDG_DATA_HOME/subtitle-overlay/libonnxruntime.so` (normally `~/.local/share/subtitle-overlay/libonnxruntime.so`). Run `verify` with the same options for an offline integrity check. Run `prepare` again to repair damaged files.

Set `ORT_DYLIB_PATH` to override loading with a compatible custom build. Preparation and verification always manage the pinned copy independently. With the variable unset, the loader tries the verified app data copy, the verified SDK copy relative to the running executable, then the system name `libonnxruntime.so`.

The CLI flag `--models PATH` overrides the profile's `models` field. That field takes priority over `SUBTITLE_MODELS`. The installed default is `$XDG_DATA_HOME/subtitle-overlay/models`, usually `~/.local/share/subtitle-overlay/models`. A development build can reuse an existing workspace `models/` when the XDG cache is absent.

The [manifest](../examples/live-captions/models.tsv) records the exact relative path, length in bytes, SHA-256 and pinned URL for each of 42 files. The executable embeds the manifest. Preparation writes verified temporary downloads atomically. Loading each engine verifies its own files.

The desktop can retain an initialized engine for 20 seconds after capture stops. Reuse checks its model directory, preset and file metadata including device, inode, size and change time. An incompatible or incomplete model set is discarded. A stopped or failed GPU worker is probed again at the next start. New loads still verify the pinned digests. The original-only mode needs no translation files.

## Remote speakers

Select **System or app audio** or **Microphone + system or app**, enable **Identify remote speakers** and use **Prepare & save**. The CLI equivalents are

```sh
target/release/live-captions prepare --source system --diarize --mode original
target/release/live-captions verify --source system --diarize --mode original
target/release/live-captions --source both --diarize --mode original
```

The manifest pins the 26,485,264-byte [3D-Speaker English VoxCeleb ERes2Net model](https://github.com/k2-fsa/sherpa-onnx/releases/download/speaker-recongition-models/3dspeaker_speech_eres2net_sv_en_voxceleb_16k.onnx) at `onnx/speaker.onnx`. The Rust front end converts 16 kHz samples to 80 log mel bands with utterance mean subtraction. ONNX Runtime uses CPU to produce one normalized 192-dimensional vector per completed remote segment. For segments longer than two seconds it uses the central two seconds to bound CPU work. Enrollment uses the entire reference up to five seconds. The similarity score averages cosine similarity to the centroid and the best match among that centroid and up to four recent samples. The closest match meeting `diarization.similarity_threshold` (default 0.6) wins. When no match qualifies, a segment shorter than 1.25 seconds including padding, or one reaching 80% of the threshold for the last voice, can continue the preceding turn within eight seconds. These uncertain assignments leave the centroid unchanged. Brief replies from a different person may inherit the preceding name. A limit of one keeps a single identity for a presenter. Lower values group more voices together. The same threshold applies to enrolled names. After 30 minutes of inactivity a centroid expires. At `diarization.max_speakers` (default 8), a new voice replaces the least recently used centroid.

### Enrollment

Play about five seconds of one person speaking while running the first command, or use the second with a mono PCM16 16 kHz WAV. Each command saves a reference for subsequent sessions.

```sh
target/release/live-captions enroll --name Alex --source system
target/release/live-captions enroll --name Sam --file sam.wav
```

Use `--source mic` to record locally. Live enrollment records five seconds. File enrollment uses the first five seconds and requires at least two. Only the embedding is saved under `$XDG_DATA_HOME/subtitle-overlay/speakers/` (normally `~/.local/share/subtitle-overlay/speakers/`). Remove the name from `[speakers.enrolled]` in the profile and delete its JSON file to erase a reference. Numbered labels are session-local. Short turns, noise and overlapping voices can cause assignment errors.

## Speech

- [Fluid Speech Pro ONNX](https://huggingface.co/FluidVoice-Labs/fluid-speech-pro-onnx/tree/fa588e9f87f1b9ad0ca2e2d8f7eaf84dc3803581) supplies the INT8 encoder, joint decoder, both external tensor files, vocabulary and configuration. Keep their original filenames together in `onnx/fluid/`. The Rust Parakeet TDT adapter uses 128 mel features and mono audio at 16 kHz.
- [nnnoiseless](https://github.com/nglmercer/nnnoiseless/tree/34818a7e25b6e8dc53ba9fcc5c710ec3918af32e) supplies the built-in RNNoise filter and the Rust inference engine for optional FastEnhancer Large. FastEnhancer Nano uses the existing ONNX Runtime and adds 145,200 bytes at `onnx/denoise/nano.onnx`. Selecting Large adds a 2,089,274-byte download at `onnx/denoise/large.onnx`. All three filters run at 48 kHz with streaming conversion from and back to 16 kHz.
- [Silero VAD](https://github.com/snakers4/silero-vad/tree/446da2ad95fc90d67a3b12e12ea3f5410b9b3ec4) runs on 512 samples with 64 preceding samples of context and recurrent state. Its file is `onnx/fluid/silero_vad.onnx`. A single thread handles each 32 ms block. This avoids keeping a second thread spinning between blocks.
- `FLUID_THREADS` sets encoder CPU threads from 1 to 12. The default uses up to six available logical CPUs. The joint decoder uses one thread. After checksum verification, Rust requests INT8 computation on both pinned graphs' MatMulNBits nodes with `accuracy_level=4`. The [runtime selects the available kernel](https://github.com/microsoft/onnxruntime/blob/main/onnxruntime/contrib_ops/cpu/quantization/matmul_nbits.cc). This can change recognition. A private temporary directory contains the modified graphs and hard links to the original external tensors during session creation. Read-only directories and initialization failures fall back to the original graphs. Set `FLUID_REFERENCE=1` to force the published graphs.
- Fluid auto-transcribes 25 model languages. The selected ONNX adapter returns text and timings without a reliable language tag or word confidence score. The app classifies the unrestricted transcript locally using the [fastText language identification model](https://fasttext.cc/docs/en/language-identification.html) with Rust inference. Run `prepare` once after upgrading to install `lid/lid.176.ftz` (917 KiB). A missing or invalid file falls back to whatlang's stricter three-word policy. Capture never fetches a model.
- An exact-match [phrase list](../examples/live-captions/src/phrases.rs) maps common short utterances in either direction before classification. It preserves accents, normalizes case and spacing, handles terminal punctuation and rejects conflicting partial evidence. In original-only mode the app skips these mappings. It contains 333 directional keys. The shared Spanish and Portuguese expressions “Por favor” and “De nada” require independent Spanish evidence from a partial of the same utterance. The dictionary cannot recover words misheard by the recognizer.
- The fastText policy requires at least two words containing letters and a top score of at least 0.60 for Spanish or English. Conflicting partials (0.90) and five-word windows (0.85) veto translation. Ambiguous phrases, mixed speech and other languages keep the original. These thresholds are heuristics. Short phrases, names and transcription errors can still lead to a missed or incorrect translation.

## Optional Vulkan speech

The tested ONNX Runtime distribution reports only CPUExecutionProvider. The optional Vulkan path uses [Fluid Speech Pro GGUF](https://huggingface.co/FluidVoice-Labs/fluid-speech-pro-gguf) with the native [parakeet.cpp ABI 11](https://github.com/mudler/parakeet.cpp/blob/2eac2e77d9c7ef8899f7a86a46e693ac5ac1a5cd/include/parakeet_capi.h). It requires an existing trusted Linux installation. The application invokes its own Rust worker and loads the native library directly. No separate caption server is required.

Set `FLUID_DIR` to the installation root or use the default `$XDG_DATA_HOME/fluid-captions` (normally `~/.local/share/fluid-captions`). The expected layout matches [Fluid Captions](https://github.com/nglmercer/fluid-captions-obs/tree/bd9e189579d4d79d70672850a2a3f7487bd04370/fluid-captions).

- `vendor/parakeet.cpp/build/libparakeet.so` and matching ggml shared libraries including the Vulkan backend
- `models/fluid-speech-pro-q8_0.gguf` and `models/silero-vad-f16.gguf` matching the size and SHA-256 checks in the worker

Keep the CPU models prepared. The desktop migrates older profiles by ignoring `speech_device` and omitting it on save. For CPU diagnostics use `--speech-device cpu` on a CLI replay. The worker probes the device with a second of generated silence and requires Vulkan0. Audio segmentation still uses Silero ONNX. Only speech segments travel over a private socket. A missing installation, failed probe, timeout or worker failure selects CPU for the rest of the session. The initial response timeout is 20 s. The transcription read timeout is 8 s. A failed segment is retried locally on CPU. Allow extra time for the initial CPU load.

## Translation

### Choosing an engine

Marian remains the default CPU engine. The top-level `model` setting chooses its Tiny, Small or Base preset. Select the translation engine in **Voice & translation** or add this table to the end of the [TOML profile](../examples/live-captions/config.example.toml).

```toml
[translation]
engine = "hymt"
gpu = "auto"
target_lang = "fr"
```

The following measurements compare Spanish → English on FLORES200. Throughput is in generated tokens per second.

| Translation model | chrF++ | CPU tok/s | GPU tok/s |
| --- | ---: | ---: | ---: |
| Marian v67 INT8 | 47.64 | 117 | — |
| HY-MT1.5-1.8B Q2_K imatrix (777 MB GGUF) | 54.36 | 25.8 (8 cores) | 127–145 (Vulkan/CUDA) |

The default `target_lang = "auto"` keeps automatic ES ↔ EN routing. Fixed `"es"` and `"en"` retain the language checks and dictionary, leaving speech already in the target language unchanged. For other targets, HY-MT sends each final transcript directly to the translator. The ES/EN dictionary and fastText checks are skipped. The [33 target codes](../examples/live-captions/src/config.rs) follow the [HY-MT model card](https://huggingface.co/tencent/HY-MT1.5-1.8B). Speech recognition coverage is unchanged.

### HY-MT draft setup

**Publication pending.** The GGUF URL in `models.tsv` is a placeholder. Automatic GGUF download stays disabled until the publisher supplies the final byte count and SHA-256. Before release, pin the revision, replace the estimate and `PENDING`, remove the temporary local override and validate real translations on CPU and Vulkan.

Until then, use Marian or place a trusted copy at `hymt/HY-Q2_K-imat.gguf` under the selected models directory. Export its independently verified lowercase SHA-256 as `HYMT_GGUF_SHA256` for preparation, verification and every launch, including the desktop. With the sample profile saved at the default location, run from the workspace root

```sh
target/debug/live-captions prepare --mode bilingual
target/debug/live-captions verify --mode bilingual
target/debug/live-captions translate es-fr "Buenos días"
```

Preparation downloads the selected [official llama.cpp b7400 Ubuntu x64 archives](https://github.com/ggml-org/llama.cpp/releases/tag/b7400) and checks their sizes and SHA-256 digests. `gpu = true` selects Vulkan with `-ngl 99`. `gpu = false` selects the CPU build with `-ngl 0`. The default `"auto"` prepares both and tries CPU if Vulkan fails to start. CUDA throughput above is a benchmark reference. The app ships no CUDA installer.

The session unpacks verified binaries into a private temporary directory under the models folder, which must allow writes and execution. One child serves both directions on an ephemeral 127.0.0.1 port. Requests go to `/v1/chat/completions` with a prompt such as `Translate to French: Buenos días`. A dead child gets one restart and one retry. Failures or expired captions retain the original text. Stopping translation closes the child and removes the temporary files.

### Marian presets

The [ES–EN Translate project](https://github.com/nglmercer/es-en-translate) distributes Marian weights and tokenizers. At the pinned revisions each repository provided Transformers safetensors and a CTranslate2 INT8 export. None provided prebuilt ONNX graphs.

| Preset | Spanish to English | English to Spanish |
| --- | --- | --- |
| Tiny | [es-en](https://huggingface.co/melser/es-en-translate-tiny-es-en-v3/tree/8ce88b6732dda8a72179930cb2c089951cba126e) | [en-es](https://huggingface.co/melser/es-en-translate-tiny-en-es-v3/tree/f329d96d911871b1fcd76ec97e4ec1ef4eb1c60e) |
| Small | [es-en](https://huggingface.co/melser/es-en-translate-small-es-en-v3/tree/ded57cde90ca39f00079b223bc4fa602643689b4) | [en-es](https://huggingface.co/melser/es-en-translate-small-en-es-v3/tree/32df24d4eadae14ef8ed7f18e756fc8bddbec8ba) |
| Base | [es-en](https://huggingface.co/melser/es-en-translate-base-es-en-v3/tree/982e9a4a0b11a4472f1a33e14709185047e3f967) | [en-es](https://huggingface.co/melser/es-en-translate-base-en-es-v3/tree/afe6cecbb53e6706521a94eb952f5f9aec71cbad) |

The [Rust exporter](https://github.com/nglmercer/subtitle-overlay/blob/main/examples/live-captions/src/graph.rs) generates opset 17 graphs specialized for these six checkpoints. Each `hf/<preset>-<route>/` directory contains `encoder.onnx`, `decoder.onnx`, the original FP32 `model.safetensors`, `config.json`, `vocab.json`, `source.spm` and `target.spm`. Both graphs point to validated byte ranges in the original weights using the ONNX external data convention. Moving only the two graphs breaks inference.

The translator uses up to three available CPU threads for Tiny and four for Small and Base per session. `CAPTIONS_MT_THREADS` overrides this setting from 1 to 12. Tokenizer parsing overlaps ONNX session creation. The two directions load independently. See [local performance tests](PERFORMANCE.md).

The decoder uses two hypotheses, blocks repeated trigrams, and caps decoding at 128 tokens. Source text is split near word boundaries at up to 96 pieces. Base requests the target prefix used by the reference wrapper. Base ES → EN has no literal `>>eng<<` vocabulary entry, so this maps to its unknown token. The model still produced English in the smoke test. The encoder projects cross-attention keys and values once per input. Each decoder invocation batches the active hypotheses, accepts the previous self-attention keys and values and returns the new token's projections. The beam search keeps the cache belonging to each selected parent. See [timings and text comparisons](RESULTS.md#translation-engines).
