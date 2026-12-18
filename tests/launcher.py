"""Check that a second launch reuses the application and SIGTERM stops it."""

import os
import subprocess
import sys
import time
from pathlib import Path

runtime = Path(os.environ["XDG_RUNTIME_DIR"])
assert (runtime / "isolated-overlay-test").exists()
args = [sys.executable, "examples/live-captions/live-captions-gui"]
with subprocess.Popen(args) as first:
    try:
        for _ in range(120):
            if any(p.is_socket() for p in runtime.glob("captions-*")):
                break
            assert first.poll() is None
            time.sleep(0.05)
        else:
            raise TimeoutError("instance server")
        subprocess.run(args, timeout=5, check=True)
        time.sleep(0.3)
        assert first.poll() is None
    finally:
        first.terminate()
        assert first.wait(timeout=8) == 0
assert not list(runtime.glob("captions-*"))
print("PASS single instance and graceful exit")
