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

A renderer-owned event loop handles native display connections and surface objects. Hosts can submit validated commands using a bounded queue and receive asynchronous acknowledgements or typed status events. Coalesce superseded updates per caption key while preserving clear/close barriers. The event loop sleeps on display FDs, commands and deadlines; avoid periodic polling.

Creation progresses through display discovery, capability validation, surface configuration and first presentation. Set empty input regions before mapping or attaching buffers. Any failure before that point destroys the surface. Output removal releases only the affected surface. Connection loss invalidates capabilities and emits an error; recovery uses a newly created backend instance and current state, with a generation token to reject stale events.

Use monotonic time for display expiry. Never compare audio device elapsed seconds with the host monotonic epoch without a mapping. Drop/close synchronously initiates shutdown and joins resources outside the event-loop thread. Callbacks execute on an explicitly documented dispatcher, outside locks. No global singleton is required.

## Engineering constraints

Bound image allocations, queue length, active captions, text size and glyph caches. Use checked arithmetic for dimensions and strides. Avoid holding a native buffer while another component writes it. Handle repeated configure and disconnect during teardown. The library provides no input listeners for user events. Only display lifecycle and presentation events are consumed.

The advanced example supervises optional subprocesses independently. ASR or MT failure must not kill the renderer or prevent delivery of original text.
