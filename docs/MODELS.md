# Local inference and model files

The application runs the recognition, voice activity and translation networks through `ort` on CPU. Build prerequisites and the UI are described in [the project README](../README.md). The native ONNX Runtime library is loaded dynamically. The tested x86-64 host used version 1.32.0 with the bindings' API 28 feature. See [ONNX Runtime releases](https://github.com/microsoft/onnxruntime/releases) for platform builds.

The desktop launcher inherits its environment from the desktop session. One option for a per-user install is to copy the runtime shared object into the application's data directory.

```sh
install -Dm755 /path/to/libonnxruntime.so "${XDG_DATA_HOME:-$HOME/.local/share}/subtitle-overlay/libonnxruntime.so"
target/release/live-captions prepare --model tiny
target/release/live-captions verify --model tiny
```

A profile's `models` field overrides `SUBTITLE_MODELS`. Otherwise the app uses the models directory under its XDG data directory. A development build can reuse an existing workspace `models/` when the XDG cache is absent. The [manifest](../examples/live-captions/models.tsv) records the exact relative path, length in bytes, SHA-256 and pinned URL for each of 37 files. The executable embeds the manifest. Preparation writes verified temporary downloads atomically. Starting inference checks the files for each engine independently. The original-only mode needs no translation files.

## Speech

- [Fluid Speech Pro ONNX](https://huggingface.co/FluidVoice-Labs/fluid-speech-pro-onnx/tree/fa588e9f87f1b9ad0ca2e2d8f7eaf84dc3803581) supplies the INT8 encoder, joint decoder, both external tensor files, vocabulary and configuration. Keep their original filenames together in `onnx/fluid/`. The Rust Parakeet TDT adapter uses 128 mel features and mono audio at 16 kHz.
- [Silero VAD](https://github.com/snakers4/silero-vad/tree/446da2ad95fc90d67a3b12e12ea3f5410b9b3ec4) runs on 512 samples with 64 preceding samples of context and recurrent state. Its file is `onnx/fluid/silero_vad.onnx`.
- `FLUID_THREADS` sets encoder CPU threads from 1 to 12. The default uses up to six available logical CPUs. The joint decoder uses one thread.
- Fluid auto-transcribes 25 model languages. The selected ONNX adapter returns text and timings without a reliable language tag or word confidence score. The app uses whatlang on the unrestricted transcript. A reliable English or Spanish label and at least three words are required. Conflicting reliable partials or five-word windows veto translation. This conservative policy can withhold a valid translation. A missed language switch or incorrect transcription can still produce a false decision.

## Translation

The [ES–EN Translate project](https://github.com/nglmercer/es-en-translate) distributes Marian weights and tokenizers. At the pinned revisions each repository provided Transformers safetensors and a CTranslate2 INT8 export. None provided prebuilt ONNX graphs.

| Preset | Spanish to English | English to Spanish |
| --- | --- | --- |
| Tiny | [es-en](https://huggingface.co/melser/es-en-translate-tiny-es-en-v3/tree/8ce88b6732dda8a72179930cb2c089951cba126e) | [en-es](https://huggingface.co/melser/es-en-translate-tiny-en-es-v3/tree/f329d96d911871b1fcd76ec97e4ec1ef4eb1c60e) |
| Small | [es-en](https://huggingface.co/melser/es-en-translate-small-es-en-v3/tree/ded57cde90ca39f00079b223bc4fa602643689b4) | [en-es](https://huggingface.co/melser/es-en-translate-small-en-es-v3/tree/32df24d4eadae14ef8ed7f18e756fc8bddbec8ba) |
| Base | [es-en](https://huggingface.co/melser/es-en-translate-base-es-en-v3/tree/982e9a4a0b11a4472f1a33e14709185047e3f967) | [en-es](https://huggingface.co/melser/es-en-translate-base-en-es-v3/tree/afe6cecbb53e6706521a94eb952f5f9aec71cbad) |

The [Rust exporter](https://github.com/nglmercer/subtitle-overlay/blob/main/examples/live-captions/src/graph.rs) generates opset 17 graphs specialized for these six checkpoints. Each `hf/<preset>-<route>/` directory contains `encoder.onnx`, `decoder.onnx`, the original FP32 `model.safetensors`, `config.json`, `vocab.json`, `source.spm` and `target.spm`. Both graphs point to validated byte ranges in the original weights using the ONNX external data convention. Moving only the two graphs breaks inference.

The decoder uses two hypotheses, blocks repeated trigrams, and caps decoding at 128 tokens. Source text is split near word boundaries at up to 96 pieces. Base requests the target prefix used by the reference wrapper. Base ES → EN has no literal `>>eng<<` vocabulary entry, so this maps to its unknown token. The model still produced English in the smoke test. This implementation recomputes the decoder prefix at each step. Exact parity with other inference engines or precisions is unverified.
