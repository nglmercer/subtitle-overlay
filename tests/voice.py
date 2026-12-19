"""Replay a multilingual WAV through a private PulseAudio monitor and the mic CLI."""

import json
import os
import subprocess as sp
import sys
import time
from pathlib import Path

runtime = Path(os.environ["XDG_RUNTIME_DIR"])
if not (runtime / "isolated-overlay-test").exists():
    raise RuntimeError("run through desktop.py")
modules = Path("target/desktop/usr/lib/pulseaudio").resolve()
socket = runtime / "pulse-test"
env = dict(
    os.environ,
    PULSE_SERVER=f"unix:{socket}",
    PULSE_RUNTIME_PATH=str(runtime),
    PULSE_STATE_PATH=str(runtime),
    PULSE_COOKIE=str(runtime / "cookie"),
)
command = [
    "pulseaudio",
    "-n",
    "--daemonize=no",
    "--exit-idle-time=-1",
    "--use-pid-file=no",
    "--disable-shm",
    "-L",
    f"module-native-protocol-unix socket={socket}",
    "-L",
    "module-null-sink sink_name=fixture rate=16000 channels=1",
]
if modules.exists():
    env["LD_LIBRARY_PATH"] = (
        str(modules)
        + ":"
        + str(modules / "modules")
        + ":"
        + env.get("LD_LIBRARY_PATH", "")
    )
    command += ["--dl-search-path=" + str(modules / "modules")]


def wait_capture(app):
    for _ in range(150):
        if app.poll() is not None:
            raise RuntimeError("capture failed")
        if (
            socket.exists()
            and sp.run(
                ["pactl", "list", "short", "source-outputs"],
                env=env,
                stdout=sp.PIPE,
                check=False,
                timeout=2,
            ).stdout
        ):
            return
        time.sleep(0.2)
    raise TimeoutError("source didn't open")


server = sp.Popen(command, env=env)
try:
    for _ in range(100):
        if socket.exists():
            break
        if server.poll() is not None:
            raise RuntimeError("private PulseAudio failed")
        time.sleep(0.05)
    app = sp.Popen(
        [sys.executable, "tests/gui_audio.py"]
        if "--gui" in sys.argv
        else [
            sys.executable,
            "examples/live-captions/live-captions",
            "--no-config",
            "--mic",
            "fixture.monitor",
            "--metrics",
        ],
        env=env,
        stdout=sp.PIPE,
        text=True,
    )
    try:
        wait_capture(app)
        if "--restart" in sys.argv:
            time.sleep(3 if "--after-ready" in sys.argv else 1)
            server.terminate()
            server.wait(timeout=5)
            server = sp.Popen(command, env=env)
            wait_capture(app)
            print("PASS private PulseAudio capture restored", flush=True)
        sp.run(
            ["paplay", "-d", "fixture", sys.argv[1]], env=env, check=True, timeout=40
        )
        time.sleep(3)
        if "--gui" in sys.argv:
            (runtime / "played").touch()
            assert app.wait(15) == 0
    finally:
        if app.poll() is None:
            app.terminate()
        stdout = app.communicate(timeout=10)[0]
    if "--gui" in sys.argv:
        print(stdout)
        assert "PASS GUI" in stdout
        assert not sp.check_output(
            ["pactl", "list", "short", "source-outputs"], env=env
        )
        sys.exit(0)
    results = [json.loads(line) for line in stdout.splitlines()]
    finals = [e.get("route") for e in results if e.get("state") == "final"]
    jobs = [e["direction"] for e in results if "direction" in e]
    print(finals, jobs)
    assert finals == ["es-en", "en-es", None] and jobs == ["es-en", "en-es"]
finally:
    server.terminate()
    server.wait(timeout=5)
