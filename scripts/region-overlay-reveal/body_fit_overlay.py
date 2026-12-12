#!/usr/bin/env python3
"""Body-fit Region Overlay Reveal (Linux VM lane; free: MediaPipe pose + person mask, OpenCV, numpy).

The muscle layer is drawn ON the person: it is warped to the tracked bones of the
named region, cut to the person's silhouette (so its edge is the limb/torso outline),
shaded by the original skin lighting, and kept off the hands when they pass in front.
It fades in and out with the timed Arabic + Latin label. Nothing outside the region changes.

Script JSON: {"fade_frames":10,"label_fade_frames":6,"bottom_margin":0.09,
 "beats":[{"start":1.0,"end":3.5,"region":"chest"|"abs"|"deltoid_L"|"biceps_R"|"triceps_L"|"forearm_R"|"quads_L"|"calf_R"|"lats",
           "opacity":0.92,"label_main":"..","label_sub":".."}]}
 _L / _R is the person's own left or right side.
"""
import argparse, importlib.util, json, os, subprocess, sys
import numpy as np, cv2

HERE = os.path.dirname(os.path.abspath(__file__))
def _load(name):
    spec = importlib.util.spec_from_file_location(name, os.path.join(HERE, name + ".py"))
    m = importlib.util.module_from_spec(spec); spec.loader.exec_module(m); return m
ror = _load("region_overlay_reveal"); art = _load("muscle_art"); bt = _load("body_track")

# MediaPipe pose indices
NOSE, LS, RS, LE, RE, LW, RW, LH, RH, LK, RK, LA, RA = 0, 11, 12, 13, 14, 15, 16, 23, 24, 25, 26, 27, 28
HANDS = {"L": (15, 17, 19, 21), "R": (16, 18, 20, 22)}
LIMB = {  # name: (a, b, t0, t1, half-width / length, texture)
    "biceps": ("S", "E", 0.18, 0.95, 0.20, "biceps"),
    "triceps": ("S", "E", 0.18, 0.95, 0.20, "triceps"),
    "deltoid": ("S", "E", -0.12, 0.48, 0.24, "deltoid"),
    "forearm": ("E", "W", 0.05, 1.00, 0.20, "forearm"),
    "quads": ("H", "K", 0.08, 0.95, 0.24, "quads"),
    "calf": ("K", "A", 0.08, 0.92, 0.20, "calf"),
}
SIDE = {"L": dict(S=LS, E=LE, W=LW, H=LH, K=LK, A=LA), "R": dict(S=RS, E=RE, W=RW, H=RH, K=RK, A=RA)}


def parse_region(name):
    if name in ("chest", "abs", "lats"): return name, None
    base, side = name.rsplit("_", 1)
    if base not in LIMB or side not in ("L", "R"): raise ValueError(f"unknown region {name}")
    return base, side


def region_quad(name, lm, W, H, minvis=0.35):
    """Return (corners TL,TR,BR,BL in frame px, texture kind, confidence 0..1, side) or None."""
    base, side = parse_region(name)
    P = lambda i: np.array([lm[i, 0] * W, lm[i, 1] * H], np.float32)
    V = lambda i: float(lm[i, 2])
    if side:
        a_k, b_k, t0, t1, r, tex = LIMB[base]; idx = SIDE[side]
        ia, ib = idx[a_k], idx[b_k]
        conf = min(V(ia), V(ib))
        a, b = P(ia), P(ib); d = b - a; L = float(np.linalg.norm(d))
        if L < 8: return None
        u = d / L; n = np.array([-u[1], u[0]], np.float32)
        p0, p1 = a + d * t0, a + d * t1
        c = np.array([p0 - n * r * L, p0 + n * r * L, p1 + n * r * L, p1 - n * r * L], np.float32)
        return c, tex, conf, side
    S = (P(LS) + P(RS)) / 2; Hc = (P(LH) + P(RH)) / 2; T = Hc - S; Wv = P(LS) - P(RS)   # Wv: person's left (image right) -> right
    conf = min(V(LS), V(RS), V(LH), V(RH)) if name != "chest" else min(V(LS), V(RS))
    if name == "chest":
        c = [S - Wv * 0.50 + T * 0.07, S + Wv * 0.50 + T * 0.07, S + Wv * 0.42 + T * 0.56, S - Wv * 0.42 + T * 0.56]; tex = "chest"
    elif name == "abs":
        c = [S - Wv * 0.26 + T * 0.45, S + Wv * 0.26 + T * 0.45, S + Wv * 0.24 + T * 0.92, S - Wv * 0.24 + T * 0.92]; tex = "abs"
    else:
        c = [S - Wv * 0.62 + T * 0.10, S + Wv * 0.62 + T * 0.10, S + Wv * 0.40 + T * 0.78, S - Wv * 0.40 + T * 0.78]; tex = "lats"
    return np.array(c, np.float32), tex, conf, None


