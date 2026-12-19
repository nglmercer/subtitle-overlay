# Validation report

Recorded on CachyOS x86-64, AMD BC-250 with RADV, Rust 1.100.1, Python 3.14.10. Desktop automation uses isolated displays. A separate microphone smoke test ran on the host after consent. The release gates in [VALIDATION.md](VALIDATION.md) include additional hardware and human evaluation.

| Check | Observed result |
| --- | --- |
| CPU rasterization | Multilingual pixels, repeat rendering, alpha and invalid UTF-8 boundaries passed |
| Fixed-font snapshots | Exact SHA-256 matches for dimensions and pixels at 100%, 125% and 200% in debug and release. Covers Hebrew, Arabic, Japanese, decomposed accent, emoji, wrap, shrink, outline, shadow and translucent background. A separate unsupported code point raised the missing glyph count |
| Mock backend | Expiration without host updates, hide/show, 16-caption limit, 4,000 concurrent updates and repeated close passed |
| Xvfb with xcompmgr | Two-line screenshot, timed clearing, underlying GTK pointer motion, button down/up, scrolling, keyboard input and focus passed |
| Xorg 21.1.26 with xcompmgr | A dummy screen and the Xorg inputtest driver sent direct touches and absolute pen presses at an opaque glyph and a transparent pixel. GTK beneath the caption received the two positions and 0.65 normalized pen pressure. ShapeInput had zero rectangles |
| Lifecycle | 40 sessions each on Xvfb and nested Sway. The GTK background retained focus. Samples of long and short magenta text on both black and white backgrounds showed shrink and restoration of the full blank image on close |
| Xvfb without compositor | Opening failed with TransparencyUnavailable |
| Sway 1.12 | Two headless monitors at different scales displayed the text. Nested Sway delivered pointer, drag, scroll and keyboard events to the fullscreen GTK receiver |
| Sway session lock | On a private headless session, the lock protocol blanked the outputs. Updates during lock stayed hidden. After unlock only the latest unexpired caption was visible |
| Niri 26.04 and cosmic-comp 1.12.0 | Nested on Xvfb at 1280 × 800. Fullscreen GTK received clicks, motion, drag, scroll and keys with no focus loss. The sampled glyph cleared |
| Hyprland 0.57.2 | Nested on KWin at 1280 × 720. The caption region showed magenta text and returned to baseline on hide and after TTL. Show restored text. The comparison excluded changing compositor notices. Input was not evaluated here |
| Output changes | Sway and KWin with two virtual outputs passed 100/125/150/200% scale, rotation, disable/enable and 1,000 updates. Both returned a new ID for the same connector. The binding reported loss and restoration. Sway pixel checks also verified text on the selected monitor only |
| Connection loss | Restarted xcompmgr on Xvfb and relaunched Sway on the same socket. Both passed pixel comparisons for the restored caption, expiration during the outage, suppression of a stale numeric target, retargeting, clear and close during backoff. A paused private Sway process withheld buffer releases during 600 updates. The final pixels matched the reference after resumption |
| Xfwm 4.20.0 | Two Xvfb workspaces, unchanged EWMH client lists, active window and work area. Hide, show, shrink, timed clearing and fullscreen GTK input passed. The isolated test had no running accessibility bus or panel |
| XWayland on Sway | Automatic selection preferred Wayland. Explicit X11 opened XWayland. Both showed and hid text in screenshots. XWayland used software rendering |
| XWayland on virtual KWin | Both overlay and receiver used X11. Empty ShapeInput and two sampled pixels were verified directly. A virtual seat delivered touch at the opaque and transparent locations, plus mouse, scroll, drag and keyboard events without a focus change |
| KWin virtual | Timed example, C client initialization, invalid UTF-8 rejection, clear and close passed. A fullscreen GTK application received virtual pointer presses, drag, scroll, key and touch while the overlay was active, with no focus loss |
| Qt 6.12.1 | XCB on composited Xvfb and native Wayland on Sway passed preference persistence, preview, a second launch, application exit, StatusNotifierItem registration against a test panel, XEmbed icon docking on X11, tray actions, panel loss and window recovery. Both ran a private PulseAudio fixture and released the source on stop. The host Plasma Wayland watcher registered the app and exposed its four menu actions. The native monitor query succeeded |
| Accessibility | AT-SPI on private X11 and Sway sessions exposed labels for settings, selectors and the sample. Activating preview and save through the accessibility API produced announcements and saved the profile only on request. Local Alt+P and Ctrl+S also passed Qt keyboard tests |
| Live microphone | A consented 20-second session on KDE Wayland received Spanish and English final segments and an ES → EN translation. Only aggregate language and timing information was retained |
| GNOME Shell 51.2 | Headless session with an isolated bus loaded the extension. Explicit and automatic client selection, output query and pixel updates succeeded. A separate GTK receiver kept focus and received simulated button, drag, wheel and keyboard events via the test compositor. Disabling the extension while idle reported a disconnect. Re-enabling it restored the outputs with a new connection generation |
| Translation | Six v3 INT8 exports verified against local checksums and exercised with directional test phrases. Tiny also downloaded from the pinned Hub revisions. Both directions of all three presets matched the upstream wrapper on the parity fixture with beam widths 1 and 2 |
| Speech | Synthetic Spanish, English and French WAV replayed through Fluid Speech Pro on Vulkan and the native Sway overlay. Also passed through a private PulseAudio monitor and the X11 client. Final routes were ES → EN, EN → ES and original only |
| Performance | Short X11 run of 93 updates, p95 2.56 ms to submission and about 20 MiB RSS including Python. This measures command submission through the client event, excluding compositor scanout |

