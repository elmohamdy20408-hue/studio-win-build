"""Procedural red muscle-fibre textures (free, original, no external art).
Each texture is RGB uint8 [h,w,3], columns across the muscle, rows along it.
Look: saturated red/pink fibres, darker red separation lines, soft highlights."""
import numpy as np, cv2

def _grid(w, h):
    v = np.linspace(-1, 1, w, dtype=np.float32)[None, :].repeat(h, 0)
    t = np.linspace(0, 1, h, dtype=np.float32)[:, None].repeat(w, 1)
    return v, t

def _noise(w, h, scale, seed):
    r = np.random.default_rng(seed)
    n = r.random((max(h // scale, 2), max(w // scale, 2))).astype(np.float32)
    return cv2.resize(n, (w, h), interpolation=cv2.INTER_CUBIC)

def _colour(phase, w, h, seed, groove=None):
    """phase: fibre coordinate (fibre lines at integers). Returns RGB."""
    n1 = _noise(w, h, 24, seed); n2 = _noise(w, h, 6, seed + 1)
    s = np.abs(np.sin(np.pi * phase + (n1 - 0.5) * 0.9))           # 0 at fibre gaps
    ridge = np.clip(s, 0, 1) ** 0.45
    ridge = 0.8 * ridge + 0.2 * (0.5 + 0.5 * n2)
    ridge = np.clip((ridge - 0.12) / 0.88, 0, 1) ** 1.3
    dark = np.array([62, 2, 10], np.float32); mid = np.array([214, 34, 46], np.float32); hi = np.array([255, 105, 112], np.float32)
    rgb = dark[None, None] * (1 - ridge[..., None]) + mid[None, None] * ridge[..., None]
    spec = np.clip((ridge - 0.78) / 0.22, 0, 1) ** 2 * (0.4 + 0.6 * n2)
    rgb = rgb * (1 - 0.45 * spec[..., None]) + hi[None, None] * 0.45 * spec[..., None]
    if groove is not None:  # 0..1 strength of dark separation (muscle heads)
        rgb = rgb * (1 - 0.7 * groove[..., None])
    return np.clip(rgb, 0, 255).astype(np.uint8)

def fusiform(w=256, h=512, seed=1, fibres=5, heads=2):
    v, t = _grid(w, h)
    env = np.clip(1 - 0.78 * np.abs(2 * t - 1) ** 3, 0.18, 1)
    phase = v / env * fibres / 2
    groove = np.zeros_like(v)
    for k in range(1, heads):
        c = -1 + 2 * k / heads
        groove = np.maximum(groove, np.exp(-((v / env - c) / 0.04) ** 2))
    return _colour(phase, w, h, seed, groove)

def converging(w=256, h=512, seed=2, fibres=6, end=0.35):
    """Fibres narrowing toward the bottom (forearm to wrist, calf)."""
    v, t = _grid(w, h)
    env = np.clip(1 - (1 - end) * t, 0.12, 1)
    phase = v / env * fibres / 2
    return _colour(phase, w, h, seed)

def fan(w=384, h=256, seed=3, fibres=14, mirrored=True):
    """Chest: fibres fan from the sternum line out to each armpit."""
    v, t = _grid(w, h)
    ang = np.zeros_like(v)
    ax = np.abs(v)
    # focus point outside the lateral edge, at upper third height
    fx, fy = 1.35, 0.30
    ang = np.arctan2(t - fy, fx - ax)
    phase = ang * fibres / (np.pi / 2) * 0.6
    groove = np.exp(-(v / 0.03) ** 2) * 1.0    # sternum line
    groove = np.maximum(groove, np.exp(-(((t - 0.78) + 0.5 * (1 - ax)) / 0.05) ** 2) * 0.5)  # lower pec border
    return _colour(phase, w, h, seed, groove)

def radial_down(w=256, h=256, seed=4, fibres=8, heads=3):
    """Deltoid: fibres fan from the top (shoulder cap) to a point below."""
    v, t = _grid(w, h)
    ang = np.arctan2(v, 1.2 - t * 1.0 + 0.3)
    phase = ang * fibres / 0.9
    groove = np.zeros_like(v)
    for k in range(1, heads):
        c = (-1 + 2 * k / heads) * 0.55
        groove = np.maximum(groove, np.exp(-((ang - c * 0.6) / 0.05) ** 2) * 0.8)
    return _colour(phase, w, h, seed, groove)

def tall_heads(w=256, h=512, seed=5, heads=3, fibres=4):
    """Quadriceps: tall parallel heads."""
    v, t = _grid(w, h)
    env = np.clip(1 - 0.35 * np.abs(2 * t - 1) ** 2, 0.4, 1)
    groove = np.zeros_like(v)
    for k in range(1, heads):
        c = -1 + 2 * k / heads
        groove = np.maximum(groove, np.exp(-((v / env - c) / 0.05) ** 2) * (0.9 - 0.3 * t))
    return _colour(v / env * fibres / 2, w, h, seed, groove)

def abs_grid(w=256, h=384, seed=6):
    v, t = _grid(w, h)
    groove = np.exp(-(v / 0.04) ** 2)
    for k in range(1, 4):
        groove = np.maximum(groove, np.exp(-((t - k / 4) / 0.025) ** 2) * (np.abs(v) < 0.95))
    return _colour(v * 4, w, h, seed, np.clip(groove, 0, 1))

def lats(w=384, h=384, seed=7):
    v, t = _grid(w, h)
    ang = np.arctan2(1 - t, np.abs(v) * 0.9 + 0.05) * np.sign(v)
    return _colour(ang * 5, w, h, seed, np.exp(-(v / 0.03) ** 2))

TEXTURES = {
    "chest": fan, "biceps": lambda: fusiform(heads=2), "triceps": lambda: fusiform(seed=11, heads=3, fibres=6),
    "forearm": converging, "calf": lambda: converging(seed=12, end=0.25, fibres=5), "deltoid": radial_down,
    "quads": tall_heads, "abs": abs_grid, "lats": lats,
}
def _sm(x, a, b):
    x = np.clip((x - a) / (b - a), 0, 1); return x * x * (3 - 2 * x)

def shape_alpha(kind, w, h):
    """Anatomical outline of each muscle (0..1), so ends and borders are muscle-shaped.
    The person's silhouette still gives the real limb edge at render time."""
    v, t = _grid(w, h); av = np.abs(v)
    ends = _sm(t, 0.0, 0.10) * _sm(1 - t, 0.0, 0.10)
    if kind == "chest":
        top = _sm(t, 0.02 + 0.18 * av ** 1.5, 0.10 + 0.18 * av ** 1.5)
        low = _sm(0.97 - 0.30 * av ** 1.5 - t, -0.04, 0.08)
        return top * low * _sm(1 - av, 0.0, 0.05)
    if kind == "deltoid":
        return _sm(t, 0.0, 0.08) * _sm(1.0 - t - 0.45 * av ** 2, 0.0, 0.12)
    if kind == "abs":
        return _sm(1 - av, 0, 0.06) * _sm(t, 0, 0.05) * _sm(1 - t, 0, 0.06)
    if kind == "lats":
        return _sm(0.95 - t - 0.55 * (1 - av) ** 1.5, 0, 0.1) * _sm(1 - av, 0, 0.06) * _sm(t, 0, 0.08)
    return ends

_cache = {}
def get_rgba(kind):
    if ("a", kind) not in _cache:
        rgb = get(kind).astype(np.float32); h, w = rgb.shape[:2]
        vv, tt = _grid(w, h)
        rgb = np.clip(rgb * (0.62 + 0.55 * np.sqrt(np.clip(1 - np.minimum(np.abs(vv), 1) ** 2, 0, 1)))[..., None], 0, 255).astype(np.uint8)
        a = (shape_alpha(kind, w, h) * 255).astype(np.uint8)
        _cache[("a", kind)] = np.dstack([rgb, a])
    return _cache[("a", kind)]

def get(kind):
    if kind not in _cache: _cache[kind] = TEXTURES[kind]()
    return _cache[kind]

if __name__ == "__main__":
    import sys
    names = list(TEXTURES)
    tiles = []
    for n in names:
        im = get(n); im = cv2.resize(im, (200, 300)); tiles.append(im)
    cv2.imwrite(sys.argv[1] if len(sys.argv) > 1 else "/tmp/tex.png", cv2.cvtColor(np.hstack(tiles), cv2.COLOR_RGB2BGR))
