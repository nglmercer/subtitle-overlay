"""Verify live Sway and KWin output reconfiguration and rendering on two headless monitors."""

import json
import os
import subprocess
import sys
import time
from argparse import Namespace
from pathlib import Path

sys.path.insert(0, "examples/live-captions")
from overlay import Overlay

runtime = Path(os.environ["XDG_RUNTIME_DIR"])
assert (runtime / "isolated-overlay-test").exists()
socket = next(runtime.glob("sway-ipc.*.sock"), None)
kwin = socket is None
if kwin:
    assert os.environ.get("WAYLAND_DISPLAY") == "wayland-2" and not os.getenv(
        "WAYLAND_SOCKET"
    )
    assert (runtime / "wayland-2").is_socket()
first, second = ("Virtual-0", "Virtual-1") if kwin else ("HEADLESS-1", "HEADLESS-2")
client = Overlay(Namespace(backend="wayland", font_size=32, margin=48, monitor=first))


transitions = []


def outputs():
    client.poll(transitions.append)
    return {out["name"]: out for out in client.outputs()}


def has_text(output):
    image = subprocess.check_output(["grim", "-o", output, "-t", "ppm", "-"], timeout=5)
    assert image.startswith(b"P6")
    return image.split(b"\n", 3)[-1].count(b"\xff") > 100


def change(action, value=None):
    if kwin:
        option = {"transform": "rotation"}.get(action, action)
        suffix = f".{value}" if value is not None else ""
        subprocess.run(
            ["kscreen-doctor", f"output.{first}.{option}{suffix}"],
            check=True,
            timeout=6,
        )
    else:
        extra = [str(value)] if value is not None else []
        result = subprocess.check_output(
            ["swaymsg", "-s", str(socket), "-r", "output", first, action, *extra],
            timeout=6,
        )
        assert all(item["success"] for item in json.loads(result)), result


def until(predicate):
    for _ in range(150):
        current = outputs()
        if predicate(current):
            return current
        time.sleep(0.03)
    raise TimeoutError(current)


try:
    client.display("a", "Hello\n¡Hola!", 60)
    initial = until(
        lambda o: len(o) == 2 and o[first]["scale"] == (1 if kwin else 1.25)
    )
    print("initial", initial, flush=True)
    if not kwin:
        until(lambda _: has_text(first) and not has_text(second))
    for scale in [1.25, 1.5, 2, 1]:
        change("scale", scale)
        until(lambda o, expected=scale: o[first]["scale"] == expected)
    change("transform", "left" if kwin else "90")
    until(lambda o: o[first]["width"] < o[first]["height"])
    change("transform", "normal")
    until(lambda o: o[first]["width"] > o[first]["height"])
    change("disable")
    until(lambda o: len(o) == 1 and second in o)
    until(lambda _: transitions == [False])
    client.display("a", "Updated while disconnected", 45)
    change("enable")
    restored = until(lambda o: len(o) == 2 and first in o)
    print("restored", restored, flush=True)
    until(lambda _: transitions == [False, True])
    if not kwin:
        until(lambda _: has_text(first) and not has_text(second))
    client.send("set_target", {"id": restored[second]["id"]})
    for i in range(1000):
        client.display("a", f"Updated {i}", 1)
    time.sleep(0.3)
    client.poll()
    print("Scale, rotation, output removal, restoration and rapid updates passed")
finally:
    client.close()
