# Validation report

Recorded on CachyOS x86-64, AMD BC-250 with RADV, Rust 1.100.1, Python 3.14.10. Desktop automation uses isolated displays. A separate microphone smoke test ran on the host after consent. The release gates in [VALIDATION.md](VALIDATION.md) include additional hardware and human evaluation.

| Check | Observed result |
| --- | --- |
| CPU rasterization | Multilingual pixels, repeat rendering, alpha and invalid UTF-8 boundaries passed |
| Fixed-font snapshots | Exact SHA-256 matches for dimensions and pixels at 100%, 125% and 200% in debug and release. Covers Hebrew, Arabic, Japanese, decomposed accent, emoji, wrap, shrink, outline, shadow and translucent background. A separate unsupported code point raised the missing glyph count |
| Mock backend | Expiration without host updates, hide/show, 16-caption limit, 4,000 concurrent updates and repeated close passed |
| Xvfb with xcompmgr | Two-line screenshot, timed clearing, underlying GTK pointer motion, button down/up, scrolling, keyboard input and focus passed |
| Xvfb without compositor | Opening failed with TransparencyUnavailable |
| Sway 1.12 | Two headless monitors at different scales displayed the text. Nested Sway delivered pointer, drag, scroll and keyboard events to the fullscreen GTK receiver |
| Output changes | Sway and KWin with two virtual outputs passed 100/125/150/200% scale, rotation, disable/enable and 1,000 updates. Both returned a new ID for the same connector. The binding reported loss and restoration. Sway pixel checks also verified text on the selected monitor only |
| Connection loss | Restarted xcompmgr on Xvfb and relaunched Sway on the same socket. Both passed pixel comparisons for the restored caption, expiration during the outage, suppression of a stale numeric target, retargeting, clear and close during backoff. A paused private Sway process withheld buffer releases during 600 updates. The final pixels matched the reference after resumption |
| Xfwm 4.20.0 | Two Xvfb workspaces, unchanged EWMH client lists, active window and work area. Hide, show, shrink, timed clearing and fullscreen GTK input passed. The isolated test had no running accessibility bus or panel |
| XWayland on Sway | Automatic selection preferred Wayland. Explicit X11 opened XWayland. Both showed and hid text in screenshots. XWayland used software rendering |
| KWin virtual | Timed example, C client initialization, invalid UTF-8 rejection, clear and close passed. A fullscreen GTK application received virtual pointer presses, drag, scroll, key and touch while the overlay was active, with no focus loss |
| Qt 6.12.1 | XCB on composited Xvfb and native Wayland on Sway passed preference persistence, preview, a second launch, application exit, StatusNotifierItem registration against a test panel, XEmbed icon docking on X11, tray actions, panel loss and window recovery. Both ran a private PulseAudio fixture and released the source on stop. The host Plasma Wayland watcher registered the app and exposed its four menu actions. The native monitor query succeeded |
| Live microphone | A consented 20-second session on KDE Wayland received Spanish and English final segments and an ES → EN translation. Only aggregate language and timing information was retained |
| GNOME Shell 51.2 | Headless session with an isolated bus loaded the extension. Explicit and automatic client selection, output query and pixel updates succeeded. A separate GTK receiver kept focus and received simulated button, drag, wheel and keyboard events via the test compositor |
| Translation | Six v3 INT8 exports verified against local checksums and exercised with directional test phrases. Tiny also downloaded from the pinned Hub revisions. Both directions of all three presets matched the upstream wrapper on the parity fixture with beam widths 1 and 2 |
| Speech | Synthetic Spanish, English and French WAV replayed through Fluid Speech Pro on Vulkan and the native Sway overlay. Also passed through a private PulseAudio monitor and the X11 client. Final routes were ES → EN, EN → ES and original only |
| Performance | Short X11 run of 93 updates, p95 2.56 ms to submission and about 20 MiB RSS including Python. This measures command submission through the client event, excluding compositor scanout |

## Stability

Both runs used the release library, one Python client and changing bilingual text with a 100 ms pause after each submission. The test includes a first caption and a style command in the revision counter. Samples were taken at roughly one-minute intervals. RSS includes the Python process, the binding, fonts and the native renderer. The two-second idle CPU sample rounded to 0.00% on both runs.

