"""Small type sample. The full desktop preview uses the native Rust renderer."""

from PySide6.QtCore import Qt
from PySide6.QtGui import QColor, QFont, QLinearGradient, QPainter, QPainterPath, QPen
from PySide6.QtWidgets import QWidget

ORIGINAL = "Buenos días a todos."
TRANSLATED = "Good morning, everyone."


def lines(prefs):
    if prefs.mode != "translation":
        yield ORIGINAL, prefs.foreground
    if prefs.mode != "original":
        yield TRANSLATED, prefs.translation_color


class Sample(QWidget):
    def __init__(self, prefs):
        super().__init__()
        self.prefs = prefs
        self.setFixedHeight(82)
        self.setAccessibleName("Muestra de texto")
        self.setToolTip(
            "Muestra a escala. Usa Vista previa para ver el tamaño exacto en pantalla."
        )

    def paintEvent(self, event):
        prefs = self.prefs
        with QPainter(self) as painter:
            painter.setRenderHint(QPainter.RenderHint.Antialiasing)
            backdrop = QLinearGradient(0, 0, self.width(), self.height())
            backdrop.setColorAt(0, QColor("#13303c"))
            backdrop.setColorAt(0.6, QColor("#1d283f"))
            backdrop.setColorAt(1, QColor("#354058"))
            painter.setBrush(backdrop)
            painter.setPen(Qt.PenStyle.NoPen)
            painter.drawRoundedRect(self.rect(), 7, 7)
            painter.setBrush(Qt.BrushStyle.NoBrush)
            font = QFont(prefs.family) if prefs.family else self.font()
            font.setWeight(QFont.Weight.DemiBold)
            font.setPixelSize(max(10, min(27, round(prefs.font_size * 0.63))))
            rows = list(lines(prefs))[: prefs.max_lines]
            for index, (text, color) in enumerate(rows):
                path = QPainterPath()
                path.addText(0, 0, font, text)
                center = path.boundingRect().center()
                path.translate(
                    self.width() / 2 - center.x(),
                    self.height() / 2
                    - center.y()
                    + (index - (len(rows) - 1) / 2) * (font.pixelSize() + 7),
                )
                if prefs.outline_width:
                    painter.strokePath(
                        path, QPen(QColor("#101010"), prefs.outline_width * 1.25)
                    )
                painter.fillPath(path, QColor(color))
