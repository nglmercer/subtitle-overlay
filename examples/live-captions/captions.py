"""Revision-aware display and translation policy for Fluid protocol v1."""

import asyncio
import hashlib
import json
import sys
import time
from collections import OrderedDict

from models import HERE, REVISIONS


def direction(event):
    # In v1 the sticky and unreliable paths are capped at 0.5. For mixed
    # segments langConf measures word share, so it cannot gate translation.
    lang = event["lang"]
    spans = event["spans"]
    if (
        len(spans) != 1
        or spans[0].get("lang") != lang
        or spans[0].get("text") != event["text"]
    ):
        return None
    words = len(event["words"])
    minimum = 0.55 if words <= 5 else 0.5
    if words < 3 or not minimum < event["langConf"] <= 1:
        return None
    return {"es": "es-en", "en": "en-es"}.get(lang)


class Worker:
    def __init__(self, args, route, apply):
        self.folder = args.models / "ctranslate2" / f"{args.model}-{route}-int8"
        self.apply = apply
        self.pending = asyncio.Queue(maxsize=4)
        self.process = None
        self.task = asyncio.create_task(self.run())

    def submit(self, job):
        if self.pending.full():
            self.pending.get_nowait()
            print("Translation queue full, keeping original", file=sys.stderr)
        self.pending.put_nowait(job)

    async def stop(self):
        if self.process and self.process.returncode is None:
            try:
                self.process.kill()
            except ProcessLookupError:
                pass
            await self.process.wait()
        self.process = None

    async def start(self):
        self.process = await asyncio.create_subprocess_exec(
            sys.executable,
            HERE / "worker.py",
            self.folder,
            stdin=asyncio.subprocess.PIPE,
            stdout=asyncio.subprocess.PIPE,
            limit=131072,
        )
        response = json.loads(
            await asyncio.wait_for(self.process.stdout.readline(), 20)
        )
        if (
            not isinstance(response, dict)
            or response.get("ready") != REVISIONS[self.folder.name]["revision"]
        ):
            raise ValueError("unexpected model revision")

    async def run(self):
        delay = 0.5
        try:
            while True:
                try:
                    if self.process is None:
                        await self.start()
                    job = await self.pending.get()
                    remaining = job["deadline"] - time.monotonic()
                    if remaining <= 0:
                        continue
                    self.process.stdin.write(
                        (json.dumps(job, ensure_ascii=False) + "\n").encode()
                    )
                    async with asyncio.timeout(min(5, remaining)):
                        await self.process.stdin.drain()
                        result = json.loads(await self.process.stdout.readline())
                    if not isinstance(result, dict) or any(
                        result.get(k) != v for k, v in job.items() if k != "text"
                    ):
                        raise ValueError("mismatched translation reply")
                    if result.get("model") != REVISIONS[self.folder.name][
                        "revision"
                    ] or (
                        "error" not in result
                        and (
                            not isinstance(result.get("translation"), str)
                            or not isinstance(result.get("latency_ms"), (float, int))
                        )
                    ):
                        raise ValueError("mismatched translation reply")
                    if "error" in result:
                        print("Translation failed", result["error"], file=sys.stderr)
                    else:
                        self.apply(result)
                    delay = 0.5
                except (OSError, ValueError, TimeoutError) as error:
                    print(
                        "Translation unavailable",
                        self.folder.name,
                        error,
                        file=sys.stderr,
                    )
                    await self.stop()
                    await asyncio.sleep(delay)
                    delay = min(30, delay * 2)
        finally:
            await self.stop()


class Captions:
    def __init__(self, args, overlay):
        self.args = args
        self.overlay = overlay
        self.generation = 0
        self.serial = 0
        self.rows = OrderedDict()
        self.finished = OrderedDict()
        self.workers = {}
        self.multilingual = False
        if args.mode != "original":
            for route in ("es-en", "en-es"):
                folder = args.models / "ctranslate2" / f"{args.model}-{route}-int8"
                if (folder / "model.bin").is_file():
                    self.workers[route] = Worker(args, route, self.translated)
                else:
                    print(f"Missing {folder}, displaying originals", file=sys.stderr)

    def reset(self):
        self.generation += 1
        self.finished.clear()
        for key, row in list(self.rows.items()):
            if not row["final"]:
                self.overlay.remove(key)
        self.rows.clear()

    def segment(self, event):
        if event.get("source") != self.args.source:
            return
        final = event["state"] == "final"
        if not final and (event["state"] != "partial" or not self.args.partials):
            return
        text = event["text"]
        if not isinstance(text, str) or len(text.encode()) > 8000 or not text.strip():
            return
        key = f"{self.generation}/{event['id']}"
        if len(key.encode()) > 128 or key in self.finished:
            return
        if final:
            self.finished[key] = True
            if len(self.finished) > 512:
                self.finished.popitem(last=False)
        previous = self.rows.get(key)
        if previous and not final and previous["text"] == text:
            return
        self.serial += 1
        now = time.monotonic()
        ttl = self.args.ttl_ms / 1000
        if len(self.rows) >= 2 and key not in self.rows:
            old, _ = self.rows.popitem(last=False)
            self.overlay.remove(old)
        deadline = now + ttl
        self.rows[key] = {
            "text": text,
            "revision": self.serial,
            "deadline": deadline,
            "final": final,
        }
        self.overlay.display(key, text, ttl)
        route = direction(event) if self.multilingual else None
        if self.args.metrics:
            print(
                json.dumps(
                    {
                        "state": event["state"],
                        "lang": event["lang"],
                        "lang_conf": event["langConf"],
                        "spans": [s["lang"] for s in event["spans"]],
                        "route": route,
                        "revision": self.serial,
                        "time": now,
                    }
                ),
                flush=True,
            )
        if not final:
            if not self.args.translate_stable_prefix or event["stable"] < 4:
                return
            text = " ".join(w["text"] for w in event["words"][: event["stable"]])
        if route in self.workers:
            self.workers[route].submit(
                {
                    "key": key,
                    "generation": self.generation,
                    "source": self.args.source,
                    "revision": self.serial,
                    "direction": route,
                    "text": text,
                    "deadline": deadline,
                    "digest": hashlib.sha256(text.encode()).hexdigest(),
                }
            )

    def translated(self, reply):
        row = self.rows.get(reply["key"])
        remaining = reply["deadline"] - time.monotonic()
        if (
            not row
            or row["revision"] != reply["revision"]
            or remaining <= 0
            or not self.multilingual
        ):
            return
        translated = reply["translation"]
        if not translated or len(translated.encode()) > 8000:
            return
        text = (
            translated
            if self.args.mode == "translation"
            else row["text"] + "\n" + translated
        )
        self.overlay.display(
            reply["key"],
            text,
            remaining,
            translated_at=len(text.encode()) - len(translated.encode()),
        )
        if self.args.metrics:
            print(
                json.dumps(
                    {
                        key: reply[key]
                        for key in ("revision", "direction", "latency_ms", "model")
                    }
                ),
                flush=True,
            )

    async def close(self):
        tasks = [w.task for w in self.workers.values()]
        for task in tasks:
            task.cancel()
        await asyncio.gather(*tasks, return_exceptions=True)