| Isolated desktop | Duration | Last revision | Submission p95 | Highest sampled RSS | Final RSS |
| --- | ---: | ---: | ---: | ---: | ---: |
| Sway, two virtual displays | 60 min | 34,597 | 5.23 ms | 22.2 MiB | 12.1 MiB |
| KWin, one virtual display | 24 min | 14,142 | 2.00 ms | 21.0 MiB | 15.8 MiB |

An earlier Sway run was interrupted by SIGTERM after roughly 35 minutes. The full one-hour run used a separate temporary user service and completed independently. A missing swaybg executable produced a wallpaper warning. The unit containing the compositor, client and harness reported a 42.1 MiB memory peak and a 26.6 MiB swap peak. The trial exercises the overlay without continuous speech recognition.

## Timing

Synthetic Spanish, English and French speech was streamed to a managed Fluid engine over loopback in 50 ms blocks paced by the monotonic clock. The engine used Vulkan and the two warm Tiny INT8 workers used two CPU threads each. Sway used two virtual outputs at 100% and 125%. Speech boundaries are estimated at −35 dB with gaps over 900 ms. Render time includes up to roughly 3 ms of polling. The endpoint is the Rust submission event. Display scanout, physical capture and device buffering are outside this benchmark.

| Metric | Initial p95, 1000 ms interval | Selected p95, 600 ms interval | 600 ms with concurrent ASR |
| --- | ---: | ---: | ---: |
| Speech start to first partial | 2114.1 ms | 739.0 ms | 855.1 ms |
| End of speech to final | 650.3 ms | 668.2 ms | 714.5 ms |
| Final to translated update, including queue | 150.2 ms | 141.2 ms | 150.7 ms |
| Translated update to submission | 8.6 ms | 8.8 ms | 9.7 ms |
| End of speech to bilingual submission | 798.4 ms | 803.7 ms | 853.5 ms |

The first run repeated a three-phrase WAV 10 times and the second 11 times. The third ran 3 repeats with a second Vulkan engine evaluating labelled recordings for most of the trial and another microphone simulation overlapping part of it. With only six bilingual submissions its nearest-rank p95 is the maximum. Every Spanish and English final produced its expected direction, and all French finals remained original. Median first partial and bilingual submission times at 600 ms in the second run were 662.4 and 726.5 ms. The selected default favors faster initial feedback at the cost of more frequent ASR work. These repeated synthetic phrases provide a regression check. Real conversations may behave differently.

## Speech calibration

The first batch used six clips each from ten languages in the Fluid Captions spike manifest. It included MINDS-14 and Multilingual LibriSpeech rows 20–25. The longest final in each clip matched its language on all 60 clips. Across 140 final segments the initial rule routed 25 of 26 ES/EN segments correctly and misrouted one five-word Dutch fragment as English. The stricter short-phrase gate also skips a five-word Spanish fragment in that batch. Normalized word and character edits totalled 181/1802 and 365/9987.

On an independent set of 60 clips (rows 60–65 from the same ten languages), the longest final matched the expected language in 60/60 clips. The updated rule made 23 correct translation decisions in 31 ES/EN segments, withheld eight and made zero requests in 110 other-language segments. Observed routing precision was 23/23 and coverage was 74.2% of ES/EN segments. Normalized word error rate was 183/1641 (11.2%) and character error rate was 426/9288 (4.6%). The samples cover English, Spanish, French, German, Italian, Portuguese, Polish, Dutch, Russian and Czech. These are transcription and routing results. Translation quality needs separate evaluation.

## Input interruptions and overlapping speech

A private PulseAudio daemon was restarted during FFmpeg startup on X11 and during live capture on Sway. In each run the original client reopened the test monitor, translated Spanish and English in the expected directions and left French untranslated. Unit fixtures also exercised missing offline files, a corrupt download, a crashed worker, timeout, malformed response and successful replacement worker.

A synthetic Sway replay used eight contiguous Spanish repetitions (41 seconds), English with seeded white noise at 10 dB signal-to-noise ratio, Spanish and English overlapped at comparable levels, then clean French. Three Spanish finals and the noisy English final took the expected routes. There was no separate final for the overlapping voices. The final French segment stayed original and the process drained successfully. No speaker separation or simultaneous-speaker accuracy is claimed.

## Reproduction

