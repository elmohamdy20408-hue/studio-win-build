#!/usr/bin/env python3
"""Region Overlay Reveal (Linux VM lane, free: ffmpeg + numpy + Pillow only).

A locked-off talking shot. While the speaker names a muscle, a transparent
anatomy layer fades in over one body region (soft mask, optional keyframed
motion so it follows the limb), and a two-line label (main + Latin) shows
under it. Both fade out. Pixels outside the masks and labels are not touched.

Script JSON:
{"fade_frames":10, "label_fade_frames":6, "bottom_margin":0.09,
 "font":"/usr/share/fonts/truetype/noto/NotoSansArabic-Regular.ttf",
 "beats":[{"start":1.0,"end":3.5,"overlay":"path.png"|"slug",
           "box":[x,y,w,h]  # fractions of frame, or
           "keys":[{"t":0,"box":[..]},{"t":2.5,"box":[..]}],  # t relative to beat start
           "shape":"ellipse"|"rect", "feather":4, "opacity":0.9,
           "blend":"normal"|"multiply", "crop":[x,y,w,h] (art fractions), "tint":"red", "label_main":"..", "label_sub":".."}]}
"""
import argparse, json, os, subprocess, sys
import numpy as np
from PIL import Image, ImageDraw, ImageFilter, ImageFont

HERE = os.path.dirname(os.path.abspath(__file__))
ANATOMY = os.path.normpath(os.path.join(HERE, "..", "..", "assets", "anatomy"))
SLUGS = {  # slug -> source art with a transparent or plain background
    "quads": "quadriceps-anterior.png", "pec-major": "pectoralis-major-anterior.png",
    "hams": "hamstrings-posterior.png", "glute-max": "gluteus-maximus-posterior.png",
    "biceps": "Biceps_brachii_muscle06.png", "triceps": "triceps-brachii-posterior-alpha.png",
    "forearm": "brachioradialis-anterior.png", "deltoid": "Deltoid_muscle_lateral.png",
    "lats": "Latissimus_dorsi_muscle_back.png", "calf": "Gastrocnemius_muscle_-_posterior_view.png",
}
DEFAULT_FONT = "/usr/share/fonts/truetype/noto/NotoSansArabic-Regular.ttf"
LATIN_FONT = "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf"


def probe(path):
    r = subprocess.run(["ffprobe", "-v", "error", "-select_streams", "v:0", "-count_frames", "-show_entries",
                        "stream=width,height,r_frame_rate,nb_read_frames", "-of", "json", path],
                       capture_output=True, text=True, check=True)
    s = json.loads(r.stdout)["streams"][0]
    n, d = s["r_frame_rate"].split("/")
    return int(s["width"]), int(s["height"]), int(n) / int(d), int(s["nb_read_frames"])


def resolve_overlay(name):
    if name in SLUGS:
        return os.path.join(ANATOMY, SLUGS[name])
    return name


def boxes_of(beat):
    if "keys" in beat:
        return [(k["t"], k["box"]) for k in beat["keys"]]
    return [(0.0, beat["box"])]


def check(script, duration=None, size=None):
    """Return a list of problems (empty means the script is usable)."""
    errs = []
    beats = script.get("beats") or []
    if not beats:
        errs.append("no beats")
    prev_end = 0.0
    for i, b in enumerate(beats):
        p = f"beat {i}"
        s, e = b.get("start"), b.get("end")
        if s is None or e is None or not (e > s >= 0):
            errs.append(f"{p}: needs 0 <= start < end"); continue
        if duration is not None and e > duration + 1e-6:
            errs.append(f"{p}: ends after the clip ({e} > {duration:.2f})")
        if s < prev_end - 1e-6:
            errs.append(f"{p}: overlaps the previous beat")
        prev_end = e
        if (e - s) < 0.8:
            errs.append(f"{p}: shorter than 0.8 s, too short to read")
        if not os.path.exists(resolve_overlay(b.get("overlay", ""))):
            errs.append(f"{p}: overlay not found: {b.get('overlay')}")
        if "box" not in b and "keys" not in b:
            errs.append(f"{p}: needs box or keys"); continue
        last_t = -1
        for t, bx in boxes_of(b):
            if t <= last_t:
                errs.append(f"{p}: keys must be strictly increasing in t")
            last_t = t
            if len(bx) != 4 or bx[2] <= 0 or bx[3] <= 0 or bx[0] < -0.5 or bx[1] < -0.5 or bx[0] + bx[2] > 1.5 or bx[1] + bx[3] > 1.5:
                errs.append(f"{p}: box out of range {bx}")
        if not b.get("label_main"):
            errs.append(f"{p}: label_main missing")
    return errs


def interp_box(beat, t):
    ks = boxes_of(beat)
    if t <= ks[0][0]: return list(ks[0][1])
    if t >= ks[-1][0]: return list(ks[-1][1])
    for (t0, b0), (t1, b1) in zip(ks, ks[1:]):
        if t0 <= t <= t1:
            u = (t - t0) / (t1 - t0)
            return [a + (b - a) * u for a, b in zip(b0, b1)]


