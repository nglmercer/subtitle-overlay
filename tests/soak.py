"""Measure client submission time and process RSS on a disposable display."""

import ctypes
import json
import sys
import time
from argparse import Namespace
from pathlib import Path
from statistics import quantiles

sys.path.insert(0, "examples/live-captions")
from overlay import Overlay

duration = float(sys.argv[1])
overlay = Overlay(Namespace(backend="auto", font_size=32, margin=48, monitor="all"))
started = time.monotonic()
last_report = started
latencies = []
try:
    overlay.display("demo", "Hello, world!", 5)
    time.sleep(0.75)
    overlay.poll()
    cpu = time.process_time()
    time.sleep(2)
    print(f"idle CPU {(time.process_time() - cpu) * 50:.2f}%", flush=True)
    revision = 2  # initial style and first caption
    while time.monotonic() - started < duration:
        revision += 1
        sent = time.monotonic()
        overlay.display(
            "demo",
            f"Buenos días a todos {revision}\nGood morning everyone {revision}",
            4,
        )
        while True:
            code = overlay.lib.so_poll_event(
                overlay.handle, overlay.buffer, ctypes.c_size_t(len(overlay.buffer))
            )
            overlay.check(code)
            if time.monotonic() - sent > 2:
                raise TimeoutError("renderer stalled")
            if code == 1:
                time.sleep(0.0005)
                continue
            event = json.loads(overlay.buffer.value)
            if event["type"] in ("closed", "error"):
                raise RuntimeError(event)
            if event.get("version") == revision:
                break
        latencies.append((time.monotonic() - sent) * 1000)
        if (
            time.monotonic() - last_report >= min(60, duration - 3)
            or time.monotonic() - started + 0.1 >= duration
        ):
            rss = next(
                line
                for line in Path("/proc/self/status").read_text().splitlines()
                if line.startswith("VmRSS")
            )
            print(
                f"{revision} updates {rss} p95 {quantiles(latencies, n=100)[94]:.2f} ms",
                flush=True,
            )
            last_report = time.monotonic()
        time.sleep(0.1)
finally:
    overlay.close()
