# Implementation and release plan

| Area | Implementation | Next verification |
| --- | --- | --- |
| Rendering | Rust layout, rasterization, expiration, bounded updates and glyph snapshots | Recheck pinned fonts after renderer changes |
| X11 and Wayland | Passive X11 windows, Layer Shell and GNOME Shell 51 adapter | Physical pen and touch, Plasma X11 and Hyprland input |
| SDK | Rust API, C ABI, examples, packaging and dependency notices | Verify additional architectures before publishing binaries |
| Voice | Rust audio capture, Silero VAD and Fluid Speech Pro INT8 via ort | Improve slow CPU inference and overlapping voices |
| Translation | Six Marian FP32 conversions using Rust and ONNX external weights | Broader bilingual evaluation, decoder caching, quantify memory before loading Base |
| Desktop | GTK4, StatusNotifierItem, TOML reload, two progress meters, explicit capture and preview | Additional panels and accessibility checks |
| Validation | Rust tests and isolated Linux smoke runs | Repeat extended concurrent load testing on the ONNX pipeline |

See [the current report](docs/RESULTS.md), [validation criteria](docs/VALIDATION.md) and [platform matrix](docs/BACKENDS.md). The application is a reference integration. The library remains usable with no speech models installed.
