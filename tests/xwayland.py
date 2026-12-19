"""Check native preference and explicit X11 presentation on isolated Sway."""

import os
import subprocess
import sys
import time
from pathlib import Path

sys.path.insert(0, "examples/live-captions")
from overlay import Overlay
from settings import Settings

runtime = Path(os.environ["XDG_RUNTIME_DIR"])
assert (runtime / "isolated-overlay-test").exists()
assert (runtime / "xdisplay").read_text().strip() == os.environ["DISPLAY"]


def screen():
    return subprocess.check_output(
        ["grim", "-o", "HEADLESS-2", "-t", "ppm", "-"], timeout=4
    )


def check(predicate):
    for _ in range(60):
        if predicate(screen()):
            return
        time.sleep(0.04)
    raise TimeoutError(predicate)


for backend, expected in [("auto", "wayland"), ("x11", "x11")]:
    baseline = screen()
    client = Overlay(Settings(backend=backend, monitor="HEADLESS-2"))
    try:
        assert client.capabilities()["backend"] == expected
        client.display("live", "Hello XWayland", 10)
        check(
            lambda image, baseline=baseline: (
                image != baseline and image.count(b"\xff") > 100
            )
        )
        client.check(client.lib.so_hide(client.handle))
        check(lambda image, baseline=baseline: image == baseline)
        client.poll()
        print("PASS", backend, expected, flush=True)
    finally:
        client.close()
