#!/usr/bin/env python3
"""Local speech-to-text for Studio auto captions. Free and offline after the
first model download: faster-whisper (MIT) running Whisper (MIT) on the CPU.
Nothing is uploaded. Usage:
  pip install --user faster-whisper
  transcribe.py AUDIO_OR_VIDEO OUT.json [--lang ar] [--model small]
Writes an InsertKineticCaptions command (words with start/end seconds) that
Studio applies as-is. Spoken-word accuracy depends on the audio: clean
speech is good, music and heavy dialect are not. Always review the text
before using it. No VAD, so quiet speech after music is not skipped."""
import json, sys, argparse
from faster_whisper import WhisperModel

ap = argparse.ArgumentParser()
ap.add_argument("audio"); ap.add_argument("out")
ap.add_argument("--lang", default=None); ap.add_argument("--model", default="small")
a = ap.parse_args()
m = WhisperModel(a.model, device="cpu", compute_type="int8", cpu_threads=2)
segs, info = m.transcribe(a.audio, language=a.lang, word_timestamps=True,
                          vad_filter=False, condition_on_previous_text=False, beam_size=3)
words = []
for s in segs:
    for w in (s.words or []):
        t = w.word.strip()
        if t and w.end > w.start:
            words.append({"text": t, "start": round(w.start, 3), "end": round(w.end, 3)})
cmd = {"op": "insertKineticCaptions", "spec": {"words": words}}
json.dump(cmd, open(a.out, "w"), ensure_ascii=False, indent=1)
# Pause cutter: same words as bare spans. Fill clipIds with the take's clips.
pc = {"op": "cutPauses", "spec": {"clipIds": [], "words": [{"start": w["start"], "end": w["end"]} for w in words]}}
json.dump(pc, open(a.out.replace(".json", ".pauses.json"), "w"), indent=1)
print(f"{len(words)} words, language {info.language}", file=sys.stderr)
