"""Linux desktop controls for the local caption client."""

import argparse
import hashlib
import os
import shutil
import signal
import sys
from pathlib import Path

from controls import Preferences
from overlay import Overlay
from PySide6.QtCore import QLockFile, QProcess, QProcessEnvironment, Qt, QTimer
from PySide6.QtGui import (
    QAccessible,
    QAccessibleAnnouncementEvent,
    QColor,
    QIcon,
    QKeySequence,
    QPainter,
)
from PySide6.QtNetwork import QLocalServer, QLocalSocket
from PySide6.QtWidgets import (
    QApplication,
    QHBoxLayout,
    QLabel,
    QMenu,
    QMessageBox,
    QPushButton,
    QSystemTrayIcon,
    QVBoxLayout,
    QWidget,
)
from sample import TRANSLATED, Sample, lines
from settings import Settings, default_path

from models import HERE


class StatusLabel(QLabel):
    """Announce state changes without moving focus or speaking caption content."""

    def setText(self, text):
        if text == self.text():
            return
        super().setText(text)
        if self.isVisible() and QAccessible.isActive() and text:
            announcement = QAccessibleAnnouncementEvent(self, text)
            announcement.setPoliteness(QAccessible.AnnouncementPoliteness.Polite)
            QAccessible.updateAccessibility(announcement)


