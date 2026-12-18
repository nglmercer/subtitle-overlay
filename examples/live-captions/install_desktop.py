"""Register the current checkout or SDK in the user's Linux application menu."""

import os
import sys
from pathlib import Path


def quote(value):
    value = str(value)
    if any(ch in value for ch in "\r\n"):
        raise ValueError("invalid desktop entry path")
    for ch in ("\\", '"', "$", "\x60"):
        value = value.replace(ch, "\\" + ch)
    return '"' + value.replace("\\", "\\\\").replace("%", "%%") + '"'


if __name__ == "__main__":
    if sys.platform != "linux":
        raise SystemExit("Linux required")
    root = Path(__file__).resolve().parent
    path = (
        Path(os.environ.get("XDG_DATA_HOME") or Path.home() / ".local/share")
        / "applications/io.github.nglmercer.SubtitleOverlay.desktop"
    )
    path.parent.mkdir(exist_ok=True, parents=True)
    entry = f"""[Desktop Entry]
Type=Application
Name=Live Captions
Name[es]=Subtítulos en vivo
Comment=Display local speech captions and translations
Comment[es]=Transcribe y traduce la voz en este equipo
Exec={quote(sys.executable)} {quote(root / "live-captions-gui")}
Icon={root / "captions.svg"}
Terminal=false
Categories=Utility;Accessibility;
Keywords=subtitle;caption;translation;
Keywords[es]=subtítulos;voz;traducción;
"""
    if path.exists() and path.read_text() != entry:
        raise SystemExit(f"Refusing to overwrite a different launcher at {path}")
    if not path.exists():
        with path.open("x") as file:
            file.write(entry)
    print(path)
