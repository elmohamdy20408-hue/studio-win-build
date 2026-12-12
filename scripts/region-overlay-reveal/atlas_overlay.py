#!/usr/bin/env python3
"""Anatomical region overlay (Linux VM lane, free: MediaPipe + OpenCV + real muscle meshes).
Script JSON beats: {"start","end","regions":["chest","abs","biceps_R"], "label_main","label_sub"}
usage: atlas_overlay.py base.mp4 script.json out.mp4 [--audio a.wav] [--sheet sheet.jpg] [--debug]"""
import argparse, importlib.util, json, os, subprocess
import numpy as np, cv2
from PIL import Image, ImageDraw, ImageFont
HERE = os.path.dirname(os.path.abspath(__file__))
def _load(n):
    s = importlib.util.spec_from_file_location(n, os.path.join(HERE, n + ".py")); m = importlib.util.module_from_spec(s); s.loader.exec_module(m); return m
BL = os.environ.get("BLENDER", "1") == "1"
if BL:
    bs = _load("blender_sprites")
aw = _load("atlas_warp")
if BL: aw.CANON = bs.CANON; bt = _load("body_track"); ror = _load("region_overlay_reveal"); bfo = _load("body_fit_overlay")
LATIN = "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf"
MID = 265 if BL else 417
K = bs.SCALE if BL else 1.0

def split_region(r):
    if "_" in r:
        b, s = r.rsplit("_", 1)
        if s in ("L", "R") and b in aw.GROUPS: return b, s
    if r in aw.GROUPS: return r, None
    raise ValueError(f"unknown region {r}")

_scache = {}
def beat_sprite(regions, view):
    """one sprite per (regions, view): all parts rendered together (correct depth), side halves cut per region"""
    key = (tuple(regions), view)
    if key in _scache: return _scache[key]
    gm = aw.gm
    if aw._parts is None and not BL: aw._parts = gm.load()
    pieces = []
    for r in regions:
        g, side = split_region(r)
        img = bs.render(view, set(aw.GROUPS[g])) if BL else gm.render(aw._parts, view, only=set(aw.GROUPS[g]))[0]
        if side:
            keep_left = (side == "R") == (view == "front")      # person's right is image-left in the front view
            cut = img.copy()
            if keep_left: cut[:, MID:, 3] = 0
            else: cut[:, :MID, 3] = 0
            img = cut
        if g in ("arm", "forearm", "biceps", "triceps"):
            img = img.copy(); img[aw.CANON[view][15][1] + int(14*K):, :, 3] = 0          # stop at the wrist: hands are the person's own
        if g in ("arm", "upperbody"):
            img = img.copy(); y0 = aw.CANON[view][11][1]; img[:y0 - int(12*K), MID - int(125*K):MID + int(125*K), 3] = 0           # keep trapezius slope, leave the head/neck alone
        if BL and g not in ('quads','hamstrings','calf','shin','glutes'):
            img = img.copy(); img[:aw.CANON[view][11][1] + int(45*K), MID - int(80*K):MID + int(80*K), 3] = 0   # no neck
        pieces.append(img)
    out = pieces[0].copy()
    for p in pieces[1:]:
        a = p[:, :, 3:4].astype(np.float32) / 255
        out[:, :, :3] = (out[:, :, :3] * (1 - a) + p[:, :, :3] * a).astype(np.uint8)
        out[:, :, 3] = np.maximum(out[:, :, 3], p[:, :, 3])
    if BL:
        m = (out[:, :, 3] > 0).astype(np.uint8)
        n, lab, st, _ = cv2.connectedComponentsWithStats(m, connectivity=8)
        if n > 2:
            big = st[1:, cv2.CC_STAT_AREA].max()
            for i in range(1, n):
                if st[i, cv2.CC_STAT_AREA] < 0.04 * big: out[lab == i, 3] = 0
    _scache[key] = out
    return out

