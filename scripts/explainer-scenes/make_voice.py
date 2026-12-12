#!/usr/bin/env python3
"""Voice for explainer scenes from a typed script, with free tools only.
Each script line is spoken on its own (so each line gets its own sentence
melody), a short pause is put between lines, and the result is level-matched.
  make_voice.py SCRIPT.txt OUT.wav [--voice ar-EG-SalmaNeural] [--rate -6%] [--pitch +0Hz] [--pause 0.45]
Voice: Microsoft neural Egyptian Arabic voices through the free edge-tts
package. This is an ONLINE service: the script text is sent to it, so use it
only for text you are happy to send. It is a stock voice, no real person is
cloned. Or skip this tool and give explainer_scenes.py your own recording.
Also writes OUT.lines.json: the exact start and end of every line."""
import argparse, asyncio, json, os, subprocess, tempfile
import edge_tts
ap = argparse.ArgumentParser()
ap.add_argument("script"); ap.add_argument("out")
ap.add_argument("--voice", default="ar-EG-SalmaNeural"); ap.add_argument("--rate", default="-6%")
ap.add_argument("--pitch", default="+0Hz"); ap.add_argument("--pause", type=float, default=0.45)
a = ap.parse_args()
lines = [l.strip() for l in open(a.script, encoding="utf-8") if l.strip()]
tmp = tempfile.mkdtemp(); parts = []; timing = []; t = 0.0
async def go():
    for i, l in enumerate(lines):
        raw = f"{tmp}/l{i}.mp3"
        await edge_tts.Communicate(l, a.voice, rate=a.rate, pitch=a.pitch).save(raw)
        wav = f"{tmp}/l{i}.wav"
        subprocess.run(["ffmpeg", "-v", "error", "-y", "-i", raw, "-ar", "24000", "-ac", "1",
                        "-af", "silenceremove=start_periods=1:start_threshold=-45dB,areverse,silenceremove=start_periods=1:start_threshold=-45dB,areverse",
                        wav], check=True)
        parts.append(wav)
asyncio.run(go())
sil = f"{tmp}/sil.wav"
subprocess.run(["ffmpeg", "-v", "error", "-y", "-f", "lavfi", "-i", f"anullsrc=r=24000:cl=mono", "-t", str(a.pause), sil], check=True)
lst = f"{tmp}/list.txt"
with open(lst, "w") as f:
    for i, p in enumerate(parts):
        f.write(f"file '{p}'\n")
        if i < len(parts) - 1: f.write(f"file '{sil}'\n")
        d = float(subprocess.run(["ffprobe", "-v", "error", "-show_entries", "format=duration", "-of", "csv=p=0", p], capture_output=True, text=True).stdout)
        timing.append({"line": i, "text": lines[i], "start": round(t, 3), "end": round(t + d, 3)}); t += d + a.pause
subprocess.run(["ffmpeg", "-v", "error", "-y", "-f", "concat", "-safe", "0", "-i", lst, "-af", "loudnorm=I=-16:TP=-1.5:LRA=11", "-ar", "24000", a.out], check=True)
json.dump(timing, open(a.out.rsplit(".", 1)[0] + ".lines.json", "w"), ensure_ascii=False, indent=1)
print(f"{len(lines)} lines, {t:.2f}s")
