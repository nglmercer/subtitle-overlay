"""Build the native SDK, examples, notices and optional Shell extension."""

import gzip
import hashlib
import json
import os
import platform
import subprocess
import tarfile
import tempfile
import zipfile
from pathlib import Path


def cargo(*args):
    return subprocess.check_output(["cargo", *args])


def files():
    metadata = json.loads(
        cargo("metadata", "--locked", "--format-version=1", f"--filter-platform={host}")
    )
    target = Path(metadata["target_directory"]) / "release"
    yield target / "libsubtitle_overlay_ffi.so", "lib/libsubtitle_overlay_ffi.so"
    yield Path("include/subtitle_overlay.h"), "include/subtitle_overlay.h"
    for name in ["basic", "timed", "multi_monitor"]:
        yield target / "examples" / name, f"bin/{name}"
    for source in [
        "README.md",
        "LICENSE",
        "LICENSES.md",
        "CONTRIBUTING.md",
        "PLAN.md",
        "examples/client.c",
    ]:
        yield Path(source), source
    for folder in ["docs", "examples/live-captions", "integrations/gnome-shell"]:
        for source in sorted(Path(folder).iterdir()):
            if source.is_file():
                yield source, str(source)
    for crate in sorted(metadata["packages"], key=lambda p: p["id"]):
        if not crate["source"]:
            continue
        root = Path(crate["manifest_path"]).parent
        notices = [
            file
            for file in sorted(root.iterdir())
            if file.name.upper().startswith(("LICEN", "COPYING", "NOTICE"))
        ]
        if not notices:
            raise ValueError(f"Missing notice for {crate['name']}")
        for path in notices:
            yield path, f"licenses/{crate['name']}-{crate['version']}/{path.name}"


def normalize(entry):
    entry.mtime = 0
    entry.uid = entry.gid = 0
    entry.uname = entry.gname = ""
    entry.mode = 0o755 if entry.isdir() or entry.mode & 0o111 else 0o644
    return entry


if __name__ == "__main__":
    host = next(
        line.split()[1]
        for line in subprocess.check_output(["rustc", "-vV"], text=True).splitlines()
        if line.startswith("host:")
    )
    if platform.system() != "Linux":
        raise SystemExit("Linux required")
    cargo("build", "--release", "--workspace", "--lib", "--examples", "--locked")
    output = Path("target/dist")
    output.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=output) as staging:
        archive = Path(staging) / f"subtitle-overlay-{host}.tar.gz"
        with (
            archive.open("wb") as raw,
            gzip.GzipFile(filename="", fileobj=raw, mode="wb", mtime=0) as gz,
            tarfile.open(fileobj=gz, mode="w") as tar,
        ):
            for source, name in files():
                tar.add(source, arcname=f"subtitle-overlay/{name}", filter=normalize)
        extension = Path(staging) / "subtitle-overlay@nglmercer.shell-extension.zip"
        with zipfile.ZipFile(extension, "w") as package:
            package.writestr(zipfile.ZipInfo("LICENSE"), Path("LICENSE").read_bytes())
            for name in ("metadata.json", "extension.js"):
                package.writestr(
                    zipfile.ZipInfo(name),
                    (Path("integrations/gnome-shell") / name).read_bytes(),
                )
        checksums = []
        for file in (archive, extension):
            with file.open("rb") as stream:
                checksums.append(
                    hashlib.file_digest(stream, "sha256").hexdigest() + "  " + file.name
                )
            os.replace(file, output / file.name)
        (output / "SHA256SUMS").write_text("\n".join(checksums) + "\n")
        print(*checksums, sep="\n")
