# Validation report

Recorded on CachyOS x86-64, AMD BC-250 with RADV, Rust 1.100.1, Python 3.14.10. These checks use isolated desktops. The release gates in [VALIDATION.md](VALIDATION.md) include additional hardware and human evaluation.

| Check | Observed result |
| --- | --- |
| CPU rasterization | Multilingual pixels, repeat rendering, alpha and invalid UTF-8 boundaries passed |
| Mock backend | Expiration without host updates, hide/show, 16-caption limit, 4,000 concurrent updates and repeated close passed |
| Xvfb with xcompmgr | Two-line screenshot, timed clearing, underlying GTK pointer motion, button down/up, scrolling, keyboard input and focus passed |
| Xvfb without compositor | Opening failed with TransparencyUnavailable |
| Sway 1.12 | Two headless monitors at different scales displayed the text. Nested Sway delivered pointer, drag, scroll and keyboard events to the fullscreen GTK receiver |
| Output changes | Sway scale changes through 100/125/150/200%, rotation, disable/enable and 1,000 updates passed |
| KWin virtual | Timed example, C client initialization, invalid UTF-8 rejection, clear and close passed |
| GNOME Shell 51.2 | Headless session with an isolated bus loaded the extension. Explicit and automatic client selection, output query and pixel updates succeeded |
| Translation | Six v3 INT8 exports verified against local checksums and exercised with directional test phrases. Tiny also downloaded from the pinned Hub revisions |
| Speech | Synthetic Spanish, English and French WAV replayed through Fluid Speech Pro on Vulkan and the native Sway overlay. Also passed through a private PulseAudio monitor and the X11 client. Final routes were ES → EN, EN → ES and original only |
| Performance | Short X11 run of 93 updates, p95 2.56 ms to submission and about 20 MiB RSS including Python. This measures command submission through the client event, excluding compositor scanout |

## Speech calibration

The first batch used six clips each from ten languages in the Fluid Captions spike manifest. It included MINDS-14 and Multilingual LibriSpeech rows 20–25. The longest final in each clip matched its language on all 60 clips. Across 140 final segments the initial rule routed 25 of 26 ES/EN segments correctly and misrouted one five-word Dutch fragment as English. The stricter short-phrase gate also skips a five-word Spanish fragment in that batch. Normalized word and character edits totalled 181/1802 and 365/9987.

## Reproduction

Build debug libraries and examples using `cargo build --workspace --lib --examples --locked`. The desktop helper uses Xvfb, xcompmgr, xdotool, Sway, grim, KWin and GTK 3 via PyGObject. Use the system Python for GTK. The helper accepts a command to run on a disposable display. It also searches `target/desktop/usr` for locally extracted desktop packages.

```sh
python3 tests/desktop.py x11 python3 tests/passive.py
python3 tests/desktop.py nested python3 tests/passive.py
python3 tests/desktop.py sway python3 tests/outputs.py
python3 tests/desktop.py kwin
python3 tests/desktop.py sway python3 tests/soak.py 3600
.venv/bin/python -m unittest discover examples/live-captions
```

The GNOME harness uses bubblewrap and a local GNOME Shell 51 installation tree at `target/gnome/usr`. It mounts that tree over the system files in a temporary namespace. Run `python3 tests/gnome.py`. The test bus also acts as a stand-in for system services. Unavailable portal, calendar and account services emitted warnings. The test covers the Shell extension API.

For microphone-path testing, generate a mono WAV with Spanish, English and French utterances separated by 1.5 seconds of silence. Use `python3 tests/desktop.py x11 .venv/bin/python tests/voice.py AUDIO.wav`. The test uses a private PulseAudio daemon with a synthetic sink. Use `tests/evaluate.py` with a directory containing the Fluid spike manifest and the path to an installed engine to measure transcript errors and routing.

## Remaining verification

Physical microphone speech, touch and tablet input, additional desktops and window managers, real lock transitions and shared GPU workloads need validation. Human translation review and hardware-specific presentation latency measurements are pending. The sample results describe the tested inputs and configurations.