def person_alpha(mask_small, W, H):
    m = cv2.resize(mask_small, (W, H), interpolation=cv2.INTER_LINEAR).astype(np.float32) / 255.0
    m = np.clip((m - 0.45) / 0.35, 0, 1)                      # firm the edge of the soft mask
    return cv2.GaussianBlur(m, (0, 0), 1.2)


def hand_keepout(lm, W, H, side, region):
    """1 over forearms and hands that are in front of the region (other side's arm, or both for torso regions)."""
    out = np.zeros((H, W), np.uint8)
    P = lambda i: np.array([lm[i, 0] * W, lm[i, 1] * H], np.float32)
    for sd in ("L", "R"):
        if sd == side: continue
        e, w = (LE, LW) if sd == "L" else (RE, RW)
        if lm[w, 2] < 0.4: continue
        flen = float(np.linalg.norm(P(e) - P(w))) + 1
        if lm[e, 2] > 0.4:
            cv2.line(out, tuple(P(e).astype(int)), tuple(P(w).astype(int)), 255, max(int(flen * 0.24), 6))
        pts = [P(i) for i in HANDS[sd] if lm[i, 2] > 0.3]
        hr = max(int(flen * 0.20), 6)
        if len(pts) >= 3:
            cv2.fillConvexPoly(out, cv2.convexHull(np.array(pts, np.int32)), 255)
        for p in pts: cv2.circle(out, tuple(p.astype(int)), hr, 255, -1)
    return cv2.GaussianBlur(out.astype(np.float32) / 255.0, (0, 0), 2.5)


def composite_region(frame, lm, mask_small, name, env, opacity=0.92):
    H, W = frame.shape[:2]
    q = region_quad(name, lm, W, H)
    if q is None or env <= 0: return frame, None
    corners, tex, conf, side = q
    if conf < 0.3: return frame, None
    t = art.get_rgba(tex); th, tw = t.shape[:2]
    Hm = cv2.getPerspectiveTransform(np.array([[0, 0], [tw, 0], [tw, th], [0, th]], np.float32), corners)
    wr = cv2.warpPerspective(t, Hm, (W, H), flags=cv2.INTER_LINEAR, borderMode=cv2.BORDER_CONSTANT).astype(np.float32)
    warped = wr[:, :, :3]; shape_a = cv2.GaussianBlur(wr[:, :, 3] / 255.0, (0, 0), 1.5)
    poly = np.zeros((H, W), np.float32); cv2.fillConvexPoly(poly, corners.astype(np.int32), 1.0)
    poly = cv2.GaussianBlur(poly, (0, 0), 3) * shape_a
    a = person_alpha(mask_small, W, H) * poly
    if not name.startswith("forearm"):
        a = a * (1 - hand_keepout(lm, W, H, side, name))
    a = a * opacity * env * min(1.0, (conf - 0.3) / 0.3)
    if a.max() <= 0.003: return frame, corners
    fr = frame.astype(np.float32)
    lum = cv2.cvtColor(frame, cv2.COLOR_RGB2GRAY).astype(np.float32) / 255.0
    ref = float((lum * a).sum() / (a.sum() + 1e-6)) + 1e-3
    low = cv2.GaussianBlur(lum, (0, 0), 6)
    shade = np.clip(0.62 + 0.38 * (low / ref) + 1.6 * (lum - low), 0.45, 1.3)[..., None]   # skin shading + fine folds
    layer = np.clip(warped * shade, 0, 255)
    out = fr * (1 - a[..., None]) + layer * a[..., None]
    return np.clip(out + 0.5, 0, 255).astype(np.uint8), corners


class Plan:
    def __init__(self, script, W, H, fps, n):
        self.W, self.H, self.fps, self.n = W, H, fps, n
        self.fade = int(script.get("fade_frames", 10)); self.lfade = int(script.get("label_fade_frames", 6))
        font = script.get("font", ror.DEFAULT_FONT); margin = float(script.get("bottom_margin", 0.09))
        self.beats = []
        for b in script["beats"]:
            lab = ror.make_label(b["label_main"], b.get("label_sub", ""), W, H, font)
            self.beats.append(dict(b=b, f0=int(round(b["start"] * fps)), f1=min(int(round(b["end"] * fps)) - 1, n - 1),
                                   lab=np.asarray(lab).astype(np.float32), lx=(W - lab.width) // 2,
                                   ly=int(H * (1 - margin)) - lab.height))


