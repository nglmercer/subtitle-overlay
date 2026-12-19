"""Qt editors for every persisted caption preference."""

import json
from dataclasses import asdict

from PySide6.QtCore import QProcess, Qt, Signal
from PySide6.QtGui import QColor, QFontDatabase, QIcon, QPixmap
from PySide6.QtWidgets import (
    QApplication,
    QCheckBox,
    QColorDialog,
    QComboBox,
    QDoubleSpinBox,
    QFileDialog,
    QFormLayout,
    QHBoxLayout,
    QLabel,
    QLineEdit,
    QPushButton,
    QScrollArea,
    QSpinBox,
    QTabWidget,
    QWidget,
)
from settings import CHOICES, RANGES, Settings


class Preferences(QTabWidget):
    changed = Signal()

    def __init__(self, prefs):
        super().__init__()
        self.fields = {}
        self.page("Voz y traducción")
        self.combo(
            "mic",
            "Micrófono",
            ["Predeterminado del sistema"],
            ["default"],
            editable=True,
        )
        self.combo(
            "mode",
            "Mostrar",
            ["Original y traducción", "Solo el original", "Solo la traducción"],
        )
        self.combo(
            "model",
            "Modelo de traducción",
            ["Tiny · Ligero", "Small · Equilibrado", "Base · Mayor tamaño"],
        )
        self.check("partials", "Mostrar mientras hablo")
        self.check(
            "translate_stable_prefix", "Traducir fragmentos estables (experimental)"
        )
        self.note(
            "El español se traduce al inglés y el inglés al español. Los demás idiomas y las frases dudosas se muestran en el idioma original."
        )
        self.page("Texto")
        fonts = QFontDatabase.families()
        self.combo(
            "family", "Fuente", ["Automática", *fonts], ["", *fonts], editable=True
        )
        self.number("font_size", "Tamaño")
        self.number("outline_width", "Contorno")
        self.color("foreground", "Original")
        self.color("translation_color", "Traducción")
        self.number("max_lines", "Máximo de líneas", "")
        self.page("Pantalla")
        screens = [s.name() for s in QApplication.screens() if s.name()]
        self.combo(
            "monitor",
            "Monitor",
            ["Todos los monitores", *screens],
            ["all", *screens],
            editable=True,
        )
        self.detect = QPushButton("Detectar monitores")
        row = self.form.takeRow(self.fields["monitor"])
        controls = QHBoxLayout()
        controls.addWidget(row.fieldItem.widget(), 1)
        controls.addWidget(self.detect)
        self.form.addRow(row.labelItem.widget(), controls)
        self.combo("placement", "Posición", ["Abajo", "Centro", "Arriba"])
        self.number("margin", "Margen")
        self.number("max_width", "Ancho máximo")
        self.number("ttl_ms", "Duración", " ms")
        self.combo(
            "backend",
            "Sistema gráfico",
            ["Automático", "X11", "Wayland · Layer Shell", "GNOME Shell"],
        )
        self.page("Motor local")
        self.directory("fluid_dir", "Fluid Captions")
        self.directory("models", "Modelos")
        self.number("partial_ms", "Intervalo de avances", " ms")
        self.model_status = self.note("")
        self.install = QPushButton("Descargar o verificar el par de modelos")
        self.form.addRow("", self.install)
        self.note(
            "Selecciona la carpeta que contiene ctranslate2. Los archivos se verifican antes de usarlos. La transcripción funciona también sin traducción."
        )
        self.populate(prefs)
        self.probe = QProcess(self)
        self.probe.finished.connect(self.devices)
        self.probe.start("pactl", ["--format=json", "list", "sources"])

    def page(self, title):
        panel = QWidget()
        self.form = QFormLayout(panel)
        self.form.setContentsMargins(20, 12, 20, 12)
        self.form.setVerticalSpacing(8)
        self.form.setHorizontalSpacing(20)
        self.form.setFieldGrowthPolicy(
            QFormLayout.FieldGrowthPolicy.AllNonFixedFieldsGrow
        )
        scroll = QScrollArea()
        scroll.setFrameShape(QScrollArea.Shape.NoFrame)
        scroll.setWidgetResizable(True)
        scroll.setWidget(panel)
        self.addTab(scroll, title)

    def note(self, text):
        label = QLabel(text)
        label.setWordWrap(True)
        label.setTextFormat(Qt.TextFormat.PlainText)
        self.form.addRow(label)
        return label

    def combo(self, key, label, names, values=None, editable=False):
        box = QComboBox()
        self.fields[key] = box
        box.setEditable(editable)
        box.setAccessibleName(label)
        if editable:
            box.lineEdit().setAccessibleName(label)
        box.setSizeAdjustPolicy(
            QComboBox.SizeAdjustPolicy.AdjustToMinimumContentsLengthWithIcon
        )
        box.setMinimumContentsLength(12)
        box.setInsertPolicy(QComboBox.InsertPolicy.NoInsert)
        for name, value in zip(
            names, CHOICES[key] if values is None else values, strict=True
        ):
            box.addItem(name, value)
        box.setAccessibleDescription(f"{label} · {box.currentText()}")
        box.currentTextChanged.connect(
            lambda value: box.setAccessibleDescription(f"{label} · {value}")
        )
        box.currentTextChanged.connect(lambda: self.changed.emit())
        self.form.addRow(label, box)

    def devices(self):
        try:
            devices = json.loads(bytes(self.probe.readAllStandardOutput()))
        except (UnicodeError, ValueError):
            return
        box = self.fields["mic"]
        selected = self.values().mic
        for dev in devices:
            name = dev["name"]
            box.addItem(dev.get("description") or name, name)
            box.setItemData(box.count() - 1, name, Qt.ItemDataRole.ToolTipRole)
            if selected == name:
                box.setCurrentIndex(box.count() - 1)

    def refresh_outputs(self, outputs):
        selected = self.values().monitor
        item = self.fields["monitor"]
        item.blockSignals(True)
        item.clear()
        item.addItem("Todos los monitores", "all")
        for output in outputs:
            name = output["name"]
            item.addItem(f"{name} · {output['width']} × {output['height']}", name)
        index = item.findData(selected)
        item.setCurrentIndex(index)
        if index < 0:
            item.setEditText(selected)
        item.blockSignals(False)
        self.changed.emit()

    def number(self, key, label, suffix=" px"):
        spin = QDoubleSpinBox() if key == "font_size" else QSpinBox()
        self.fields[key] = spin
        spin.setRange(*RANGES[key])
        spin.setSuffix(suffix)
        if key in ("ttl_ms", "partial_ms"):
            spin.setSingleStep(100)
        spin.valueChanged.connect(lambda: self.changed.emit())
        self.form.addRow(label, spin)

    def color(self, key, label):
        button = QPushButton()
        self.fields[key] = button
        button.setProperty("colorLabel", label)

        def select():
            color = QColorDialog.getColor(QColor(button.text()), self, label)
            if color.isValid():
                self.set_color(button, color.name())
                self.changed.emit()

        button.clicked.connect(select)
        self.form.addRow(label, button)

    @staticmethod
    def set_color(button, value):
        swatch = QPixmap(24, 18)
        swatch.fill(QColor(value))
        button.setIcon(QIcon(swatch))
        button.setText(value)
        button.setAccessibleName(f"Color · {button.property('colorLabel')} · {value}")

    def directory(self, key, label):
        row = QHBoxLayout()
        edit = QLineEdit()
        edit.setAccessibleName(f"Carpeta de {label}")
        self.fields[key] = edit
        edit.textChanged.connect(lambda: self.changed.emit())
        button = QPushButton("Elegir…")
        button.setAccessibleName(f"Elegir carpeta de {label}")

        def browse():
            value = QFileDialog.getExistingDirectory(self, label, edit.text())
            if value:
                edit.setText(value)

        button.clicked.connect(browse)
        row.addWidget(edit)
        row.addWidget(button)
        self.form.addRow(label, row)

    def check(self, key, label):
        check = QCheckBox(label)
        self.fields[key] = check
        check.toggled.connect(lambda: self.changed.emit())
        self.form.addRow("", check)

    def populate(self, prefs):
        self.blockSignals(True)
        for key, value in asdict(prefs).items():
            item = self.fields[key]
            item.setObjectName(key)
            if isinstance(item, QComboBox):
                index = item.findData(value)
                item.setCurrentIndex(index)
                if index < 0:
                    item.setEditText(value)
            elif isinstance(item, QCheckBox):
                item.setChecked(value)
            elif isinstance(item, QPushButton):
                self.set_color(item, value)
            elif isinstance(item, QLineEdit):
                item.setText(value)
                item.setCursorPosition(0)
            else:
                item.setValue(value)
        self.blockSignals(False)
        self.changed.emit()

    def values(self):
        data = {}
        for key, item in self.fields.items():
            if isinstance(item, QComboBox):
                data[key] = (
                    item.currentData()
                    if item.currentIndex() >= 0
                    and item.currentText() == item.itemText(item.currentIndex())
                    else item.currentText()
                )
            elif isinstance(item, QCheckBox):
                data[key] = item.isChecked()
            elif isinstance(item, (QLineEdit, QPushButton)):
                data[key] = item.text()
            else:
                data[key] = item.value()
        return Settings(**data)
