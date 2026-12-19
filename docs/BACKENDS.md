# Native platform backends

[Installation](INSTALL.md) · [Rust and C API](LIBRARY.md) · [Platform test checklist](VALIDATION.md#passive-surface-tests)

## Selection and guarantees

| Session | Use | Requirements |
| --- | --- | --- |
| X11 | `auto` or `x11` | Compositing manager, 32-bit ARGB visual, SHAPE 1.1, XFixes, Render and RandR |
| Wayland with Layer Shell | `auto` or `wayland` | Compositor exposing `zwlr_layer_shell_v1`, shared memory and outputs |
| GNOME Wayland without Layer Shell | `auto` or `gnome` | Enabled [GNOME Shell 51 extension](../integrations/gnome-shell/README.md) |
| XWayland | Explicit `x11` | A working XWayland display. Stacking over native applications depends on the compositor |

Set `backend` in the [desktop profile](../examples/live-captions/config.example.toml) or use `Overlay::builder().backend(...)` in Rust. Automatic selection tries Wayland when `WAYLAND_DISPLAY` or `WAYLAND_SOCKET` is present, or when `XDG_SESSION_TYPE=wayland`. Otherwise it tries X11. On a Wayland missing-protocol error, automatic selection can try the GNOME adapter if `XDG_CURRENT_DESKTOP` includes GNOME. An explicit selection disables fallback.

The overlay has an empty input region from its first visible frame. It never requests keyboard focus, grabs a pointer or reserves desktop space. The separate GTK settings window accepts input normally. The compositor controls visibility over fullscreen applications, lock screens and protected content. Check screen sharing and recordings with the intended capture tool.

## X11

The `x11rb` backend checks the compositing selection and uses XRender to find an ARGB visual. It creates borderless override-redirect windows and sets SHAPE input rectangles to an empty list before mapping. Both requests are checked. The backend uploads pixels into pixmaps and updates the window background. XFixes watches compositor ownership. RandR 1.5 monitor names are preferred, with CRTC enumeration as a fallback.

If the overlay reports `TransparencyUnavailable`, enable composition and verify that an alpha-capable visual exists. With a missing output, check the names reported by `outputs()` rather than assuming the primary monitor has a fixed identifier.

[X Shape specification](https://xorg.freedesktop.org/archive/current/doc/xextproto/shape.html)

## Wayland

Each visible caption has a Layer Shell surface on each selected output. Before the initial commit the backend sets explicit empty input and opaque regions, keyboard interactivity `None`, layer `Overlay` and an exclusive zone of −1. An absent input region would restore the default hit testing.

Pixel storage uses shared memory. The renderer waits for configure and respects buffer releases. Fractional scaling uses the viewport path when available. See [frame ownership](RENDERING.md#surface-lifetime).

[Layer Shell](https://wayland.app/protocols/wlr-layer-shell-unstable-v1) · [Wayland core](https://wayland.app/protocols/wayland) · [Fractional scale](https://wayland.app/protocols/fractional-scale-v1)

## GNOME Wayland

The Shell extension receives bounded premultiplied BGRA frames over the session bus and owns non-reactive, non-focusable actors. It clears frames on session mode changes, client disconnect and extension disable. It rejects frames while locked or at the greeter. See the [installation and troubleshooting guide](../integrations/gnome-shell/README.md).

## Compatibility matrix

| Platform | Method | Status |
| --- | --- | --- |
| Xfwm 4.20 on Xvfb | X11 ARGB + Shape | Fullscreen input, virtual desktops, work area and managed client lists passed |
| Plasma X11 | X11 ARGB + Shape | Pending |
| Xorg 21.1.26, dummy display and xcompmgr | X11 ARGB + Shape | GTK received virtual touch and pen pressure at glyph and transparent pixels. Empty ShapeInput verified |
| Sway 1.12 and virtual KWin | Layer Shell | Input, monitor changes and scaling passed. Virtual KWin also passed touch. Private Sway passed session lock and unlock |
| Niri 26.04 and COSMIC 1.12.0 | Layer Shell | Nested fullscreen GTK input and clearing passed |
| Hyprland 0.57.2 | Layer Shell | Nested display, hide, show and TTL passed. Input delivery remains untested here |
| GNOME Wayland | Shell extension | GNOME 51.2 headless D-Bus, GTK pointer, scroll, drag, key, focus and extension reload tests passed |
| XWayland | Explicit opt-in, compositor-dependent | Sway under software rendering passed display and hide. Auto chose native Wayland. KWin virtual passed X11 touch, drag, keyboard, scroll and focus |
| X11 without compositor | Transparency unavailable error | Passed on Xvfb |

These observations apply to the tested versions and configurations. Use the timed example to confirm presentation, then check input delivery in your target application.