## Build verification

On the same host with the same toolchain and locked dependencies, a separate empty Cargo target directory produced byte-identical release binaries for the C ABI library, basic, timed and multi_monitor. Rebuilding the two archives with unchanged inputs also reproduced their SHA-256 values. The application and model dependencies are installed separately. No cross-toolchain reproducibility is implied.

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

With the word-confidence and partial-history checks enabled, three more repeats ran while two long-running caption sessions and two evaluation engines shared the GPU. The nine finals yielded all six expected bilingual updates, no French translation and zero queue drops. First partial, final, MT, render and bilingual p95 values were 1388.8, 2015.8, 244.4, 13.4 and 2273.1 ms respectively. Median bilingual time was 1313.3 ms. The final and bilingual p95 exceeded the provisional targets under this five-engine load. For this small trial p95 again equals the slowest sample.

After the competing sessions exited, the same three repeats with the updated policy and a single engine yielded nine finals and six bilingual submissions with no drops. First partial, final, MT, render and bilingual p95 were 1269.0, 806.8, 239.2, 14.1 and 1060.0 ms respectively. Median bilingual submission was 826.0 ms. Both short comparisons use the same three synthetic utterances and exclude physical capture and scanout.

### Two simultaneous one-hour sessions

Two independent user services each replayed 180 copies of the same ES, EN and FR fixture in real time on a private Sway display. Each ran Fluid Speech Pro on Vulkan, a Python client and two Tiny INT8 CPU workers with two threads each. The timing probe and drop counter ran against the earlier release build at `7911507`. These sessions started before the new confidence and partial-history rules. Additional speech evaluation jobs shared the GPU for part of the hour. Both services exited successfully after 1 h 6.3 s.

| Observation per session | A | B |
| --- | ---: | ---: |
| Engine hello from client start | 2.885 s | 2.884 s |
| Final segments, ES / EN / FR | 180 / 180 / 180 | 180 / 180 / 180 |
| Bilingual submissions / queue drops | 360 / 0 | 360 / 0 |
| First partial p95 | 1397.2 ms | 1396.3 ms |
| Final p95 | 1355.8 ms | 1347.6 ms |
| MT including queue p95 | 265.6 ms | 267.9 ms |
| Renderer submission p95 | 13.2 ms | 13.2 ms |
| End of speech to bilingual submission, median | 970.6 ms | 975.6 ms |
| End of speech to bilingual submission, p95 | 1527.0 ms | 1528.5 ms |
| Mean CPU as a fraction of one core | 19.02% | 19.29% |
| Peak sampled RSS / last sample | 644.1 / 286.4 MiB | 643.9 / 237.9 MiB |
| Accumulated GPU engine time | 390.44 s | 390.73 s |

Each run checked language order and the presence of a bilingual update for every Spanish and English final and none for French. Both missed the 1200 ms final transcript target. First partial, MT, renderer and bilingual submission p95 stayed within their targets.

Resource sampling covered the Python client and direct child processes at 60 one-minute intervals. Summed RSS counts shared pages in each process and excludes the compositor. The full systemd service peaks including the test desktop were 1.4G and 1.3G, with swap peaks of 344.9M and 357.9M. GPU time adds DRM engine counter deltas after deduplicating client IDs. Multiple engines can overlap, so the sum cannot be interpreted as wall time or normalized GPU utilization. Engine hello measures availability of the speech service. It excludes any outstanding initialization of translation workers.

