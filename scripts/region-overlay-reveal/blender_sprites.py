"""Sprites cut from the Blender/Cycles beauty render using the id pass (Linux VM lane)."""
import os, json, numpy as np, cv2
R = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "assets", "anatomy", "renders")
CANON = {"front": {11: (363, 201), 12: (159, 201), 13: (398, 355), 14: (126, 362), 15: (438, 503), 16: (98, 522),
                   23: (318, 466), 24: (225, 472), 25: (289, 675), 26: (257, 696), 27: (299, 880), 28: (264, 894)},
         "back": {11: (164, 196), 12: (379, 194), 13: (197, 369), 14: (411, 359), 15: (224, 516), 16: (435, 511),
                  23: (220, 481), 24: (319, 479), 25: (231, 673), 26: (283, 667), 27: (234, 890), 28: (278, 896)}}
SCALE = 0.65
_c = {}
def _ld(view):
    if view not in _c:
        b = cv2.imread(os.path.join(R, f"m_{view}_beauty.png"), cv2.IMREAD_UNCHANGED)
        i = cv2.imread(os.path.join(R, f"m_{view}_id.png"), cv2.IMREAD_UNCHANGED)
        meta = json.load(open(os.path.join(R, f"m_{view}_meta.json")))
        _c[view] = (b[:, :, [2, 1, 0, 3]], i[:, :, 2], meta["names"])   # RGBA; id in red channel (BGR read)
    return _c[view]
def render(view, only):
    b, ids, names = _ld(view)
    def enc(k):
        l = k / 255.0
        return int(round(255 * (12.92 * l if l <= 0.0031308 else 1.055 * l ** (1 / 2.4) - 0.055)))   # id colour is sRGB encoded in the PNG
    keep = [enc(k + 1) for k, n in enumerate(names) if n in only]
    m = np.isin(ids, keep)
    m = cv2.morphologyEx(m.astype(np.uint8), cv2.MORPH_CLOSE, np.ones((3, 3), np.uint8)).astype(bool)
    out = b.copy(); out[:, :, 3] = np.where(m, b[:, :, 3], 0)
    # bleed colour into transparent pixels so warping never mixes in black
    rgb = out[:, :, :3].copy(); a = (out[:, :, 3] > 0).astype(np.uint8)
    for r in (3, 9, 25):
        k = cv2.dilate(a, np.ones((2 * r + 1, 2 * r + 1), np.uint8))
        bl = cv2.blur((rgb * a[..., None]).astype(np.float32), (2 * r + 1, 2 * r + 1)) / np.maximum(cv2.blur(a.astype(np.float32), (2 * r + 1, 2 * r + 1)), 1e-3)[..., None]
        sel = (a == 0) & (k > 0); rgb[sel] = bl[sel].astype(np.uint8); a = np.maximum(a, k)
    # grade: deeper crimson, more contrast (reel B is muted crimson-brown, not pale pink)
    f = rgb.astype(np.float32) / 255
    f = np.clip(f ** 1.12 * np.array([0.93, 0.95, 1.0], np.float32), 0, 1)
    g = f.mean(2, keepdims=True); f = np.clip(g + (f - g) * 0.92, 0, 1)
    out[:, :, :3] = (f * 255).astype(np.uint8)
    return out
