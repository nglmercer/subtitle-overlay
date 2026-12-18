import unittest
from types import SimpleNamespace
from unittest.mock import Mock, patch

from captions import Captions, direction


def event(lang="es", confidence=0.62, state="final", text="Buenos días a todos"):
    return {
        "id": "mic-1",
        "source": "mic",
        "state": state,
        "lang": lang,
        "langConf": confidence,
        "words": text.split(),
        "text": text,
        "spans": [{"lang": lang, "text": text}],
    }


class Routing(unittest.TestCase):
    def test_languages(self):
        self.assertEqual(direction(event()), "es-en")
        self.assertEqual(direction(event("en")), "en-es")
        for other in [
            "bg",
            "hr",
            "cs",
            "da",
            "nl",
            "et",
            "fi",
            "fr",
            "de",
            "el",
            "hu",
            "it",
            "lv",
            "lt",
            "mt",
            "pl",
            "pt",
            "ro",
            "sk",
            "sl",
            "sv",
            "ru",
            "uk",
            "und",
        ]:
            self.assertIsNone(direction(event(other, 0.99)))
        self.assertIsNone(direction(event("es", 0.5)))
        self.assertIsNone(direction(event("en", 0.54, text="One two three four five")))
        self.assertIsNone(direction(event(text="OK")))
        mixed = event()
        mixed["spans"].append({"lang": "fr", "text": "bonjour"})
        self.assertIsNone(direction(mixed))

    def setUp(self):
        self.overlay = Mock()
        args = SimpleNamespace(
            mode="original",
            source="mic",
            ttl_ms=5000,
            partials=True,
            metrics=False,
            translate_stable_prefix=False,
        )
        self.app = Captions(args, self.overlay)
        self.app.multilingual = True
        args.mode = "bilingual"
        self.worker = Mock()
        self.app.workers["es-en"] = self.worker

    def test_partial_final_and_reconnect(self):
        self.app.segment(event(state="partial"))
        self.worker.submit.assert_not_called()
        self.app.segment(event())
        self.app.segment(event())
        self.app.segment(event(state="partial"))
        self.worker.submit.assert_called_once()
        reply = dict(
            self.worker.submit.call_args.args[0], translation="Good morning everyone"
        )
        self.app.translated(reply)
        self.assertEqual(self.overlay.display.call_count, 3)
        self.assertEqual(
            self.overlay.display.call_args.args[1],
            "Buenos días a todos\nGood morning everyone",
        )
        self.app.reset()
        self.app.segment(event())
        self.app.translated(reply)
        self.assertEqual(self.overlay.display.call_count, 4)

    def test_expiry_and_restricted_engine(self):
        self.app.segment(event())
        reply = dict(self.worker.submit.call_args.args[0], translation="Too late")
        with patch("captions.time.monotonic", return_value=reply["deadline"] + 1):
            self.app.translated(reply)
        self.overlay.display.assert_called_once()
        self.app.reset()
        self.app.multilingual = False
        self.app.segment(event())
        self.worker.submit.assert_called_once()


if __name__ == "__main__":
    unittest.main()
