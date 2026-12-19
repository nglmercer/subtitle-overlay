# Architecture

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
    Audio[Microphone] --> ASR[Fluid Captions engine]
    ASR --> Route[Language routing]
    Route --> MT[ES/EN worker]
    Route --> CAP
    MT --> CAP
```

## Package boundaries

| Component | Responsibility |
| --- | --- |
| overlay-core | Typed caption state, output identifiers, placement, scheduling, validation, errors |
| overlay-text | Fonts, shaping, bidi layout, glyph cache, premultiplied pixel buffers |
| overlay-x11 | XCB protocol, visual selection, input shape, RandR, buffer presentation |
| overlay-wayland | Registry discovery, layer surfaces, SHM pools, configure and output lifecycle |
| subtitle-overlay | Unified public API, backend selection and lifecycle |
| overlay-ffi | C ABI and ownership documentation |
| examples/live-captions | Audio acquisition, service adapter, routing, translation and presentation |
| integrations/gnome-shell | Optional compositor-owned passive text adapter |

Core and rendering crates should build without either display backend. Use Cargo features for X11, Wayland, and optional FFI. Keep process endpoints, recognizer, translation weights and D-Bus GNOME integration outside the core.

## Threading and lifecycle

A renderer-owned event loop handles native display connections and surface objects. Hosts update a bounded snapshot behind a mutex. A nonblocking Unix datagram wakes the renderer. Concurrent revisions may coalesce. Each subscriber receives up to 64 queued events. The renderer sleeps until a display event, wakeup or expiration deadline.

Creation progresses through display discovery, capability validation, surface configuration and first presentation. Set empty input regions before mapping or attaching buffers. Any failure before that point destroys the surface. Output removal releases only the affected surface. Connection loss invalidates the output list and emits a disconnection event. A new backend instance replays the current state under a fresh generation. See [recovery semantics](LIBRARY.md#output-identity-and-recovery).

Use monotonic time for display expiry. Never compare audio device elapsed seconds with the host monotonic epoch without a mapping. Drop/close synchronously initiates shutdown and joins resources outside the event-loop thread. Subscribers drain events on their own threads. No global singleton is required.

## Engineering constraints

Bound image allocations, queue length, active captions, text size and glyph caches. Use checked arithmetic for dimensions and strides. Avoid holding a native buffer while another component writes it. Handle repeated configure and disconnect during teardown. The library provides no input listeners for user events. Only display lifecycle and presentation events are consumed.

The advanced example supervises optional subprocesses independently. ASR or MT failure must not kill the renderer or prevent delivery of original text.
