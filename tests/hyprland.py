"""Run Hyprland inside desktop.py kwin without inheriting a host display."""

import os
import subprocess as sp
import sys
import time
from pathlib import Path

sys.path.insert(0, "examples/live-captions")
from overlay import Overlay
from settings import Settings

runtime = Path(os.environ["XDG_RUNTIME_DIR"])
if not (
    (runtime / "isolated-overlay-test").is_file()
    and os.environ.get("WAYLAND_DISPLAY") == "wayland-2"
    and (runtime / "wayland-2").is_socket()
    and not os.getenv("WAYLAND_SOCKET")
):
    raise RuntimeError("requires isolated KWin")
local = Path("target/hyprland/usr").resolve()
env = dict(
    os.environ,
    PATH=f"{local}/bin:" + os.environ["PATH"],
    LD_LIBRARY_PATH=f"{local}/lib:" + os.environ["LD_LIBRARY_PATH"],
    HOME=str(runtime),
    XDG_DATA_HOME=str(runtime),
    XDG_STATE_HOME=str(runtime),
    XDG_CACHE_HOME=str(runtime),
    HYPRLAND_NO_SD_NOTIFY="1",
    HYPRLAND_NO_SD_VARS="1",
    XDG_CURRENT_DESKTOP="Hyprland",
)
config = runtime / "hyprland.lua"
config.write_text(
    'hl.monitor({ output="", mode="preferred", position="auto", scale=1 })\nhl.config({animations={enabled=false}, misc={disable_hyprland_logo=true, disable_splash_rendering=true}, xwayland={enabled=false}})\n'
)


def image():
    frame = sp.check_output(["grim", "-t", "ppm", "-"], timeout=4)
    magic, size, depth, rgb = frame.split(b"\n", 3)
    assert magic == b"P6" and depth == b"255"
    w, h = map(int, size.split())
    # Ignore status messages and compositor decorations above the caption.
    return rgb[(h - 120) * w * 3 : (h - 35) * w * 3]


def wait(predicate):
    for _ in range(120):
        if server.poll() is not None:
            raise RuntimeError("Hyprland exited")
        value = predicate()
        if value:
            return value
        time.sleep(0.05)
    raise TimeoutError(predicate)


with sp.Popen(["Hyprland", "-c", str(config)], env=env) as server:
    try:
        sock = wait(
            lambda: next(
                (
                    item
                    for item in runtime.glob("wayland-*")
                    if item.is_socket() and item.name != "wayland-2"
                ),
                None,
            )
        )
        os.environ["WAYLAND_DISPLAY"] = sock.name
        time.sleep(1)
        client = Overlay(Settings(foreground="#ff00ff"))
        try:
            print(client.capabilities(), flush=True)
            assert client.capabilities()["backend"] == "wayland"
            before = image()
            assert before.count(b"\xff\x00\xff") == 0
            client.display("one", "Hyprland subtitles", 5)
            wait(lambda: image().count(b"\xff\x00\xff") > 100)
            client.check(client.lib.so_hide(client.handle))
            wait(lambda: image() == before)
            client.check(client.lib.so_show(client.handle))
            wait(lambda: image().count(b"\xff\x00\xff") > 100)
            wait(lambda: image() == before)
            client.poll()
            print("PASS Hyprland show, hide and TTL")
        finally:
            client.close()
    finally:
        server.terminate()
        server.wait(timeout=4)