Build debug libraries and examples using `cargo build --workspace --lib --examples --locked`. The desktop helper uses Xvfb, xcompmgr, xdotool, Sway, grim, KWin and GTK 3 via PyGObject. Use the system Python for GTK. The helper accepts a command to run on a disposable display. It also searches `target/desktop/usr` for locally extracted desktop packages.

```sh
cargo test --locked -p overlay-text pixel_snapshots -- --ignored
python3 tests/desktop.py x11 python3 tests/passive.py
python3 tests/desktop.py x11 dbus-run-session -- python3 tests/xfwm.py nocomp
python3 tests/desktop.py xwayland python3 tests/xwayland.py
python3 tests/desktop.py x11 python3 tests/recovery.py x11 nocomp
python3 tests/desktop.py x11 python3 tests/recovery.py sway nocomp
python3 tests/desktop.py kwin-dual dbus-run-session -- env QT_QPA_PLATFORM=wayland python3 tests/outputs.py
python3 tests/desktop.py nested python3 tests/passive.py
python3 tests/desktop.py sway python3 tests/outputs.py
python3 tests/desktop.py kwin
python3 tests/desktop.py sway python3 tests/soak.py 3600
.venv/bin/python -m unittest discover examples/live-captions
```

The snapshot test uses Fontconfig and sha256sum to verify the exact DejaVu Sans, Noto Color Emoji and Noto Sans CJK JP files listed in the test. Font files are external. The Xfwm test requires xfwm4, xfconf, xprop and ImageMagick. The KWin output test uses kscreen-doctor. Set `SUBTITLE_OVERLAY_LIB` to the absolute shared library path to select a specific build. The Python binding prefers release over debug.

Run the desktop tests with the GUI requirements installed. The test watcher uses the system Python with dbus-python and PyGObject on a private bus. Repeat with `sway` instead of `x11`.

```sh
python3 tests/desktop.py x11 dbus-run-session -- .venv/bin/python tests/gui.py
python3 tests/desktop.py x11 dbus-run-session -- .venv/bin/python tests/launcher.py
python3 tests/desktop.py x11 dbus-run-session -- .venv/bin/python tests/voice.py AUDIO.wav --gui
```

To check X11 tray docking without a D-Bus watcher, run the following on an isolated display.

```sh
cc tests/xembed.c -lX11 -o target/xembed
python3 tests/desktop.py x11 dbus-run-session -- .venv/bin/python tests/xembed.py
```

For KWin, set `FAKE_INPUT_XML` to the path of `fake-input.xml` from plasma-wayland-protocols. This isolated test creates a virtual seat in the test compositor. It does not use the host's input devices.

```sh
wayland-scanner client-header "$FAKE_INPUT_XML" target/fake.h
wayland-scanner private-code "$FAKE_INPUT_XML" target/protocol.c
cc -Itarget tests/kwin-input.c target/protocol.c -lwayland-client -o target/kwin-input
python3 tests/desktop.py kwin python3 tests/passive.py
```

The GNOME harness uses bubblewrap and a local GNOME Shell 51 installation tree at `target/gnome/usr`. It mounts that tree over the system files in a temporary namespace. Run `python3 tests/gnome.py`. The test bus also acts as a stand-in for system services. Unavailable portal, calendar and account services emitted warnings. The test covers the Shell extension API and the private Mutter remote desktop session.

For a fresh regression fixture, install espeak-ng and FFmpeg. Generate a 16 kHz mono WAV with Spanish, English and French utterances separated by 1.5 seconds of silence. The phrases are illustrative and need not produce identical numbers across ASR or synthesizer versions.

```sh
python3 tests/fixture.py
python3 tests/desktop.py sway .venv/bin/python tests/latency.py target/fixture.wav --repeat 10 --partial-ms 600
python3 tests/desktop.py x11 .venv/bin/python tests/voice.py target/fixture.wav --restart
python3 tests/desktop.py sway .venv/bin/python tests/voice.py target/fixture.wav --restart --after-ready
python3 tests/desktop.py sway .venv/bin/python tests/stress_audio.py
```

The microphone-path test uses a private PulseAudio daemon with a synthetic sink. Use `tests/evaluate.py` with a directory containing the Fluid spike manifest and the path to an installed engine to measure transcript errors and routing.

## Remaining verification

Physical touch and tablet input, additional desktops and window managers, real lock transitions and sustained GPU contention need validation. Human translation review and hardware-specific presentation latency measurements are pending. The sample results describe the tested inputs and configurations.
