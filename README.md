# Subtitle Overlay

A native Linux text-overlay library for X11 and Wayland, with an advanced example that displays live speech captions and automatically translates Spanish and English.

**Status:** design and specifications. The library, examples, and validation suite are planned.

## Project goals

- Place antialiased Unicode text over desktop applications on transparent surfaces.
- Guarantee empty input regions and avoid keyboard focus, grabs, desktop reservations and taskbar entries.
- Provide one Rust API and a versioned C ABI, independent of UI toolkits and speech engines.
- Support multilingual live captions using [Fluid Captions](https://github.com/nglmercer/fluid-captions-obs), with local bidirectional ES/EN translation via [ES–EN Translate](https://github.com/nglmercer/es-en-translate).
- Preserve the original transcript for any other recognized language and for uncertain language classifications.

## Documentation

| Document | Purpose |
| --- | --- |
| [PLAN.md](PLAN.md) | Implementation phases, dependencies and completion gates |
| [Architecture](docs/ARCHITECTURE.md) | Components, lifecycle, threading and dependency boundaries |
| [Library specification](docs/LIBRARY.md) | Rust and C APIs, text model and errors |
| [Platform backends](docs/BACKENDS.md) | X11, Wayland, GNOME and compatibility |
| [Rendering](docs/RENDERING.md) | Typography, composition, scaling and performance |
| [Live captions example](examples/live-captions/README.md) | Audio, ASR, translation, routing and user experience |
| [Model integration](docs/MODELS.md) | Existing projects, exact artifacts and inference contracts |
| [Validation](docs/VALIDATION.md) | Integration, safety, latency and accuracy tests |
| [Contributing](CONTRIBUTING.md) | Development and evidence requirements |
| [Licensing](LICENSES.md) | Third-party attribution and model terms |

The core library accepts plain text from any application. Model runtimes and microphone handling belong to the example application. The example supports both translation directions and can operate locally after models have been downloaded.

## Intended workspace

Rust crates: overlay-core, overlay-text, overlay-x11, overlay-wayland, subtitle-overlay and overlay-ffi. Optional integration: GNOME Shell extension. Examples: static text, timed captions, multi-monitor and live-captions.
