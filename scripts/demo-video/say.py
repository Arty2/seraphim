#!/usr/bin/env python3
"""Speaks narration.py into $DEMO_WORK/voice/<part>_<n>.wav, 48 kHz mono.

The voice is one of Kokoro's (Apache-2.0), slowed, with room left at each | and a trace of
German in it: open vowels closed a little, word endings hard. It copies nobody's voice.
`--voice <name>` picks another; `--check` has Whisper write down what it hears beside each
line, to catch a sentence nobody would understand.
"""
import os
import re
import subprocess
import sys
from pathlib import Path

import numpy as np
import sherpa_onnx
import soundfile

from narration import NARRATION

WORK = Path(os.environ.get("DEMO_WORK", Path.home() / ".cache/seraphim-demo-video"))
MODEL = WORK / "voice-model"
VOICES = {"adam": 11, "echo": 12, "eric": 13, "fenrir": 14, "liam": 15, "michael": 16,
          "onyx": 17, "puck": 18, "daniel": 24, "fable": 25, "george": 26, "lewis": 27}
VOICE = "michael"
SPEED = .88  # 1 is the voice's own pace
THOUGHT = .6  # a | in the script, seconds
# Lighter: less chest, a little air.
EFFECTS = ("highpass=95,equalizer=f=170:t=q:w=1:g=-2.5,equalizer=f=4200:t=q:w=1:g=1.5,"
           "acompressor=threshold=-20dB:ratio=2:attack=10:release=180:makeup=1.3,"
           "aecho=0.9:0.4:23|41:0.05|0.04")


def tinted_words():
    """The script's words with their sounds tinted, as a word list the voice reads first."""
    words = set(re.findall(r"[a-z]+", " ".join(t for _, ss in NARRATION for t in ss).lower()))
    known, lines = {}, []
    for line in (MODEL / "lexicon-us-en.txt").read_text(encoding="utf-8").splitlines():
        word, *sounds = line.split(" ")
        known.setdefault(word, sounds)
    for word in sorted(words):
        # The list lacks some plurals (displays, minutes), and the voice skips what it lacks.
        sounds = known.get(word) or known.get(word.removesuffix("s"), []) + ["s"]
        if sounds == ["s"]:
            raise SystemExit(f"the voice can't say \"{word}\": use another word")
        sounds = ["ɛ" if s == "æ" else s for s in sounds]
        if len(word) > 3:
            sounds[-1] = {"z": "s", "d": "t", "v": "f"}.get(sounds[-1], sounds[-1])
        lines.append(" ".join([word, *sounds]))
    path = WORK / "lexicon-tinted.txt"
    path.write_text("\n".join(lines) + "\n", encoding="utf-8")
    return path


def speaker():
    kokoro = sherpa_onnx.OfflineTtsKokoroModelConfig(
        model=str(MODEL / "model.onnx"), voices=str(MODEL / "voices.bin"),
        tokens=str(MODEL / "tokens.txt"), data_dir=str(MODEL / "espeak-ng-data"),
        dict_dir=str(MODEL / "dict"),
        lexicon=f"{tinted_words()},{MODEL}/lexicon-us-en.txt,{MODEL}/lexicon-zh.txt")
    return sherpa_onnx.OfflineTts(sherpa_onnx.OfflineTtsConfig(
        model=sherpa_onnx.OfflineTtsModelConfig(kokoro=kokoro, num_threads=4)))


def trimmed(audio, rate):
    loud = np.where(np.abs(audio) > .012)[0]
    return audio[max(0, loud[0] - rate // 50):loud[-1] + rate // 10]


def main():
    name = sys.argv[sys.argv.index("--voice") + 1] if "--voice" in sys.argv else VOICE
    out = WORK / "voice"
    out.mkdir(exist_ok=True)
    tts = speaker()
    listen = listener() if "--check" in sys.argv else None
    total = 0
    for part, sentences in NARRATION:
        for n, text in enumerate(sentences):
            pieces = []
            for phrase in text.split("|"):
                said = tts.generate(phrase.strip(), sid=VOICES[name], speed=SPEED)
                rate = said.sample_rate
                pieces += [trimmed(np.array(said.samples), rate),
                           np.zeros(int(THOUGHT * rate), np.float32)]
            audio = np.concatenate(pieces[:-1])
            raw, path = out / "raw.wav", out / f"{part}_{n}.wav"
            soundfile.write(raw, audio / np.abs(audio).max() * .8, rate)
            subprocess.run(["ffmpeg", "-y", "-loglevel", "error", "-i", raw, "-af", EFFECTS,
                            "-ar", "48000", path], check=True)
            raw.unlink()
            secs = soundfile.info(path).duration
            total += secs
            print(f"{secs:5.2f} s  {text}" + (f"\n         {listen(path)}" if listen else ""),
                  flush=True)
    print(f"{total:.1f} s of speech")


def listener():
    d = str(WORK / "whisper/small.en-")
    ear = sherpa_onnx.OfflineRecognizer.from_whisper(
        encoder=d + "encoder.int8.onnx", decoder=d + "decoder.int8.onnx",
        tokens=d + "tokens.txt", num_threads=4)

    def hear(path):
        audio, rate = soundfile.read(path, dtype="float32")
        s = ear.create_stream()
        s.accept_waveform(rate, audio)
        ear.decode_stream(s)
        return s.result.text.strip()
    return hear


if __name__ == "__main__":
    main()
