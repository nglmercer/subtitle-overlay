"""Compare worker output with a checked-out ES–EN Translate reference wrapper."""

import runpy
import sys
from pathlib import Path

sys.path.insert(0, "examples/live-captions")
from worker import Translator

from models import DEFAULT_ROOT, REVISIONS

wrapper = Path(sys.argv[1]) / "artifacts/es-en-translate/translate.py"
reference = runpy.run_path(str(wrapper))["translate_opus"]
for name in REVISIONS:
    path = DEFAULT_ROOT / "ctranslate2" / name
    prefix = None
    if name.startswith("base-"):
        prefix = ">>eng<<" if "es-en" in name else ">>spa<<"
    phrase = (
        "Buenos días, hoy presentamos un ejemplo de subtítulos."
        if "es-en" in name
        else "Good morning, we are presenting an example of live captions."
    )
    actual = Translator(path)
    for beam in [1, 2]:
        expected = reference(path, phrase, prefix, beam, 128, 1, 2, "cpu")
        output = actual.translate(phrase, beam)
        assert output == expected and output.strip(), (name, beam, output, expected)
    print(name, "passed both beam settings", flush=True)
