"""Small binding to the installed or local version 1 C ABI."""

import ctypes as c
import json
import os
from pathlib import Path


class Config(c.Structure):
    _fields_ = [("size", c.c_uint32), ("version", c.c_uint32), ("backend", c.c_uint32)]


class Overlay:
    def __init__(self, args):
        self.monitor_name = None
        self.available = True
        self.placement = getattr(args, "placement", "bottom_center")
        self.translation_color = int(
            "ff" + getattr(args, "translation_color", "#91e7ff")[1:], 16
        )
        target = Path(__file__).resolve().parents[2] / "target"
        library = "libsubtitle_overlay_ffi.so"
        paths = [target / profile / library for profile in ("release", "debug")]
        paths.insert(0, target.parent / "lib" / library)
        self.lib = c.CDLL(
            os.getenv("SUBTITLE_OVERLAY_LIB")
            or next((p for p in paths if p.exists()), library)
        )
        self.handle = c.c_void_p()
        self.buffer = c.create_string_buffer(65536)
        config = Config(
            c.sizeof(Config), 1, ["auto", "x11", "wayland", "gnome"].index(args.backend)
        )
        self.check(self.lib.so_create(c.byref(config), c.byref(self.handle)))
        try:
            self.send(
                "set_style",
                {
                    "font_size": args.font_size,
                    "margin": args.margin,
                    "overflow": "shrink",
                    "foreground": int(
                        "ff" + getattr(args, "foreground", "#ffffff")[1:], 16
                    ),
                    **{
                        key: getattr(args, key)
                        for key in ("family", "outline_width", "max_width", "max_lines")
                        if hasattr(args, key)
                    },
                },
            )
            if args.monitor != "all":
                outputs = self.outputs()
                output = next(
                    (o for o in outputs if args.monitor in (o["id"], o["name"])), None
                )
                if not output:
                    raise ValueError(f"Unknown monitor. Available outputs {outputs}")
                # Display servers can reuse numeric IDs after a hotplug or restart.
                self.monitor_name = output["name"]
                self.send("set_target", {"name": self.monitor_name})
        except Exception:
            self.close()
            raise

    def outputs(self):
        return self.capabilities()["outputs"]

    def capabilities(self):
        self.check(
            self.lib.so_capabilities(
                self.handle, self.buffer, c.c_size_t(len(self.buffer))
            )
        )
        return json.loads(self.buffer.value)

    def check(self, code):
        if code < 0:
            self.lib.so_last_error(self.buffer, c.c_size_t(len(self.buffer)))
            raise RuntimeError(f"overlay error {code} {self.buffer.value.decode()}")

    def send(self, operation, payload):
        data = json.dumps(payload, ensure_ascii=False).encode()
        self.check(
            getattr(self.lib, "so_" + operation)(
                self.handle, data, c.c_size_t(len(data))
            )
        )

    def display(self, key, text, seconds, translated_at=None):
        spans = []
        if translated_at is not None:
            spans = [
                {
                    "start": translated_at,
                    "end": len(text.encode()),
                    "color": self.translation_color,
                }
            ]
        millis = max(1, int(seconds * 1000))
        self.send(
            "upsert",
            {
                "id": key,
                "text": text,
                "placement": self.placement,
                "spans": spans,
                "ttl": {"secs": millis // 1000, "nanos": millis % 1000 * 1000000},
            },
        )

    def remove(self, key):
        data = key.encode()
        self.check(self.lib.so_remove(self.handle, data, c.c_size_t(len(data))))

    def poll(self, on_display=None):
        refresh = False
        while True:
            result = self.lib.so_poll_event(
                self.handle, self.buffer, c.c_size_t(len(self.buffer))
            )
            if result == 1:
                break
            self.check(result)
            event = json.loads(self.buffer.value)
            if event["type"] in {"error", "closed"}:
                raise RuntimeError(event)
            refresh |= event["type"] in {
                "outputs_changed",
                "disconnected",
                "reconnected",
                "ready",
            }
        if refresh:
            available = any(
                self.monitor_name is None or output["name"] == self.monitor_name
                for output in self.outputs()
            )
            if available != self.available:
                self.available = available
                if on_display:
                    on_display(available)

    def close(self):
        self.lib.so_free(self.handle)
        self.handle = None
