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

from models import HERE, REVISIONS

client = runpy.run_path(str(HERE / "live-captions"))


class Session(unittest.IsolatedAsyncioTestCase):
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

    async def test_worker_crash_then_resume(self):
        with (
            tempfile.TemporaryDirectory() as tmp,
            patch.object(captions, "HERE", Path(tmp)),
            contextlib.redirect_stderr(io.StringIO()),
        ):
            rev = REVISIONS["tiny-es-en-int8"]["revision"]
            (Path(tmp) / "worker.py").write_text(f"""
import json, sys
print(json.dumps({{"ready":{rev!r}}}),flush=True)
for raw in sys.stdin.buffer:
    data=json.loads(raw)
    word=data.pop("text")
    if word=="crash":
        sys.exit(1)
    print(json.dumps(dict(data,translation=word,model={rev!r})),flush=True)
""")
            results = asyncio.Queue()
            worker = Worker(
                SimpleNamespace(models=Path(tmp), model="tiny"),
                "es-en",
                results.put_nowait,
            )
            try:
                for index, text in enumerate(["crash", "resumed"]):
                    worker.submit(
                        {
                            "text": text,
                            "revision": index,
                            "deadline": time.monotonic() + 5,
                        }
                    )
                response = await asyncio.wait_for(results.get(), 6)
                self.assertEqual(response["translation"], "resumed")
                self.assertEqual(response["revision"], 1)
                self.assertTrue(results.empty())
            finally:
                worker.task.cancel()
                await asyncio.gather(worker.task, return_exceptions=True)
            self.assertIsNone(worker.process)
