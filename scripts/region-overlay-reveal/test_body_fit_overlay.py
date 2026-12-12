import importlib.util, json, os, subprocess, tempfile, unittest
import numpy as np, cv2
d = os.path.dirname(os.path.abspath(__file__))
spec = importlib.util.spec_from_file_location("bfo", os.path.join(d, "body_fit_overlay.py"))
bfo = importlib.util.module_from_spec(spec); spec.loader.exec_module(bfo)
CLIP = os.environ.get("BODY_CLIP", "/downloads/ep1/demo_gym.mp4")
W, H = 360, 640

def fake_lm(dx=0.0, dy=0.0, vis=1.0):
    lm = np.zeros((33, 3), np.float32); lm[:, 2] = vis
    pts = {11: (0.62, 0.40), 12: (0.38, 0.40), 13: (0.68, 0.55), 14: (0.32, 0.55), 15: (0.70, 0.70), 16: (0.30, 0.70),
           23: (0.56, 0.72), 24: (0.44, 0.72), 25: (0.58, 0.88), 26: (0.42, 0.88), 27: (0.58, 0.98), 28: (0.42, 0.98),
           17: (0.71, 0.73), 19: (0.72, 0.75), 21: (0.69, 0.74), 18: (0.29, 0.73), 20: (0.28, 0.75), 22: (0.31, 0.74)}
    for k, (x, y) in pts.items(): lm[k, :2] = (x + dx, y + dy)
    return lm

