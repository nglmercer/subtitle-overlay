"""Revision-aware display and translation policy for Fluid protocol v1."""

import asyncio
import hashlib
import json
import sys
import time
from collections import OrderedDict

from models import HERE, REVISIONS


def reliable_language(event):
    # In v1 the sticky and unreliable paths are capped at 0.5. For mixed
    # segments langConf measures word share, so it cannot gate translation.
    lang = event.get("lang")
    spans = event.get("spans")
    tokens = event.get("words")
    confidence = event.get("langConf")
    if (
        not isinstance(lang, str)
        or len(lang) != 2
        or type(confidence) not in (float, int)
        or not isinstance(spans, list)
        or len(spans) != 1
        or not isinstance(spans[0], dict)
        or spans[0].get("lang") != lang
        or spans[0].get("text") != event.get("text")
        or not isinstance(tokens, list)
        or any(
            not isinstance(w, dict)
            or not isinstance(w.get("text"), str)
            or not w["text"].strip()
            or type(w.get("conf")) not in (int, float)
            or not 0 <= w["conf"] <= 1
            for w in tokens
        )
        or " ".join(w["text"] for w in tokens) != event.get("text")
    ):
        return None
    words = len(tokens)
    minimum = 0.55 if words <= 5 else 0.5
    if words < 3 or not minimum < confidence <= 1:
        return None
    # ELD can be confident in an English-looking misrecognition. Independently
    # require acoustic evidence from Fluid for the words being translated.
    required_mean = 0.85 if confidence <= 0.55 else 0.70
    if sum(w["conf"] for w in tokens) < required_mean * words:
        return None
    return lang


ROUTES = {"es": "es-en", "en": "en-es"}


def direction(event):
    return ROUTES.get(reliable_language(event))


class LanguageHistory:
    """Veto a translation when an earlier revision showed another language."""

    def __init__(self):
        self.pending = OrderedDict()

    def observe(self, event):
        key = event["id"]
        previous = self.pending.pop(key, None)
        lang = reliable_language(event)
        spans = event.get("spans")
        mixed = isinstance(spans, list) and len(spans) > 1
        # Empty string marks a persistent conflict. Absence of evidence
        # in an early partial must not prevent a later reliable final.
        if mixed or (previous is not None and lang and lang != previous):
            previous = ""
        if event["state"] == "partial" and (previous is not None or lang):
            self.pending[key] = previous if previous is not None else lang
            if len(self.pending) > 32:
                self.pending.popitem(last=False)
        if previous is not None and lang != previous:
            return None
        return ROUTES.get(lang)


class Worker:
    def __init__(self, args, route, apply):
        self.folder = args.models / "ctranslate2" / f"{args.model}-{route}-int8"
        self.apply = apply
        self.pending = OrderedDict()
        self.ready = asyncio.Event()
        self.dropped = 0
        self.process = None
        self.task = asyncio.create_task(self.run())

    def discard(self, key):
        self.pending.pop(key, None)
        if not self.pending:
            self.ready.clear()

    def submit(self, job):
        # One waiting revision per caption. No stale partial should hold up its final.
        self.discard(job["key"])
        if len(self.pending) >= 4:
            self.pending.popitem(last=False)
            self.dropped += 1
            print("Translation queue full, keeping original", file=sys.stderr)
        self.pending[job["key"]] = job
        self.ready.set()

    async def take(self):
        while not self.pending:
            await self.ready.wait()
        key = next(iter(self.pending))
        job = self.pending[key]
        self.discard(key)
        return job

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
                    job = await self.take()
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
        self.rows = {}
        self.visible = OrderedDict()
        self.finished = OrderedDict()
        self.languages = LanguageHistory()
        self.workers = {}
        self.multilingual = False
        if args.mode != "original":
            for route in ("es-en", "en-es"):
                folder = args.models / "ctranslate2" / f"{args.model}-{route}-int8"
                if (folder / "model.bin").is_file():
                    self.workers[route] = Worker(args, route, self.translated)
                else:
                    print(f"Missing {folder}, displaying originals", file=sys.stderr)

    def discard(self, key):
        for worker in self.workers.values():
            worker.discard(key)

    def reset(self):
        self.generation += 1
        self.finished.clear()
        self.languages.pending.clear()
        # Retain only the keys of finals that remain on screen. They still
        # occupy the two visual slots but can no longer accept worker replies.
        for key, row in list(self.rows.items()):
            self.discard(key)
            if not row["final"]:
                self.overlay.remove(key)
                self.visible.pop(key, None)
        self.rows.clear()

    def segment(self, event):
        if event.get("source") != self.args.source:
            return
        final = event["state"] == "final"
        if not final and event["state"] != "partial":
            return
        text = event["text"]
        if not isinstance(text, str) or len(text.encode()) > 8000 or not text.strip():
            return
        if not isinstance(event.get("id"), str) or not event["id"]:
            return
        key = f"{self.generation}/{event['id']}"
        if len(key.encode()) > 128 or key in self.finished:
            return
        if final:
            self.finished[key] = True
            if len(self.finished) > 512:
                self.finished.popitem(last=False)
        previous = self.rows.get(key)
        end = event.get("end")
        if (
            previous
            and not final
            and (
                isinstance(end, (float, int))
                and isinstance(previous["end"], (float, int))
                and end < previous["end"]
            )
        ):
            return
        route = self.languages.observe(event) if self.multilingual else None
        if not final and not self.args.partials:
            return
        if (
            previous
            and not final
            and previous["text"] == text
            and previous["route"] == route
        ):
            previous["end"] = end
            return
        self.discard(key)
        self.serial += 1
        now = time.monotonic()
        ttl = self.args.ttl_ms / 1000
        if len(self.visible) >= 2 and key not in self.visible:
            old, _ = self.visible.popitem(last=False)
            self.rows.pop(old, None)
            self.discard(old)
            self.overlay.remove(old)
        self.visible[key] = None
        deadline = now + ttl
        self.rows[key] = {
            "text": text,
            "revision": self.serial,
            "deadline": deadline,
            "final": final,
            "route": route,
            "end": end,
            "stable": previous["stable"] if previous else 0,
        }
        self.overlay.display(key, text, ttl)
        if self.args.metrics:
            spans = event.get("spans")
            if not isinstance(spans, list) or not all(
                isinstance(span, dict) for span in spans
            ):
                spans = []
            print(
                json.dumps(
                    {
                        "state": event["state"],
                        "lang": event.get("lang", "und"),
                        "lang_conf": event.get("langConf", 0),
                        "spans": [s.get("lang", "und") for s in spans],
                        "route": route,
                        "revision": self.serial,
                        "time": now,
                    }
                ),
                flush=True,
            )
        if not final:
            stable = event.get("stable")
            if (
                not self.args.translate_stable_prefix
                or route not in self.workers
                or type(stable) is not int
                or not 4 <= stable <= len(event["words"])
                or stable < self.rows[key]["stable"] + 2
            ):
                return
            self.rows[key]["stable"] = stable
            text = " ".join(w["text"] for w in event["words"][:stable])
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
