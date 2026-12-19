"""Validate lock isolation on desktop.py's private headless Sway compositor."""

import os
import select
import socket
import subprocess
import sys
import time
from pathlib import Path

sys.path.insert(0, "examples/live-captions")
from overlay import Overlay
from settings import Settings

runtime = Path(os.environ["XDG_RUNTIME_DIR"])
endpoint = runtime / os.environ["WAYLAND_DISPLAY"]
if not (
    (runtime / "isolated-overlay-test").is_file()
    and endpoint.resolve().parent == runtime
    and endpoint.is_socket()
    and any(runtime.glob("sway-ipc.*.sock"))
    and os.environ.get("WLR_BACKENDS") == "headless"
    and "WAYLAND_SOCKET" not in os.environ
):
    raise RuntimeError("only on the private Sway test desktop")


def image():
    return subprocess.check_output(["grim", "-t", "ppm", "-"], timeout=3)


def expect(predicate):
    for _ in range(50):
        frame = image()
        if predicate(frame):
            return frame
        time.sleep(0.04)
    raise TimeoutError(predicate)


client = Overlay(Settings())
try:
    blank = image()
    client.display("live", "Latest", 30)
    live = expect(lambda p: p != blank)
    client.display("live", "Before lock", 30)
    expect(lambda p: p not in (live, blank))
    with socket.socket(socket.AF_UNIX) as sock:
        sock.connect(str(endpoint))
        fd = sock.fileno()
        with subprocess.Popen(
            ["target/session-lock", str(fd)],
            pass_fds=[fd],
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
        ) as locker:
            try:
                assert select.select([locker.stdout], [], [], 4)[0]
                assert locker.stdout.readline() == b"locked\n"
                locked = image()
                # The session lock client has no surfaces. Sway must blank the outputs.
                pixels = locked.split(b"\n", 3)[-1]
                assert pixels == pixels[:3] * (len(pixels) // 3)
                client.display("live", "Latest", 30)
                client.display("expire", "Must expire", 0.3)
                time.sleep(0.65)
                assert image() == locked
                client.poll()
            finally:
                locker.communicate(input=b"\n", timeout=4)
            assert locker.returncode == 0
    expect(lambda p: p == live)
    print(
        "PASS private Sway lock, hidden updates, TTL and current caption after unlock"
    )
finally:
    client.close()
