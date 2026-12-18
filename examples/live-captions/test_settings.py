import argparse
import os
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

from settings import Settings, add_preferences, apply_preferences, default_path


class PreferencesTests(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        environment = patch.dict(os.environ, XDG_CONFIG_HOME=folder.name)
        environment.start()
        self.addCleanup(environment.stop)
        self.path = default_path()
        self.parser = argparse.ArgumentParser()
        audio = self.parser.add_mutually_exclusive_group()
        add_preferences(self.parser, audio)
        audio.add_argument("--file")
        self.parser.add_argument("--engine")

    def parse(self, *options):
        args = self.parser.parse_args(options)
        apply_preferences(args)
        return args

    def test_roundtrip_and_overrides(self):
        prefs = Settings(
            mic="sample.monitor",
            family="Noto Sans 日本語",
            model="base",
            font_size=36.5,
            partials=False,
            translate_stable_prefix=True,
        )
        prefs.save(self.path)
        self.assertEqual(self.path, self.root / "subtitle-overlay/config.toml")
        self.assertEqual(Settings.load(self.path), prefs)
        self.assertEqual(self.path.stat().st_mode & 0o777, 0o600)
        self.assertEqual(self.parse().mic, "sample.monitor")
        args = self.parse(
            "--model", "small", "--partials", "--no-translate-stable-prefix"
        )
        self.assertEqual(args.model, "small")
        self.assertTrue(args.partials)
        self.assertFalse(args.translate_stable_prefix)
        self.assertEqual(Settings.load(self.path), prefs)
        self.assertEqual(self.parse("--no-config").model, "tiny")

    def test_never_implicitly_feed_external_engine_or_file(self):
        Settings(mic="real-source").save(self.path)
        self.assertIsNone(self.parse("--engine", "ws://localhost/events").mic)
        self.assertIsNone(self.parse("--file", "clip.wav").mic)
        self.assertEqual(
            self.parse("--engine", "ws://localhost/events", "--mic", "other").mic,
            "other",
        )

    def test_invalid_or_partial_config(self):
        file = self.root / "profile.toml"
        file.write_text('model="small"')
        self.assertEqual(self.parse("--config", str(file)).model, "small")
        for value in [
            'model="large"',
            "translate_stable_prefix=1",
            "margin=-5",
            "margin=true",
            "ttl_ms=20",
            'foreground="red"',
            "font_size=nan",
            "auto_start=true",
            "[",
            'backend="windows"',
        ]:
            with self.subTest(value=value), self.assertRaises(ValueError):
                file.write_text(value)
                Settings.load(file)

    def test_failure_preserves_last_good_config(self):
        prefs = Settings()
        prefs.save(self.path)
        with (
            patch("settings.os.replace", side_effect=OSError),
            self.assertRaises(OSError),
        ):
            Settings(mode="original").save(self.path)
        self.assertEqual(Settings.load(self.path), prefs)
        self.assertEqual(list(self.path.parent.iterdir()), [self.path])
