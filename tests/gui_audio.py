"""Exercise a real GUI capture against voice.py's private null sink."""

import os
import sys
import time
from pathlib import Path

from PySide6.QtTest import QTest
from PySide6.QtWidgets import QApplication

sys.path.insert(0, "examples/live-captions")
from gui import Window
from settings import Settings, default_path


def wait(check, seconds):
    deadline = time.monotonic() + seconds
    while not check():
        if time.monotonic() >= deadline:
            raise TimeoutError((window.state.text(), window.notice.text()))
        QTest.qWait(50)


runtime = Path(os.environ["XDG_RUNTIME_DIR"])
assert (runtime / "isolated-overlay-test").exists()
assert os.environ["PULSE_SERVER"] == f"unix:{runtime}/pulse-test"
assert default_path().is_relative_to(runtime)
app = QApplication([])
window = Window(default_path())
window.show()
try:
    wait(lambda: window.panel.fields["mic"].findData("fixture.monitor") >= 0, 5)
    mic = window.panel.fields["mic"]
    mic.setCurrentIndex(mic.findData("fixture.monitor"))
    window.save.click()
    assert Settings.load(default_path()).mic == "fixture.monitor"
    window.tray_start.trigger()
    wait(lambda: "Micrófono activo" in window.state.text(), 40)
    assert window.task == "capture"
    print("Audio active", flush=True)
    wait(lambda: (runtime / "played").exists(), 45)
    window.start.click()
    wait(lambda: window.task is None, 12)
    assert "apagado" in window.state.text()
    print("PASS GUI private microphone start and stop", flush=True)
finally:
    window.cleanup()
