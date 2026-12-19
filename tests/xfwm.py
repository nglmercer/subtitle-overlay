"""Run inside desktop.py x11 dbus-run-session with nocomp. Xfwm owns composition."""

import os
import subprocess as sp
import sys
import time
from pathlib import Path

sys.path.insert(0, "examples/live-captions")
from overlay import Overlay
from settings import Settings

runtime = Path(os.environ["XDG_RUNTIME_DIR"])
assert (runtime / "isolated-overlay-test").exists() and "nocomp" in sys.argv
assert (
    os.environ["XDG_SESSION_TYPE"] == "x11" and os.environ["DBUS_SESSION_BUS_ADDRESS"]
)
os.environ.update(
    HOME=str(runtime), XDG_CACHE_HOME=str(runtime), XDG_CURRENT_DESKTOP="XFCE"
)


def run(*args):
    return sp.check_output(args, timeout=4)


def wait(predicate):
    for _ in range(80):
        if predicate():
            return
        time.sleep(0.05)
    raise TimeoutError(predicate)


def properties():
    return (
        run(
            "xprop",
            "-root",
            "_NET_CLIENT_LIST",
            "_NET_CLIENT_LIST_STACKING",
            "_NET_WORKAREA",
        )
        + run("xprop", "-root", "_NET_ACTIVE_WINDOW").split(b",", 1)[0]
    )


def image():
    return run("import", "-window", "root", "-depth", "8", "rgb:-")


wm = sp.Popen(["xfwm4", "--compositor=on", "--vblank=off", "--sm-client-disable"])
try:
    wait(lambda: b"0x" in run("xprop", "-root", "_NET_SUPPORTING_WM_CHECK"))
    run("xdotool", "set_num_desktops", "2")
    time.sleep(0.4)
    for step in ("1", "0"):
        run("xdotool", "set_desktop", step)
        time.sleep(0.4)
    before = properties()
    assert b"_NET_WORKAREA(CARDINAL)" in before
    empty = image()
    client = Overlay(Settings())
    try:
        client.display("test", "Workspace overlay", 30)
        wait(lambda: image() != empty)
        visible = image()
        assert before == properties(), (before, properties())
        for desktop in ("1", "0"):
            run("xdotool", "set_desktop", desktop)
            wait(
                lambda desktop=desktop: (
                    run("xdotool", "get_desktop").strip().decode() == desktop
                )
            )
            time.sleep(0.35)
            assert before == properties(), (before, properties())
            wait(lambda: image() == visible)
        client.check(client.lib.so_hide(client.handle))
        wait(lambda: image() == empty)
        client.check(client.lib.so_show(client.handle))
        wait(lambda: image() == visible)
        client.display("test", "OK", 0.65)
        wait(lambda: image() not in (empty, visible))
        wait(lambda: image() == empty)
    finally:
        client.close()
    assert before == properties(), (before, properties())
    print(
        "PASS Xfwm workspaces, unchanged managed windows and work area, hide/show, shrink and TTL",
        flush=True,
    )
    sp.run([sys.executable, "tests/passive.py"], check=True, timeout=15)
finally:
    wm.terminate()
    wm.wait(timeout=4)