def check(script, duration=None):
    errs = []; prev = 0.0
    if not script.get("beats"): errs.append("no beats")
    for i, b in enumerate(script.get("beats", [])):
        p = f"beat {i}"
        s, e = b.get("start"), b.get("end")
        if s is None or e is None or not (e > s >= 0): errs.append(f"{p}: needs 0 <= start < end"); continue
        if duration is not None and e > duration + 1e-6: errs.append(f"{p}: ends after the clip")
        if s < prev - 1e-6: errs.append(f"{p}: overlaps the previous beat")
        prev = e
        if e - s < 0.8: errs.append(f"{p}: shorter than 0.8 s")
        try: parse_region(b.get("region", ""))
        except Exception: errs.append(f"{p}: unknown region {b.get('region')!r}")
        if not b.get("label_main"): errs.append(f"{p}: label_main missing")
    return errs


def apply_frame(frame, plan, idx, lm, mask_small, debug=False):
    out = frame
    for x in plan.beats:
        if not (x["f0"] <= idx <= x["f1"]): continue
        b = x["b"]
        env = ror.envelope(idx, x["f0"], x["f1"], plan.fade)
        out, corners = composite_region(out, lm, mask_small, b["region"], env, float(b.get("opacity", 0.92)))
        if debug and corners is not None: cv2.polylines(out, [corners.astype(np.int32)], True, (0, 255, 0), 2)
        lab = x["lab"]; lenv = ror.envelope(idx, x["f0"], x["f1"], plan.lfade)
        lh, lw = lab.shape[:2]; lx, ly = x["lx"], x["ly"]
        if lenv > 0:
            l = lab; la = (l[:, :, 3:4] / 255.0) * lenv
            s2 = out[ly:ly + lh, lx:lx + lw].astype(np.float32)
            out = out.copy(); out[ly:ly + lh, lx:lx + lw] = np.clip(s2 * (1 - la) + l[:, :, :3] * la + 0.5, 0, 255).astype(np.uint8)
    return out


def render(base, script_path, out_path, audio=None, codec="libx264", crf=18, debug=False):
    script = json.load(open(script_path))
    W, H, fps, n = ror.probe(base)
    errs = check(script, n / fps)
    if errs: raise SystemExit("script problems:\n  " + "\n  ".join(errs))
    tr = bt.track(base)
    plan = Plan(script, W, H, fps, n)
    dec = subprocess.Popen(["ffmpeg", "-v", "error", "-i", base, "-vsync", "passthrough", "-f", "rawvideo", "-pix_fmt", "rgb24", "-"], stdout=subprocess.PIPE)
    venc = ["-c:v", "ffv1", "-pix_fmt", "rgb24"] if codec == "ffv1" else ["-c:v", codec, "-crf", str(crf), "-pix_fmt", "yuv420p"]
    ain = ["-i", audio or base]
    enc = subprocess.Popen(["ffmpeg", "-v", "error", "-y", "-f", "rawvideo", "-pix_fmt", "rgb24", "-s", f"{W}x{H}", "-r", f"{fps}", "-i", "-",
                            *ain, "-map", "0:v", "-map", "1:a?", *venc, "-c:a", "aac", "-shortest", out_path], stdin=subprocess.PIPE)
    i = 0; fs = W * H * 3
    while True:
        buf = dec.stdout.read(fs)
        if len(buf) < fs: break
        fr = np.frombuffer(buf, np.uint8).reshape(H, W, 3)
        j = min(i, len(tr["lm"]) - 1)
        enc.stdin.write(apply_frame(fr, plan, i, tr["lm"][j], tr["masks"][j], debug).tobytes()); i += 1
    enc.stdin.close(); enc.wait(); dec.wait()
    return i


if __name__ == "__main__":
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("base"); ap.add_argument("script"); ap.add_argument("out")
    ap.add_argument("--audio"); ap.add_argument("--codec", default="libx264"); ap.add_argument("--debug", action="store_true")
    a = ap.parse_args()
    print("frames", render(a.base, a.script, a.out, a.audio, a.codec, debug=a.debug))