def label_img(main, sub, W, H, font):
    size = max(int(W * 0.036), 16)
    f1 = ImageFont.truetype(font, size); f2 = ImageFont.truetype(LATIN, int(size * 0.72))
    rtl = any("\u0600" <= c <= "\u06ff" for c in main); kw = dict(direction="rtl", language="ar") if rtl else {}
    try: w1 = f1.getlength(main, **kw)
    except Exception: w1 = f1.getlength(main); kw = {}
    sub = f"({sub.strip('()')})" if sub else ""
    w2 = f2.getlength(sub) if sub else 0; gap = size * 0.45 if sub else 0
    pad = size * 0.7; w = int(w1 + w2 + gap + pad * 2); h = int(size * 2.0)
    im = Image.new("RGBA", (w, h), (0, 0, 0, 0)); d = ImageDraw.Draw(im)
    d.rounded_rectangle((0, 0, w - 1, h - 1), int(size * 0.45), fill=(8, 8, 8, 175), outline=(255, 255, 255, 40))
    x = pad
    if sub: d.text((x, size * 0.52), sub, font=f2, fill=(235, 235, 235, 255)); x += w2 + gap
    d.text((x, size * 0.28), main, font=f1, fill=(255, 255, 255, 255), **kw)
    return np.asarray(im).astype(np.float32)

def check(script, duration=None):
    errs = []; prev = 0.0
    for i, b in enumerate(script.get("beats", [])):
        s, e = b.get("start"), b.get("end")
        if s is None or e is None or not (e > s >= 0): errs.append(f"beat {i}: needs 0 <= start < end"); continue
        if duration is not None and e > duration + 1e-6: errs.append(f"beat {i}: ends after the clip")
        if s < prev - 1e-6: errs.append(f"beat {i}: overlaps previous")
        prev = e
        try:
            for r in b.get("regions", []): split_region(r)
            if not b.get("regions"): errs.append(f"beat {i}: no regions")
        except Exception as ex: errs.append(f"beat {i}: {ex}")
    return errs

def person_alpha(mask_small, W, H):
    pa = bfo.person_alpha(mask_small, W, H)
    b = (pa > 0.5).astype(np.uint8)
    b = cv2.morphologyEx(b, cv2.MORPH_CLOSE, cv2.getStructuringElement(cv2.MORPH_ELLIPSE, (35, 35)))
    ff = b.copy(); pad = np.zeros((H + 2, W + 2), np.uint8)
    cv2.floodFill(ff, pad, (0, 0), 2)
    b[ff == 0] = 1                                   # holes inside the silhouette (dark clothing) belong to the person
    return np.maximum(pa, cv2.GaussianBlur(b.astype(np.float32), (0, 0), 1.5))

def composite(frame, lm, mask_small, regions, env, opacity=1.0):
    H, W = frame.shape[:2]
    view = aw.facing(lm)
    spr = beat_sprite(regions, view)
    # for bilateral meshes the sprite is built for 'front' framing; landmark L/R follows the same convention
    acc = aw.warp_sprite(spr, aw.CANON[view], lm, W, H, view)
    a = acc[:, :, 3] / 255.0
    a = cv2.morphologyEx(a, cv2.MORPH_CLOSE, np.ones((5, 5), np.uint8))
    a = cv2.GaussianBlur(a, (0, 0), 1.0)
    pa = person_alpha(mask_small, W, H)
    # grow the muscle to the person's real outline (<= ~14 px) so it fills the limb/torso like the body does
    core = (a > 0.5).astype(np.uint8)
    grow = cv2.dilate(core, cv2.getStructuringElement(cv2.MORPH_ELLIPSE, (29, 29))).astype(np.float32)
    prem = acc[:, :, :3] * (acc[:, :, 3:4] / 255.0)
    num = cv2.GaussianBlur(prem, (0, 0), 9); den = cv2.GaussianBlur(acc[:, :, 3] / 255.0, (0, 0), 9)[..., None]
    fillc = num / np.maximum(den, 1e-3) * 0.95
    wcore = np.clip(a[..., None] * 1.0, 0, 1)
    acc = np.dstack([acc[:, :, :3] * wcore + fillc * (1 - wcore), acc[:, :, 3]])
    a = np.maximum(a, cv2.GaussianBlur(grow, (0, 0), 2.0) * (den[:, :, 0] > 0.02))
    clo = cv2.morphologyEx((a > 0.3).astype(np.uint8), cv2.MORPH_CLOSE, cv2.getStructuringElement(cv2.MORPH_ELLIPSE, (45, 45))).astype(np.float32)
    a = np.maximum(a, cv2.GaussianBlur(clo, (0, 0), 2.0))
    a = a * pa
    keep = np.zeros((H, W), np.float32)
    for r in regions:
        g, side = split_region(r)
        if g != "forearm": keep = np.maximum(keep, cv2.GaussianBlur(cv2.erode((bfo.hand_keepout(lm, W, H, side, g) > 0.5).astype(np.uint8), cv2.getStructuringElement(cv2.MORPH_ELLIPSE, (31, 31))).astype(np.float32), (0, 0), 3))
    a = a * (1 - keep) * opacity * env
    if a.max() <= 0.003: return frame
    fr = frame.astype(np.float32)
    lum = cv2.cvtColor(frame, cv2.COLOR_RGB2GRAY).astype(np.float32) / 255.0
    ref = float((lum * a).sum() / (a.sum() + 1e-6)) + 1e-3
    low = cv2.GaussianBlur(lum, (0, 0), 8)
    shade = (1.0 + np.clip(0.5 * (lum - cv2.GaussianBlur(lum, (0, 0), 3)), -0.12, 0.12))[..., None]
    layer = np.clip(acc[:, :, :3] * shade, 0, 255)
    return np.clip(fr * (1 - a[..., None]) + layer * a[..., None] + 0.5, 0, 255).astype(np.uint8)

