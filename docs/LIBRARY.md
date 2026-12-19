# Embed Subtitle Overlay

[Overview](../README.md) · [Supported desktops](BACKENDS.md) · [Rendering](RENDERING.md) · [C ABI v1](#c-abi-v1)

The renderer accepts text from your application. It does not open audio devices, load speech models or need a GTK main loop. The host controls caption IDs, timing and text. The renderer owns the display connection and passive surfaces.

## Rust quick start

Add the renderer from the tagged source. For local development you can instead use a path to `crates/subtitle-overlay` in a checkout.

```toml
[dependencies]
subtitle-overlay = { git = "https://github.com/nglmercer/subtitle-overlay.git", tag = "v0.2.0" }
```

Use one stable ID to replace a partial subtitle with the final version. A newline keeps the original and translation in a single update.

```rust
use std::{thread, time::Duration};
use subtitle_overlay::{Caption, Overlay, Placement, Result};

fn main() -> Result<()> {
    let overlay = Overlay::new()?;
    overlay.upsert(Caption::new("speech", "Buenos días…"))?;
    thread::sleep(Duration::from_millis(500));

    let final_text = Caption::new("speech", "Buenos días a todos.\nGood morning, everyone.")
        .placement(Placement::BottomCenter)
        .ttl(Duration::from_secs(3));
    overlay.upsert(final_text)?;
    thread::sleep(Duration::from_secs(4));
    overlay.close()
}
```

The sleeps keep this short example alive. An application with its own event loop can keep the handle in its state. Cloning the handle shares one session. Closing it affects all clones. Dropping the last handle also shuts down the renderer.

## Operations

| Call | Behavior |
| --- | --- |
| `Overlay::new()` | Select the session backend, all outputs and default style |
| `Overlay::builder()` | Choose `backend`, `target` or `style` before `build()` |
| `upsert(caption)` | Add or atomically replace one ID and restart its lifetime |
| `remove(id)` / `clear()` | Remove one or all IDs. Removing a missing ID succeeds |
| `hide()` / `show()` | Suspend and restore visible captions. Their expiration clocks keep running |
| `set_style(style)` / `set_target(target)` | Change live defaults or output selection and refresh layout |
| `outputs()` / `capabilities()` | Read output geometry, scale and primary flags, or get the backend, connection state, generation and outputs |
| `subscribe()` | Obtain a receiver for best-effort session events |
| `close()` | Shut down and join the renderer. Repeated calls are safe |

An accepted update can be coalesced with the next one. `Submitted(version)` signals backend submission, which can repeat when a display changes. Actual scanout depends on the compositor. Each subscriber has a 64-event queue. Drain it promptly and refresh `capabilities()` when the view may be stale.

## Caption limits

| Field | Accepted values |
| --- | --- |
| Caption ID | 1–128 UTF-8 bytes, up to 16 active IDs per session |
| Text | Up to 16 KiB of literal UTF-8, including line breaks |
| Color spans | Up to 256 sorted, nonempty, nonoverlapping half-open byte ranges on UTF-8 boundaries |
| Lifetime | Optional duration up to 24 hours. Without a TTL the caption remains until removed, replaced or closed |
| Placement | `TopCenter`, `Center` or `BottomCenter` |
| Rendering | Up to 4,194,304 pixels per caption frame and 64 MiB of frames per submission |

A per-caption `style` overrides the session style. See [style ranges and font fallback](RENDERING.md). Invalid requests can return `InvalidCaption` or `ResourceLimit`. A display error can also arrive later as a renderer event.

## Output identity and recovery

Use `OutputTarget::All`, `Primary` when available, `Name("DP-1".into())` or `Id(id)`. Check the current output list before choosing a specific target. A connector name follows the connector across removal and return. While it is absent, presentation on that target pauses. The text stays off other monitors.

1. Setup errors such as `BackendUnavailable`, `MissingProtocol` or `TransparencyUnavailable` return from creation. A missing target can return `OutputUnavailable`.
2. After an established connection fails, `Disconnected { generation, error }` signals that the output list is empty. Updates, clear and close still work. The renderer retries the same backend up to ten times, starting at 100 ms and doubling to a two-second cap. A connection lasting 30 seconds resets the retry budget.
3. On `Reconnected(generation)` or `OutputsChanged`, refresh the output list. IDs are connection-local and may also change during hotplug. After reconnection an ID target stays suspended until retargeted. Only current visible, unexpired captions are replayed.
4. An unrecoverable failure or exhausted retry budget produces `Failed` and `Closed`. Open a new session after resolving the cause.

`MissingGlyphs { output, id, count }` reports missing font glyphs without including the caption text.

## C ABI v1

The [header](../include/subtitle_overlay.h) and [sample client](../examples/client.c) are included in the Linux archive. From its extracted root, compile and run the sample in a graphical session.

```sh
cc -std=c11 -Iinclude examples/client.c -Llib -lsubtitle_overlay_ffi \
  -Wl,-rpath,'$ORIGIN/lib' -o caption-client
./caption-client
```

The client prints capabilities, checks invalid UTF-8 handling, displays a caption for two seconds and closes twice. When using a source checkout, build `cargo build --release --locked -p overlay-ffi` and substitute `target/release` for `lib` in both library paths.

Initialize `SoConfig` with its size, `SO_ABI_VERSION` and backend number (0 automatic, 1 X11, 2 Wayland, 3 GNOME). Serialize calls per handle. Pass readable UTF-8 bytes and their length excluding the NUL terminator. Inputs are copied synchronously. Call `so_close` to join and `so_free` exactly once to release the handle.

`so_upsert`, `so_set_style` and `so_set_target` accept UTF-8 JSON. `so_remove` takes a plain UTF-8 ID. A valid upsert looks like this.

```json
{"id":"current","text":"Hello","placement":"bottom_center","ttl":{"secs":3,"nanos":0},"spans":[{"start":0,"end":5,"color":4294967295}]}
```

JSON placements are `top_center`, `center` and `bottom_center`. Colors are unsigned 32-bit ARGB. Omitted style fields take their defaults. Output targets are `"all"`, `"primary"`, `{"name":"DP-1"}` or `{"id":"55"}` using a current output ID.

| Return code | Meaning |
| ---: | --- |
| 0 | Success |
| 1 | No event available when polling |
| −1 | Error. Read `so_last_error` on the same thread |
| −2 | Rust panic caught at the ABI boundary |
| −3 | Output buffer too small. Include space for the terminating NUL and retry |

`so_capabilities` returns `backend`, `connected`, `generation` and `outputs`. Poll `so_poll_event` for JSON events. A pending event is retained if the buffer is too small. Read `type` before examining event-specific fields and tolerate unknown event types.
