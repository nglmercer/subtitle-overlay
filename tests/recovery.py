"""Lose and recreate the compositor while captions change. Requires desktop.py x11 nocomp."""

import ctypes
import json
import os
import signal
import subprocess
import sys
import time
from contextlib import contextmanager
from pathlib import Path

sys.path.insert(0, "examples/live-captions")
from overlay import Overlay
from settings import Settings

runtime = Path(os.environ["XDG_RUNTIME_DIR"])
assert (runtime / "isolated-overlay-test").exists() and "nocomp" in sys.argv
assert "WAYLAND_SOCKET" not in os.environ
wayland = sys.argv[1] == "sway"
if wayland:
    os.environ.pop("DISPLAY", None)
    os.environ.update(XDG_SESSION_TYPE="wayland", WLR_HEADLESS_OUTPUTS="1")
    config = runtime / "recovery.conf"
    config.write_text("xwayland disable\noutput HEADLESS-1 mode 960x540\n")


def until(predicate, timeout=5):
    end = time.monotonic() + timeout
    while time.monotonic() < end:
        value = predicate()
        if value:
            return value
        time.sleep(0.03)
    raise TimeoutError(predicate)


@contextmanager
def compositor():
    args = ["sway", "-c", str(config)] if wayland else ["xcompmgr", "-n"]
    env = os.environ.copy()
    env.pop("WAYLAND_DISPLAY", None)
    with subprocess.Popen(args, env=env) as process:
        try:
            if wayland:
                sock = until(lambda: next(runtime.glob("wayland-?"), None))
                assert os.environ.setdefault("WAYLAND_DISPLAY", sock.name) == sock.name
            time.sleep(0.2)
            assert process.poll() is None
            yield process
        finally:
            process.terminate()
            process.wait(timeout=5)


def image():
    if wayland:
        return subprocess.check_output(["grim", "-t", "ppm", "-"], timeout=3)
    return subprocess.check_output(
        ["import", "-window", "root", "-depth", "8", "rgb:-"], timeout=3
    )


def receive(kind):
    while True:
        code = client.lib.so_poll_event(
            client.handle, client.buffer, ctypes.c_size_t(len(client.buffer))
        )
        if code == 1:
            return None
        client.check(code)
        message = json.loads(client.buffer.value)
        assert message["type"] not in ("error", "closed"), message
        if message["type"] == kind:
            return message


client = None
# Keep an opaque client beneath the compositor. Xvfb does not repaint its
# bare root after a redirected window disappears.
backdrop = (
    None
    if wayland
    else subprocess.Popen(["xmessage", "-geometry", "960x540+0+0", "Test background"])
)
try:
    with compositor() as server:
        empty = image()
        client = Overlay(Settings())
        first = client.capabilities()
        assert first["connected"] and first["generation"] == 1
        name = first["outputs"][0]["name"]
        client.send("set_target", {"name": name})
        client.display("line", "Final image", 30)
        expected = until(lambda: pixels if (pixels := image()) != empty else None)
        client.display("line", "Superseded", 30)
        until(lambda: image() != expected)
        if wayland:
            # This compositor is a private child started on the test socket.
            # Withhold releases while allowing the renderer to consume updates.
            server.send_signal(signal.SIGSTOP)
            try:
                for i in range(600):
                    client.display("line", f"Delayed release {i}", 20)
                    time.sleep(0.002)
                    client.poll()
                client.display("line", "Final image", 30)
                time.sleep(0.15)
                assert client.capabilities()["generation"] == 1
            finally:
                server.send_signal(signal.SIGCONT)
            until(lambda: image() == expected)
            print("PASS deferred buffer release and coalesced rendering", flush=True)
    assert until(lambda: receive("disconnected"))["generation"] == 1
    lost = client.capabilities()
    assert not lost["connected"] and not lost["outputs"]
    client.display("expired", "Must expire while offline", 0.1)
    client.display("line", "Final image", 30)
    time.sleep(0.4)
    with compositor():
        assert until(lambda: receive("reconnected"))["generation"] == 2
        current = client.capabilities()
        assert current["connected"] and current["generation"] == 2
        until(lambda: image() == expected)
        # Never send an old connection's numeric target to a reused ID.
        client.send("set_target", {"id": current["outputs"][0]["id"]})
    assert until(lambda: receive("disconnected"))["generation"] == 2
    with compositor():
        assert until(lambda: receive("reconnected"))["generation"] == 3
        until(lambda: receive("submitted"))
        time.sleep(0.25)
        assert image() == empty
        client.send("set_target", "all")
        until(lambda: image() == expected)
        client.check(client.lib.so_clear(client.handle))
        until(lambda: image() == empty)
    assert until(lambda: receive("disconnected"))["generation"] == 3
    start = time.monotonic()
    client.close()
    client = None
    assert time.monotonic() - start < 0.5
    print(
        "PASS",
        sys.argv[1],
        "lost display, TTL, named output, reused ID, clear and close",
    )
finally:
    if client:
        client.close()
    if backdrop:
        backdrop.terminate()
        backdrop.wait(timeout=3)
