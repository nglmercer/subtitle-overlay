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
if mode not in {
    "x11",
    "nested",
    "niri",
    "cosmic",
    "kwin",
    "kwin-dual",
    "kwin-xwayland",
    "sway",
    "xwayland",
}:
    raise SystemExit(
        "expected x11, nested, niri, cosmic, kwin, kwin-dual, kwin-xwayland, sway or xwayland"
    )


def interrupted(signum, frame):
    # Unwind the ExitStack so a timeout cannot orphan a test compositor.
    raise SystemExit(128 + signum)


signal.signal(signal.SIGTERM, interrupted)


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
                p.wait()


with tempfile.TemporaryDirectory() as d, contextlib.ExitStack() as stack:
    (pathlib.Path(d) / "isolated-overlay-test").touch()
    env.update(
        XDG_RUNTIME_DIR=d,
        GIO_USE_VFS="local",
        GSETTINGS_BACKEND="memory",
        XDG_CONFIG_HOME=d,
        XDG_SESSION_TYPE="wayland",
        WLR_BACKENDS="headless",
        WLR_RENDERER="pixman",
        WLR_HEADLESS_OUTPUTS="2",
        XDG_CURRENT_DESKTOP="sway",
    )
    for key in (
        "DISPLAY",
        "AT_SPI_BUS_ADDRESS",
        "XAUTHORITY",
        "WAYLAND_DISPLAY",
        "WAYLAND_SOCKET",
        "SWAYSOCK",
        "DBUS_SESSION_BUS_ADDRESS",
    ):
        env.pop(key, None)
    if mode in ("x11", "nested", "niri", "cosmic"):
        env.update(XDG_SESSION_TYPE="x11")
        x = stack.enter_context(
            launch(
                "Xvfb",
                "-displayfd",
                "1",
                "-screen",
                "0",
                "1280x800x24" if mode in ("niri", "cosmic") else "960x540x24",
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
        if mode in ("niri", "cosmic"):
            env.update(
                XDG_CURRENT_DESKTOP=mode,
                XDG_SESSION_TYPE="wayland",
                GDK_BACKEND="wayland",
                LIBGL_ALWAYS_SOFTWARE="1",
            )
            package = "niri" if mode == "niri" else "cosmic-comp"
            local = base / "target" / package / "usr"
            env["PATH"] = f"{local}/bin:" + env["PATH"]
            env["LD_LIBRARY_PATH"] = f"{local}/lib:" + env["LD_LIBRARY_PATH"]
        if mode == "cosmic":
            command = [
                "dbus-run-session",
                "--",
                "env",
                "HOME=" + d,
                "XDG_DATA_HOME=" + d,
                "XDG_STATE_HOME=" + d,
                "XDG_CACHE_HOME=" + d,
                "cosmic-comp",
                "--no-xwayland",
            ]
        if mode == "niri":
            config = pathlib.Path(d) / "config.kdl"
            config.write_text("animations { off; }\n")
            command = ["dbus-run-session", "--", "niri", "-c", str(config)]
        if mode == "kwin-xwayland":
            report = pathlib.Path(d) / "xwayland-ready"
            report.write_text(
                '#!/bin/sh\nprintf "%s\\n%s\\n" "$DISPLAY" "$XAUTHORITY" > "$XDG_RUNTIME_DIR/xdisplay"\n'
            )
            report.chmod(0o700)
            command.extend(["--xwayland", str(report)])
        server = stack.enter_context(launch(*command))
        for _ in range(100):
            sockets = list(pathlib.Path(d).glob("wayland-?"))
            if sockets:
                break
            if server.poll() is not None:
                sys.exit(server.returncode)
            time.sleep(0.05)
        if not sockets:
            raise TimeoutError(f"{mode} did not create a Wayland socket")
        env.update(WAYLAND_DISPLAY=sockets[0].name)
        if mode in ("xwayland", "kwin-xwayland"):
            display = pathlib.Path(d) / "xdisplay"
            for _ in range(60):
                if display.is_file() and display.read_text().strip():
                    break
                time.sleep(0.05)
            address, *auth = display.read_text().splitlines()
            env["DISPLAY"] = address
            if mode == "kwin-xwayland":
                env["GDK_BACKEND"] = "x11"
                if auth and auth[0]:
                    env["XAUTHORITY"] = auth[0]
            assert env["DISPLAY"].startswith(":")
        screenshot = ["grim"]
    time.sleep(0.5)
    if len(sys.argv) > 2 and sys.argv[2] != "nocomp":
        with launch(*sys.argv[2:]) as command_process:
            sys.exit(command_process.wait(timeout=4000))
    with launch("target/debug/examples/timed", stdout=sp.PIPE, text=True) as app:
        print(app.stdout.readline(), flush=True)
        time.sleep(1)
        if not mode.startswith("kwin") and app.poll() is None:
            sp.run(
                screenshot + ["target/" + mode + ".png"], env=env, timeout=5, check=True
            )
        print(app.communicate(timeout=8), app.returncode)
        sys.exit(app.returncode)
