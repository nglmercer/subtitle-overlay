"""Fetch one pair of pinned INT8 exports. Inference only reads local files."""

import argparse
import hashlib
import json
import os
import shutil
import tempfile
import urllib.request
from pathlib import Path

HERE = Path(__file__).resolve().parent
DEFAULT_ROOT = Path(os.environ.get("SUBTITLE_MODELS", HERE.parents[1] / "models"))
CHECKSUMS = json.loads((HERE / "checksums.json").read_text())
REVISIONS = json.loads((HERE / "revisions.json").read_text())


def verify(folder: Path):
    prefix = f"ctranslate2/{folder.name}/"
    files = {
        key.removeprefix(prefix): digest
        for key, digest in CHECKSUMS.items()
        if key.startswith(prefix)
    }
    if "model.bin" not in files:
        raise ValueError("unknown model")
    for filename, expected in files.items():
        with (folder / filename).open("rb") as stream:
            if hashlib.file_digest(stream, "sha256").hexdigest() != expected:
                raise ValueError(f"hash mismatch for {folder / filename}")


def fetch(root: Path, name: str, offline: bool):
    directory = root / "ctranslate2"
    target = directory / name
    if target.exists() or offline:
        verify(target)
        return
    directory.mkdir(parents=True, exist_ok=True)
    info = REVISIONS[name]
    with tempfile.TemporaryDirectory(dir=directory) as tmp:
        staging = Path(tmp) / name
        staging.mkdir()
        for path in CHECKSUMS:
            if not path.startswith(f"ctranslate2/{name}/"):
                continue
            print(f"Downloading {path}", flush=True)
            url = f"https://huggingface.co/{info['repo']}/resolve/{info['revision']}/{path}"
            with (
                urllib.request.urlopen(url, timeout=90) as source,
                (staging / Path(path).name).open("wb") as dest,
            ):
                shutil.copyfileobj(source, dest)
        verify(staging)
        try:
            staging.rename(target)
        except OSError:
            verify(target)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("size", choices=["tiny", "small", "base"])
    parser.add_argument("--offline", action="store_true")
    parser.add_argument("--models", type=Path, default=DEFAULT_ROOT)
    args = parser.parse_args()
    for direction in ("es-en", "en-es"):
        name = f"{args.size}-{direction}-int8"
        fetch(args.models, name, args.offline)
        print("Verified", name)
