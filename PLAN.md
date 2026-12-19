# Project roadmap

[Release downloads](https://github.com/nglmercer/subtitle-overlay/releases) · [Validation report](docs/RESULTS.md) · [Performance measurements](docs/PERFORMANCE.md)

## What ships in v0.1.0

- A Rust renderer, C ABI v1, native examples and Linux x86-64 SDK.
- Passive X11 and Layer Shell surfaces and a separate GNOME Shell 51 extension.
- A GTK4 app and CLI that share local capture, Fluid recognition, language detection, a short-phrase dictionary and ES ↔ EN translation.
- English and Spanish controls, an optional tray icon, live profile updates and a first-run guide.

The renderer stays usable with no microphone, GTK or model installation. Speech and translation changes belong in the example client.

## Next work and evidence needed

| Area | Next question | How to evaluate |
| --- | --- | --- |
| Short speech | Can we recover more short phrases without translating other languages by mistake? | Compare held-out speakers, negations, shared Portuguese phrases and the [24-clip fixture](examples/live-captions/tests/short.tsv). Score words and meaning as well as route |
| Loading and CPU | How does 20-second reuse affect memory and restart time on smaller machines? | Record initial and repeat latency, idle CPU, peak RSS and memory after expiry for all three presets |
| Translation | Does lower precision help without losing fidelity? | Compare FP32 and candidate exports on identical inputs with blinded bilingual review |
| Reliability | Do voice and translation stay responsive under a sustained GPU workload? | Run the [one-hour workload](docs/VALIDATION.md#performance-targets-provisional) with CPU fallback, queue pressure and device reconnection |
| Desktop compatibility | Which input types and desktops still need physical checks? | Repeat touch and pen tests on hardware, then cover Plasma X11, Hyprland input, different trays and accessibility tools |
| Distribution | Can additional Linux environments use the binaries? | Build and run isolated SDK smoke tests on older glibc baselines and new architectures before advertising support |

The [platform matrix](docs/BACKENDS.md#compatibility-matrix) records tested configurations. Provisional targets and proposed work are separate from measured results.
