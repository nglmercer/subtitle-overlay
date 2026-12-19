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

## Implementation status

All phases have code and repeatable checks in this repository. The following evidence distinguishes implementation from broader release qualification.

| Phases | Evidence | Scope limits |
| --- | --- | --- |
| 0–1 | [Protocol and model choices](docs/MODELS.md), [fixed-font snapshots and stress tests](docs/RESULTS.md) | Exact pixels require the pinned font files |
| 2–3 | [Backend matrix](docs/BACKENDS.md) and [input, lifecycle and output tests](docs/RESULTS.md) | Touch and pressure used virtual devices. Plasma X11 and Hyprland input remain unverified |
| 4 | [Library and ABI contract](docs/LIBRARY.md), [C client](examples/client.c), Rust examples | C callers serialize access per handle |
| 5–6 | [Live client](examples/live-captions/README.md), [speech results](docs/RESULTS.md#speech-calibration), [paired review](docs/RESULTS.md#paired-review) | Fluid can miss overlapping speech. Uncertain segments keep the original. Two reviewed pairs cannot rank the models |
| 6a | [Desktop controls](docs/DESKTOP.md), GUI, AT-SPI, XEmbed and StatusNotifierItem tests | Tray availability depends on the panel |
| 7 | [Timing and concurrent load](docs/RESULTS.md#timing), [recovery](docs/RESULTS.md#input-interruptions-and-overlapping-speech) | The provisional final transcript target was missed under contention. Timings stop at submission |
| 8 | [Shell extension](integrations/gnome-shell/README.md), isolated input and reload checks | GNOME Shell 51 only |
| 9 | [Native SDK](README.md#native-sdk), [build verification](docs/RESULTS.md#build-verification), [notices](LICENSES.md) | Local Linux builds. Models and third-party runtimes remain separate |

## Priorities

The library is the primary deliverable. The live-captions application is a reference integration and may use its own process dependencies. Start with CPU rasterization and native surfaces. Implement translation initially against the existing Python/CTranslate2 wrapper semantics and benchmark native integration later.

## Proposed release scope

- **0.1:** X11 and supported Wayland environments, static/timed captions, Rust API.
- **0.2:** C ABI, multilingual live example, local translation, both directions.
- **0.3:** GNOME extension and expanded compositor coverage.

Release versions are planning estimates. Unsupported platforms return actionable errors; document the observed runtime behavior for each release.
