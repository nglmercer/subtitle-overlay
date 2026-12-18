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
    sys.exit(
        sp.run(
            [
                "python",
                "-c",
                """import sys,time
sys.path.insert(0,'examples/live-captions')
from overlay import Overlay
from argparse import Namespace
o=Overlay(Namespace(backend='auto',font_size=30,margin=50,monitor='all'))
assert o.handle.value
o.display('one','GNOME Shell 51',2)
time.sleep(1)
o.poll()
o.send("upsert", {"id":"one","text":"Second caption"})
time.sleep(.25)
o.poll()
print('presented')
o.close()
""",
            ],
            check=False,
        ).returncode
    )
finally:
    shell.terminate()
    shell.wait(timeout=4)
