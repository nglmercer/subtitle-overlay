import os
import pathlib
import shutil
import subprocess as sp
import sys
import time

p = pathlib.Path
if len(sys.argv) == 1:
    args = [
        "bwrap",
        "--ro-bind",
        "/",
        "/",
        "--overlay-src",
        "/usr",
        "--overlay-src",
        str(p("target/gnome/usr").resolve()),
        "--tmp-overlay",
        "/usr",
        "--tmpfs",
        "/tmp",
        "--tmpfs",
        "/run",
        "--dev",
        "/dev",
        "--proc",
        "/proc",
        "--unshare-pid",
        "--die-with-parent",
        "--new-session",
        "--clearenv",
    ]
    for k, v in {
        "PATH": "/usr/bin",
        "HOME": "/tmp/demo",
        "LANG": "C.UTF-8",
        "GSETTINGS_BACKEND": "keyfile",
        "XDG_RUNTIME_DIR": "/tmp/runtime",
        "XDG_CURRENT_DESKTOP": "GNOME",
        "XDG_SESSION_TYPE": "wayland",
        "LIBGL_ALWAYS_SOFTWARE": "1",
    }.items():
        args += ["--setenv", k, v]
    sys.exit(
        sp.run(
            args + ["dbus-run-session", "--", "python", "tests/gnome.py", "inside"],
            timeout=45,
            check=False,
        ).returncode
    )
if sys.argv[1:] != ["inside"] or os.environ.get("HOME") != "/tmp/demo":
    raise RuntimeError("requires isolated session")
os.environ["DBUS_SYSTEM_BUS_ADDRESS"] = os.environ["DBUS_SESSION_BUS_ADDRESS"]
p("/tmp/runtime").mkdir(mode=0o700)
shutil.copytree(
    "integrations/gnome-shell",
    "/tmp/demo/.local/share/gnome-shell/extensions/subtitle-overlay@nglmercer",
)
sp.run(["glib-compile-schemas", "/usr/share/glib-2.0/schemas"], check=True)
sp.run(
    [
        "gsettings",
        "set",
        "org.gnome.shell",
        "enabled-extensions",
        "['subtitle-overlay@nglmercer']",
    ],
    check=True,
)
shell = sp.Popen(
    [
        "gnome-shell",
        "--headless",
        "--no-x11",
        "--wayland",
        "--virtual-monitor",
        "960x540",
    ]
)
try:
    for _ in range(50):
        if shell.poll() is not None:
            sys.exit(1)
        if (
            sp.run(
                [
                    "gdbus",
                    "call",
                    "--session",
                    "--dest",
                    "org.gnome.Shell.Extensions.SubtitleOverlay",
                    "--object-path",
                    "/org/gnome/Shell/Extensions/SubtitleOverlay",
                    "--method",
                    "org.gnome.Shell.Extensions.SubtitleOverlay.Outputs",
                ],
                stderr=sp.DEVNULL,
                check=False,
            ).returncode
            == 0
        ):
            break
        time.sleep(0.3)
    else:
        sys.exit("No extension")
    os.environ["WAYLAND_DISPLAY"] = next(p("/tmp/runtime").glob("wayland-?")).name
    os.environ["SUBTITLE_OVERLAY_LIB"] = str(
        p("target/debug/libsubtitle_overlay_ffi.so").resolve()
    )
    assert (
        os.environ["DBUS_SYSTEM_BUS_ADDRESS"] == os.environ["DBUS_SESSION_BUS_ADDRESS"]
    )
    import dbus
    import gi

    gi.require_version("Gtk", "3.0")
    gi.require_version("Gdk", "3.0")
    from gi.repository import Gdk, Gtk

    sys.path.insert(0, "examples/live-captions")
    from argparse import Namespace

    from overlay import Overlay

    def pump(seconds):
        end = time.monotonic() + seconds
        while time.monotonic() < end:
            while Gtk.events_pending():
                Gtk.main_iteration()
            time.sleep(0.005)

    bus = dbus.SessionBus()
    remote = "org.gnome.Mutter.RemoteDesktop"
    desktop = dbus.Interface(
        bus.get_object(remote, "/org/gnome/Mutter/RemoteDesktop"), remote
    )
    path = desktop.CreateSession()
    session = dbus.Interface(bus.get_object(remote, path), remote + ".Session")
    session.Start()
    window = Gtk.Window()
    window.set_title("Overlay input receiver")
    window.set_default_size(960, 540)
    window.add_events(Gdk.EventMask.ALL_EVENTS_MASK)
    events = []
    for kind in (
        "button-press",
        "button-release",
        "motion-notify",
        "key-press",
        "scroll",
        "focus-out",
    ):
        window.connect(
            kind + "-event", lambda widget, data, name=kind: events.append(name)
        )
    window.show_all()
    window.fullscreen()
    pump(2.5)
    session.NotifyKeyboardKeycode(1, True)
    session.NotifyKeyboardKeycode(1, False)
    pump(0.6)
    events.clear()
    o = Overlay(Namespace(backend="auto", font_size=30, margin=50, monitor="all"))
    o.display("one", "GNOME Shell 51", 3)
    pump(0.55)
    o.poll()
    o.display("one", "Second caption", 3)
    pump(0.25)
    o.poll()
    session.NotifyPointerMotionRelative(0.0, 174.0)
    pump(0.4)
    session.NotifyPointerMotionRelative(2.0, 0.0)
    pump(0.1)
    session.NotifyPointerButton(272, True)
    pump(0.15)
    session.NotifyPointerMotionRelative(20.0, 0.0)
    pump(0.1)
    session.NotifyPointerButton(272, False)
    session.NotifyPointerAxisDiscrete(0, 1)
    session.NotifyKeyboardKeycode(30, True)
    session.NotifyKeyboardKeycode(30, False)
    pump(0.4)
    o.poll()
    assert o.capabilities()["generation"] == 1
    o.display("one", "Before extension reload", 60)
    pump(0.15)

    def enabled(value):
        sp.run(
            [
                "gsettings",
                "set",
                "org.gnome.shell",
                "enabled-extensions",
                "['subtitle-overlay@nglmercer']" if value else "[]",
            ],
            check=True,
        )

    def wait_connection(connected):
        for _ in range(60):
            pump(0.06)
            o.poll()
            caps = o.capabilities()
            if caps["connected"] == connected:
                return caps
        raise TimeoutError(caps)

    enabled(False)
    assert not wait_connection(False)["outputs"]
    enabled(True)
    restored = wait_connection(True)
    assert restored["generation"] == 2 and restored["outputs"]
    print("PASS GNOME idle extension loss and reconnection", flush=True)
    o.display("one", "After extension reload", 3)
    pump(0.25)
    o.poll()
    o.close()
    pump(0.25)
    print("received", events)
    assert "focus-out" not in events
    assert {
        "button-press",
        "button-release",
        "motion-notify",
        "key-press",
        "scroll",
    } <= set(events)
    session.Stop()
    window.destroy()
    pump(0.1)
finally:
    shell.terminate()
    shell.wait(timeout=4)
