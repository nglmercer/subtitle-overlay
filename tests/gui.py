"""Integration on a disposable desktop with a private bus and no physical input."""

import os
import subprocess
import sys
import time
from pathlib import Path

from PySide6.QtCore import Qt
from PySide6.QtTest import QTest
from PySide6.QtWidgets import QApplication

sys.path.insert(0, "examples/live-captions")
from gui import Window
from settings import Settings, default_path


def wait(predicate, timeout=4):
    deadline = time.monotonic() + timeout
    while not predicate():
        if time.monotonic() > deadline:
            raise TimeoutError(predicate)
        QTest.qWait(30)


runtime = Path(os.environ["XDG_RUNTIME_DIR"])
assert (runtime / "isolated-overlay-test").exists() and os.getenv(
    "DBUS_SESSION_BUS_ADDRESS"
)
assert default_path().is_relative_to(runtime)
mock = subprocess.Popen(["python3", "tests/tray.py"], stdout=subprocess.PIPE)
assert mock.stdout.readline() == b"ready\n"
try:
    app = QApplication([])
    app.setQuitOnLastWindowClosed(False)
    window = Window(default_path())
    window.show()
    QTest.qWait(400)
    print(app.platformName(), window.tray_available, window.notice.text(), flush=True)
    assert (
        app.platformName()
        == {"x11": "xcb", "wayland": "wayland"}[os.environ["XDG_SESSION_TYPE"]]
    )
    assert not window.windowIcon().isNull() and not window.task
    for index in range(window.panel.count()):
        window.panel.setCurrentIndex(index)
        QTest.qWait(40)
        suffix = f"-{index}" if index else ""
        assert window.grab().save(f"target/gui-{app.platformName()}{suffix}.png")
    window.panel.setCurrentIndex(0)
    assert window.tray_available
    wait(lambda: (runtime / "registered").exists())
    assert not default_path().exists()
    window.panel.detect.click()
    assert window.panel.fields["monitor"].count() >= 2, window.notice.text()
    window.panel.fields["monitor"].setCurrentIndex(1)
    window.panel.fields["font_size"].setValue(37.5)
    window.panel.fields["placement"].setCurrentIndex(2)
    window.panel.fields["ttl_ms"].setValue(800)
    assert not window.start.isEnabled()
    if app.platformName() == "xcb":
        # Bare Xvfb has no window manager to focus newly shown windows.
        subprocess.run(["xdotool", "windowfocus", str(int(window.winId()))], check=True)
    wait(window.isActiveWindow)
    QTest.keyClick(window, Qt.Key.Key_P, Qt.KeyboardModifier.AltModifier)
    wait(lambda: window.preview is not None)
    assert not window.task, window.notice.text()
    wait(lambda: window.preview is None)
    assert not default_path().exists()
    QTest.keyClick(window, Qt.Key.Key_S, Qt.KeyboardModifier.ControlModifier)
    wait(default_path().is_file)
    saved = Settings.load(default_path())
    assert (
        saved.font_size == 37.5
        and saved.placement == "top_center"
        and saved.ttl_ms == 800
        and saved.monitor != "all"
    )
    assert window.start.isEnabled()
    window.close()
    assert not window.isVisible()
    window.menu.actions()[0].trigger()
    assert window.isVisible()
    window.tray_test.trigger()
    assert window.preview and not window.task
    window.cleanup()
    window.hide()
    second = Window(default_path())
    second.show()
    assert second.panel.values() == saved
    second.panel.fields["margin"].setValue(60)
    second.undo.click()
    assert second.panel.values() == saved
    mock.terminate()
    mock.wait(3)
    second.hide()
    wait(lambda: second.isVisible() and not second.tray_available, 6)
    second.close()
    assert second.quitting
    second.cleanup()
    print("PASS tray, preferences, preview, host loss, close")
finally:
    if mock.poll() is None:
        mock.terminate()
        mock.wait(3)
