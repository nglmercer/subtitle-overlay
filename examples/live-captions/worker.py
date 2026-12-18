"""One warm CPU translator per direction, isolated from audio capture."""

import json
import sys
import time
from pathlib import Path

import ctranslate2
import sentencepiece

from models import REVISIONS, verify


class Translator:
    def __init__(self, folder: Path):
        verify(folder)
        self.revision = REVISIONS[folder.name]["revision"]
        self.prefix = {"base-es-en-int8": ">>eng<<", "base-en-es-int8": ">>spa<<"}.get(
            folder.name
        )
        self.source = sentencepiece.SentencePieceProcessor(
            model_file=str(folder / "source.spm")
        )
        self.target = sentencepiece.SentencePieceProcessor(
            model_file=str(folder / "target.spm")
        )
        self.eos = not json.loads((folder / "config.json").read_text()).get(
            "add_source_eos"
        )
        self.engine = ctranslate2.Translator(
            str(folder),
            device="cpu",
            compute_type="int8",
            inter_threads=1,
            intra_threads=2,
        )

    def translate(self, text, beam=2):
        tokens = self.source.encode(text, out_type=str)
        chunks = []
        while tokens:
            cut = min(len(tokens), 96)
            if cut < len(tokens):
                cut = next(
                    (i for i in range(cut, 48, -1) if tokens[i].startswith("▁")), cut
                )
            part, tokens = tokens[:cut], tokens[cut:]
            if self.prefix:
                part.insert(0, self.prefix)
            if self.eos:
                part.append("</s>")
            chunks.append(part)
        result = self.engine.translate_batch(
            chunks, beam_size=beam, max_decoding_length=128, no_repeat_ngram_size=3
        )
        output = []
        for item in result:
            pieces = item.hypotheses[0]
            if len(pieces) >= 128:
                raise ValueError("decoding limit")
            output.append(
                self.target.decode(
                    [p for p in pieces if p not in {"</s>", "<s>", "<pad>"}]
                ).strip()
            )
        return " ".join(output)


if __name__ == "__main__":
    translator = Translator(Path(sys.argv[1]))
    print(json.dumps({"ready": translator.revision}), flush=True)
    for line in sys.stdin.buffer:
        if len(line) > 131072:
            raise ValueError("request too large")
        request = json.loads(line)
        text = request.pop("text")
        start = time.monotonic()
        try:
            if start >= request["deadline"]:
                raise TimeoutError()
            request["translation"] = translator.translate(text)
        except (TimeoutError, ValueError, RuntimeError) as error:
            request["error"] = type(error).__name__
        request.update(
            model=translator.revision,
            latency_ms=round((time.monotonic() - start) * 1000, 2),
        )
        print(json.dumps(request), flush=True)
