# Install on Linux

[Project overview](../README.md) · [Guía en español](DESKTOP.md) · [Compatibility matrix](BACKENDS.md#compatibility-matrix)

## Pick the files

Get the files from [GitHub Releases](https://github.com/nglmercer/subtitle-overlay/releases/latest). Choose the prebuilt archive for x86-64 Linux with glibc 2.43 or newer. Run `uname -m` and `getconf GNU_LIBC_VERSION` to check. If your system has an older glibc or a different architecture, [build locally](#build-from-source).

| Release file | Contents |
| --- | --- |
| `subtitle-overlay-x86_64-unknown-linux-gnu.tar.gz` | Live Captions, renderer examples, C SDK, documentation and dependency notices |
| `subtitle-overlay@nglmercer.shell-extension.zip` | Optional adapter for [GNOME Shell 51](../integrations/gnome-shell/README.md) |
| `SHA256SUMS` | Checksums for both downloads |

GitHub also provides source archives. The prebuilt executables are in the named Linux archive.

## Check and unpack

In the download directory, verify the files you downloaded. Check that the command prints `OK` for the archive you intend to use. Choose a permanent location before installing the application launcher.

```sh
sha256sum --check --ignore-missing SHA256SUMS
mkdir -p "$HOME/.local/opt/subtitle-overlay-0.3.0"
tar -xzf subtitle-overlay-x86_64-unknown-linux-gnu.tar.gz \
  -C "$HOME/.local/opt/subtitle-overlay-0.3.0" --strip-components=1
cd "$HOME/.local/opt/subtitle-overlay-0.3.0"
./bin/timed "¡Hola! Hello!"
```

The text should disappear after three seconds. This test needs a graphical session and installed fonts. If it fails, check [X11 composition or the Wayland protocol](BACKENDS.md) before setting up speech.

## Run Live Captions

Install GTK4 and libpulse using your distribution's package manager. Use a PulseAudio server or PipeWire with PulseAudio compatibility for microphone input. On Linux x86-64 with glibc, a single setup command provisions [ONNX Runtime 1.32.0](MODELS.md#runtime-and-storage) and the selected models.

```sh
./bin/live-captions prepare
./bin/live-captions gui
```

Optional commands include `preview` and `install`. `preview` draws a sample without opening the microphone. `install` writes a per-user application menu entry and icon. It points to the current binary and leaves it in place. Repeat `install` after moving or replacing the directory.

In the [setup guide](../README.md#desktop-application), **Prepare & save** downloads missing files and checks their digests. The default Tiny setup needs about 1.36 GB of model downloads. Choose **Original only** to skip translation models. Once prepared, capture works offline.

## Build from source

Use a Rust toolchain with Cargo, a C compiler and linker, and pkg-config. The library declares Rust 1.88. The Live Captions package requires Rust 1.92 or newer. Install GTK4 and libpulse development files for the desktop build. The CLI-only build needs libpulse development files. The standalone renderer has neither dependency.

```sh
git clone --depth 1 https://github.com/nglmercer/subtitle-overlay.git
cd subtitle-overlay
cargo run --release --locked -p subtitle-overlay --example timed
cargo build --release --locked -p live-captions
target/release/live-captions prepare
target/release/live-captions gui
```

For command-line use without GTK, see the [CLI build](../examples/live-captions/README.md#build). For a C host, see [C ABI v1](LIBRARY.md#c-abi-v1).

## Troubleshooting

| Symptom | Check |
| --- | --- |
| `GLIBC_2.43 not found` | Build from source on your distribution |
| A library is missing at startup | Run `ldd ./bin/live-captions` to identify missing system libraries |
| ONNX Runtime cannot open | Run `live-captions prepare` and check [runtime discovery](MODELS.md#runtime-and-storage). The app loads this library dynamically, so it need not appear in `ldd` |
| The menu launcher fails but the terminal works | Run `install` again from the final directory. A shell export may be absent in the desktop session |
| No microphone appears | Confirm that the sound server lists an input with `pactl list short sources` |
| Preview works but live text is missing | Check both engine meters, try **Original only**, then [verify the models](MODELS.md) |
| Subtitles vanish before a translation arrives | Increase **Display → Duration** or try Tiny |
| GTK reports an accessibility bus connection refusal | Check the desktop AT-SPI service. If the socket is stale on a systemd desktop, restart the user service with `systemctl --user restart at-spi-dbus-bus.service` and reopen the app |
| Duplicate frame presentation feedback on Wayland | On GTK 4.24.2 the GUI disables the optional wp_presentation protocol unless you set `GDK_WAYLAND_DISABLE` explicitly |
| Need native Vulkan device details | Launch with `FLUID_VERBOSE=1 live-captions gui` to include device discovery messages |
| The tray icon is absent | The desktop panel needs StatusNotifierItem support. Keep the window available for controls |

## Upgrade or remove

Quit with **Ctrl+Q**. Extract a newer version into a separate directory and run its `install` command. Your profile and downloaded models live outside the archive by default. Recheck them with **Models → Prepare models**.

To remove the app, delete its installation directory, the launcher `applications/io.github.nglmercer.SubtitleOverlay.desktop` and the icon `subtitle-overlay/captions.svg` under `$XDG_DATA_HOME` (usually `~/.local/share`). The profile lives under `$XDG_CONFIG_HOME/subtitle-overlay`, usually `~/.config/subtitle-overlay`. Keep the profile and model directory if you intend to reinstall. A custom model directory can be shared by other programs.