def render(base, script_path, out_path, audio=None, crf=18, sheet=None):
    script = json.load(open(script_path)); W, H, fps, n = ror.probe(base)
    errs = check(script, n / fps)
    if errs: raise SystemExit("script problems:\n  " + "\n  ".join(errs))
    tr = bt.track(base); font = script.get("font", ror.DEFAULT_FONT)
    fade = int(script.get("fade_frames", 8)); lfade = int(script.get("label_fade_frames", 6)); margin = float(script.get("bottom_margin", 0.2))
    beats = []
    for b in script["beats"]:
        lab = label_img(b["label_main"], b.get("label_sub", ""), W, H, font)
        beats.append(dict(b=b, f0=int(round(b["start"] * fps)), f1=min(int(round(b["end"] * fps)) - 1, n - 1), lab=lab,
                          lx=(W - lab.shape[1]) // 2, ly=int(H * (1 - margin)) - lab.shape[0]))
    dec = subprocess.Popen(["ffmpeg", "-v", "error", "-i", base, "-vsync", "passthrough", "-f", "rawvideo", "-pix_fmt", "rgb24", "-"], stdout=subprocess.PIPE)
    enc = subprocess.Popen(["ffmpeg", "-v", "error", "-y", "-f", "rawvideo", "-pix_fmt", "rgb24", "-s", f"{W}x{H}", "-r", f"{fps}", "-i", "-",
                            "-i", audio or base, "-map", "0:v", "-map", "1:a?", "-c:v", "libx264", "-crf", str(crf), "-pix_fmt", "yuv420p", "-c:a", "aac", "-shortest", out_path], stdin=subprocess.PIPE)
    i = 0; fs = W * H * 3
    while True:
        buf = dec.stdout.read(fs)
        if len(buf) < fs: break
        out = np.frombuffer(buf, np.uint8).reshape(H, W, 3); j = min(i, len(tr["lm"]) - 1)
        for x in beats:
            if not (x["f0"] <= i <= x["f1"]): continue
            env = ror.envelope(i, x["f0"], x["f1"], fade)
            out = composite(out, tr["lm"][j], tr["masks"][j], x["b"]["regions"], env, float(x["b"].get("opacity", 1.0)))
            le = ror.envelope(i, x["f0"], x["f1"], lfade)
            if le > 0:
                l = x["lab"]; lh, lw = l.shape[:2]; la = (l[:, :, 3:4] / 255.0) * le
                s2 = out[x["ly"]:x["ly"] + lh, x["lx"]:x["lx"] + lw].astype(np.float32)
                out = out.copy(); out[x["ly"]:x["ly"] + lh, x["lx"]:x["lx"] + lw] = np.clip(s2 * (1 - la) + l[:, :, :3] * la + .5, 0, 255).astype(np.uint8)
        enc.stdin.write(out.tobytes()); i += 1
    enc.stdin.close(); enc.wait(); dec.wait(); return i

if __name__ == "__main__":
    ap = argparse.ArgumentParser(); ap.add_argument("base"); ap.add_argument("script"); ap.add_argument("out"); ap.add_argument("--audio")
    a = ap.parse_args(); print("frames", render(a.base, a.script, a.out, a.audio))