def smooth(x):
    x = min(max(x, 0.0), 1.0)
    return x * x * (3 - 2 * x)


def envelope(frame, f0, f1, fade):
    """0..1 alpha for frames f0..f1 inclusive with fade-in and fade-out (frames)."""
    if frame < f0 or frame > f1: return 0.0
    fi = smooth((frame - f0 + 1) / max(fade, 1))
    fo = smooth((f1 - frame + 1) / max(fade, 1))
    return min(fi, fo)


def load_overlay(path):
    im = Image.open(path).convert("RGBA")
    a = np.array(im)
    if a[:, :, 3].min() == 255:  # no alpha: drop the plain corner colour
        bg = a[0, 0, :3].astype(float)
        dist = np.linalg.norm(a[:, :, :3].astype(float) - bg, axis=2)
        a[:, :, 3] = np.where(dist > 40, 255, 0).astype("uint8")
        im = Image.fromarray(a)
    bb = im.getbbox()
    if bb: im = im.crop(bb)
    im.thumbnail((1000, 1000), Image.Resampling.LANCZOS)
    return im


def prep_art(im, beat):
    """Optional crop (fractions of the art, to pick one limb) and red tint (reference look)."""
    c = beat.get("crop")
    if c:
        w, h = im.size
        im = im.crop((int(c[0] * w), int(c[1] * h), int((c[0] + c[2]) * w), int((c[1] + c[3]) * h)))
        bb = im.getbbox()
        if bb: im = im.crop(bb)
    if beat.get("tint") == "red":
        a = np.array(im).astype(np.float32)
        lum = (a[:, :, 0] * 0.3 + a[:, :, 1] * 0.59 + a[:, :, 2] * 0.11) / 255.0
        a[:, :, 0] = np.clip(60 + lum * 230, 0, 255)
        a[:, :, 1] = lum * 55
        a[:, :, 2] = lum * 70
        im = Image.fromarray(a.astype(np.uint8))
    return im


def make_label(main, sub, W, H, font_path):
    """RGBA label image, lower third, two lines, white text on a soft dark plate."""
    size = max(int(W * 0.045), 18)
    f1 = ImageFont.truetype(font_path, size)
    f2 = ImageFont.truetype(LATIN_FONT, int(size * 0.7))
    try:
        w1 = f1.getlength(main, direction="rtl", language="ar") if any("\u0600" <= c <= "\u06ff" for c in main) else f1.getlength(main)
    except Exception:
        w1 = f1.getlength(main)
    w2 = f2.getlength(sub) if sub else 0
    pad = int(size * 0.5)
    w = int(max(w1, w2) + pad * 2); h = int(size * 1.9 + (size * 0.8 if sub else 0) + pad * 0.5)
    img = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)
    d.rounded_rectangle((0, 0, w - 1, h - 1), int(size * 0.35), fill=(0, 0, 0, 150))
    rtl = any("\u0600" <= c <= "\u06ff" for c in main)
    kw = dict(direction="rtl", language="ar") if rtl else {}
    d.text(((w - w1) / 2, pad * 0.35), main, font=f1, fill=(255, 255, 255, 255), **kw)
    if sub: d.text(((w - w2) / 2, pad * 0.35 + size * 1.7), sub, font=f2, fill=(235, 235, 235, 255))
    return img


class Plan:
    """Everything per-beat that does not change frame to frame."""
    def __init__(self, script, W, H, fps, nframes):
        self.W, self.H, self.fps, self.n = W, H, fps, nframes
        self.fade = int(script.get("fade_frames", 10))
        self.lfade = int(script.get("label_fade_frames", 6))
        font = script.get("font", DEFAULT_FONT)
        margin = float(script.get("bottom_margin", 0.09))
        self.beats = []
        for b in script["beats"]:
            f0 = int(round(b["start"] * fps)); f1 = min(int(round(b["end"] * fps)) - 1, nframes - 1)
            lab = make_label(b["label_main"], b.get("label_sub", ""), W, H, font)
            lab_a = np.asarray(lab).astype(np.float32)
            ly = int(H * (1 - margin)) - lab.height
            lx = (W - lab.width) // 2
            self.beats.append(dict(b=b, f0=f0, f1=f1, ov=prep_art(load_overlay(resolve_overlay(b["overlay"])), b),
                                   lab=lab_a, lx=lx, ly=ly))

    def active(self, frame):
        return [x for x in self.beats if x["f0"] <= frame <= x["f1"]]


