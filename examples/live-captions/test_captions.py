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
        "words": [{"text": word, "conf": 0.95} for word in text.split()],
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

    def test_conflicting_revisions(self):
        for visible in (True, False):
            self.app.args.partials = visible
            for lang in ("en", "pt", "fr"):
                self.app.reset()
                self.app.segment(event(lang, state="partial"))
                self.app.segment(event(state="partial"))
                self.app.segment(event())
                self.worker.submit.assert_not_called()
                self.assertEqual(
                    self.overlay.display.call_args.args[1], event()["text"]
                )
                self.assertFalse(self.app.languages.pending)
        self.app.reset()
        self.app.segment(event("en", state="partial", text="OK"))
        self.app.segment(event())
        self.worker.submit.assert_called_once()
        for i in range(100):
            self.app.segment(dict(event(state="partial"), id=str(i)))
        self.assertLessEqual(len(self.app.languages.pending), 32)
        self.app.reset()
        self.assertFalse(self.app.languages.pending)

    def test_acoustic_evidence(self):
        for value in (0, 0.55, False, None, 1.5, float("nan")):
            with self.subTest(value=value):
                segment = event("en", 0.99, text="This is a possible misrecognition")
                for word in segment["words"]:
                    word["conf"] = value
                self.assertIsNone(direction(segment))
        segment = event(confidence=0.54, text="Un mensaje de prueba para el público")
        for word in segment["words"]:
            word["conf"] = 0.80
        self.assertIsNone(direction(segment))
        segment["langConf"] = 0.62
        self.assertEqual(direction(segment), "es-en")
        segment = event()
        del segment["words"][0]["conf"]
        self.app.segment(segment)
        self.overlay.display.assert_called_once()
        self.worker.submit.assert_not_called()

    def test_evidence_must_match(self):
        for broken in [
            {"spans": [None]},
            {"words": "fake transcript"},
            {"langConf": True},
            {"words": [{"text": "replaced"}] * 4},
            {"words": []},
            {"langConf": float("nan")},
            {"lang": "en", "spans": [{"lang": "es", "text": "Buenos días a todos"}]},
        ]:
            self.assertIsNone(direction(dict(event(), **broken)))
        self.app.segment(dict(event(), spans=[None]))
        self.overlay.display.assert_called_once()
        self.worker.submit.assert_not_called()

    def test_stable_prefix_and_reordered_partials(self):
        self.app.args.translate_stable_prefix = True
        first = event(state="partial", text="Esta es una prueba de voz")
        self.app.segment(dict(first, end=4.0, stable=4))
        self.worker.submit.assert_called_once()
        early = self.worker.submit.call_args.args[0]
        self.assertEqual(early["text"], "Esta es una prueba")
        self.app.segment(dict(event(state="partial"), end=3.0, stable=4))
        self.overlay.display.assert_called_once()
        self.app.segment(
            dict(
                event(state="partial", text="Esta es una prueba de voz nueva"),
                end=5.0,
                stable=5,
            )
        )
        self.worker.submit.assert_called_once()
        self.app.translated(dict(early, translation="Late reply"))
        self.assertEqual(self.overlay.display.call_count, 2)
        self.app.segment(
            dict(
                event(state="partial", text="Esta es una prueba de voz diferente"),
                end=6.0,
                stable=6,
            )
        )
        self.assertEqual(self.worker.submit.call_count, 2)
        self.app.segment(dict(event(), end=4.0))
        self.assertEqual(self.worker.submit.call_count, 3)
        self.assertEqual(self.overlay.display.call_args.args[1], "Buenos días a todos")

    def test_reconnect_history_stays_bounded(self):
        for _ in range(20):
            self.app.segment(event())
            self.app.reset()
        self.assertEqual(len(self.app.visible), 2)
        self.assertEqual(self.overlay.remove.call_count, 18)
        self.assertFalse(self.app.rows)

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
