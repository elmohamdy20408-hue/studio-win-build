#!/usr/bin/env python3
"""Studio explainer scenes: a typed script plus a voice file become scenes
timed to the voice. Free and offline: faster-whisper (MIT) listens to the
voice only to find WHEN each typed word is said. The words on screen are always
the typed script, never the recogniser's text.

  explainer_scenes.py plan  SCRIPT.txt VOICE.wav PLAN.json [--lang ar] [--model small] [--lines VOICE.lines.json]
  explainer_scenes.py render PLAN.json VOICE.wav OUT.mp4 [--font TTF]

SCRIPT.txt: one scene per line. PLAN.json: scenes with start/end seconds, a
per-word timing list, and a confidence. If fewer than half the typed words are
found in the voice, the plan falls back to timing by text length across the
voice length and says so ("method": "proportional"); review it before use.
The plan also carries an insertKineticCaptions command of the typed words.
render draws code-made 2D stickman scenes (original art, no assets) with the
typed line as the caption, and puts the voice under them. Voices: use your own
or a stock TTS voice; never clone a real person without their consent."""
import argparse, difflib, json, math, re, subprocess, sys

def norm(w):
    w = re.sub(r"[\u064B-\u0652\u0640]", "", w)
    w = re.sub("[أإآٱ]", "ا", w).replace("ى", "ي").replace("ة", "ه")
    return re.sub(r"[^\w]", "", w.lower())

def listen(voice, lang, model):
    from faster_whisper import WhisperModel
    m = WhisperModel(model, device="cpu", compute_type="int8", cpu_threads=2)
    segs, _ = m.transcribe(voice, language=lang, word_timestamps=True, vad_filter=False,
                           condition_on_previous_text=False, beam_size=3)
    return [(norm(w.word), w.start, w.end) for s in segs for w in (s.words or []) if norm(w.word)]

def duration(voice):
    o = subprocess.run(["ffprobe", "-v", "error", "-show_entries", "format=duration", "-of", "csv=p=0", voice],
                       capture_output=True, text=True).stdout
    return float(o)

def align(lines, heard, total):
    toks = [(i, w) for i, l in enumerate(lines) for w in l.split()]
    typed = [norm(w) for _, w in toks]
    times = [None] * len(toks)
    sm = difflib.SequenceMatcher(None, typed, [h[0] for h in heard], autojunk=False)
    for a, b, n in sm.get_matching_blocks():
        for k in range(n):
            times[a + k] = (heard[b + k][1], heard[b + k][2])
    found = sum(t is not None for t in times)
    if not toks: return [], "empty", 0.0
    if found / len(toks) < 0.5:
        chars = [max(1, len(t)) for t in typed]; tot = sum(chars); acc = 0.0; out = []
        for c in chars:
            out.append((total * acc / tot, total * (acc + c) / tot)); acc += c
        return out, "proportional", found / len(toks)
    # fill gaps by interpolating between known neighbours
    idx = [i for i, t in enumerate(times) if t]
    for i in range(len(times)):
        if times[i]: continue
        lo = max([j for j in idx if j < i], default=None); hi = min([j for j in idx if j > i], default=None)
        t0 = times[lo][1] if lo is not None else 0.0
        t1 = times[hi][0] if hi is not None else total
        glo = lo if lo is not None else -1; ghi = hi if hi is not None else len(times)
        span = ghi - glo; step = (t1 - t0) / span
        pos = i - glo - 1
        times[i] = (t0 + step * pos, t0 + step * (pos + 1))
    return times, "aligned", found / len(toks)

def plan_by_lines(lines, a, total):
    """Voice made line by line (make_voice.py): each line's window is exact, so
    each line is listened to on its own and its words aligned inside it."""
    win = json.load(open(a.lines)); times = []; found = 0; n = 0
    for i, l in enumerate(lines):
        w0, w1 = win[i]["start"], win[i]["end"]
        pad0, pad1 = max(0.0, w0 - 0.15), min(total, w1 + 0.25)
        subprocess.run(["ffmpeg", "-v", "error", "-y", "-ss", str(pad0), "-to", str(pad1), "-i", a.voice, "-ar", "16000", "/tmp/_seg.wav"], check=True)
        heard = [(w, s + pad0, e + pad0) for w, s, e in listen("/tmp/_seg.wav", a.lang, a.model)]
        t, m, c = align([l], heard, w1)
        if m == "proportional":  # spread the words over the exact window by length
            chars = [max(1, len(norm(x))) for x in l.split()]; tot = sum(chars); acc = 0.0; t = []
            for ch in chars:
                t.append((w0 + (w1 - w0) * acc / tot, w0 + (w1 - w0) * (acc + ch) / tot)); acc += ch
        t = [(max(w0, x), min(w1, y)) for x, y in t]
        times += t; found += c * len(l.split()); n += len(l.split())
    return times, "aligned-per-line", found / max(1, n)

