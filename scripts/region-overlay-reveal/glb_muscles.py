"""Load the free Studio muscle model (assets/anatomy/rectus-source/muscles.glb: Z-Anatomy / BodyParts3D
derived, CC BY-SA 4.0) and render it as an atlas-style RGBA image (painter's algorithm, numpy+OpenCV)."""
import json, os, struct
import numpy as np, cv2

GLB = os.path.normpath(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "assets", "anatomy", "rectus-source", "muscles.glb"))

def load(path=GLB):
    b = open(path, "rb").read(); n = struct.unpack_from("<I", b, 12)[0]; j = json.loads(b[20:20 + n]); o = 20 + n
    size, kind = struct.unpack_from("<II", b, o); data = b[o + 8:o + 8 + size]
    def arr(i):
        a = j["accessors"][i]; v = j["bufferViews"][a["bufferView"]]
        typ = {5126: "<f4", 5125: "<u4", 5123: "<u2", 5121: "u1"}[a["componentType"]]
        k = {"VEC3": 3, "VEC4": 4, "SCALAR": 1, "VEC2": 2}[a["type"]]
        return np.frombuffer(data, dtype=typ, count=a["count"] * k, offset=v.get("byteOffset", 0) + a.get("byteOffset", 0)).reshape(-1, k) if k > 1 else np.frombuffer(data, dtype=typ, count=a["count"], offset=v.get("byteOffset", 0) + a.get("byteOffset", 0))
    parts = {}
    for node in j["nodes"]:
        if "mesh" not in node: continue
        tris, norms, ao = [], [], []
        for prim in j["meshes"][node["mesh"]]["primitives"]:
            v = arr(prim["attributes"]["POSITION"]).astype(np.float32); f = arr(prim["indices"]).astype(np.int64).reshape(-1, 3)
            nm = arr(prim["attributes"]["NORMAL"]).astype(np.float32)
            tris.append(v[f]); norms.append(nm[f])
            ao.append(arr(prim["attributes"]["COLOR_0"])[f][:, :, :3].mean(2).astype(np.float32) / (65535. if "COLOR_0" in prim["attributes"] else 1) if "COLOR_0" in prim["attributes"] else np.ones(f.shape, np.float32))
        parts[node["name"]] = (np.concatenate(tris), np.concatenate(norms), np.concatenate(ao))
    return parts

if __name__ == "__main__":
    p = load()
    allv = np.concatenate([t.reshape(-1, 3) for t, _, _ in p.values()])
    print("parts", len(p), "tris", sum(len(t) for t, _, _ in p.values()), "min", allv.min(0), "max", allv.max(0))
    for k, (t, _, _) in p.items(): print(k, len(t), t.reshape(-1, 3).min(0).round(2), t.reshape(-1, 3).max(0).round(2))


MUSCLE_PARTS = None
SKIP = {"body_context", "context_skin", "context_bone", "breathing", "hip_rotators"}
CREAM = np.array([232, 212, 190], np.float32)


def _lic(angfield_c, angfield_s, noise, L=14):
    """line-integral-convolve noise along a (doubled-angle) direction field."""
    Hh, Ww = noise.shape
    th = 0.5 * np.arctan2(angfield_s, angfield_c)
    dx, dy = np.cos(th).astype(np.float32), np.sin(th).astype(np.float32)
    gx, gy = np.meshgrid(np.arange(Ww, dtype=np.float32), np.arange(Hh, dtype=np.float32))
    acc = noise.copy(); n = 1
    for sign in (1, -1):
        px, py = gx.copy(), gy.copy()
        for _ in range(L):
            vx = cv2.remap(dx, px, py, cv2.INTER_LINEAR, borderMode=cv2.BORDER_REPLICATE)
            vy = cv2.remap(dy, px, py, cv2.INTER_LINEAR, borderMode=cv2.BORDER_REPLICATE)
            if sign == 1 and _ == 0: pass
            px = px + sign * vx; py = py + sign * vy
            acc += cv2.remap(noise, px, py, cv2.INTER_LINEAR, borderMode=cv2.BORDER_REPLICATE); n += 1
    return acc / n


