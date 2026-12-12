"""Anatomical overlay: renders real muscle meshes (BodyParts3D-derived glb) and skins them onto the tracked pose
with 2D linear-blend skinning. Linux VM lane."""
import os, importlib.util
import numpy as np, cv2
HERE = os.path.dirname(os.path.abspath(__file__))
def _load(name):
    s = importlib.util.spec_from_file_location(name, os.path.join(HERE, name + ".py"))
    m = importlib.util.module_from_spec(s); s.loader.exec_module(m); return m
gm = _load("glb_muscles")

GROUPS = {
    "chest": ["pec_major_upper", "pec_major_lower"],
    "abs": ["rectus_abdominis", "obliques", "transverse_abdominis"],
    "serratus": ["serratus_anterior"],
    "biceps": ["biceps", "brachialis"],
    "triceps": ["triceps_lateral", "triceps_long", "triceps_medial"],
    "deltoid": ["anterior_delt", "lateral_delt", "posterior_delt"],
    "forearm": ["forearm_flexors", "forearm_extensors", "brachioradialis"],
    "quads": ["rectus_femoris", "vastus_group"],
    "hamstrings": ["lateral_hamstrings", "medial_hamstrings"],
    "calf": ["gastrocnemius", "soleus"],
    "glutes": ["glute_max", "glute_med"],
    "lats": ["upper_lats", "lower_lats", "teres_major"],
    "traps": ["upper_traps", "mid_traps", "lower_traps"],
    "back_shoulder": ["posterior_delt", "rotator_cuff"],
    "shin": ["tibialis_anterior", "fibularis"],
}
GROUPS["arm"] = GROUPS["deltoid"] + GROUPS["biceps"] + GROUPS["triceps"] + GROUPS["forearm"] + ["upper_traps"]
GROUPS["upperbody"] = GROUPS["arm"] + GROUPS["chest"] + GROUPS["abs"] + GROUPS["serratus"]
GROUPS["leg"] = GROUPS["quads"] + GROUPS["calf"] + GROUPS["shin"] + ["adductors", "hip_flexors"]
WIDEN = 1.30
SIDED = {"biceps", "triceps", "deltoid", "forearm", "quads", "hamstrings", "calf", "shin", "back_shoulder"}
# canonical MediaPipe-detected landmarks on the 1000 px/m render (front view; back view mirrored by detection)
CANON = {"front": {11: (594, 293), 12: (241, 288), 13: (654, 547), 14: (182, 556), 15: (687, 794), 16: (149, 795),
                   23: (498, 821), 24: (321, 824), 25: (505, 1243), 26: (326, 1249), 27: (504, 1621), 28: (327, 1616)},
         "back": {11: (233, 282), 12: (590, 281), 13: (189, 565), 14: (648, 549), 15: (140, 816), 16: (682, 805),
                  23: (335, 790), 24: (499, 793), 25: (324, 1221), 26: (485, 1209), 27: (321, 1604), 28: (496, 1604)}}
BONES = [(11, 13), (13, 15), (12, 14), (14, 16), (23, 25), (25, 27), (24, 26), (26, 28)]
_cache = {}
_parts = None

def sprite(group, view):
    global _parts
    k = (group, view)
    if k in _cache: return _cache[k]
    if _parts is None: _parts = gm.load()
    img, _ = gm.render(_parts, view, only=set(GROUPS[group]) | {"context_tendon"} if False else set(GROUPS[group]))
    _cache[k] = img
    return img

def facing(lm):
    return "front" if lm[11, 0] > lm[12, 0] else "back"

def _sim(a0, a1, b0, b1, sp=None):
    """bone-frame map a0-a1 -> b0-b1: scale sl along the bone, sp across it (default = sl)"""
    va, vb = a1 - a0, b1 - b0
    la, lb = np.linalg.norm(va) + 1e-6, np.linalg.norm(vb) + 1e-6
    sl = float(np.clip(lb / la, 0.30, 3.0)); sp = sl if sp is None else float(sp)
    ua, ub = va / la, vb / lb
    Ra = np.array([[ua[0], -ua[1]], [ua[1], ua[0]]], np.float32)       # canonical bone frame -> world
    Rb = np.array([[ub[0], -ub[1]], [ub[1], ub[0]]], np.float32)
    M = Rb @ np.diag([sl, sp]).astype(np.float32) @ Ra.T
    t = b0 - M @ a0
    return np.hstack([M, t[:, None]]).astype(np.float32)

