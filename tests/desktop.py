import contextlib
import os
import pathlib
import signal
import subprocess as sp
import sys
import tempfile
import time

base = pathlib.Path.cwd()
prefix = base / "target/desktop/usr"
env = dict(
    os.environ,
    PATH=f"{prefix}/bin:" + os.environ["PATH"],
    LD_LIBRARY_PATH=f"{prefix}/lib:{base}/target/debug",
)
mode = sys.argv[1]
if mode not in {"x11", "nested", "kwin", "kwin-dual", "sway", "xwayland"}:
    raise SystemExit("expected x11, nested, kwin, kwin-dual, sway or xwayland")


@contextlib.contextmanager
def launch(*args, **kwargs):
    p = sp.Popen(args, env=env, start_new_session=True, **kwargs)
    try:
        yield p
    finally:
        if p.poll() is None:
            os.killpg(p.pid, signal.SIGTERM)
            try:
                p.wait(3)
            except sp.TimeoutExpired:
                os.killpg(p.pid, signal.SIGKILL)


with tempfile.TemporaryDirectory() as d, contextlib.ExitStack() as stack:
    (pathlib.Path(d) / "isolated-overlay-test").touch()
    env.update(
        XDG_RUNTIME_DIR=d,
        XDG_CONFIG_HOME=d,
        XDG_SESSION_TYPE="wayland",
        WLR_BACKENDS="headless",
        WLR_RENDERER="pixman",
        WLR_HEADLESS_OUTPUTS="2",
        XDG_CURRENT_DESKTOP="sway",
    )
    for key in (
        "DISPLAY",
        "WAYLAND_DISPLAY",
        "WAYLAND_SOCKET",
        "SWAYSOCK",
        "DBUS_SESSION_BUS_ADDRESS",
    ):
        env.pop(key, None)
    if mode in ("x11", "nested"):
        env.update(XDG_SESSION_TYPE="x11")
        x = stack.enter_context(
            launch(
                "Xvfb",
                "-displayfd",
                "1",
                "-screen",
                "0",
                "960x540x24",
                "-nolisten",
                "tcp",
                stdout=sp.PIPE,
            )
        )
        env.update(DISPLAY=":" + x.stdout.readline().decode().strip())
        if mode == "x11" and "nocomp" not in sys.argv:
            stack.enter_context(launch("xcompmgr", "-n"))
        screenshot = ["import", "-window", "root"]
    if mode != "x11":
        if mode == "nested":
            env.update(
                WLR_BACKENDS="x11",
                XDG_SESSION_TYPE="wayland",
                GDK_BACKEND="wayland",
                WLR_X11_OUTPUTS="1",
            )
        config = pathlib.Path(d) / "sway.conf"
        config.write_text(
            "output HEADLESS-1 scale 1.25\noutput HEADLESS-2 scale 1\noutput X11-1 mode 960x540\n"
            + (
                'xwayland force\nexec printenv DISPLAY > "$XDG_RUNTIME_DIR/xdisplay"\n'
                if mode == "xwayland"
                else "xwayland disable\n"
            )
        )
        command = (
            ["sway", "-c", str(config)]
            if mode in ("sway", "nested", "xwayland")
            else [
                "dbus-run-session",
                "--",
                "kwin_wayland",
                "--virtual",
                "--socket",
                "wayland-2",
                "--width",
                "960",
                "--height",
                "540",
                "--output-count",
                "2" if mode == "kwin-dual" else "1",
                "--no-lockscreen",
            ]
        )
        server = stack.enter_context(launch(*command))
        for _ in range(100):
            sockets = list(pathlib.Path(d).glob("wayland-?"))
            if sockets:
                break
            if server.poll() is not None:
                sys.exit(server.returncode)
            time.sleep(0.05)
        env.update(WAYLAND_DISPLAY=sockets[0].name)
        if mode == "xwayland":
            display = pathlib.Path(d) / "xdisplay"
            for _ in range(60):
                if display.is_file() and display.read_text().strip():
                    break
                time.sleep(0.05)
            env["DISPLAY"] = display.read_text().strip()
            assert env["DISPLAY"].startswith(":")
        screenshot = ["grim"]
    time.sleep(0.5)
    if len(sys.argv) > 2 and sys.argv[2] != "nocomp":
        sys.exit(sp.run(sys.argv[2:], env=env, timeout=4000, check=False).returncode)
    with launch("target/debug/examples/timed", stdout=sp.PIPE, text=True) as app:
        print(app.stdout.readline(), flush=True)
        time.sleep(1)
        if not mode.startswith("kwin") and app.poll() is None:
            sp.run(
                screenshot + ["target/" + mode + ".png"], env=env, timeout=5, check=True
            )
        print(app.communicate(timeout=8), app.returncode)
        sys.exit(app.returncode)
