"""Verify live Sway output reconfiguration and rendering on two headless monitors."""

import ctypes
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
socket = next(runtime.glob("sway-ipc.*.sock"))
client = Overlay(Namespace(backend="wayland", font_size=32, margin=48, monitor="all"))


def outputs():
    client.poll()
    client.check(
        client.lib.so_capabilities(
            client.handle, client.buffer, ctypes.c_size_t(len(client.buffer))
        )
    )
    return {out["name"]: out for out in json.loads(client.buffer.value)["outputs"]}


def change(*args):
    result = subprocess.check_output(["swaymsg", "-s", str(socket), "-r", *args])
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
    until(lambda o: len(o) == 2 and o["HEADLESS-1"]["scale"] == 1.25)
    for scale in [1.5, 2, 1, 1.25]:
        change("output", "HEADLESS-1", "scale", str(scale))
        until(lambda o, expected=scale: o["HEADLESS-1"]["scale"] == expected)
    change("output", "HEADLESS-1", "transform", "90")
    until(lambda o: o["HEADLESS-1"]["width"] < o["HEADLESS-1"]["height"])
    change("output", "HEADLESS-1", "disable")
    until(lambda o: len(o) == 1)
    change("output", "HEADLESS-1", "enable")
    restored = until(lambda o: len(o) == 2)
    client.send("set_target", {"id": restored["HEADLESS-2"]["id"]})
    for i in range(1000):
        client.display("a", f"Updated {i}", 1)
    time.sleep(0.3)
    client.poll()
    print("Scale, rotation, output removal, restoration and rapid updates passed")
finally:
    client.close()