def transforms(canon, lm, W, H, view, minvis=0.3):
    P0 = lambda i: np.array([lm[i, 0] * W, lm[i, 1] * H], np.float32)
    mid = (P0(11) + P0(12)) / 2; hmid = (P0(23) + P0(24)) / 2
    def P(i):
        p = P0(i)
        if i in (11, 12): return mid + (p - mid) * WIDEN
        if i in (23, 24): return hmid + (p - hmid) * (1 + (WIDEN - 1) * 0.6)
        return p
    C = lambda i: np.array(canon[i], np.float32)
    sw = np.linalg.norm(P(11) - P(12)) / (np.linalg.norm(C(11) - C(12)) + 1e-6)
    sp = float(np.clip(sw, 0.5, 2.0))
    Ts, segs = [], []
    # torso: affine from 4 points
    tor = [11, 12, 23, 24]
    src = np.array([C(i) for i in tor], np.float32); dst = np.array([P(i) for i in tor], np.float32)
    A = np.hstack([src, np.ones((4, 1), np.float32)])
    sol, *_ = np.linalg.lstsq(A, dst, rcond=None)
    Ts.append(sol.T.astype(np.float32)); segs.append((( C(11) + C(12)) / 2, (C(23) + C(24)) / 2))
    Ts.append(Ts[0]); segs.append((C(11), C(12)))          # shoulder line follows torso
    Ts.append(Ts[0]); segs.append((C(23), C(24)))
    for a, b in BONES:
        if min(lm[a, 2], lm[b, 2]) < minvis:
            Ts.append(Ts[0]); segs.append((C(a), C(b))); continue
        Ts.append(_sim(C(a), C(b), P(a), P(b), sp)); segs.append((C(a), C(b)))
    return Ts, segs

def _seg_dist(pts, a, b):
    ab = b - a; t = np.clip(((pts - a) @ ab) / (ab @ ab + 1e-6), 0, 1)
    return np.linalg.norm(pts - (a + t[:, None] * ab), axis=1)

def warp_sprite(spr, canon, lm, W, H, view, cell=14, power=3.0):
    """Forward-mesh the sprite through linear blend skinning; returns RGBA frame-size float image."""
    h, w = spr.shape[:2]
    ys, xs = np.mgrid[0:h + cell:cell, 0:w + cell:cell]
    gh, gw = ys.shape
    pts = np.stack([xs.ravel(), ys.ravel()], 1).astype(np.float32)
    Ts, segs = transforms(canon, lm, W, H, view)
    D = np.stack([_seg_dist(pts, a, b) for a, b in segs], 1) + 6.0
    Wt = 1.0 / D ** power; Wt /= Wt.sum(1, keepdims=True)
    out = np.zeros_like(pts)
    for i, T in enumerate(Ts):
        out += Wt[:, i:i + 1] * (pts @ T[:, :2].T + T[:, 2])
    out4 = np.zeros((H, W, 4), np.float32)
    src_pad = np.zeros((h + cell + 2, w + cell + 2, 4), np.uint8); src_pad[:h, :w] = spr
    acc = np.zeros((H, W, 4), np.float32)
    idx = lambda r, c: r * gw + c
    for r in range(gh - 1):
        for c in range(gw - 1):
            x0, y0 = c * cell, r * cell
            if x0 >= w or y0 >= h: continue
            blk = spr[y0:y0 + cell, x0:x0 + cell, 3]
            if blk.size == 0 or blk.max() == 0: continue
            for tri in (((r, c), (r, c + 1), (r + 1, c)), ((r + 1, c + 1), (r, c + 1), (r + 1, c))):
                s = np.array([pts[idx(*q)] for q in tri], np.float32); d = np.array([out[idx(*q)] for q in tri], np.float32)
                bx0, by0 = np.floor(d.min(0)).astype(int) - 1; bx1, by1 = np.ceil(d.max(0)).astype(int) + 2
                bx0, by0 = max(bx0, 0), max(by0, 0); bx1, by1 = min(bx1, W), min(by1, H)
                if bx1 <= bx0 or by1 <= by0: continue
                M = cv2.getAffineTransform(s, d - np.array([bx0, by0], np.float32))
                patch = cv2.warpAffine(src_pad, M, (bx1 - bx0, by1 - by0), flags=cv2.INTER_LINEAR, borderMode=cv2.BORDER_CONSTANT)
                m = np.zeros((by1 - by0, bx1 - bx0), np.uint8)
                cv2.fillConvexPoly(m, np.round((d - np.array([bx0, by0], np.float32)) * 16).astype(np.int32), 1, shift=4)
                reg = acc[by0:by1, bx0:bx1]; sel = m > 0
                reg[sel] = patch[sel]
    return acc

def side_cut(canon_w, view, region_side):
    """sprite column mask for person's L/R side"""
    return None
