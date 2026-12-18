"""Run only inside tests/desktop.py on a disposable display."""

import os
import subprocess
import time
from pathlib import Path

import gi

gi.require_version("Gtk", "3.0")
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
events.clear()
with subprocess.Popen(
    ["target/debug/examples/timed"], stdout=subprocess.PIPE, text=True
) as client:
    print(client.stdout.readline())
    pump(0.6)
    assert client.poll() is None
    if "DISPLAY" in os.environ:
        subprocess.run(
            [
                "xdotool",
                "mousemove",
                "480",
                "425",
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
    else:
        sock = next(runtime.glob("sway-ipc.*.sock"))
        for action in (
            "set 640 600",
            "press button1",
            "set 650 610",
            "release button1",
            "press button4",
            "release button4",
        ):
            subprocess.run(
                [
                    "swaymsg",
                    "-s",
                    str(sock),
                    "seat",
                    "seat0",
                    "cursor",
                    *action.split(),
                ],
                check=True,
            )
            pump(0.05)
    pump(0.25)
    print(events)
    assert "focus-out" not in events
    assert {"motion-notify", "button-press", "button-release", "scroll"} <= set(events)
    if "DISPLAY" in os.environ:
        assert "key-press" in events
    assert client.wait(timeout=6) == 0
