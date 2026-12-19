"""Play a synthetic continuous, noisy and overlapping fixture on a disposable desktop."""

import json
import os
import subprocess
import sys
import tempfile
import wave
from pathlib import Path

import numpy as np

runtime = Path(os.environ["XDG_RUNTIME_DIR"])
assert (runtime / "isolated-overlay-test").exists()
rate = 16000
with wave.open("target/fixture.wav") as source:
    assert (source.getframerate(), source.getnchannels(), source.getsampwidth()) == (
        rate,
        1,
        2,
    )
    clip = (
        np.frombuffer(source.readframes(source.getnframes()), dtype="<i2").astype(float)
        / 32768
    )

edges = np.flatnonzero(np.abs(clip) > 10 ** (-35 / 20))
cuts = np.split(edges, np.flatnonzero(np.diff(edges) > rate * 0.9) + 1)
assert len(cuts) == 3
es, en, fr = [clip[c[0] : c[-1] + 1] for c in cuts]
# Repeat without intersentence silence, then add 10 dB SNR noise, mix two
# speakers at equal RMS, and end with clean French to check recovery.
noise = np.random.default_rng(42).normal(0, en.std() / np.sqrt(10), len(en))
overlap = es * 0.5
n = min(len(es), len(en))
overlap[:n] += en[:n] * (es.std() / en.std()) * 0.5
with tempfile.TemporaryDirectory(dir=runtime) as tmp:
    path = Path(tmp) / "synthetic.wav"
    with wave.open(str(path), "wb") as out:
        out.setparams((1, 2, rate, 0, "NONE", "not compressed"))
        for label, part in [
            ("continuous-es", np.tile(es, 8)),
            ("noisy-en", en + noise),
            ("overlap-es-en", overlap),
            ("clean-fr", fr),
        ]:
            print(
                label,
                round(out.tell() / rate, 2),
                round((out.tell() + len(part)) / rate, 2),
                flush=True,
            )
            out.writeframes((np.clip(part, -1, 1) * 32767).astype("<i2").tobytes())
            out.writeframes(bytes(4 * rate))
    result = subprocess.run(
        [
            sys.executable,
            "examples/live-captions/live-captions",
            "--no-config",
            "--file",
            str(path),
            "--metrics",
        ],
        stdout=subprocess.PIPE,
        text=True,
        timeout=145,
        check=True,
    )
rows = [json.loads(line) for line in result.stdout.splitlines()]
finals = [row for row in rows if row.get("state") == "final"]
print(len(rows), "updates")
for row in finals:
    print(round(row["time"] - rows[0]["time"], 2), row["lang"], row["route"])
assert finals and finals[-1]["lang"] == "fr" and finals[-1]["route"] is None
assert all(row["route"] is None or row["route"] in ("es-en", "en-es") for row in finals)
print("PASS stream drained and returned to French original")
