# GNOME Shell 51 adapter

[Compatibility matrix](../../docs/BACKENDS.md) · [Linux installation](../../docs/INSTALL.md)

Use this optional extension for GNOME Wayland when Layer Shell is unavailable. It targets GNOME Shell 51 on little-endian Linux. The X11 backend and compositors with Layer Shell work without it.

## Install

Download `subtitle-overlay@nglmercer.shell-extension.zip` and `SHA256SUMS` from the [release](https://github.com/nglmercer/subtitle-overlay/releases/latest). From a source checkout, the [SDK build](../../README.md#native-sdk) writes both files to `target/dist/`. Run these commands as the desktop user in the directory with the ZIP.

```sh
gnome-shell --version
sha256sum --check --ignore-missing SHA256SUMS
gnome-extensions install subtitle-overlay@nglmercer.shell-extension.zip
gnome-extensions enable subtitle-overlay@nglmercer
gnome-extensions info subtitle-overlay@nglmercer
```

If the new extension is missing from the list, log out and back in, then repeat the enable and info commands. To replace an existing installation deliberately, use `gnome-extensions install --force` with the new ZIP.

## Test

From the extracted SDK, run `./bin/timed "Hello from GNOME"`. In Live Captions, try **Display → Automatic** first. To select the adapter explicitly, set `backend = "gnome"` in the [profile](../../examples/live-captions/config.example.toml) and press **Alt+P**.

If no text appears, confirm that you are running in the GNOME user's graphical session and that the extension is enabled. Inspect the service with `busctl --user status org.gnome.Shell.Extensions.SubtitleOverlay`.

## Session behavior

The service `org.gnome.Shell.Extensions.SubtitleOverlay` receives pixel updates over the user session bus. Each sender owns separate passive actors. They disappear on sender disconnect, session mode changes, output reconfiguration or extension disable. The Rust client listens for output changes and rebuilds layout.

Disable with `gnome-extensions disable subtitle-overlay@nglmercer`. Remove with `gnome-extensions uninstall subtitle-overlay@nglmercer`. Switch the client back to automatic selection if you set an explicit backend.
