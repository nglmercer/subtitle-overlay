"""Evaluate the Fluid adapter against a labelled WAV manifest without logging speech."""

import asyncio
import json
import re
import runpy
import sys
import wave
from collections import Counter
from pathlib import Path
from types import SimpleNamespace

from websockets.asyncio.client import connect

sys.path.insert(0, "examples/live-captions")
import numpy as np
from captions import LanguageHistory

engine = runpy.run_path("examples/live-captions/live-captions")["engine"]


def distance(reference, hypothesis):
    costs = list(range(len(hypothesis) + 1))
    for i, token in enumerate(reference):
        row = [i + 1]
        for j, other in enumerate(hypothesis):
            row.append(min(row[-1] + 1, costs[j + 1] + 1, costs[j] + (token != other)))
        costs = row
    return costs[-1]


def normalize(text):
    return " ".join(re.findall(r"\w+", text.lower()))


async def evaluate(folder, fluid_dir):
    rows = json.loads((folder / "manifest.json").read_text())
    stats = Counter()
    confusion = Counter()
    args = SimpleNamespace(engine=None, fluid_dir=fluid_dir)
    async with engine(args) as url, connect(url, proxy=None, ping_timeout=60) as events:
        hello = json.loads(await events.recv())
        assert hello["version"] == 1 and hello["config"]["allowedLangs"] is None
        for index, row in enumerate(rows):
            source = f"test-{index}"
            with wave.open(str(folder / row["file"])) as wav:
                assert (wav.getframerate(), wav.getnchannels(), wav.getsampwidth()) == (
                    16000,
                    1,
                    2,
                )
                pcm = (
                    np.frombuffer(wav.readframes(wav.getnframes()), dtype="<i2").astype(
                        "<f4"
                    )
                    / 32768
                )
            async with connect(
                url.removesuffix("events") + "audio?source=" + source, proxy=None
            ) as audio:
                for offset in range(0, len(pcm), 8000):
                    await audio.send(pcm[offset : offset + 8000].tobytes())
                await audio.send(bytes(64000))
            finals = []
            history = LanguageHistory()
            routes = []
            while True:
                event = json.loads(await asyncio.wait_for(events.recv(), 30))
                if event.get("source") != source:
                    continue
                if event.get("state") == "disconnected":
                    break
                if event.get("type") == "segment":
                    route = history.observe(event)
                    if event["state"] == "final":
                        finals.append(event)
                        routes.append(route)
            lang = row["lang"]
            reference = normalize(row["text"])
            hypothesis = normalize(" ".join(f["text"] for f in finals))
            if finals:
                dominant = max(finals, key=lambda f: len(f["words"]))["lang"]
            else:
                dominant = "und"
            confusion[lang, dominant] += 1
            for unit, ref, hyp in [
                ("words", reference.split(), hypothesis.split()),
                ("chars", reference, hypothesis),
            ]:
                stats[unit] += len(ref)
                stats[unit + "_errors"] += distance(ref, hyp)
            for final, route in zip(finals, routes, strict=True):
                if route or lang in {"en", "es"}:
                    print(
                        "sample",
                        row["file"],
                        len(final["words"]),
                        final["lang"],
                        final["langConf"],
                        route,
                        "asr_mean",
                        round(
                            sum(word["conf"] for word in final["words"])
                            / max(1, len(final["words"])),
                            3,
                        ),
                        "low_words",
                        sum(word["conf"] < 0.5 for word in final["words"]),
                        flush=True,
                    )
                stats["segments"] += 1
                stats["unknown"] += final["lang"] == "und"
                stats["mixed_spans"] += len(final["spans"]) > 1
                if route:
                    stats["translated"] += 1
                if lang in {"es", "en"}:
                    stats["eligible"] += 1
                    if route and route.startswith(lang):
                        stats["correct"] += 1
                else:
                    stats["other"] += 1
                    if route:
                        stats["false_positive"] += 1
            if (index + 1) % 6 == 0:
                print(index + 1, lang, flush=True)
    print(confusion)
    print(stats)
    for key, num, den in [
        ("WER", "words_errors", "words"),
        ("CER", "chars_errors", "chars"),
        ("precision", "correct", "translated"),
        ("recall", "correct", "eligible"),
        ("false_route_rate", "false_positive", "other"),
        ("unknown_rate", "unknown", "segments"),
    ]:
        print(key, round(stats[num] / stats[den], 5) if stats[den] else "n/a")


if __name__ == "__main__":
    asyncio.run(evaluate(Path(sys.argv[1]), Path(sys.argv[2])))