def plan(a):
    lines = [l.strip() for l in open(a.script, encoding="utf-8") if l.strip()]
    total = duration(a.voice)
    if a.lines:
        times, method, conf = plan_by_lines(lines, a, total)
    else:
        heard = listen(a.voice, a.lang, a.model)
        times, method, conf = align(lines, heard, total)
    toks = [(i, w) for i, l in enumerate(lines) for w in l.split()]
    words = [{"text": w, "start": round(times[k][0], 3), "end": round(max(times[k][1], times[k][0] + 0.05), 3)}
             for k, (_, w) in enumerate(toks)]
    scenes = []
    for i, l in enumerate(lines):
        ws = [x for k, x in enumerate(words) if toks[k][0] == i]
        scenes.append({"scene": i, "text": l, "start": ws[0]["start"], "end": ws[-1]["end"], "words": ws})
    for i in range(len(scenes) - 1):  # a scene holds until the next one begins
        scenes[i]["end"] = max(scenes[i]["end"], scenes[i + 1]["start"])
    scenes[-1]["end"] = max(scenes[-1]["end"], min(total, scenes[-1]["end"] + 0.4))
    out = {"version": 1, "voice_seconds": round(total, 3), "method": method,
           "typed_words_found_in_voice": round(conf, 3), "scenes": scenes,
           "captions": {"op": "insertKineticCaptions", "spec": {"words": words}}}
    json.dump(out, open(a.out, "w"), ensure_ascii=False, indent=1)
    print(f"{len(scenes)} scenes, {method}, {conf:.0%} of typed words found", file=sys.stderr)

def fit(path, d, line, width):
    from PIL import ImageFont
    size = 30
    while size > 12:
        f = ImageFont.truetype(path, size, layout_engine=ImageFont.Layout.RAQM)
        if d.textlength(line, font=f, direction="rtl", language="ar") <= width: return f
        size -= 2
    return f

def render(a):
    from PIL import Image, ImageDraw, ImageFont
    p = json.load(open(a.plan)); W, H, FPS = 640, 360, 15
    font = ImageFont.truetype(a.font, 30, layout_engine=ImageFont.Layout.RAQM)
    total = p["scenes"][-1]["end"] + 0.3
    pal = [(235, 244, 255), (255, 244, 230), (238, 250, 240), (250, 238, 246)]
    ff = subprocess.Popen(["ffmpeg", "-v", "error", "-y", "-f", "rawvideo", "-pix_fmt", "rgb24", "-s", f"{W}x{H}",
        "-r", str(FPS), "-i", "-", "-i", a.voice, "-c:v", "libx264", "-pix_fmt", "yuv420p", "-c:a", "aac",
        "-shortest", a.out], stdin=subprocess.PIPE)
    for f in range(int(total * FPS)):
        t = f / FPS
        sc = next((s for s in p["scenes"] if s["start"] <= t < s["end"]), p["scenes"][-1] if t >= p["scenes"][-1]["end"] else p["scenes"][0])
        k = sc["scene"]; local = t - sc["start"]
        img = Image.new("RGB", (W, H), pal[k % len(pal)]); d = ImageDraw.Draw(img)
        # stickman: step k picks the pose; a bob and arm swing run on scene time
        cx, base = 140 + 60 * min(1, local / 0.5), 250 + 4 * math.sin(local * 6)
        d.ellipse((cx - 22, base - 150, cx + 22, base - 106), outline=(30, 30, 30), width=5)
        d.line((cx, base - 106, cx, base - 40), fill=(30, 30, 30), width=5)
        sw = math.sin(local * 5) * 25
        raise_arm = (k % 3 == 0)
        d.line((cx, base - 95, cx + 45, base - (125 if raise_arm else 70) + sw), fill=(30, 30, 30), width=5)
        d.line((cx, base - 95, cx - 45, base - 70 - sw), fill=(30, 30, 30), width=5)
        d.line((cx, base - 40, cx - 25, base), fill=(30, 30, 30), width=5)
        d.line((cx, base - 40, cx + 25, base), fill=(30, 30, 30), width=5)
        d.line((60, base + 2, W - 60, base + 2), fill=(120, 120, 120), width=3)
        d.text((W - 40, 40), str(k + 1), font=font, fill=(200, 60, 60), anchor="ra")
        # the typed caption, words lighting up as they are said
        shown = [w for w in sc["words"]]
        line = " ".join(w["text"] for w in shown)
        font = fit(a.font, d, line, W - 50)
        d.text((W // 2, 310), line, font=font, fill=(150, 150, 150), anchor="mm", direction="rtl", language="ar")
        said = " ".join(w["text"] for w in shown if w["start"] <= t)
        if said:
            # words said so far, anchored to the right edge as Arabic reads
            tw = d.textlength(line, font=font, direction="rtl", language="ar")
            d.text((W // 2 + tw / 2, 310), said, font=font, fill=(20, 20, 20), anchor="rm", direction="rtl", language="ar")
        ff.stdin.write(img.tobytes())
    ff.stdin.close(); ff.wait()

if __name__ == "__main__":
    ap = argparse.ArgumentParser(); sub = ap.add_subparsers(dest="cmd", required=True)
    x = sub.add_parser("plan"); x.add_argument("script"); x.add_argument("voice"); x.add_argument("out")
    x.add_argument("--lang", default="ar"); x.add_argument("--model", default="small"); x.add_argument("--lines", default=None)
    y = sub.add_parser("render"); y.add_argument("plan"); y.add_argument("voice"); y.add_argument("out")
    y.add_argument("--font", default="/usr/share/fonts/truetype/noto/NotoSansArabic-Regular.ttf")
    a = ap.parse_args(); (plan if a.cmd == "plan" else render)(a)