class Window(QWidget):
    def __init__(self, path):
        super().__init__()
        self.path = path
        self.setWindowTitle("Subtítulos en vivo")
        self.setWindowIcon(QIcon(str(HERE / "captions.svg")))
        available = QApplication.primaryScreen().availableGeometry()
        self.resize(min(680, available.width()), min(570, available.height() - 40))
        self.preview = None
        self.preview_timer = QTimer(self, singleShot=True)
        self.preview_timer.timeout.connect(self.clear_preview)
        self.preview_check = QTimer(self, interval=150)
        self.preview_check.timeout.connect(self.poll_preview)
        self.task = None
        self.stopping = False
        self.quitting = False
        self.error = ""
        self.job = QProcess(self)
        self.job.setUnixProcessParameters(QProcess.UnixProcessFlag.CreateNewSession)
        env = QProcessEnvironment.systemEnvironment()
        env.insert("SUBTITLE_GUI", "1")
        self.job.setProcessEnvironment(env)
        self.job.readyReadStandardOutput.connect(self.messages)
        self.job.readyReadStandardError.connect(self.errors)
        self.job.finished.connect(self.finished)
        self.job.errorOccurred.connect(self.failed)
        self.kill_timer = QTimer(self, singleShot=True, interval=8000)
        self.kill_timer.timeout.connect(self.force_stop)
        try:
            self.saved = Settings.load(path, optional=True)
            self.invalid = False
        except (OSError, ValueError, OverflowError) as error:
            self.saved = Settings()
            self.invalid = True
            self.error = str(error)

        root = QVBoxLayout(self)
        root.setContentsMargins(20, 16, 20, 16)
        root.setSpacing(8 if available.height() < 600 else 12)
        header = QHBoxLayout()
        icon = QLabel()
        icon.setPixmap(self.windowIcon().pixmap(42, 42))
        header.addWidget(icon)
        heading = QVBoxLayout()
        title = QLabel("Subtítulos en vivo")
        font = title.font()
        font.setPointSizeF(max(14, font.pointSizeF() + 4))
        font.setBold(True)
        title.setFont(font)
        heading.addWidget(title)
        self.state = StatusLabel()
        heading.addWidget(self.state)
        header.addLayout(heading, 1)
        self.start = QPushButton()
        self.start.setMinimumHeight(36)
        self.start.setStyleSheet("""
            QPushButton {background: #126965; color: white; border-radius: 6px; padding: 0 16px; font-weight: 600;}
            QPushButton:hover {background: #0b7974;}
            QPushButton:focus {border: 2px solid #50c9bf;}
            QPushButton:pressed {background: #074b48;}
            QPushButton:disabled {background: #687579;}
        """)
        self.start.clicked.connect(self.toggle)
        header.addWidget(self.start)
        root.addLayout(header)
        self.panel = Preferences(self.saved)
        self.panel.changed.connect(self.refresh)
        self.panel.install.clicked.connect(self.download)
        self.panel.detect.clicked.connect(self.detect)
        self.sample = Sample(self.saved)
        if available.height() < 600:
            self.sample.setFixedHeight(72)
        root.addWidget(self.sample)
        root.addWidget(self.panel, 1)
        self.notice = StatusLabel()
        self.notice.setWordWrap(True)
        self.notice.setTextFormat(Qt.TextFormat.PlainText)
        self.notice.setToolTip(str(path))
        root.addWidget(self.notice)
        bar = QHBoxLayout()
        self.test = QPushButton("Vista previa")
        self.test.setToolTip("Mostrar un ejemplo en pantalla sin activar el micrófono")
        self.test.setShortcut(QKeySequence("Alt+P"))
        self.test.clicked.connect(self.show_preview)
        bar.addWidget(self.test)
        bar.addStretch()
        self.undo = QPushButton("Revertir")
        self.undo.clicked.connect(lambda: self.panel.populate(self.saved))
        bar.addWidget(self.undo)
        self.save = QPushButton("Guardar")
        self.save.setDefault(True)
        self.save.setShortcut(QKeySequence.StandardKey.Save)
        self.save.clicked.connect(self.persist)
        bar.addWidget(self.save)
        self.exit_button = QPushButton("Salir")
        self.exit_button.clicked.connect(self.quit)
        bar.addWidget(self.exit_button)
        root.addLayout(bar)

        self.tray = QSystemTrayIcon(self.windowIcon(), self)
        active = self.windowIcon().pixmap(64, 64)
        with QPainter(active) as painter:
            painter.setRenderHint(QPainter.RenderHint.Antialiasing)
            painter.setPen(Qt.PenStyle.NoPen)
            painter.setBrush(QColor("#ffffff"))
            painter.drawEllipse(36, 36, 28, 28)
            painter.setBrush(QColor("#ed3535"))
            painter.drawEllipse(39, 39, 22, 22)
        self.live_icon = QIcon(active)
        self.menu = QMenu(self)
        self.menu.addAction("Abrir ajustes", self.restore)
        self.tray_start = self.menu.addAction("Iniciar micrófono", self.toggle)
        self.tray_test = self.menu.addAction("Vista previa", self.show_preview)
        self.menu.addSeparator()
        self.menu.addAction("Salir", self.quit)
        self.tray.setContextMenu(self.menu)
        self.tray.activated.connect(self.activated)
        self.tray.show()
        self.watcher = QTimer(self, interval=2000)
        self.watcher.timeout.connect(self.check_tray)
        self.watcher.start()
        self.tray_available = QSystemTrayIcon.isSystemTrayAvailable()
        self.status("Micrófono apagado")
        self.refresh()
        if self.invalid:
            self.notice.setText(
                "No se pudo leer el archivo. Se conservó el original. " + self.error
            )

    def check_tray(self):
        available = QSystemTrayIcon.isSystemTrayAvailable()
        if available != self.tray_available:
            self.tray_available = available
            if not available and not self.isVisible() and not self.quitting:
                self.restore()
            if not self.invalid:
                self.refresh()

    def activated(self, reason):
        if reason == QSystemTrayIcon.ActivationReason.Trigger:
            if self.isVisible() and not self.isMinimized():
                self.hide()
            else:
                self.restore()

    def restore(self):
        self.showNormal()
        self.raise_()
        self.activateWindow()

    def status(self, text):
        self.state.setText(text)
        self.tray.setIcon(
            self.live_icon if self.task == "capture" else self.windowIcon()
        )
        self.tray.setToolTip("Subtítulos en vivo · " + text)

    def refresh(self):
        prefs = self.panel.values()
        self.sample.prefs = prefs
        self.sample.setAccessibleDescription(" ".join(text for text, _ in lines(prefs)))
        self.sample.update()
        dirty = prefs != self.saved
        idle = not self.task
        self.panel.setEnabled(idle)
        self.undo.setEnabled(idle and dirty)
        self.save.setEnabled(idle and (dirty or not self.path.exists() or self.invalid))
        for b in (self.test, self.tray_test):
            b.setEnabled(idle)
        for b in (self.start, self.tray_start):
            b.setText(
                {"capture": "Detener micrófono", "models": "Cancelar descarga"}.get(
                    self.task, "Iniciar micrófono"
                )
            )
            b.setEnabled(
                not self.stopping and (not idle or (not dirty and not self.invalid))
            )
        self.panel.fields["translate_stable_prefix"].setEnabled(
            prefs.partials and prefs.mode != "original"
        )
        self.panel.fields["model"].setEnabled(prefs.mode != "original")
        try:
            directory = Path(prefs.models).expanduser() / "ctranslate2"
            installed = sum(
                (directory / f"{prefs.model}-{pair}-int8/model.bin").is_file()
                for pair in ["es-en", "en-es"]
            )
        except (OSError, RuntimeError, ValueError):
            installed = 0
        self.panel.model_status.setText(
            f"{prefs.model.title()}  ·  {installed} de 2 modelos locales"
        )
        note = (
            "Cerrar minimiza a la bandeja. Usa Salir para terminar."
            if self.tray_available
            else "Bandeja no disponible. Cerrar detiene la sesión."
        )
        if installed < 2 and prefs.mode != "original":
            note = "Faltan modelos. Se mostrará el original donde falte traducción. Ver Motor local."
        if dirty:
            note = "Cambios sin guardar. Puedes probarlos antes de guardar."
        if prefs.mode == "bilingual" and prefs.max_lines < 2:
            note = "El modo bilingüe requiere al menos dos líneas. Ajusta el máximo en Texto."
        self.notice.setText(note)

    def persist(self):
        if (
            self.invalid
            and QMessageBox.question(
                self, "Archivo no válido", "¿Reemplazar el archivo que no se pudo leer?"
            )
            != QMessageBox.StandardButton.Yes
        ):
            return
        try:
            prefs = self.panel.values()
            prefs.save(self.path)
        except (ValueError, OSError, OverflowError) as error:
            self.notice.setText(str(error))
            return
        self.saved = prefs
        self.invalid = False
        self.refresh()
        self.notice.setText("Ajustes guardados en " + str(self.path))

    def detect(self):
        try:
            prefs = self.panel.values()
            prefs.monitor = "all"
            display = Overlay(prefs)
            try:
                self.panel.refresh_outputs(display.outputs())
            finally:
                display.close()
        except (OSError, RuntimeError, ValueError) as error:
            self.report(str(error))

    def show_preview(self):
        if self.task:
            return
        self.clear_preview()
        try:
            prefs = self.panel.values().validate()
            self.preview = Overlay(prefs)
            text = "\n".join(text for text, _ in lines(prefs))
            start = (
                None
                if prefs.mode == "original"
                else len(text.encode()) - len(TRANSLATED.encode())
            )
            self.preview.display("preview", text, prefs.ttl_ms / 1000, start)
            self.preview_timer.start(prefs.ttl_ms + 100)
            self.preview_check.start()
            self.status("Vista previa · Micrófono apagado")
        except (OSError, RuntimeError, ValueError) as error:
            self.clear_preview()
            self.report(str(error))

    def report(self, message):
        self.notice.setText(message)
        if not self.isVisible() and not self.quitting:
            self.restore()

    def poll_preview(self):
        try:
            self.preview.poll(self.display_status)
        except RuntimeError as error:
            self.clear_preview()
            self.report(str(error))

    def clear_preview(self):
        self.preview_timer.stop()
        self.preview_check.stop()
        if self.preview:
            self.preview.close()
            self.preview = None
            self.status("Micrófono apagado")

    def launch(self, task, arguments):
        self.clear_preview()
        self.task = task
        self.error = ""
        self.refresh()
        self.job.start(sys.executable, arguments)

    def download(self):
        try:
            prefs = self.panel.values().validate()
            path = str(Path(prefs.models).expanduser())
        except (ValueError, RuntimeError) as error:
            self.report(str(error))
            return
        self.launch("models", [str(HERE / "models.py"), prefs.model, "--models", path])
        self.status("Verificando modelos…")

    def toggle(self):
        if self.task:
            self.stop()
            return
        try:
            if (
                self.invalid
                or self.panel.values() != self.saved
                or Settings.load(self.path, optional=True) != self.saved
            ):
                raise ValueError("Revisa los ajustes y guárdalos antes de iniciar.")
            if not (
                Path(self.saved.fluid_dir).expanduser() / "packages/engine/src/main.ts"
            ).is_file():
                raise ValueError(
                    "Selecciona el directorio de Fluid Captions en Motor local."
                )
            for tool in ("bun", "ffmpeg"):
                if not shutil.which(tool):
                    raise ValueError("Falta un ejecutable en PATH — " + tool)
        except (OSError, ValueError, RuntimeError, OverflowError) as error:
            self.report(str(error))
            return
        self.launch(
            "capture",
            [str(HERE / "live-captions"), "--config", str(self.path)]
            if self.path.exists()
            else [str(HERE / "live-captions"), "--no-config"],
        )
        self.status("Iniciando el motor…")

    def display_status(self, available):
        self.notice.setText(
            "Pantalla recuperada."
            if available
            else "Pantalla no disponible. Se reanudarán los subtítulos al reconectar."
        )

    def messages(self):
        while self.job.canReadLine():
            line = bytes(self.job.readLine()).decode(errors="replace").strip()
            if self.stopping:
                continue
            if line == "audio-ready":
                self.status("●  Micrófono activo")
            elif line in {"display-ready", "display-lost"}:
                self.display_status(line == "display-ready")
            elif line == "reconnecting":
                self.status("Reconectando…")
            elif self.task == "models" and line.startswith("Downloading"):
                self.status("Descargando modelos…")

    def errors(self):
        # Drain without storing engine logs, paths to audio or transcripts.
        data = bytes(self.job.readAllStandardError())
        if b"microphone unavailable" in data:
            self.error = "Micrófono no disponible. Revisa la fuente de audio."
        elif b"Unknown monitor" in data:
            self.error = "Monitor no disponible. Actualiza la lista en Pantalla."
        elif b"overlay error" in data:
            self.error = "No se pudo abrir la capa. Prueba Vista previa en Pantalla."
        elif b"Translation unavailable" in data:
            self.notice.setText(
                "Traducción no disponible. Revisa los modelos en Motor local."
            )
        elif b"hash mismatch" in data:
            self.error = "La verificación falló. Revisa los archivos del modelo."

    def failed(self, reason):
        if reason == QProcess.ProcessError.FailedToStart:
            self.finished(1)

    def stop(self):
        if self.stopping:
            return
        self.stopping = True
        self.refresh()
        self.status("Deteniendo…")
        self.job.terminate()
        self.kill_timer.start()

    def force_stop(self):
        pid = self.job.processId()
        if pid > 1:
            try:
                os.killpg(pid, signal.SIGKILL)
            except ProcessLookupError:
                self.job.kill()

    def finished(self, code, *_):
        self.kill_timer.stop()
        task = self.task
        requested = self.stopping
        self.task = None
        self.stopping = False
        self.refresh()
        self.status("Micrófono apagado")
        if not requested:
            if code:
                self.report(
                    self.error
                    or (
                        "No se pudo instalar el modelo. Revisa la conexión y el directorio."
                        if task == "models"
                        else "Falló la sesión. Revisa el micrófono y el motor local."
                    )
                )
            elif task == "models":
                self.notice.setText("Ambas direcciones verificadas.")
        if self.quitting:
            QApplication.quit()

    def closeEvent(self, event):
        event.ignore()
        if self.tray.isSystemTrayAvailable():
            self.hide()
        else:
            self.quit()

    def quit(self):
        self.quitting = True
        self.clear_preview()
        self.tray.hide()
        if self.task:
            self.stop()
        else:
            QApplication.quit()

    def cleanup(self):
        self.clear_preview()
        self.tray.hide()
        if self.task:
            self.stop()
            if not self.job.waitForFinished(8000):
                self.force_stop()
                self.job.waitForFinished(1000)
        if self.panel.probe.state() != QProcess.ProcessState.NotRunning:
            self.panel.probe.kill()
            self.panel.probe.waitForFinished(1000)


