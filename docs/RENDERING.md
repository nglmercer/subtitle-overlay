# Text rendering specification

Use cosmic-text with swash for font discovery, shaping, fallback, bidi and glyph rasterization. Validate with Arabic/Hebrew bidi, combining marks, non-Latin scripts, CJK, emoji and mixed-direction captions. Use grapheme-safe wrapping and preserve whitespace policy. Select fallback fonts if a system font is unavailable; report missing glyphs in diagnostics.

The renderer creates premultiplied alpha buffers, clears to transparent black, composites glyph coverage and optional shadow/outline and optional background using source-over. X11 byte order and visual masks must match the server; Wayland ARGB8888 layout follows wl_shm. Pixels outside text effects have zero alpha. Use grayscale antialiasing for transparent surfaces to avoid colored subpixel fringes.

Compute layout in logical pixels, rasterize at output scale and position relative to per-monitor safe margins. With fractional Wayland scale, use viewport destination logical dimensions and rasterize at recommended buffer dimensions; keep buffer scale 1 for the viewport path. Test negative X11 monitor coordinates and different DPI settings. Keep output-specific cached layout and pixel bounds.

A caption update invalidates old and new bounds; shrink and clear must remove previous pixels. Prefer small caption-bounds surfaces where positioning protocols permit; never allocate an entire multi-monitor desktop buffer. Reuse a bounded pool of buffers and cache glyph masks keyed by font, size, scale and subpixel position. Wayland retains a buffer until release; never overwrite a busy buffer. Coalesce partial frames if all buffers are busy. Idle event processing has no periodic rendering timer.

The renderer retains a cache for the current visible snapshot keyed by output and caption ID. It checks caption identity, geometry, scale, effective style and stack offset before reusing the raster. Hide, clear, expiration and display loss release obsolete cache entries. Wayland tracks active shared-memory slots until release, including slots for destroyed surfaces. Two active slots per caption and output or a 128 MiB limit on outstanding slots trigger coalescing. A buffer release wakes deferred work. Unchanged layers skip redundant commits.

Initial implementation is CPU-only. GPU acceleration is an optional future renderer after profiling demonstrates a need. Collect layout/raster/submit latency, cache usage, allocation and resident memory; compare against end-to-end presentation measurements.
