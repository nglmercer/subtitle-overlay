"""Run only inside tests/desktop.py on a disposable display."""

import os
import subprocess
import time
from pathlib import Path

import gi

gi.require_version("Gtk", "3.0")
gi.require_version("Gdk", "3.0")
from gi.repository import Gdk, Gtk

runtime = Path(os.environ["XDG_RUNTIME_DIR"])
if not (runtime / "isolated-overlay-test").exists():
    raise RuntimeError("requires an isolated desktop")

window = Gtk.Window()
window.set_title("Overlay input receiver")
window.set_default_size(960, 540)
window.add_events(Gdk.EventMask.ALL_EVENTS_MASK)
events = []
for event in (
    "button-press",
    "button-release",
    "motion-notify",
    "scroll",
    "key-press",
    "touch",
    "focus-out",
):
    window.connect(
        event + "-event", lambda widget, data, name=event: events.append(name)
    )
window.show_all()
window.fullscreen()


def pump(seconds):
    deadline = time.monotonic() + seconds
    while time.monotonic() < deadline:
        while Gtk.events_pending():
            Gtk.main_iteration()
        time.sleep(0.005)


pump(0.4)
x11 = os.environ["XDG_SESSION_TYPE"] == "x11"
if x11:
    subprocess.run(
        ["xdotool", "windowfocus", str(window.get_window().get_xid())], check=True
    )
    pump(0.1)


def capture():
    return subprocess.check_output(
        ["import", "-window", "root", "-depth", "8", "rgb:-"]
    )


kwin = os.getenv("WAYLAND_DISPLAY") == "wayland-2" and not os.getenv("DISPLAY")
if not kwin:
    if not os.getenv("DISPLAY"):
        raise RuntimeError("use x11, nested or kwin for input testing")
    baseline = capture()
events.clear()
with subprocess.Popen(
    ["target/debug/examples/timed"], stdout=subprocess.PIPE, text=True
) as client:
    print(client.stdout.readline())
    pump(0.6)
    assert client.poll() is None
    if kwin:
        with subprocess.Popen(["target/kwin-input"]) as fake:
            pump(0.8)
            assert fake.wait(timeout=2) == 0
    else:
        visible = capture()
        assert len(visible) == len(baseline) == 960 * 540 * 3
        changed = [
            i // 3
            for i in range(0, len(visible), 3)
            if visible[i : i + 3] != baseline[i : i + 3]
        ]
        assert 200 < len(changed) < 50000, len(changed)
        glyph = next(i for i in changed if 400 < i // 960 < 490 and 370 < i % 960 < 590)
        subprocess.run(
            [
                "xdotool",
                "mousemove",
                str(glyph % 960),
                str(glyph // 960),
                "mousedown",
                "1",
                "mousemove",
                "500",
                "420",
                "mouseup",
                "1",
                "click",
                "4",
                "key",
                "a",
            ],
            check=True,
        )
    pump(0.25)
    print(events)
    assert "focus-out" not in events
    assert {"motion-notify", "button-press", "button-release", "scroll"} <= set(events)
    assert "key-press" in events
    if kwin:
        assert "touch" in events
    assert client.wait(timeout=6) == 0
    if not kwin:
        pump(0.15)
        cleared = capture()
        assert cleared[3 * glyph : 3 * glyph + 3] == baseline[3 * glyph : 3 * glyph + 3]
        print(len(changed), "changed pixels, glyph cleared")
