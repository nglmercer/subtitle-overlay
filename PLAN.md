# Implementation roadmap

The repository includes the native library, C SDK, desktop example, tray and GNOME Shell integration. [Validation results](docs/RESULTS.md) track the checks performed and remaining hardware and human evaluation gates. A phase is complete when its tests pass and its evidence is recorded in the report.

| Phase | Work | Exit criterion |
| --- | --- | --- |
| 0 | Architecture, API contracts, dependency spikes | Confirm available compositor protocols, X11 shape support, and reference model inference |
| 1 | Rust workspace, renderer, layout and mock backend | Unicode fixture snapshots and bounded memory tests |
| 2 | X11 native surface, monitor management | Transparent text and pointer/touch/focus tests on composited X11 |
| 3 | Wayland native layer shell and monitor management | Empty input regions, protocol lifecycle, scale and hotplug tests on KWin and Sway |
| 4 | Public API, timing, multi-monitor, C ABI | Rust and C example clients, clean shutdown and failure tests |
| 5 | Fluid Captions adapter and microphone example | Real live partial/final transcript with other supported languages preserved |
| 6 | Translation workers and bilingual presentation | Both ES/EN directions verified with downloaded models, unknown/other-language cases untouched |
| 6a | Optional Linux Qt desktop settings, tray and TOML profile | Save and reload, preview without audio, tray recovery and explicit start/stop on X11 and Wayland |
| 7 | Integration and optimization | Measured end-to-end latency, GPU/CPU contention, source reconnect, full screen and accessibility validation |
| 8 | GNOME integration | Shell extension tested for each supported shell version, passive input verified |
| 9 | Packaging and release | Reproducible builds, API docs, license review, release artifacts and compatibility matrix |

## Priorities

The library is the primary deliverable. The live-captions application is a reference integration and may use its own process dependencies. Start with CPU rasterization and native surfaces. Implement translation initially against the existing Python/CTranslate2 wrapper semantics and benchmark native integration later.

## Proposed release scope

- **0.1:** X11 and supported Wayland environments, static/timed captions, Rust API.
- **0.2:** C ABI, multilingual live example, local translation, both directions.
- **0.3:** GNOME extension and expanded compositor coverage.

Release versions are planning estimates. Unsupported platforms return actionable errors; document the observed runtime behavior for each release.
