#!/usr/bin/env python3
"""Studio animal-comedy template: five beats, no dialogue, loopable.
Beats: 1 setting, 2 a prop with a job, 3 the problem (recurring character
marker on screen), 4 a visible reaction hold, 5 a quick payoff; then an SFX
pass. The idea is from a study of short animal-comedy videos; the characters,
shapes and sounds here are original and drawn or synthesised by code.

  animal_comedy.py check  TEMPLATE.json
  animal_comedy.py render TEMPLATE.json OUT.mp4 [--fps 20]

check refuses a template that is not exactly the five beats in order, has
dialogue or on-screen text, is outside 6 to 12 seconds, has an SFX cue outside
its beat, or does not loop. render draws the cat and the toaster, writes the
SFX track (click, rattle, silence on the reaction, pop) and muxes it."""
import argparse, json, math, subprocess, sys
BEATS = ["setting", "prop", "problem", "reaction", "payoff"]
CUES = {"click", "rattle", "silence", "pop", "boing", "whoosh"}

def check(t):
    errs = []
    b = t.get("beats", [])
    if [x.get("id") for x in b] != BEATS: errs.append(f"beats must be exactly {BEATS} in order")
    total = sum(x.get("seconds", 0) for x in b)
    r = t.get("rules", {})
    if r.get("dialogue"): errs.append("no dialogue allowed")
    if r.get("text_on_screen"): errs.append("no on-screen text allowed")
    if not (r.get("min_seconds", 6) <= total <= r.get("max_seconds", 12)): errs.append(f"length {total}s outside {r.get('min_seconds',6)}-{r.get('max_seconds',12)}s")
    if not t.get("loop"): errs.append("must loop")
    if not t.get("prop", {}).get("job"): errs.append("the prop needs a job")
    if not t.get("marker", {}).get("name"): errs.append("a recurring character marker is required")
    secs = {x["id"]: x["seconds"] for x in b if "id" in x}
    for s in t.get("sfx", []):
        if s.get("cue") not in CUES: errs.append(f"unknown cue {s.get('cue')}")
        if s.get("beat") not in secs or s.get("at", 0) < 0 or s.get("at", 0) > secs.get(s.get("beat"), 0): errs.append(f"sfx outside its beat: {s}")
    if "reaction" in secs and not any(s["beat"] == "reaction" and s["cue"] == "silence" for s in t.get("sfx", [])):
        errs.append("the reaction hold must be silent")
    return errs, total

def sfx(t, out):
    starts = {}; acc = 0.0
    for x in t["beats"]: starts[x["id"]] = acc; acc += x["seconds"]
    parts = []
    for s in t["sfx"]:
        at = starts[s["beat"]] + s["at"]; ms = int(at * 1000)
        if s["cue"] == "click": src = "sine=f=1800:d=0.04"
        elif s["cue"] == "rattle": src = f"anoisesrc=d={s.get('seconds',1):.2f}:c=brown:a=0.5,tremolo=f=18:d=0.9,highpass=f=300"
        elif s["cue"] == "pop": src = "sine=f=500:d=0.12,afade=t=out:st=0.03:d=0.09"
        elif s["cue"] == "boing": src = "sine=f=300:d=0.4,vibrato=f=12:d=0.8"
        elif s["cue"] == "whoosh": src = "anoisesrc=d=0.4:c=pink:a=0.4,afade=t=in:d=0.2,afade=t=out:st=0.2:d=0.2"
        else: continue
        parts.append((src, ms))
    cmd = ["ffmpeg", "-v", "error", "-y"]
    for src, _ in parts: cmd += ["-f", "lavfi", "-i", src]
    cmd += ["-f", "lavfi", "-t", str(acc), "-i", "anullsrc=r=44100:cl=mono"]
    fl = "".join(f"[{i}:a]aformat=sample_rates=44100:channel_layouts=mono,adelay={ms}[a{i}];" for i, (_, ms) in enumerate(parts))
    fl += "".join(f"[a{i}]" for i in range(len(parts))) + f"[{len(parts)}:a]amix=inputs={len(parts)+1}:duration=longest,volume={len(parts)+1}[o]"
    cmd += ["-filter_complex", fl, "-map", "[o]", "-t", str(acc), out]
    subprocess.run(cmd, check=True)

