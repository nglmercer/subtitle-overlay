# Licenses and third-party notices

[Linux archive contents](README.md#native-sdk) · [Model manifest](examples/live-captions/models.tsv) · [Model revisions](docs/MODELS.md#translation)

## Included in the release

Original library, client, test, packaging and extension code uses the [MIT license](LICENSE). Dependencies, runtimes and models retain their licenses. The SDK includes available Cargo dependency notices under `licenses/`. The whatlang 0.18 license comes from the [corresponding source revision](https://github.com/greyblake/whatlang-rs/blob/584009bbdbd715681fc1c144ac986814104bedbc/LICENSE).

The Linux archive includes the C header, client, native executables and shared library. The extension ZIP includes its own copy of `LICENSE`. The release checksums cover the archive and extension. In a source checkout, `Cargo.lock` identifies the Rust packages used by the build.

The client includes the default RNNoise weights from [nnnoiseless](https://github.com/nglmercer/nnnoiseless/blob/34818a7e25b6e8dc53ba9fcc5c710ec3918af32e/COPYING) (BSD-3-Clause).

The x86-64 SDK packager checks `ORT_DYLIB_PATH` or the application data directory for the manifest-pinned [Microsoft ONNX Runtime 1.32.0](https://github.com/microsoft/onnxruntime/releases/download/v1.32.0/onnxruntime-linux-x64-1.32.0.tgz). When bundled, its MIT license and third-party notices are under `licenses/onnxruntime/`.

## Installed separately

| Component | Source and notice |
| --- | --- |
| Fluid Speech Pro by FluidVoice | [Official ONNX model](https://huggingface.co/FluidVoice-Labs/fluid-speech-pro-onnx), CC BY 4.0 |
| Optional Vulkan speech | [Fluid Speech Pro GGUF](https://huggingface.co/FluidVoice-Labs/fluid-speech-pro-gguf) and [parakeet.cpp](https://github.com/mudler/parakeet.cpp) with ggml, installed separately |
| fastText language identification | [lid.176.ftz](https://fasttext.cc/docs/en/language-identification.html), [CC BY-SA 3.0](https://creativecommons.org/licenses/by-sa/3.0/), downloaded separately without modification |
| Optional FastEnhancer Nano and Large | [Model catalog and provenance](https://github.com/nglmercer/nnnoiseless/blob/34818a7e25b6e8dc53ba9fcc5c710ec3918af32e/docs/models.md) |
| Silero VAD | [Upstream](https://github.com/snakers4/silero-vad), MIT |
| Tiny and Small v3 | [Model references](docs/MODELS.md), Apache-2.0 as reported by the model cards |
| Base v3 | [Model references](docs/MODELS.md), CC BY 4.0 as reported by the model cards |
| GTK4 and libpulse | System libraries, separately installed |

## Generated files

The client creates local ONNX graphs from the translation weights. The SDK excludes separately downloaded model weights, generated ONNX graphs, GTK4 and libpulse. Preserve upstream attribution and review the applicable terms before redistributing those components.
