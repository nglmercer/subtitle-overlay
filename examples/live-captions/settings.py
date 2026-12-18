"""Preferences shared by the graphical client and CLI. Audio activation is never stored."""

import argparse
import os
import re
import tempfile
import tomllib
from dataclasses import asdict, dataclass
from pathlib import Path

from models import DEFAULT_ROOT

CHOICES = {
    "backend": ("auto", "x11", "wayland", "gnome"),
    "mode": ("bilingual", "original", "translation"),
    "model": ("tiny", "small", "base"),
    "placement": ("bottom_center", "center", "top_center"),
}
RANGES = {
    "font_size": (6, 160),
    "outline_width": (0, 8),
    "margin": (0, 4096),
    "ttl_ms": (100, 60000),
    "partial_ms": (200, 5000),
    "max_width": (32, 8192),
    "max_lines": (1, 16),
}
PATHS = ("models", "fluid_dir")


def default_path():
    root = Path(os.getenv("XDG_CONFIG_HOME") or Path.home() / ".config")
    return root / "subtitle-overlay/config.toml"


@dataclass
class Settings:
    mic: str = "default"
    fluid_dir: str = os.environ.get(
        "FLUID_DIR", str(Path.home() / ".local/share/fluid-captions")
    )
    models: str = str(DEFAULT_ROOT)
    model: str = "tiny"
    mode: str = "bilingual"
    partials: bool = True
    partial_ms: int = 600
    translate_stable_prefix: bool = False
    backend: str = "auto"
    monitor: str = "all"
    placement: str = "bottom_center"
    margin: int = 48
    ttl_ms: int = 5000
    max_width: int = 1200
    max_lines: int = 4
    family: str = ""
    font_size: float = 32.0
    outline_width: int = 2
    foreground: str = "#ffffff"
    translation_color: str = "#91e7ff"

    def validate(self):
        for key, value in asdict(self).items():
            kind = type(getattr(Settings, key))
            if kind is float and type(value) is int:
                value = float(value)
            if type(value) is not kind:
                raise ValueError(f"{key} requiere {kind.__name__}")
            if key in CHOICES and value not in CHOICES[key]:
                raise ValueError(f"{key} ∈ {CHOICES[key]}")
            if key in RANGES:
                low, high = RANGES[key]
                if not low <= value <= high:
                    raise ValueError(f"{key} debe estar entre {low} y {high}")
            if kind is str:
                if (key != "family" and not value.strip()) or any(
                    ord(c) < 32 for c in value
                ):
                    raise ValueError(f"{key} no es válido")
                if key == "family" and len(value.encode()) > 256:
                    raise ValueError("Nombre de fuente demasiado largo")
                if key in ("foreground", "translation_color") and not re.fullmatch(
                    "#[0-9a-fA-F]{6}", value
                ):
                    raise ValueError(f"{key} requiere #RRGGBB")
        if self.mode == "bilingual" and self.max_lines < 2:
            raise ValueError("El modo bilingüe requiere al menos dos líneas.")
        return self

    @classmethod
    def load(cls, path, *, optional=False):
        try:
            with path.open("rb") as file:
                values = tomllib.load(file)
        except FileNotFoundError:
            if not optional:
                raise
            values = {}
        unknown = values.keys() - asdict(cls()).keys()
        if unknown:
            raise ValueError(
                "Opciones desconocidas en TOML — " + ", ".join(sorted(unknown))
            )
        return cls(**values).validate()

    def save(self, path):
        import tomli_w

        data = tomli_w.dumps(asdict(self.validate()))
        path.parent.mkdir(parents=True, exist_ok=True)
        with tempfile.NamedTemporaryFile(
            "w", dir=path.parent, encoding="utf-8", delete=False
        ) as file:
            tmp = Path(file.name)
            try:
                file.write(data)
                file.flush()
                os.fsync(file.fileno())
                os.replace(tmp, path)
            finally:
                tmp.unlink(missing_ok=True)


def add_preferences(parser, audio):
    config = parser.add_mutually_exclusive_group()
    config.add_argument(
        "--config", type=Path, help="TOML preferences, default " + str(default_path())
    )
    config.add_argument(
        "--no-config", action="store_true", help="ignore saved preferences"
    )
    for key, value in asdict(Settings()).items():
        option = "--" + key.replace("_", "-")
        group = audio if key == "mic" else parser
        if type(value) is bool:
            group.add_argument(
                option, action=argparse.BooleanOptionalAction, default=argparse.SUPPRESS
            )
        else:
            group.add_argument(
                option,
                type=type(value),
                choices=CHOICES.get(key),
                default=argparse.SUPPRESS,
            )


def apply_preferences(args):
    prefs = (
        Settings()
        if args.no_config
        else Settings.load(args.config or default_path(), optional=args.config is None)
    )
    explicit_mic = hasattr(args, "mic")
    for key in asdict(prefs):
        if hasattr(args, key):
            setattr(prefs, key, getattr(args, key))
    vars(args).update(asdict(prefs.validate()))
    for key in PATHS:
        setattr(args, key, Path(getattr(args, key)).expanduser())
    if args.file or (args.engine and not explicit_mic):
        args.mic = None