## Speech calibration

The first batch used six clips each from ten languages in the Fluid Captions spike manifest. It included MINDS-14 and Multilingual LibriSpeech rows 20–25. The longest final in each clip matched its language on all 60 clips. Across 140 final segments the initial rule routed 25 of 26 ES/EN segments correctly and misrouted one five-word Dutch fragment as English. The stricter short-phrase gate also skips a five-word Spanish fragment in that batch. Normalized word and character edits totalled 181/1802 and 365/9987.

On an independent set of 60 clips (rows 60–65 from the same ten languages), the longest final matched the expected language in 60/60 clips. The updated rule made 23 correct translation decisions in 31 ES/EN segments, withheld eight and made zero requests in 110 other-language segments. Replaying this set with both the word-confidence gate and partial-language history preserved all 23 decisions. No final carried an unknown label (0/141) and one contained multiple spans. Observed routing precision was 23/23 and coverage was 74.2% of ES/EN segments. Normalized word error rate was 183/1641 (11.2%) and character error rate was 426/9288 (4.6%). The samples cover English, Spanish, French, German, Italian, Portuguese, Polish, Dutch, Russian and Czech. These are transcription and routing results.

### Synthetic language and mixed-speech probes

One eSpeak NG market sentence per model language produced 23 finals from 25 inputs. Hungarian and Romanian produced none. Of the 23 finals, 12 matched the expected language. Bulgarian and Croatian mapped to Polish, Czech to Slovak, Greek and Slovenian to Croatian, and Danish, Latvian, Lithuanian, Maltese, Russian and Ukrainian to English. Word and character error rates were 154/238 (64.7%) and 578/1384 (41.8%). This small synthetic set exposed recognition failures and was used for tuning.

Before checking mean word confidence, six of the 21 non-target finals would have been translated. Their mean word confidence was below 0.45. With the [updated policy](MODELS.md), none of those 21 finals triggered a request and the Spanish and English cases both selected the correct direction. None of the 23 final labels was unknown. A confident-looking language label does not guarantee correct recognition.

A second probe covered a short reply, a name, Turkish, mixed ES/EN, ES/PT and EN/FR, and silence. Silence yielded no final. The other six yielded no translation requests after the update. The ES/EN final retained only the English portion. A Spanish partial allowed the client to withhold translation of that final, but the missing speech could not be reconstructed. The outcome depends on what revisions Fluid provides.

### Paired review

A blind comparison of Tiny and Small used one Spanish source and one English source. Both alternatives were rated acceptable on each item, giving one tie in each direction. Six other pairs were unscored. This is too little evidence to rank the models or draw general quality conclusions. Tiny remains the default.

## Input interruptions and overlapping speech

A private PulseAudio daemon was restarted during FFmpeg startup on X11 and during live capture on Sway. In each run the original client reopened the test monitor, translated Spanish and English in the expected directions and left French untranslated. Unit fixtures also exercised missing offline files, a corrupt download, a crashed worker, timeout, malformed response and successful replacement worker.

A synthetic Sway replay used eight contiguous Spanish repetitions (41 seconds), English with seeded white noise at 10 dB signal-to-noise ratio, Spanish and English overlapped at comparable levels, then clean French. Three Spanish finals and the noisy English final took the expected routes. There was no separate final for the overlapping voices. The final French segment stayed original and the process drained successfully. No speaker separation or simultaneous-speaker accuracy is claimed.

## Reproduction

Build debug libraries and examples using `cargo build --workspace --lib --examples --locked`. The desktop helper uses Xvfb, xcompmgr, xdotool, Sway, grim, KWin and GTK 3 via PyGObject. Use the system Python for GTK. The helper accepts a command to run on a disposable display. It also searches `target/desktop/usr` for locally extracted desktop packages.

