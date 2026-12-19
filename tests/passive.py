"""Run only inside tests/desktop.py on a disposable display."""

import os
import subprocess
import sys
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
touches = []
pens = []
xorg = "--xorg" in sys.argv


def note_pen(widget, data):
    source = data.get_source_device()
    if source and source.get_name() == "Overlay test stylus":
        pens.append((data.x_root, data.y_root, data.get_axis(Gdk.AxisUse.PRESSURE)))


window.connect("button-press-event", note_pen)


def note_touch(widget, data):
    if data.type == Gdk.EventType.TOUCH_BEGIN:
        touches.append(tuple(map(round, data.get_root_coords()[-2:])))


window.connect("touch-event", note_touch)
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
if os.getenv("XDG_CURRENT_DESKTOP") in ("niri", "cosmic"):
    name = "niri" if os.environ["XDG_CURRENT_DESKTOP"] == "niri" else "Smithay"
    subprocess.run(
        ["xdotool", "search", "--onlyvisible", "--name", name, "windowfocus"],
        check=True,
    )
    pump(0.15)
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


kwin = (
    os.getenv("WAYLAND_DISPLAY") == "wayland-2" and (runtime / "wayland-2").is_socket()
)
if not kwin:
    if not os.getenv("DISPLAY"):
        raise RuntimeError("use x11, nested or kwin for input testing")
    width, height = map(
        int, subprocess.check_output(["xdotool", "getdisplaygeometry"]).split()
    )
    baseline = capture()
events.clear()
env = os.environ.copy()
if kwin and os.getenv("GDK_BACKEND") == "x11":
    env.pop("WAYLAND_DISPLAY")
    env["XDG_SESSION_TYPE"] = "x11"
    assert isinstance(window.get_window(), Gdk.Window) and hasattr(
        window.get_window(), "get_xid"
    )
with subprocess.Popen(
    ["target/debug/examples/timed"], env=env, stdout=subprocess.PIPE, text=True
) as client:
    capabilities = client.stdout.readline()
    print(capabilities)
    expected = "x11" if env.get("XDG_SESSION_TYPE") == "x11" else "wayland"
    assert f'backend: "{expected}"' in capabilities
    pump(0.6)
    assert client.poll() is None
    if kwin:
        coords = []
        if expected == "x11":
            coords = subprocess.check_output(
                ["target/xshape"], text=True, timeout=2
            ).split()
            print("opaque and transparent", coords, flush=True)
        with subprocess.Popen(["target/kwin-input", *coords]) as fake:
            pump(1.2)
            assert fake.wait(timeout=2) == 0
    else:
        visible = capture()
        assert len(visible) == len(baseline) == width * height * 3
        changed = [
            i // 3
            for i in range(0, len(visible), 3)
            if visible[i : i + 3] != baseline[i : i + 3]
        ]
        assert 200 < len(changed) < 50000, len(changed)
        glyph = next(
            i
            for i in changed
            if height - 140 < i // width < height - 50
            and abs(i % width - width // 2) < 110
        )
        if xorg:
            coords = subprocess.check_output(
                ["target/xshape"], text=True, timeout=2
            ).split()
            subprocess.run(["target/xorg-input", *coords], check=True, timeout=2)
            pump(0.15)
            print("targets", coords, "touch", touches, "pen", pens, flush=True)
        subprocess.run(
            [
                "xdotool",
                "mousemove",
                str(glyph % width),
                str(glyph // width),
                "mousedown",
                "1",
                "mousemove",
                str(width // 2 + 20),
                str(height - 120),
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
    if kwin or xorg:
        assert "touch" in events
        print("touch coordinates", touches)
        for i in range(0, len(coords), 2):
            point = tuple(map(int, coords[i : i + 2]))
            assert point in touches
            if xorg:
                assert any(
                    (int(x), int(y)) == point
                    and pressure is not None
                    and abs(pressure - 0.65) < 0.001
                    for x, y, pressure in pens
                ), pens
    assert client.wait(timeout=6) == 0
    pump(0.15)
    assert "focus-out" not in events
    if not kwin:
        cleared = capture()
        assert cleared[3 * glyph : 3 * glyph + 3] == baseline[3 * glyph : 3 * glyph + 3]
        print(len(changed), "changed pixels, glyph cleared")