def render(t, out, fps):
    from PIL import Image, ImageDraw
    W, H = 360, 640
    beats = t["beats"]; starts = {}; acc = 0.0
    for x in beats: starts[x["id"]] = acc; acc += x["seconds"]
    total = acc; sfx(t, "/tmp/_cue.wav")
    ff = subprocess.Popen(["ffmpeg", "-v", "error", "-y", "-f", "rawvideo", "-pix_fmt", "rgb24", "-s", f"{W}x{H}", "-r", str(fps),
        "-i", "-", "-i", "/tmp/_cue.wav", "-c:v", "libx264", "-pix_fmt", "yuv420p", "-c:a", "aac", "-shortest", out], stdin=subprocess.PIPE)
    ORANGE, DARK, SCARF = (235, 150, 70), (50, 40, 40), (200, 30, 40)
    for f in range(int(total * fps)):
        tt = f / fps
        beat = next(x["id"] for x in beats if starts[x["id"]] <= tt < starts[x["id"]] + x["seconds"]) if tt < total else "payoff"
        lt = tt - starts[beat]
        img = Image.new("RGB", (W, H), (250, 238, 214)); d = ImageDraw.Draw(img)
        d.rectangle((0, 420, W, H), fill=(180, 130, 90)); d.rectangle((0, 400, W, 430), fill=(120, 85, 60))   # counter
        d.rectangle((40, 80, 160, 220), fill=(190, 225, 245), outline=DARK, width=4)                         # window
        # toaster
        shake = 0
        if beat == "problem": shake = 4 * math.sin(lt * 40)
        d.rounded_rectangle((200 + shake, 330, 330 + shake, 410), 14, fill=(190, 190, 200), outline=DARK, width=4)
        d.rectangle((225 + shake, 322, 305 + shake, 334), fill=DARK)
        toast_y = 322
        if beat == "prop" and lt > 0.3: toast_y = 322 - 6 * min(1, (lt - 0.3) / 0.3)
        if beat in ("problem", "reaction"): toast_y = 300
        if beat in ("prop", "problem", "reaction"):
            d.rectangle((228 + shake, toast_y - 28, 302 + shake, toast_y + 4), fill=(222, 180, 110), outline=DARK, width=3)
        # cat (original shapes): body, head, ears, eyes, marker scarf
        cx, cy = 120, 360
        lean = 18 * min(1, lt / 1.0) if beat == "problem" else (18 if beat == "reaction" else 0)
        cx += lean
        d.ellipse((cx - 55, cy - 20, cx + 55, cy + 70), fill=ORANGE, outline=DARK, width=4)
        hy = cy - 60
        d.polygon([(cx - 45, hy - 10), (cx - 35, hy - 55), (cx - 10, hy - 30)], fill=ORANGE, outline=DARK)
        d.polygon([(cx + 45, hy - 10), (cx + 35, hy - 55), (cx + 10, hy - 30)], fill=ORANGE, outline=DARK)
        d.ellipse((cx - 48, hy - 40, cx + 48, hy + 40), fill=ORANGE, outline=DARK, width=4)
        er = 6 if beat != "reaction" else 13                       # the reaction: eyes held wide
        for ex in (-18, 18):
            d.ellipse((cx + ex - er, hy - er, cx + ex + er, hy + er), fill=(255, 255, 255), outline=DARK, width=3)
            d.ellipse((cx + ex - 3, hy - 3, cx + ex + 3, hy + 3), fill=DARK)
        d.polygon([(cx - 5, hy + 12), (cx + 5, hy + 12), (cx, hy + 18)], fill=(220, 90, 110))
        d.rectangle((cx - 44, cy - 24, cx + 44, cy - 8), fill=SCARF, outline=DARK, width=2)                  # marker
        d.rectangle((cx + 20, cy - 8, cx + 34, cy + 24), fill=SCARF, outline=DARK, width=2)
        if beat == "payoff":
            if lt > 0.1:
                k = min(1, (lt - 0.1) / 0.25)
                d.rectangle((cx - 36, hy - 66 - (1 - k) * 120, cx + 36, hy - 42 - (1 - k) * 120), fill=(222, 180, 110), outline=DARK, width=3)
        ff.stdin.write(img.tobytes())
    ff.stdin.close(); ff.wait()

if __name__ == "__main__":
    ap = argparse.ArgumentParser(); sub = ap.add_subparsers(dest="cmd", required=True)
    c = sub.add_parser("check"); c.add_argument("t")
    r = sub.add_parser("render"); r.add_argument("t"); r.add_argument("out"); r.add_argument("--fps", type=int, default=20)
    a = ap.parse_args(); t = json.load(open(a.t)); e, tot = check(t)
    if e:
        print("\n".join("ERROR: " + x for x in e), file=sys.stderr); sys.exit(1)
    print(f"template ok, {tot}s, loops")
    if a.cmd == "render": render(t, a.out, a.fps)
