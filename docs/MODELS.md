# Model and service integration

## Speech and language identification

[Fluid Captions for OBS](https://github.com/nglmercer/fluid-captions-obs/tree/bd9e189579d4d79d70672850a2a3f7487bd04370) provides an independent Bun/TypeScript engine with WebSocket protocol v1. Reuse that engine through its existing client contract instead of rewriting ASR or importing OBS plugin components.

- GET /health, WebSocket /events (JSON hello, config, source, status, segment), /audio?source=ID (binary float32 little-endian mono 16 kHz).
- Segment contains id, source, state partial/final, start/end in audio seconds, text, lang, langConf, words, spans and stable count.
- Engine defaults to partial interval 1000 ms, min pause 400 ms, maximum utterance 15 s, VAD threshold 0.5.
- [Fluid Speech Pro GGUF](https://huggingface.co/FluidVoice-Labs/fluid-speech-pro-gguf) Q8_0 (~941 MB), SHA-256 1b9c613fe3b058895885105e696c203a1a0b47c37eace80d18b51e20dcdc5ffd as pinned by upstream. Silero VAD F16 SHA-256 8160489282352accc0e95925c2f6bf3d76fb8f7bccdce5c7e46808cb15e8443c. Use upstream fetch and parakeet setup scripts (C ABI 11 at reference commit).
- 25 supported languages: bg hr cs da nl en et fi fr de el hu it lv lt mt pl pt ro sk sl es sv ru uk. ELD covers 24 of these; Maltese language labeling is unreliable. Languages beyond ASR coverage have no transcription guarantee.
- Upstream ELD smooths five-word windows, merges short spans and inherits previous language on unreliable short utterances. Its langConf is a relative margin or dominant word share. Classifying solely on this number can mistranslate ambiguous speech or code-switching. Before enabling translation for uncertain spans, extend upstream protocol or add a local ELD adapter that exposes evidence (reliable flag, candidate scores/margin, per-span evidence, sticky/provisional origin), calibrated using multilingual held-out speech. The v1 client requires unrestricted detection, a single consistent span, at least three words and a margin strictly above 0.55 for three to five words or above 0.5 for longer segments. These thresholds filter inherited and unreliable labels. They also trade coverage of short phrases for fewer false translations.
- The client also checks that the word texts joined by spaces match the transcript, that each word has a finite confidence in [0, 1] and that the arithmetic mean reaches 0.85 for a language margin at or below 0.55 or 0.70 otherwise. These are empirical safeguards against fluent-looking recognition errors. The numbers are specific to the tested protocol and model.
- A multi-span revision or two qualifying languages for one segment suppress translation for the rest of that segment. The detector sees partials even when their display is disabled. It tracks up to 32 unfinished segment IDs per source and clears evidence on finalization or reconnect. An absent or ambiguous label alone cannot select a translation direction. The final transcript remains the authority for the original text. For unsupported speech that ASR misrecognizes, measure errors and do not claim universal language rejection.

See [local integration results](RESULTS.md) for BC-250 observations. Use the existing license and attribution for the model.

## Local translation

[ES–EN Translate](https://github.com/nglmercer/es-en-translate/tree/4b3c47883816f484c210c7cd827ff7fc8211177a) includes inference source and a [benchmark dashboard](https://nglmercer.github.io/es-en-translate/). The six v3 Hugging Face model repositories expose INT8 CTranslate2 and Transformers artifacts. The following revisions and INT8 paths were confirmed via Hub metadata.

| Preset/direction | Hugging Face repository | Revision | INT8 directory |
| --- | --- | --- | --- |
| Tiny EN → ES | [melser/es-en-translate-tiny-en-es-v3](https://huggingface.co/melser/es-en-translate-tiny-en-es-v3) | f329d96d911871b1fcd76ec97e4ec1ef4eb1c60e | ctranslate2/tiny-en-es-int8 |
| Tiny ES → EN | [melser/es-en-translate-tiny-es-en-v3](https://huggingface.co/melser/es-en-translate-tiny-es-en-v3) | 8ce88b6732dda8a72179930cb2c089951cba126e | ctranslate2/tiny-es-en-int8 |
| Small EN → ES | [melser/es-en-translate-small-en-es-v3](https://huggingface.co/melser/es-en-translate-small-en-es-v3) | 32df24d4eadae14ef8ed7f18e756fc8bddbec8ba | ctranslate2/small-en-es-int8 |
| Small ES → EN | [melser/es-en-translate-small-es-en-v3](https://huggingface.co/melser/es-en-translate-small-es-en-v3) | ded57cde90ca39f00079b223bc4fa602643689b4 | ctranslate2/small-es-en-int8 |
| Base EN → ES | [melser/es-en-translate-base-en-es-v3](https://huggingface.co/melser/es-en-translate-base-en-es-v3) | afe6cecbb53e6706521a94eb952f5f9aec71cbad | ctranslate2/base-en-es-int8 |
| Base ES → EN | [melser/es-en-translate-base-es-en-v3](https://huggingface.co/melser/es-en-translate-base-es-en-v3) | 982e9a4a0b11a4472f1a33e14709185047e3f967 | ctranslate2/base-es-en-int8 |

Each directory contains model.bin, config.json, shared_vocabulary.json, source.spm, target.spm and tokenizer metadata. Download allowlisted files at a pinned revision with progress, verified hashes from a generated manifest, staging directory and atomic publication. Verify completeness before loading; preserve working cached models on failure. Provide opt-in download command and offline mode. Tiny is a provisional lower-latency default; users can select other sizes after benchmarking. Never automatically download all six.

### Inference contract

Follow upstream [translate.py](https://github.com/nglmercer/es-en-translate/blob/4b3c47883816f484c210c7cd827ff7fc8211177a/artifacts/es-en-translate/translate.py): source SentencePiece encoding, explicit target prefix for Base (>>spa<< EN→ES, >>eng<< ES→EN), conditional source EOS per config add_source_eos, CTranslate2 translate_batch and target SentencePiece decoding after filtering special tokens. Tiny and Small use their own directional artifacts without Base prefixes. Preserve punctuation and verify output with upstream parity fixtures for all six models. Set beam 2 initially, test beam 1 for latency. Bound source and decoding length; split long utterances on safe sentence/token boundaries without truncating user text silently.

Use persistent worker(s), tokenizer and Translator instances keyed by exact model/direction. Initial portable CPU INT8 path via Python with CTranslate2/SentencePiece; evaluate C++ ABI/native adapter later. ASR on parakeet Vulkan can coexist with MT on CPU on AMD BC-250. CUDA is an optional MT device where supported; Vulkan MT support is not assumed. Choose thread caps through measurements. Define local JSON-lines protocol with request id, generation, source, segment id, revision, direction, text and deadline; response carries matching identifiers, translated text or typed error, model revision, latency. Bound line length and timeouts. Workers keep diagnostic logs on stderr and protocol frames on stdout. Restart crashed worker with bounded backoff. Do not invoke the upstream one-shot script for every segment.

The model cards advertise Apache-2.0 for Tiny/Small and CC BY 4.0 for Base. See LICENSES.md for redistribution review. All six exports have passed local inference smoke tests. Check parity when changing inference runtimes.
