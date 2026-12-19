# Native platform backends

## Selection and guarantees

Auto detects the real session and available native protocols, preferring native Wayland when active. Explicit X11 selection is permitted on actual X11 and can be tried under XWayland only as a documented opt-in with separate compatibility results. No focusable fallback is allowed. Return a typed unavailable result when the server cannot supply transparency and passive input.

The core guarantee is empty input hit-testing from the first visible frame. Never request keyboard focus or pointer/keyboard grabs, register hotkeys, or create interactive child windows. No exclusive desktop work area reservations. Visibility over fullscreen windows depends on the compositor/WM; secure surfaces, lock screens and privileged content remain under compositor control.

## X11

Use x11rb (XCB protocol), XRender to find a 32-bit alpha-capable visual, an appropriate colormap and composited ARGB window. Verify active compositor ownership via _NET_WM_CM_Sn and react to changes. Use override_redirect, no border, and no client-side decorations. Set the ShapeInput region empty with ShapeRectangles or XFixes before mapping, with checked requests and flush. Use no event masks for user input and no focus calls. Optionally add EWMH skip-pager/taskbar hints where applicable. Use RandR 1.5 monitor info when available and subscribe to topology changes, with fallback enumeration by CRTC. Account for negative logical offsets and root bounds.

Present initially using checked PutImage in server-format chunks and optional MIT-SHM on supported local connections. Handle expose, resizing, visual loss and teardown. Ensure unmap/clear when compositing disappears. Test actual window stacking under multiple WMs; do not continuously raise windows as a default. [X Shape specification](https://xorg.freedesktop.org/archive/current/doc/xextproto/shape.html) and [EWMH](https://xdg.pages.freedesktop.org/xdg-specs/wm/latest-single/).

## Wayland

Use wayland-client, wayland-protocols and wayland-protocols-wlr. Discover wl_compositor, wl_shm, wl_output, zwlr_layer_shell_v1; optional xdg-output, wp_fractional_scale_v1 and wp_viewporter. Create a layer surface per visible caption on each selected output. Configure layer OVERLAY, keyboard interactivity NONE, exclusive zone -1 and anchors/margins for placement. Set an explicitly created empty wl_region as input region and empty opaque region; a null input region would restore default hit-testing. Commit initial configuration without a buffer, acknowledge configure, then attach ARGB8888 buffer and commit. Respect configured dimensions, integer or fractional scaling, output transform and wl_buffer.release. Track closed/configure/output removal events. If layer shell is missing, report missing protocol or select the GNOME integration if explicitly available.

[Layer Shell](https://wayland.app/protocols/wlr-layer-shell-unstable-v1) · [Wayland core](https://wayland.app/protocols/wayland) · [Fractional scale](https://wayland.app/protocols/fractional-scale-v1)

## GNOME Wayland

A separately installed, user-enabled GNOME Shell 51 extension receives bounded premultiplied BGRA frames over the session bus. It creates passive non-reactive, non-focusable actors and watches each client connection. Ensure no input mask, no keyboard focus, no work area reservation, hide on lock/session changes, clear on service loss and extension disable. Use supported shell APIs for the targeted versions and test independently. Reject if extension is absent or incompatible.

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

Discovery is authoritative at runtime, since protocol exposure and fullscreen policies differ by changes in compositor and configuration. Capture inclusion and screen sharing depend on compositor capture behavior.
