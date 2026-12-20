# Architecture

[Public API](LIBRARY.md) · [Rendering pipeline](RENDERING.md) · [Model files](MODELS.md)

The library handles caption presentation. The optional Live Captions client owns capture, inference and configuration. A host that already has text enters the diagram at the overlay API.

```mermaid
flowchart LR
    App[Host application] --> API[Overlay API]
    CAP[Live captions application] --> API
    API --> Core[Caption state and scheduling]
    Core --> Text[Unicode layout and rasterization]
    Text --> Backend[Platform backend]
    Backend --> X11[X11]
    Backend --> WL[Wayland]
    Backend --> GN[GNOME integration]
    Mic[PulseAudio microphone] --> Audio[Mono 16 kHz PCM16 per input]
    System[PipeWire sink or app / PulseAudio monitor] --> Audio
    WAV[WAV replay] --> Audio
    Audio --> Filter[Optional noise reduction] --> VAD[Silero VAD ONNX]
    Audio -->|Original PCM| Segments
    VAD -->|Speech boundaries| Segments --> ASR[Fluid Speech · Vulkan or ONNX CPU]
    Segments -->|Remote finals only| Embed[EREs2Net ONNX CPU]
    Embed --> Cluster[Cosine clustering and enrolled references]
    Cluster -->|Speaker update by caption ID| CAP
    ASR --> Route[Language routing]
    Route --> Dictionary[Short ES/EN phrases]
    Dictionary --> CAP
    Route --> MT[Marian ONNX worker]
    Route --> CAP
    MT --> CAP
```

## Package boundaries

| Component | Responsibility |
| --- | --- |
| overlay-core | Typed caption state, output identifiers, placement, scheduling, validation, errors |
| overlay-text | Fonts, shaping, bidi layout, glyph cache, premultiplied pixel buffers |
| overlay-x11 | X11 protocol via x11rb, visual selection, input shape, RandR, buffer presentation |
| overlay-wayland | Registry discovery, layer surfaces, SHM pools, configure and output lifecycle |
| subtitle-overlay | Unified public API, backend selection and lifecycle |
| overlay-ffi | C ABI and ownership documentation |
| examples/live-captions | GTK4, audio acquisition, ONNX sessions, routing, translation and presentation |
| integrations/gnome-shell | Optional Shell extension for passive pixel surfaces |

The `subtitle-overlay` crate enables `x11`, `wayland` and `gnome` by default. For one backend, disable default features and enable the appropriate feature. `overlay-ffi` is a separate package. `overlay-core` and `overlay-text` can be tested without a display.

## Threading and lifecycle

A renderer-owned event loop handles native display connections and surface objects. Hosts update a bounded snapshot behind a mutex. A nonblocking Unix datagram wakes the renderer. Concurrent revisions may coalesce. Each subscriber receives up to 64 queued events. The renderer sleeps until a display event, wakeup or expiration deadline.

Creation progresses through display discovery, capability validation, surface configuration and first presentation. Set empty input regions before mapping or attaching buffers. Any failure before that point destroys the surface. Output removal releases only the affected surface. Connection loss invalidates the output list and emits a disconnection event. A new backend instance replays the current state under a fresh generation. See [recovery semantics](LIBRARY.md#output-identity-and-recovery).

Use monotonic time for display expiry. Never compare audio device elapsed seconds with the host monotonic epoch without a mapping. Drop/close synchronously initiates shutdown and joins resources outside the event-loop thread. Subscribers drain events on their own threads. No global singleton is required.

## Rendering limits

Bound image allocations, queue length, active captions, text size and glyph caches. Use checked arithmetic for dimensions and strides. Avoid holding a native buffer while another component writes it. Handle repeated configure and disconnect during teardown. The library provides no input listeners for user events. Only display lifecycle and presentation events are consumed.

## Capture and inference

The Rust client uses separate audio, recognition and translation threads. They communicate through bounded queues. GTK stays on the main thread. Each capture generation owns an event receiver, so replacing a session disconnects stale responses.

PipeWire capture uses `pw-dump` to resolve the output or application and `pw-record` to stream resampled PCM. PulseAudio handles microphones and monitor fallback. Each input owns its filter, Silero state, endpoint and language history. Tagged segments share the recognizer and translator. In combined mode odd IDs identify the microphone and even IDs identify system audio. Each source replaces its own row. A translation for a retired ID cannot replace the other source.

A separate CPU worker receives original remote PCM through a two-slot queue at final recognition dispatch. It takes one centered excerpt of up to two seconds. Recognition receives all samples. Speaker results can arrive before the transcript or relabel a visible row without extending its lifetime. Partials and overload use the configured source label. Each session starts fresh centroids and loads any enrolled references.

Segmentation starts during model loading. Finals apply backpressure to the two-slot audio queue, with cancellation checks even while the queue is full. The translation queue holds two requests. File input waits for space. A live request that cannot be queued falls back to its original transcript. Translation-only mode keeps pending text hidden. The display retains at most two caption IDs and applies the remaining lifetime when a translation arrives.

A desktop-only cache serializes successive sessions on worker threads. It retains compatible, fully loaded models for 20 seconds after a normal stop. The GTK timer checks expiry without blocking and drops expired sessions off the UI thread. VAD, queues, language evidence and caption IDs are local to a capture. Model downloads run only on explicit preparation. The tray uses StatusNotifierItem over D-Bus.

## Desktop state and localization

The GTK controller in `desktop.rs` owns the active capture, overlay and profile. The sidebar and live sample are in `desktop/panel.rs`, with the setup guide in `desktop/guide.rs`. The form and its field helpers keep stable configuration values behind localized labels. `desktop/profile.rs` tracks the last accepted file so a save can detect a conflicting edit.

`i18n.rs` selects English or Spanish once for the process and updates the selection on a language change. The controller reads pending form edits before rebuilding the GTK view, restores the active page and device choices, then refreshes the tray. A language-only change leaves audio and inference workers running. Engine state uses typed events. Caption language routing works on the transcript independently of the interface preference.

## Configuration boundaries

| Edit | What changes |
| --- | --- |
| Language, colors, position or duration | Labels or active presentation update in place |
| Caption mode, partial interval or translator | The current capture continues. A changed preset reloads the translation pair |
| Input device or models directory | The controller retires the old capture and starts a fresh one when active |
| Invalid external TOML | The last accepted configuration remains active. A conflicting save is refused |

The profile watcher and form debounce both use 240 ms. The [Spanish desktop guide](DESKTOP.md#configuración-y-recarga) describes persistence and recovery. CLI sessions read the profile once.
