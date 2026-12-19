"""Run the application against a loopback Fluid event server and disposable workers."""

import asyncio
import contextlib
import io
import json
import runpy
import sys
import tempfile
import time
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import AsyncMock, Mock, patch

import captions
from captions import Worker
from test_captions import event
from websockets.asyncio.server import serve

import models
from models import HERE, REVISIONS

client = runpy.run_path(str(HERE / "live-captions"))


class Session(unittest.IsolatedAsyncioTestCase):
    async def test_capture_loss(self):
        for file, chunks, error in [
            (None, [b"pcm", b""], ConnectionError),
            (None, [b""], client["AudioUnavailable"]),
            ("sample.wav", [b"pcm", b""], RuntimeError),
        ]:
            process = Mock(returncode=1, wait=AsyncMock(return_value=1))
            process.stdout.read = AsyncMock(side_effect=chunks)
            socket = Mock()
            socket.return_value.__aenter__ = AsyncMock(return_value=AsyncMock())
            socket.return_value.__aexit__ = AsyncMock(return_value=False)
            with (
                patch.dict(client["capture"].__globals__, {"connect": socket}),
                patch.object(asyncio, "create_subprocess_exec", return_value=process),
                self.assertRaises(error),
            ):
                await client["capture"](SimpleNamespace(file=file, mic="test"), "test")

    async def test_external_reconnect(self):
        # Force the first connection to close while a partial is visible.
        count = 0
        done = asyncio.Event()
        overlay = Mock()
        capture = AsyncMock()

        def process(connection, request):
            if request.path == "/health":
                return connection.respond(200, '{"ok":true}')
            if request.path != "/events":
                return connection.respond(404, "not found")

        async def events(connection):
            nonlocal count
            count += 1
            await connection.send(
                json.dumps(
                    {
                        "type": "hello",
                        "version": 1,
                        "config": {"allowedLangs": None},
                        "sources": ["mic"],
                    }
                )
            )
            segment = event(state="partial" if count == 1 else "final")
            await connection.send(json.dumps(dict(type="segment", **segment)))
            if count > 1:
                await done.wait()

        async with serve(events, "127.0.0.1", 0, process_request=process) as server:
            port = server.sockets[0].getsockname()[1]
            with (
                patch.object(
                    sys,
                    "argv",
                    [
                        "client",
                        "--no-config",
                        "--mode",
                        "original",
                        "--engine",
                        f"ws://127.0.0.1:{port}/events",
                    ],
                ),
                patch.dict(
                    client["main"].__globals__,
                    {"Overlay": lambda args: overlay, "capture": capture},
                ),
                contextlib.redirect_stderr(io.StringIO()),
            ):
                task = asyncio.create_task(client["main"](client["options"]()))
                try:
                    async with asyncio.timeout(6):
                        while overlay.display.call_count < 2:
                            if task.done():
                                task.result()
                            await asyncio.sleep(0.01)
                    first, second = overlay.display.call_args_list
                    self.assertNotEqual(first.args[0], second.args[0])
                    overlay.remove.assert_called_once_with(first.args[0])
                    capture.assert_not_awaited()
                finally:
                    task.cancel()
                    done.set()
                    await asyncio.gather(task, return_exceptions=True)
                overlay.close.assert_called_once()

    def test_corrupt_model_never_installed(self):
        name = "tiny-es-en-int8"
        with (
            tempfile.TemporaryDirectory() as tmp,
            patch.object(
                models.urllib.request,
                "urlopen",
                side_effect=lambda *a, **kw: io.BytesIO(b"corrupt"),
            ) as request,
            contextlib.redirect_stdout(io.StringIO()),
        ):
            root = Path(tmp)
            with self.assertRaises(FileNotFoundError):
                models.fetch(root, name, offline=True)
            request.assert_not_called()
            with self.assertRaisesRegex(ValueError, "hash mismatch"):
                models.fetch(root, name, offline=False)
            self.assertFalse((root / "ctranslate2" / name).exists())
            self.assertEqual(list((root / "ctranslate2").iterdir()), [])

    async def test_queue_coalesces_and_discards(self):
        worker = Worker(
            SimpleNamespace(models=Path("."), model="tiny"), "es-en", Mock()
        )
        # Cancel before the first event loop turn. No external process needed.
        worker.task.cancel()
        await asyncio.gather(worker.task, return_exceptions=True)
        for i in range(30):
            worker.submit({"key": "one", "revision": i})
        worker.submit({"key": "two", "revision": 31})
        self.assertEqual((await worker.take())["revision"], 29)
        self.assertEqual(worker.dropped, 0)
        worker.discard("two")
        self.assertFalse(worker.pending)
        future = asyncio.create_task(worker.take())
        await asyncio.sleep(0)
        self.assertFalse(future.done())
        worker.submit({"key": "three", "revision": 32})
        self.assertEqual((await asyncio.wait_for(future, 1))["revision"], 32)

    async def test_worker_crash_then_resume(self):
        with (
            tempfile.TemporaryDirectory() as tmp,
            patch.object(captions, "HERE", Path(tmp)),
            contextlib.redirect_stderr(io.StringIO()),
        ):
            rev = REVISIONS["tiny-es-en-int8"]["revision"]
            (Path(tmp) / "worker.py").write_text(f"""
import json, sys, time
print(json.dumps({{"ready":{rev!r}}}),flush=True)
for raw in sys.stdin.buffer:
    data=json.loads(raw)
    word=data.pop("text")
    if word=="crash":
        sys.exit(1)
    if word=="stall":
        time.sleep(12)
    if word=="malformed":
        print("[]",flush=True)
        continue
    print(json.dumps(dict(data,translation=word,model={rev!r},latency_ms=1)),flush=True)
""")
            results = asyncio.Queue()
            worker = Worker(
                SimpleNamespace(models=Path(tmp), model="tiny"),
                "es-en",
                results.put_nowait,
            )
            try:
                for index, text in enumerate(
                    ["crash", "stall", "malformed", "resumed"]
                ):
                    worker.submit(
                        {
                            "text": text,
                            "revision": index,
                            "key": str(index),
                            "deadline": time.monotonic()
                            + (1.5 if text == "stall" else 12),
                        }
                    )
                response = await asyncio.wait_for(results.get(), 12)
                self.assertEqual(response["translation"], "resumed")
                self.assertEqual(response["revision"], 3)
                self.assertTrue(results.empty())
            finally:
                worker.task.cancel()
                await asyncio.gather(worker.task, return_exceptions=True)
            self.assertIsNone(worker.process)
