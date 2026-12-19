# Notices

Original library, client, test, packaging and extension code uses the [MIT license](LICENSE). Dependencies, runtimes and models retain their licenses. The SDK includes available Cargo dependency notices under `licenses/`. The whatlang 0.18 license comes from the [corresponding source revision](https://github.com/greyblake/whatlang-rs/blob/584009bbdbd715681fc1c144ac986814104bedbc/LICENSE).

| Component | Source and notice |
| --- | --- |
| Fluid Speech Pro by FluidVoice | [Official ONNX model](https://huggingface.co/FluidVoice-Labs/fluid-speech-pro-onnx), CC BY 4.0 |
| Optional Vulkan speech | [Fluid Speech Pro GGUF](https://huggingface.co/FluidVoice-Labs/fluid-speech-pro-gguf) and [parakeet.cpp](https://github.com/mudler/parakeet.cpp) with ggml, installed separately |
| fastText language identification | [lid.176.ftz](https://fasttext.cc/docs/en/language-identification.html), [CC BY-SA 3.0](https://creativecommons.org/licenses/by-sa/3.0/), downloaded separately without modification |
| Silero VAD | [Upstream](https://github.com/snakers4/silero-vad), MIT |
| Tiny and Small v3 | [Model references](docs/MODELS.md), Apache-2.0 as reported by the model cards |
| Base v3 | [Model references](docs/MODELS.md), CC BY 4.0 as reported by the model cards |
| ONNX Runtime | [Microsoft](https://github.com/microsoft/onnxruntime), separately installed |
| GTK4 and libpulse | System libraries, separately installed |

The client creates local ONNX graphs from the translation weights. The SDK excludes all model weights, generated ONNX graphs, GTK4, libpulse and ONNX Runtime. Preserve upstream attribution and review the applicable terms before redistributing those components.
