"""Repeated native opens and compositing on black and white GTK backdrops."""

import os
import subprocess as sp
import sys
import time
from pathlib import Path

import gi

gi.require_version("Gtk", "3.0")
gi.require_version("Gdk", "3.0")
from gi.repository import Gdk, Gtk

sys.path.insert(0, "examples/live-captions")
from overlay import Overlay
from settings import Settings

runtime = Path(os.environ["XDG_RUNTIME_DIR"])
assert (runtime / "isolated-overlay-test").is_file() and os.getenv("DISPLAY")
x11 = os.environ["XDG_SESSION_TYPE"] == "x11"
assert x11 or os.environ["WLR_BACKENDS"] == "x11"


def pump(seconds):
    stop = time.monotonic() + seconds
    while time.monotonic() < stop:
        while Gtk.events_pending():
            Gtk.main_iteration()
        time.sleep(0.002)


def image():
    return sp.check_output(
        ["import", "-window", "root", "-depth", "8", "rgb:-"], timeout=4
    )


def wait_image(predicate):
    for _ in range(30):
        pump(0.04)
        current = image()
        if predicate(current):
            return current
    raise TimeoutError(predicate)


window = Gtk.Window()
window.set_default_size(960, 540)
window.fullscreen()
window.show_all()
pump(0.45)
if x11:
    sp.run(["xdotool", "windowfocus", str(window.get_window().get_xid())], check=True)
    pump(0.1)
lost = []
window.connect("focus-out-event", lambda *_: lost.append(True))
css = Gtk.CssProvider()
Gtk.StyleContext.add_provider_for_screen(
    Gdk.Screen.get_default(), css, Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION
)
for value in (0, 255):
    css.load_from_data(
        ("window { background: #" + format(value, "02x") * 3 + "; }").encode()
    )
    blank = bytes([value]) * (960 * 540 * 3)
    wait_image(lambda current, blank=blank: current == blank)
    for n in range(20):
        client = Overlay(Settings(foreground="#ff00ff"))
        try:
            client.display("one", "Subtitle on a contrasting background", 20)
            if n in (0, 19):
                full = wait_image(lambda current: current.count(b"\xff\x00\xff") > 100)
                assert full[: 960 * 350 * 3] == blank[: 960 * 350 * 3]
                assert full.count(value) > len(blank) * 0.90
                client.display("one", "OK", 20)
                small = wait_image(
                    lambda current, full=full: (
                        current != full and current.count(b"\xff\x00\xff") > 30
                    )
                )
                assert small.count(value) > full.count(value)
            else:
                pump(0.025)
            client.poll()
        finally:
            client.close()
        pump(0.01)
        assert not lost
    wait_image(lambda current, blank=blank: current == blank)
print("PASS 40 native lifecycles, two backdrops, shrink, focus and cleanup")