def render(parts=None, view="front", scale=1000, margin=0.06, seed=7, only=None, tendon=True):
    """Atlas-style render of selected muscle meshes: fibre-following texture, volumetric shading, cream tendon,
    dark separations. Returns (rgba uint8, to_px)."""
    P = parts or load()
    names = [k for k in P if (only is None and k not in SKIP) or (only is not None and k in only)]
    allv = np.concatenate([P[k][0].reshape(-1, 3) for k in P if k not in SKIP | {"context_tendon"}])
    x0, x1 = float(allv[:, 0].min()) - margin, float(allv[:, 0].max()) + margin
    y0, y1 = float(allv[:, 1].min()) - margin, float(allv[:, 1].max()) + margin
    Wp, Hp = int((x1 - x0) * scale), int((y1 - y0) * scale)
    sgn = 1.0 if view == "front" else -1.0
    def to_px(x, y): return ((sgn * x - (x0 if sgn > 0 else -x1)) * scale, (y1 - y) * scale)
    rng = np.random.default_rng(seed)
    light = np.array([-0.35, 0.5, 0.80], np.float32); light /= np.linalg.norm(light)
    hlf = light + np.array([0, 0, 1.0], np.float32); hlf /= np.linalg.norm(hlf)
    T, D, NID, COL, DIR, SPEC = [], [], [], [], [], []
    ids = list(names) + (["context_tendon"] if tendon and "context_tendon" in P and "context_tendon" not in names else [])
    for idx, k in enumerate(ids):
        t, nm, ao = P[k]
        z = sgn * t[:, :, 2]; n = nm.copy(); n[:, :, 2] *= sgn; n[:, :, 0] *= sgn
        facing = n.mean(1)[:, 2] > -0.15
        # fibre axis: longest PCA axis of the mesh in 3D, projected onto each triangle's tangent plane
        V = t.reshape(-1, 3); c = V - V.mean(0); w, vec = np.linalg.eigh(np.cov(c.T)); ax = vec[:, 2].astype(np.float32)
        nt = n.mean(1); nt /= (np.linalg.norm(nt, axis=1, keepdims=True) + 1e-6)
        ax3 = ax[None] * np.array([sgn, 1, sgn], np.float32)       # mirror for back view
        d3 = ax3 - (nt @ ax3.T) * nt
        ang = np.arctan2(-d3[:, 1], d3[:, 0])                       # screen (x right, y down)
        t, z, n, ao, nt, ang = t[facing], z[facing], n[facing], ao[facing], nt[facing], ang[facing]
        lam = np.maximum((n * light).sum(2), 0)
        spec = np.maximum((n * hlf).sum(2), 0) ** 24
        sh = (0.22 + 1.05 * lam) * (0.45 + 0.55 * ao)
        if k == "context_tendon": b = CREAM
        else:
            hue = 0.88 + 0.24 * rng.random(); b = np.array([150, 56, 50], np.float32) * np.array([hue, hue * 0.95, hue * 0.95], np.float32)
        T.append(t); D.append(z.mean(1)); NID.append(np.full(len(t), idx))
        COL.append(np.clip(b[None, None] * sh[:, :, None], 0, 255).mean(1)); SPEC.append(spec.mean(1)); DIR.append(ang)
    T = np.concatenate(T); D = np.concatenate(D); NID = np.concatenate(NID); COL = np.concatenate(COL)
    SPEC = np.concatenate(SPEC); DIR = np.concatenate(DIR)
    px = np.stack(to_px(T[:, :, 0], T[:, :, 1]), axis=2)
    img = np.zeros((Hp, Wp, 3), np.uint8); alpha8 = np.zeros((Hp, Wp), np.uint8)
    idm = np.full((Hp, Wp), -1, np.int16); fld = np.zeros((Hp, Wp, 3), np.float32)   # cos2a, sin2a, spec
    for i in np.argsort(D):
        poly = np.round(px[i] * 16).astype(np.int32)
        cv2.fillConvexPoly(img, poly, tuple(int(v) for v in COL[i]), shift=4)
        cv2.fillConvexPoly(alpha8, poly, 255, shift=4)
        cv2.fillConvexPoly(idm, poly, int(NID[i]), shift=4)
        cv2.fillConvexPoly(fld, poly, (float(np.cos(2 * DIR[i])), float(np.sin(2 * DIR[i])), float(SPEC[i])), shift=4)
    alpha = alpha8 > 0
    tend = (idm == len(ids) - 1) & (ids[-1] == "context_tendon")
    fc = cv2.GaussianBlur(fld[:, :, 0], (0, 0), 5); fs = cv2.GaussianBlur(fld[:, :, 1], (0, 0), 5)
    noise = rng.random((Hp, Wp)).astype(np.float32)
    noise = cv2.GaussianBlur(noise, (0, 0), 0.7)
    tex = _lic(fc, fs, noise, L=12)
    tex = (tex - cv2.GaussianBlur(tex, (0, 0), 6)); tex /= (tex.std() + 1e-6)
    # belly roundness: bright centre, darker rim, per muscle
    rim = np.ones((Hp, Wp), np.float32)
    for idx in range(len(ids)):
        mk = (idm == idx).astype(np.uint8)
        if mk.sum() < 150: continue
        dt = cv2.distanceTransform(mk, cv2.DIST_L2, 3)
        mx = max(float(dt.max()), 1.0); r = np.clip(dt / min(mx, 22.0), 0, 1)
        rim = np.where(mk > 0, 0.60 + 0.55 * (r * r * (3 - 2 * r)), rim)
    rgb = img.astype(np.float32) * rim[..., None]
    rgb *= np.where(tend, 1 + 0.06 * tex, 1 + 0.15 * tex)[..., None]
    rgb += 14 * cv2.GaussianBlur(fld[:, :, 2], (0, 0), 6)[..., None] * (~tend)[..., None]   # soft sheen
    if "rectus_abdominis" in ids:
        ri = ids.index("rectus_abdominis"); m = idm == ri
        if m.any():
            ys = np.nonzero(m)[0]; ya, yb = ys.min(), ys.max()
            yy = np.arange(Hp, dtype=np.float32)[:, None] * np.ones((1, Wp), np.float32)
            u = np.clip((yy - ya) / (yb - ya + 1e-6), 0, 1) * 4.0      # 4 segments (+ the lower plain one)
            ph = np.abs(np.sin(np.pi * u))
            k = 0.62 + 0.55 * ph ** 0.6
            rgb[m] *= k[m][:, None]
            ins = m & (ph < 0.15)                                       # tendinous inscriptions
            rgb[ins] = rgb[ins] * 0.3 + CREAM * 0.7 * np.clip(0.55 + 0.45 * (img[ins].mean(1, keepdims=True) / 160.0), 0, 1)
    edge = np.zeros_like(alpha)
    for dy, dx in ((0, 1), (1, 0), (1, 1), (1, -1)):
        sh2 = np.roll(np.roll(idm, dy, 0), dx, 1); edge |= (sh2 != idm) & alpha & (sh2 >= 0)
    edge = cv2.dilate(edge.astype(np.uint8), np.ones((2, 2), np.uint8)) > 0
    # soft occlusion halo along separations (gives each head its own volume)
    halo = cv2.GaussianBlur(edge.astype(np.float32), (0, 0), 4)
    rgb *= (1 - 0.55 * np.clip(halo * 2.5, 0, 1))[..., None]
    rgb[edge] = rgb[edge] * 0.5 + CREAM * 0.22
    out = np.dstack([np.clip(rgb, 0, 255).astype(np.uint8), alpha8])
    # tendon only near the requested muscles
    if tendon and only is not None:
        mus = alpha & ~tend
        near = cv2.dilate(mus.astype(np.uint8), cv2.getStructuringElement(cv2.MORPH_ELLIPSE, (41, 41))) > 0
        out[:, :, 3] = np.where(tend & ~near, 0, out[:, :, 3])
    out = cv2.GaussianBlur(out, (0, 0), 0.7)
    return out, to_px