def instance(app, path):
    """A second launch restores the first window. No commands are accepted."""
    runtime = os.getenv("XDG_RUNTIME_DIR")
    if not runtime:
        return None
    identity = (
        str(path.resolve()),
        app.platformName(),
        os.getenv("WAYLAND_DISPLAY") or os.getenv("DISPLAY"),
    )
    key = hashlib.sha256(repr(identity).encode()).hexdigest()[:16]
    name = str(Path(runtime) / f"captions-{key}")
    lock = QLockFile(name + ".lock")
    lock.setStaleLockTime(0)
    if not lock.tryLock(0):
        client = QLocalSocket()
        client.connectToServer(name)
        if client.waitForConnected(1000):
            client.disconnectFromServer()
            raise SystemExit(0)
        raise SystemExit("Ya hay una sesión de subtítulos en ejecución.")
    server = QLocalServer(app)
    server.setSocketOptions(QLocalServer.SocketOption.UserAccessOption)
    QLocalServer.removeServer(name)
    if not server.listen(name):
        raise SystemExit(server.errorString())
    server.lock = lock
    return server


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--config", type=Path, default=default_path())
    args = parser.parse_args()
    if sys.platform != "linux" or not (
        os.getenv("WAYLAND_DISPLAY") or os.getenv("DISPLAY")
    ):
        parser.error("Se requiere una sesión Linux con Wayland o X11.")
    if not shutil.which("bun") and (Path.home() / ".bun/bin/bun").is_file():
        os.environ["PATH"] = os.pathsep.join(
            (os.environ.get("PATH", ""), str(Path.home() / ".bun/bin"))
        )
    app = QApplication([sys.argv[0]])
    if app.platformName() not in ("wayland", "wayland-egl", "xcb"):
        parser.error("Plataforma Qt no compatible")
    app.setApplicationName("Subtítulos en vivo")
    app.setDesktopFileName("io.github.nglmercer.SubtitleOverlay")
    app.setQuitOnLastWindowClosed(False)
    server = instance(app, args.config)
    window = Window(args.config.absolute())
    if server:

        def restore_window():
            while server.hasPendingConnections():
                peer = server.nextPendingConnection()
                peer.close()
                peer.deleteLater()
            window.restore()

        server.newConnection.connect(restore_window)
        app.aboutToQuit.connect(server.close)
    app.aboutToQuit.connect(window.cleanup)
    for sig in (signal.SIGINT, signal.SIGTERM):
        signal.signal(sig, lambda *_: QTimer.singleShot(0, window.quit))
    timer = QTimer(interval=250)
    timer.timeout.connect(lambda: None)
    timer.start()
    window.show()
    return app.exec()
