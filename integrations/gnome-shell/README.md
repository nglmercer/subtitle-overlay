# GNOME Shell 51

Follow the [Native SDK build](../../README.md#native-sdk) to create the extension ZIP. Install and enable it in your GNOME user session.

```sh
gnome-extensions install target/dist/subtitle-overlay@nglmercer.shell-extension.zip
gnome-extensions enable subtitle-overlay@nglmercer
```

GNOME may require a fresh login after the first installation. Use `backend = "gnome"` in the TOML profile with the live client. Automatic selection tries the extension when GNOME Wayland lacks Layer Shell.

The session bus service `org.gnome.Shell.Extensions.SubtitleOverlay` accepts local pixel updates from applications under the same account. Each sender owns its own passive actors. They disappear on sender disconnect, session mode changes, output reconfiguration or extension disable. The Rust client subscribes to output changes and rebuilds the layout. The current pixel transfer targets little-endian Linux.

Disable with `gnome-extensions disable subtitle-overlay@nglmercer`.
