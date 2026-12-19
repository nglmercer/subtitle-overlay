"""Build a deterministic synthetic ES / EN / FR test WAV. No recording device."""

import os
import subprocess as sp
import tempfile
import wave
from pathlib import Path

target = Path("target")
target.mkdir(exist_ok=True)
prefix = target.resolve() / "desktop/usr"
env = os.environ.copy()
if (prefix / "bin/espeak-ng").exists():
    env["PATH"] = str(prefix / "bin") + ":" + env["PATH"]
    env["LD_LIBRARY_PATH"] = str(prefix / "lib") + ":" + env.get("LD_LIBRARY_PATH", "")
    env["ESPEAK_DATA_PATH"] = str(prefix / "share")
phrases = [
    (
        "es",
        "Buenos días a todos, hoy estamos hablando en español y queremos probar los subtítulos.",
    ),
    (
        "en-us",
        "Good morning everyone, today we are speaking English and testing the subtitles.",
    ),
    (
        "fr-fr",
        "Bonjour à tous, aujourd'hui nous parlons français et nous allons tester les sous titres.",
    ),
]


def synthesize(voice, text, directory):
    clip = Path(directory) / (voice + ".wav")
    sp.run(
        ["espeak-ng", "-v", voice, "-s", "155", "-w", clip, text],
        env=env,
        check=True,
    )
    audio = sp.check_output(
        [
            "ffmpeg",
            "-nostdin",
            "-v",
            "error",
            "-i",
            clip,
            "-ar",
            "16000",
            "-ac",
            "1",
            "-f",
            "s16le",
            "pipe:1",
        ]
    )
    return audio


if __name__ == "__main__":
    with (
        tempfile.TemporaryDirectory() as directory,
        wave.open(str(target / "fixture.wav"), "wb") as output,
    ):
        output.setnchannels(1)
        output.setsampwidth(2)
        output.setframerate(16000)
        for index, (voice, text) in enumerate(phrases):
            audio = synthesize(voice, text, directory)
            if index:
                output.writeframes(bytes(48000))
            output.writeframes(audio)
    print(target / "fixture.wav")