def apply_frame(frame_rgb, plan, idx):
    """Composite overlay + label for frame idx. Returns a new array; only touched boxes change."""
    act = plan.active(idx)
    if not act: return frame_rgb
    out = frame_rgb.copy(); W, H = plan.W, plan.H
    for x in act:
        b = x["b"]; t = idx / plan.fps - b["start"]
        env = envelope(idx, x["f0"], x["f1"], plan.fade)
        bx = interp_box(b, t)
        bw, bh = max(int(bx[2] * W), 2), max(int(bx[3] * H), 2)
        px, py = int(bx[0] * W), int(bx[1] * H)
        ov = x["ov"].copy(); ov.thumbnail((bw, bh), Image.Resampling.LANCZOS)
        # centre the art in the box
        ox, oy = px + (bw - ov.width) // 2, py + (bh - ov.height) // 2
        mask = Image.new("L", (bw, bh), 0); md = ImageDraw.Draw(mask)
        if b.get("shape", "ellipse") == "rect": md.rectangle((0, 0, bw - 1, bh - 1), fill=255)
        else: md.ellipse((0, 0, bw - 1, bh - 1), fill=255)
        feather = float(b.get("feather", 4))
        if feather > 0: mask = mask.filter(ImageFilter.GaussianBlur(feather))
        m = np.zeros((bh, bw), np.float32)
        art = np.zeros((bh, bw, 4), np.float32)
        ax, ay = ox - px, oy - py
        art[ay:ay + ov.height, ax:ax + ov.width] = np.asarray(ov).astype(np.float32)
        m = (np.asarray(mask).astype(np.float32) / 255.0) * (art[:, :, 3] / 255.0) * float(b.get("opacity", 0.9)) * env
        # clip to the frame
        x0, y0 = max(px, 0), max(py, 0); x1, y1 = min(px + bw, W), min(py + bh, H)
        if x1 <= x0 or y1 <= y0: continue
        sub = out[y0:y1, x0:x1].astype(np.float32)
        a = art[y0 - py:y1 - py, x0 - px:x1 - px, :3]; mm = m[y0 - py:y1 - py, x0 - px:x1 - px, None]
        if b.get("blend", "normal") == "multiply": a = sub * a / 255.0
        out[y0:y1, x0:x1] = np.clip(sub * (1 - mm) + a * mm + 0.5, 0, 255).astype(np.uint8)
        # label
        lab = x["lab"]; lenv = envelope(idx, x["f0"], x["f1"], plan.lfade)
        lh, lw = lab.shape[:2]; lx, ly = x["lx"], x["ly"]
        lx0, ly0 = max(lx, 0), max(ly, 0); lx1, ly1 = min(lx + lw, W), min(ly + lh, H)
        if lx1 > lx0 and ly1 > ly0 and lenv > 0:
            l = lab[ly0 - ly:ly1 - ly, lx0 - lx:lx1 - lx]; la = (l[:, :, 3:4] / 255.0) * lenv
            s2 = out[ly0:ly1, lx0:lx1].astype(np.float32)
            out[ly0:ly1, lx0:lx1] = np.clip(s2 * (1 - la) + l[:, :, :3] * la + 0.5, 0, 255).astype(np.uint8)
    return out


def render(base, script_path, out_path, codec="libx264", crf=18):
    script = json.load(open(script_path))
    W, H, fps, n = probe(base)
    errs = check(script, n / fps)
    if errs:
        raise SystemExit("script problems:\n  " + "\n  ".join(errs))
    plan = Plan(script, W, H, fps, n)
    dec = subprocess.Popen(["ffmpeg", "-v", "error", "-i", base, "-vsync", "passthrough", "-f", "rawvideo", "-pix_fmt", "rgb24", "-"],
                           stdout=subprocess.PIPE)
    if codec == "ffv1":
        venc = ["-c:v", "ffv1", "-pix_fmt", "rgb24"]
    else:
        venc = ["-c:v", codec, "-crf", str(crf), "-pix_fmt", "yuv420p"]
    enc = subprocess.Popen(["ffmpeg", "-v", "error", "-y", "-f", "rawvideo", "-pix_fmt", "rgb24", "-s", f"{W}x{H}",
                            "-r", f"{fps}", "-i", "-", "-i", base, "-map", "0:v", "-map", "1:a?", *venc,
                            "-c:a", "copy", "-shortest", out_path], stdin=subprocess.PIPE)
    i = 0; fs = W * H * 3
    while True:
        buf = dec.stdout.read(fs)
        if len(buf) < fs: break
        fr = np.frombuffer(buf, np.uint8).reshape(H, W, 3)
        enc.stdin.write(apply_frame(fr, plan, i).tobytes()); i += 1
    enc.stdin.close(); enc.wait(); dec.wait()
    return i


if __name__ == "__main__":
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("base"); ap.add_argument("script"); ap.add_argument("out")
    ap.add_argument("--codec", default="libx264"); ap.add_argument("--check", action="store_true")
    a = ap.parse_args()
    if a.check:
        W, H, fps, n = probe(a.base); e = check(json.load(open(a.script)), n / fps)
        print("\n".join(e) if e else "ok"); sys.exit(1 if e else 0)
    print("frames", render(a.base, a.script, a.out, a.codec))
