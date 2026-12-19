"""Blind, paired translation check with original sample text and no live audio."""

import argparse
import random
import sys
from collections import Counter
from pathlib import Path

sys.path.insert(0, "examples/live-captions")
from worker import Translator

from models import DEFAULT_ROOT

PHRASES = {
    "es-en": [
        "Si se corta el audio, avísame por el chat.",
        "La reunión se adelantó media hora.",
        "No cierres la ventana hasta que termine la descarga.",
        "Me quedé sin batería a mitad de la llamada.",
    ],
    "en-es": [
        "I didn't catch the last part. Could you repeat it?",
        "Let's get back to the main screen.",
        "I was about to leave when you called.",
        "Please turn down the music a little.",
    ],
}


def review(root, seed, votes):
    rng = random.Random(seed)
    decisions = Counter()
    index = 0
    for direction, lines in PHRASES.items():
        candidates = {}
        for size in ("tiny", "small"):
            engine = Translator(root / "ctranslate2" / f"{size}-{direction}-int8")
            candidates[size] = [engine.translate(line) for line in lines]
            del engine
        order = list(candidates)
        for i, line in enumerate(lines):
            index += 1
            rng.shuffle(order)
            first, second = (candidates[name][i] for name in order)
            print(f"{index}. {line}\nA. {first}\nB. {second}")
            if votes:
                vote = votes[index - 1]
                if vote != "-":
                    decisions[
                        direction,
                        {"A": order[0], "B": order[1], "=": "tie", "X": "neither"}[
                            vote
                        ],
                    ] += 1
    if votes:
        print("Human ratings", dict(decisions))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--models", type=Path, default=DEFAULT_ROOT)
    parser.add_argument("--seed", type=int, default=17)
    parser.add_argument(
        "--votes",
        help="A or B for the more faithful and natural caption, = for both acceptable, X for neither, - to skip",
    )
    args = parser.parse_args()
    if args.votes is not None and (
        len(args.votes) != sum(map(len, PHRASES.values()))
        or set(args.votes) - set("AB=X-")
    ):
        parser.error("expected one A, B, =, X or - per sample")
    review(args.models, args.seed, args.votes)
