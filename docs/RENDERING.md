# Caption layout and rendering

[Library API](LIBRARY.md) · [Platform backends](BACKENDS.md) · [Visual tests](VALIDATION.md#rendering-tests)

The CPU renderer uses cosmic-text and Swash for font discovery, Unicode shaping, bidirectional layout and glyph rasterization. The optional Vulkan speech worker runs independently. A renderer-only installation needs system fonts and a compatible desktop.

## Style reference

| `CaptionStyle` field | Default | Accepted values |
| --- | --- | --- |
| `family` | System sans serif | Up to 256 UTF-8 bytes |
| `font_size` / `min_font_size` | 32 / 14 | 6–160 logical pixels |
| `weight` | 600 | 1–1000 |
| `line_spacing` | 1.3 | 1–3 times the font size |
| `max_width` / `margin` | 1200 / 48 | 32–8192 / 0–4096 logical pixels |
| `max_lines` | 4 | 1–16 |
| `alignment` | Center | Left, center or right |
| `overflow` | Wrap | Wrap or shrink |
| `outline_width` / `shadow_offset` | 2 / 2 | 0–8 / 0–16 logical pixels |

The library accepts straight-alpha `0xAARRGGBB` colors. Defaults are white text, an opaque `0xff101010` outline, a transparent background and a transparent shadow. The desktop form accepts `#RRGGBB`. Its translation color defaults to `#91e7ff`.

## Layout and glyphs

- A caption can override the session style. Its placement anchors the block at the top, middle or bottom. Alignment positions text **within** that block.
- Width is limited by the output width minus both margins. The rasterizer scales logical sizes to the output. A blank caption or a space too small for layout can produce no frame.
- `Wrap` caps visible lines. `Shrink` reduces the font toward the minimum before applying the line limit. The desktop app uses `Shrink`. For long speech, split captions at phrase boundaries.
- Color spans use UTF-8 **byte** offsets. For `¡Hola!`, the substring `Hola` occupies bytes `2..6`. Use character boundaries and keep combining characters with their base glyph.
- Install a font for each script you expect. The `MissingGlyphs` event identifies the output and caption ID and gives the missing count without the subtitle text.

The renderer composites glyph coverage, outline and shadow over the chosen background. The resulting buffer uses premultiplied alpha. With a transparent background, unaffected pixels stay transparent. Input pass-through is enforced by the surface independently of pixel opacity.

## Surface lifetime

A snapshot cache keys frames by output and caption ID. It checks caption identity, geometry, scale, style and stacking offset before reusing a frame. Hide, clear, expiry or display loss releases obsolete entries. The renderer waits for display events, updates and expiration deadlines when idle.

Wayland holds shared memory until the compositor releases it. Two active slots for a caption on an output, or 128 MiB of outstanding slots, can defer a newer frame. Release wakes the renderer to submit the latest pending state. Fractional scaling uses a viewport to map the raster to logical dimensions when supported. X11 uses a background pixmap for each caption window.

See the [per-frame and per-submission limits](LIBRARY.md#caption-limits) before choosing very large font sizes on high-DPI outputs.
