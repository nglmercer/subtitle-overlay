# License and attribution inventory

The original code in Subtitle Overlay is available under the [MIT License](LICENSE). This covers the Rust library, C interface, examples, desktop controls, tests and Shell integration. Third-party components and speech and translation models retain their own terms.

| Component | Reported license / source |
| --- | --- |
| Fluid Captions protocol, engine and client | MIT, nglmercer; see upstream [license inventory](https://github.com/nglmercer/fluid-captions-obs/blob/master/LICENSE.md) |
| Fluid Speech Pro | CC BY 4.0; attribution “Fluid Speech Pro by FluidVoice” |
| parakeet.cpp, Silero VAD, ELD | MIT according to upstream inventory |
| ES–EN Translate Tiny/Small v3 | Apache-2.0 according to model cards |
| ES–EN Translate Base v3 | CC BY 4.0 according to model cards |

The application connects to the independent Fluid Captions service. OBS's GPL-licensed plugin is not required for this example. Preserve notices and attribution if distributing any upstream code or converted weights. Review model source dataset terms, original model licenses, dependency notices and redistribution permission before packaging weights. The repository contains no model weights. The optional desktop app uses PySide6 Essentials and tomli-w installed separately. Consult the [Qt for Python licensing information](https://doc.qt.io/qtforpython-6/licenses.html) and installed package notices before redistributing a bundled runtime.
