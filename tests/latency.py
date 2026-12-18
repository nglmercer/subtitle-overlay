"""Pace a 16 kHz mono PCM fixture in real time and time events vs speech edges."""

import argparse
import asyncio
import ctypes
import json
import math
import os
import runpy
import sys
import time
import wave
from collections import defaultdict
from pathlib import Path
from statistics import median

import numpy as np
from websockets.asyncio.client import connect

sys.path.insert(0, "examples/live-captions")
from captions import Captions
from overlay import Overlay
from settings import Settings

engine = runpy.run_path("examples/live-captions/live-captions")["engine"]
clock = time.monotonic


class Probe(Overlay):
    def __init__(self, prefs):
        super().__init__(prefs)
        self.version = 1
        self.events = {}
        self.stamps = {}
        self.index = 0

    def remove(self, key):
        self.version += 1
        super().remove(key)

    def display(self, key, text, seconds, translated_at=None):
        self.version += 1
        super().display(key, text, seconds, translated_at)
        if translated_at is not None:
            self.events[self.version] = (self.index, clock())

    def poll(self):
        while True:
            code = self.lib.so_poll_event(
                self.handle, self.buffer, ctypes.c_size_t(len(self.buffer))
            )
            if code == 1:
                return
            self.check(code)
            event = json.loads(self.buffer.value)
            if event["type"] in {"closed", "error"}:
                raise RuntimeError(event)
            if event.get("version") in self.events:
                index, received = self.events.pop(event["version"])
                self.stamps[index] = (received, clock())


async def play(url, pcm, start):
    async with connect(
        url.removesuffix("events") + "audio?source=mic", proxy=None
    ) as audio:
        for offset in range(0, len(pcm), 800):
            block = pcm[offset : offset + 800]
            await asyncio.sleep(max(0, start + (offset + len(block)) / 16000 - clock()))
            await audio.send(block.tobytes())


async def measure(args):
    with wave.open(str(args.file)) as source:
        assert (
            source.getframerate(),
            source.getnchannels(),
            source.getsampwidth(),
        ) == (16000, 1, 2)
        clip = (
            np.frombuffer(source.readframes(source.getnframes()), dtype="<i2").astype(
                "<f4"
            )
            / 32768
        )
    edges = np.flatnonzero(np.abs(clip) > 10 ** (-35 / 20))
    cuts = np.split(edges, np.flatnonzero(np.diff(edges) > 16000 * 0.9) + 1)
    assert len(cuts) == 3, "expected three utterances"
    pcm = np.tile(np.concatenate([clip, np.zeros(32000, dtype="<f4")]), args.repeat)
    times = [
        (
            (i * (len(clip) + 32000) + c[0]) / 16000,
            (i * (len(clip) + 32000) + c[-1]) / 16000,
        )
        for i in range(args.repeat)
        for c in cuts
    ]
    prefs = Settings(partial_ms=args.partial_ms).validate()
    prefs.models = Path(prefs.models)
    prefs.fluid_dir = Path(prefs.fluid_dir)
    prefs.engine = None
    prefs.source = "mic"
    prefs.metrics = False
    overlay = Probe(prefs)
    captions = Captions(prefs, overlay)
    rows = []
    try:
        async with engine(prefs) as url, connect(url, proxy=None) as stream:
            hello = json.loads(await stream.recv())
            assert hello["version"] == 1 and hello["config"]["allowedLangs"] is None
            captions.multilingual = True
            start = clock() + 1
            task = asyncio.create_task(play(url, pcm, start))
            partial = None
            while clock() < start + len(pcm) / 16000 + 6:
                overlay.poll()
                if task.done():
                    task.result()
                try:
                    data = json.loads(await asyncio.wait_for(stream.recv(), 0.003))
                except TimeoutError:
                    continue
                if data.get("source") != "mic":
                    continue
                if data["type"] == "source" and data["state"] == "disconnected":
                    break
                if data["type"] != "segment":
                    continue
                now = clock()
                if data["state"] == "partial" and partial is None:
                    partial = now
                if data["state"] == "final":
                    overlay.index = len(rows)
                    rows.append((data["lang"], partial, now))
                    partial = None
                captions.segment(data)
            await task
            overlay.poll()
    finally:
        await captions.close()
        overlay.close()
    values = defaultdict(list)
    assert len(rows) == len(times), (len(rows), len(times))
    for i, ((lang, first, final), (begin, end)) in enumerate(
        zip(rows, times, strict=True)
    ):
        assert lang == ("es", "en", "fr")[i % 3], (i, lang)
        assert (i in overlay.stamps) == (lang != "fr"), i
        if first:
            values["first_partial"].append(first - start - begin)
        values["final"].append(final - start - end)
        if i in overlay.stamps:
            translated, submitted = overlay.stamps[i]
            values["mt_including_queue"].append(translated - final)
            values["render"].append(submitted - translated)
            values["bilingual"].append(submitted - start - end)
    for name, samples in values.items():
        p95 = sorted(samples)[math.ceil(len(samples) * 0.95) - 1]
        print(
            name,
            len(samples),
            "median",
            round(median(samples) * 1000, 1),
            "p95",
            round(p95 * 1000, 1),
            "ms",
        )


if __name__ == "__main__":
    assert (Path(os.environ["XDG_RUNTIME_DIR"]) / "isolated-overlay-test").exists()
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("file", type=Path)
    parser.add_argument("--repeat", type=int, default=10)
    parser.add_argument("--partial-ms", type=int, default=600)
    asyncio.run(measure(parser.parse_args()))