```sh
cargo test --locked -p overlay-text pixel_snapshots -- --ignored
python3 tests/desktop.py x11 python3 tests/passive.py
python3 tests/desktop.py x11 python3 tests/lifecycle.py
python3 tests/desktop.py nested python3 tests/lifecycle.py
bash tests/xorg.sh
python3 tests/desktop.py niri python3 tests/passive.py
python3 tests/desktop.py cosmic python3 tests/passive.py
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

The Xorg test requires bubblewrap, Xorg with the inputtest driver and development header, xf86-video-dummy, Xlib and Xext. It uses a private network and device namespace. On Arch the required Xorg files can also be extracted under `target/xorg/usr`. The nested compositor tests also search `target/niri/usr`, `target/cosmic-comp/usr` and `target/hyprland/usr`. The Hyprland test below exposes only a render node to the nested compositor. Adapt the render node name to the test machine.

```sh
bwrap --ro-bind / / --tmpfs /tmp --tmpfs /run --dev /dev \
    --dev-bind /dev/dri/renderD128 /dev/dri/renderD128 --proc /proc \
    --unshare-pid --die-with-parent --new-session --setenv HOME /tmp \
    python3 tests/desktop.py kwin dbus-run-session -- python3 tests/hyprland.py
```

The snapshot test uses Fontconfig and sha256sum to verify the exact DejaVu Sans, Noto Color Emoji and Noto Sans CJK JP files listed in the test. Font files are external. The Xfwm test requires xfwm4, xfconf, xprop and ImageMagick. The KWin output test uses kscreen-doctor. Set `SUBTITLE_OVERLAY_LIB` to the absolute shared library path to select a specific build. The Python binding prefers release over debug.

Run the desktop tests with the GUI requirements installed. The test watcher uses the system Python with dbus-python and PyGObject on a private bus. Repeat with `sway` instead of `x11`.

```sh
python3 tests/desktop.py x11 dbus-run-session -- .venv/bin/python tests/gui.py
python3 tests/desktop.py x11 dbus-run-session -- python3 tests/accessibility.py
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
cc tests/xshape.c -lX11 -lXext -o target/xshape
python3 tests/desktop.py kwin-xwayland python3 tests/passive.py
```

Run the session lock test exclusively on the isolated headless Sway compositor created by the test harness. The helper accepts an already-open test socket. Set `LOCK_XML` to `staging/ext-session-lock/ext-session-lock-v1.xml` from wayland-protocols.

```sh
wayland-scanner client-header "$LOCK_XML" target/session-lock.h
wayland-scanner private-code "$LOCK_XML" target/session-lock-protocol.c
cc -Itarget tests/session-lock.c target/session-lock-protocol.c -lwayland-client -o target/session-lock
python3 tests/desktop.py sway python3 tests/lock.py
```

The GNOME harness uses bubblewrap and a local GNOME Shell 51 installation tree at `target/gnome/usr`. It mounts that tree over the system files in a temporary namespace. Run `python3 tests/gnome.py`. The test bus also acts as a stand-in for system services. Unavailable portal, calendar and account services emitted warnings. The test covers the Shell extension API and the private Mutter remote desktop session.

For a fresh regression fixture, install espeak-ng and FFmpeg. Generate a 16 kHz mono WAV with Spanish, English and French utterances separated by 1.5 seconds of silence. The phrases are illustrative and need not produce identical numbers across ASR or synthesizer versions.

```sh
python3 tests/fixture.py
.venv/bin/python tests/speech_matrix.py "$HOME/.local/share/fluid-captions"
.venv/bin/python tests/review.py
python3 tests/desktop.py sway .venv/bin/python tests/latency.py target/fixture.wav --repeat 10 --partial-ms 600
python3 tests/desktop.py x11 .venv/bin/python tests/voice.py target/fixture.wav --restart
python3 tests/desktop.py sway .venv/bin/python tests/voice.py target/fixture.wav --restart --after-ready
python3 tests/desktop.py sway .venv/bin/python tests/stress_audio.py
```

The microphone-path test uses a private PulseAudio daemon with a synthetic sink. Use `tests/evaluate.py` with a directory containing the Fluid spike manifest and the path to an installed engine to measure transcript errors and routing.

To reproduce the sustained workload, run the following command in two separate shells at the same time after generating the fixture. Use a separate log per process. Both sessions create private Sway displays.

```sh
python3 tests/desktop.py sway .venv/bin/python tests/latency.py target/fixture.wav --repeat 180 --observe 60
```

The paired review needs both Tiny and Small model pairs. Use `tests/review.py --help` for scoring instructions. Keep the seed and model revisions fixed between viewing and scoring.

## Remaining verification

Physical touch and pen devices, Plasma X11, Hyprland input delivery and lock behavior outside the tested Sway session remain unverified. The small paired review should be expanded before making comparative quality claims. Hardware-specific presentation latency and individual VAD and language detector timings are unavailable from the client measurements.