class Geometry(unittest.TestCase):
    def test_validation(self):
        ok = {"beats": [{"start": 1, "end": 3, "region": "chest", "label_main": "x"}]}
        self.assertEqual(bfo.check(ok, 5), [])
        bad = {"beats": [{"start": 1, "end": 3, "region": "wing_L", "label_main": "x"}, {"start": 2, "end": 2.5, "region": "chest"}]}
        e = bfo.check(bad, 2.4); self.assertGreaterEqual(len(e), 4, e)
    def test_quad_on_bone_and_follows(self):
        lm = fake_lm(); c, tex, conf, side = bfo.region_quad("biceps_L", lm, W, H)
        a = np.array([0.62 * W, 0.40 * H]); b = np.array([0.68 * W, 0.55 * H])
        mid = c.mean(0); self.assertLess(np.linalg.norm(mid - (a + (b - a) * 0.565)), 1.0)       # centred on the bone span
        c2 = bfo.region_quad("biceps_L", fake_lm(0.05, -0.03), W, H)[0]
        self.assertTrue(np.allclose(c2 - c, np.array([0.05 * W, -0.03 * H]), atol=1e-3))        # moves with the body
        self.assertEqual((tex, side), ("biceps", "L"))
    def test_sides_differ(self):
        l = bfo.region_quad("biceps_L", fake_lm(), W, H)[0].mean(0); r = bfo.region_quad("biceps_R", fake_lm(), W, H)[0].mean(0)
        self.assertGreater(l[0], r[0])
    def test_low_visibility_skips(self):
        fr = np.full((H, W, 3), 120, np.uint8); m = np.full((H // 2, W // 2), 255, np.uint8)
        out, _ = bfo.composite_region(fr, fake_lm(vis=0.1), m, "chest", 1.0)
        self.assertTrue(np.array_equal(out, fr))

class Composite(unittest.TestCase):
    def setUp(self):
        self.fr = np.random.default_rng(3).integers(40, 200, (H, W, 3), dtype=np.uint8)
        self.m = np.zeros((H // 2, W // 2), np.uint8); self.m[:, : W // 4] = 255          # person = left half of frame
    def test_env_zero_identical(self):
        out, _ = bfo.composite_region(self.fr, fake_lm(), self.m, "chest", 0.0); self.assertTrue(np.array_equal(out, self.fr))
    def test_only_inside_person_and_region(self):
        out, corners = bfo.composite_region(self.fr, fake_lm(), self.m, "chest", 1.0)
        changed = (out != self.fr).any(2)
        self.assertTrue(changed.any())
        self.assertFalse(changed[:, int(W * 0.5) + 6:].any())                                 # nothing outside the person mask
        x0, y0 = corners.min(0).astype(int); x1, y1 = corners.max(0).astype(int)
        mk = np.ones((H, W), bool); mk[max(y0 - 8, 0):y1 + 9, max(x0 - 8, 0):x1 + 9] = False
        self.assertFalse(changed[mk].any())                                                   # nothing outside the region box
    def test_hand_keepout(self):
        m = np.full((H // 2, W // 2), 255, np.uint8)
        lm = fake_lm(); lm[16, :2] = (0.5, 0.48); lm[18, :2] = (0.5, 0.49); lm[20, :2] = (0.51, 0.49); lm[22, :2] = (0.49, 0.48)  # right hand over the chest
        a, _ = bfo.composite_region(self.fr, lm, m, "chest", 1.0)
        b, _ = bfo.composite_region(self.fr, fake_lm(), m, "chest", 1.0)
        hx, hy = int(0.5 * W), int(0.485 * H)
        self.assertTrue(np.abs(a[hy-3:hy+4, hx-3:hx+4].astype(int) - self.fr[hy-3:hy+4, hx-3:hx+4]).mean() < 6)   # hand pixels kept
        self.assertGreater(np.abs(b[hy-3:hy+4, hx-3:hx+4].astype(int) - self.fr[hy-3:hy+4, hx-3:hx+4]).mean(), 10) # painted without hand

@unittest.skipUnless(os.path.exists(CLIP), "needs a real person clip (BODY_CLIP)")
class RealClip(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.tr = bfo.bt.track(CLIP, cache=True); cls.W, cls.H, cls.fps, cls.n = bfo.ror.probe(CLIP)
    def test_track_complete(self):
        self.assertEqual(len(self.tr["lm"]), self.n)
        self.assertGreater(float(np.median(self.tr["lm"][:, [11, 12, 13, 14], 2])), 0.8)
    def test_overlay_stays_on_body_every_frame(self):
        for region, bones in (("biceps_R", (12, 14)), ("deltoid_L", (11, 13)), ("chest", None)):
            for i in range(0, self.n, 6):
                lm, ms = self.tr["lm"][i], self.tr["masks"][i]
                corners = bfo.region_quad(region, lm, self.W, self.H)[0]
                fr = np.full((self.H, self.W, 3), 90, np.uint8)
                out, _ = bfo.composite_region(fr, lm, ms, region, 1.0)
                ch = (out != fr).any(2)
                if ch.sum() < 50: continue
                pm = bfo.person_alpha(ms, self.W, self.H) > 0.3
                self.assertGreater((ch & pm).sum() / ch.sum(), 0.97, (region, i))          # painted pixels lie on the person
                ys, xs = np.nonzero(ch); cen = np.array([xs.mean(), ys.mean()]); span = np.linalg.norm(corners[0] - corners[3]) + np.linalg.norm(corners[0] - corners[1])
                self.assertLess(np.linalg.norm(cen - corners.mean(0)), span * 0.5, (region, i))  # centred on its tracked quad
    def test_render_frames_outside_beats_identical(self):
        script = {"fade_frames": 8, "beats": [{"start": 1.0, "end": 2.5, "region": "biceps_R", "label_main": "ab", "label_sub": "c"}]}
        with tempfile.TemporaryDirectory() as t:
            sp, out = os.path.join(t, "s.json"), os.path.join(t, "o.mkv"); json.dump(script, open(sp, "w"))
            n = bfo.render(CLIP, sp, out, codec="ffv1")
            self.assertEqual(n, self.n)
            def stream(p):
                pr = subprocess.Popen(["ffmpeg", "-v", "error", "-i", p, "-vsync", "passthrough", "-f", "rawvideo", "-pix_fmt", "rgb24", "-"], stdout=subprocess.PIPE)
                fs = self.W * self.H * 3
                while True:
                    buf = pr.stdout.read(fs)
                    if len(buf) < fs: break
                    yield np.frombuffer(buf, np.uint8)
                pr.wait()
            f0, f1 = int(round(1.0 * self.fps)), int(round(2.5 * self.fps)) - 1
            same = {}
            for i, (x, y) in enumerate(zip(stream(CLIP), stream(out))):
                same[i] = bool(np.array_equal(x, y))
            self.assertEqual(len(same), self.n)
            self.assertTrue(all(same[i] for i in range(self.n) if not (f0 <= i <= f1)))      # bit-identical outside the beat
            self.assertTrue(not any(same[i] for i in (f0 + 6, (f0 + f1) // 2, f1 - 6)))      # changed inside it
if __name__ == "__main__": unittest.main()
