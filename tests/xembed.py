"""Check native X11 tray docking without a StatusNotifier watcher."""

import os
import subprocess
import sys
from pathlib import Path

from PySide6.QtTest import QTest
from PySide6.QtWidgets import QApplication

sys.path.insert(0, "examples/live-captions")
from gui import Window
from settings import default_path

runtime = Path(os.environ["XDG_RUNTIME_DIR"])
assert (runtime / "isolated-overlay-test").exists() and os.environ[
    "XDG_SESSION_TYPE"
] == "x11"
assert default_path().is_relative_to(runtime)
with subprocess.Popen(
    ["target/xembed"], stdin=subprocess.PIPE, stdout=subprocess.PIPE
) as host:
    assert host.stdout.readline() == b"ready\n"
    app = QApplication([])
    app.setQuitOnLastWindowClosed(False)
    w = Window(default_path())
    try:
        w.show()
        assert w.tray_available
        QTest.qWait(750)
        assert host.stdout.readline() == b"docked\n"
        w.close()
        assert not w.isVisible() and not w.quitting
        print("PASS X11 tray icon docked")
    finally:
        w.cleanup()
        QTest.qWait(100)
        host.stdin.close()
        assert host.wait(timeout=3) == 0
