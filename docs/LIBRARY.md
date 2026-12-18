# Library API specification

The following API is a design contract subject to compile-time validation during implementation.

```rust
let overlay = Overlay::builder()
    .backend(BackendPreference::Auto)
    .target(OutputTarget::All)
    .style(CaptionStyle::default())
    .build()?;

overlay.upsert(Caption::new("greeting", "Hola / Hello")
    .placement(Placement::BottomCenter)
    .ttl(Duration::from_secs(5)))?;
overlay.remove("greeting")?;
overlay.close()?;
```

## Public types and operations

| Item | Semantics |
| --- | --- |
| OverlayBuilder | Backend preference, output target, initial style, resource limits |
| Overlay | Shareable handle to one renderer-owned session |
| CaptionId | Caller-owned UTF-8 key, scoped to session |
| Caption | UTF-8 text, optional styled spans, placement, style override, optional expiry |
| CaptionStyle | Font families, size in logical pixels, weight, line spacing, foreground, outline, shadow, optional background |
| OutputInfo | Connection-scoped identifier, name, logical geometry, effective scale and capabilities |
| OutputTarget | All, specific output ID or backend primary where available |
| Placement | Anchor, margins, maximum width, horizontal alignment |
| upsert | Atomic replace/add by ID, TTL starts on accepted update |
| remove / clear | Remove one/all captions; old pixels invalidated |
| hide / show | Suspend/resume presentation; hiding preserves unexpired state |
| set_style / set_target | Update live defaults and relayout |
| outputs / capabilities | Query available outputs and runtime support |
| subscribe | Receive readiness, output changes, presentation errors and disconnect |
| close | Idempotent shutdown; later updates return Closed |

Upsert is atomic for a caption, including a bilingual block. A successful submit acknowledges command acceptance; presentation confirmation is a separate event. On expiry, the renderer clears the relevant pixels even when the host sends no further updates. Explicit hide and clear are distinct operations. Validate finite sizes, opacity/color ranges, limits, UTF-8, and output existence. Reject invalid input with structured typed errors: BackendUnavailable, MissingProtocol, TransparencyUnavailable, OutputUnavailable, InvalidCaption, ResourceLimit, Busy, Closed, NativeFailure.

Text defaults to centered bottom placement, two to four wrapped lines, white foreground with dark outline and a fully transparent canvas. Expose configurable safe margins and line overflow behavior (wrap, ellipsize or shrink within minimum size). Spans identify grapheme-safe or validated UTF-8 boundaries and optional style. Text is literal. No markup execution.

## C ABI (planned v1)

Build a cdylib and install subtitle_overlay.h. Use opaque handles, fixed-width integer enums and size/version fields for extensible structs. Use pointer+length UTF-8 strings copied during calls, with a documented null-pointer policy. Return integer results and a caller-buffer error-message accessor. Provide create, upsert, remove, clear, hide, show, set_style, set_target, poll_event, capabilities, close and free operations. Provide destructor even after error. No Rust panic may cross the ABI. Define callback threading and data ownership explicitly; callers may opt into polling instead. C tests must compile against installed headers and exercise repeated create/free and invalid inputs.

Optional language bindings can call the C ABI or use a thin IPC adapter in the example. The ABI does not depend on ASR, audio, Python or OBS.
