# Library API specification

The workspace exposes the following API through the subtitle-overlay crate.

```rust
use subtitle_overlay::{Caption, CaptionStyle, OutputTarget, Overlay, BackendPreference, Placement};
use std::time::Duration;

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
| OutputTarget | All outputs, an exact name, a connection-local ID or the primary output where available |
| Placement | Anchor, margins, maximum width, horizontal alignment |
| upsert | Atomic replace/add by ID, TTL starts on accepted update |
| remove / clear | Remove one/all captions; old pixels invalidated |
| hide / show | Suspend/resume presentation; hiding preserves unexpired state |
| set_style / set_target | Update live defaults and relayout |
| outputs / capabilities | Query available outputs and runtime support |
| subscribe | Receive readiness, output changes, presentation errors and disconnect |
| close | Idempotent shutdown; later updates return Closed |

Upsert is atomic for a caption, including a bilingual block. A successful submit acknowledges command acceptance; the Submitted event reports a backend submission attempt. It does not measure scanout. Events are best-effort with a 64-entry buffer per subscriber. On expiry, the renderer clears the relevant pixels even when the host sends no further updates. Explicit hide and clear are distinct operations. Validate finite sizes, opacity/color ranges, limits, UTF-8, and output existence. Reject invalid input with structured typed errors: BackendUnavailable, MissingProtocol, TransparencyUnavailable, OutputUnavailable, InvalidCaption, ResourceLimit, Busy, Closed, NativeFailure.

Text defaults to centered bottom placement, two to four wrapped lines, white foreground with dark outline and a fully transparent canvas. Use configurable margins, Wrap or Shrink with min_font_size. Both modes cap the rendered lines. Ellipsis remains a future overflow option. Spans identify grapheme-safe or validated UTF-8 boundaries and optional style. Text is literal. No markup execution.

## Output identity and recovery

Choose `OutputTarget::Name("DP-1".into())` for a connector that may disappear and return with a different ID. Names are provided by the display server. They identify connectors rather than physical displays. The builder and `set_target` check for a matching output. Once selected, an absent name suspends presentation on that target until it returns. The overlay never redirects a missing named target to another monitor.

After an established connection fails, `Disconnected { generation, error }` signals that the output list is empty. Updates, clear and close still work. The renderer tries the same backend up to ten times, initially after 100 ms, doubling to a maximum interval of two seconds. A connection lasting at least 30 seconds resets the retry budget on the next outage. Initial setup errors return directly. An unrecoverable error or exhausted budget produces `Failed` and `Closed`.

`Reconnected(generation)` and `OutputsChanged` signal a new connection. Refresh `capabilities()` for the current generation, connection status and outputs. Only the latest visible, unexpired captions are resubmitted. An existing `Id` target stays suspended across connection generations until the caller selects a current target. A monitor hotplug on the same connection can change output IDs without changing the generation.

`MissingGlyphs { output, id, count }` reports glyphs that resolved to the missing-glyph index. Font fallback depends on installed fonts. The event carries no caption text.

## C ABI v1

See [the header](../include/subtitle_overlay.h) and [C client](../examples/client.c). The handle owns a Rust session. Serialize calls on each handle. Inputs are copied synchronously. Call so_close to join the renderer, then so_free once. Errors are thread-local. Retrieve them with so_last_error. The API uses polling and runs no client callbacks.

The data arguments to so_upsert, so_set_style and so_set_target are UTF-8 JSON. The removal argument is a plain UTF-8 ID. The following example is an upsert request.

```json
{"id":"current","text":"Hello","placement":"bottom_center","ttl":{"secs":3,"nanos":0},"spans":[{"start":0,"end":5,"color":4294967295}]}
```

Positions are top_center, center and bottom_center. Span offsets are byte indices. Colors are unsigned 32-bit ARGB integers. Style fields use the Rust names and omitted fields use defaults. A target is `"all"`, `"primary"` when advertised, `{"name":"DP-1"}` or `{"id":"55"}` using the current capabilities response. Limits are 16 active IDs, 128 bytes per ID, 16 KiB of text, 256 spans, 24 hours TTL, 4,194,304 pixels per caption and 64 MiB of frame data per submission. Invalid geometry and backend failures are reported through events.

The JSON from `so_capabilities` includes `backend`, `connected`, `generation` and `outputs`. In `so_poll_event` the types `disconnected` and `reconnected` include `generation`. A disconnection also includes `message`. The type `missing_glyphs` includes `output`, `id` and `count`. Ignore unknown event types and refresh the snapshot if events overflow.

Optional language bindings can call the C ABI or use a thin IPC adapter in the example. The ABI does not depend on ASR, audio, Python or OBS.
