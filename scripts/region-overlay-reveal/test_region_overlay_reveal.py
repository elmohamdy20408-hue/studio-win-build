import copy, importlib.util, json, os, subprocess, tempfile, unittest
import numpy as np
d = os.path.dirname(os.path.abspath(__file__))
spec = importlib.util.spec_from_file_location("ror", os.path.join(d, "region_overlay_reveal.py"))
ror = importlib.util.module_from_spec(spec); spec.loader.exec_module(ror)
W, H, FPS, SECS = 360, 640, 25, 6
SCRIPT = {"fade_frames": 8, "label_fade_frames": 5, "beats": [
    {"start": 1.0, "end": 3.0, "overlay": "quads", "crop": [0, 0, 0.5, 1], "tint": "red",
     "keys": [{"t": 0, "box": [0.45, 0.45, 0.25, 0.35]}, {"t": 2.0, "box": [0.50, 0.40, 0.25, 0.35]}],
     "feather": 4, "opacity": 0.95, "label_main": "العضلة الرباعية", "label_sub": "(Quadriceps femoris)"},
    {"start": 4.0, "end": 5.5, "overlay": "pec-major", "box": [0.2, 0.2, 0.6, 0.2], "shape": "rect",
     "label_main": "Pectoralis major", "label_sub": "(chest)"}]}

def base_clip(path):
    subprocess.run(["ffmpeg", "-v", "error", "-y", "-f", "lavfi", "-i", f"testsrc2=s={W}x{H}:r={FPS}:d={SECS}",
                    "-f", "lavfi", "-i", f"sine=f=440:d={SECS}", "-c:v", "ffv1", "-pix_fmt", "rgb24", "-c:a", "aac",
                    "-shortest", path], check=True)

def frames(path):
    r = subprocess.run(["ffmpeg", "-v", "error", "-i", path, "-vsync", "passthrough", "-f", "rawvideo", "-pix_fmt", "rgb24", "-"],
                       capture_output=True, check=True).stdout
    return np.frombuffer(r, np.uint8).reshape(-1, H, W, 3)

class Unit(unittest.TestCase):
    def test_script_ok(self): self.assertEqual(ror.check(SCRIPT, SECS), [])
    def test_overlap(self):
        s = copy.deepcopy(SCRIPT); s["beats"][1]["start"] = 2.5
        self.assertTrue(any("overlaps" in e for e in ror.check(s, SECS)))
    def test_after_clip(self):
        s = copy.deepcopy(SCRIPT); s["beats"][1]["end"] = 9
        self.assertTrue(any("after the clip" in e for e in ror.check(s, SECS)))
    def test_missing_label_overlay_box(self):
        s = copy.deepcopy(SCRIPT); del s["beats"][0]["label_main"]; s["beats"][1]["overlay"] = "nope.png"
        s["beats"][1]["box"] = [0.9, 0.9, 0.9, 0.9]
        e = ror.check(s, SECS); self.assertEqual(len(e), 3, e)
    def test_too_short(self):
        s = copy.deepcopy(SCRIPT); s["beats"][0]["end"] = 1.5
        self.assertTrue(any("shorter" in e for e in ror.check(s, SECS)))
    def test_key_order(self):
        s = copy.deepcopy(SCRIPT); s["beats"][0]["keys"][1]["t"] = 0
        self.assertTrue(any("increasing" in e for e in ror.check(s, SECS)))
    def test_envelope(self):
        self.assertEqual(ror.envelope(9, 10, 20, 8), 0); self.assertEqual(ror.envelope(21, 10, 20, 8), 0)
        self.assertEqual(ror.envelope(25, 10, 40, 8), 1.0)
        self.assertTrue(0 < ror.envelope(10, 10, 20, 8) < 0.2)
    def test_key_interp(self):
        b = SCRIPT["beats"][0]; self.assertAlmostEqual(ror.interp_box(b, 1.0)[0], 0.475)
        self.assertEqual(ror.interp_box(b, 9)[0], 0.50)
    def test_pixels_outside_untouched(self):
        plan = ror.Plan(SCRIPT, W, H, FPS, FPS * SECS)
        rng = np.random.default_rng(1); fr = rng.integers(0, 255, (H, W, 3), dtype=np.uint8)
        self.assertTrue(np.array_equal(ror.apply_frame(fr, plan, 10), fr))      # no beat at 0.4 s
        out = ror.apply_frame(fr, plan, 50)                                       # mid beat 1 (2.0 s)
        x = plan.beats[0]; b = x["b"]; bx = ror.interp_box(b, 1.0)
        keep = np.ones((H, W), bool)
        keep[int(bx[1]*H):int((bx[1]+bx[3])*H)+1, int(bx[0]*W):int((bx[0]+bx[2])*W)+1] = False
        keep[x["ly"]:x["ly"]+x["lab"].shape[0], x["lx"]:x["lx"]+x["lab"].shape[1]] = False
        self.assertTrue(np.array_equal(out[keep], fr[keep]))
        self.assertTrue((out != fr).any())
    def test_label_timing(self):
        plan = ror.Plan(SCRIPT, W, H, FPS, FPS * SECS); fr = np.full((H, W, 3), 90, np.uint8)
        x = plan.beats[1]; ly, lx, lh, lw = x["ly"], x["lx"], x["lab"].shape[0], x["lab"].shape[1]
        changed = [i for i in range(90, FPS * SECS) if (ror.apply_frame(fr, plan, i)[ly:ly+lh, lx:lx+lw] != 90).any()]
        self.assertEqual((changed[0], changed[-1]), (x["f0"], x["f1"]))
        self.assertEqual(len(changed), x["f1"] - x["f0"] + 1)

class EndToEnd(unittest.TestCase):
    def test_render_lossless(self):
        with tempfile.TemporaryDirectory() as t:
            base, out, sp = [os.path.join(t, n) for n in ("b.mkv", "o.mkv", "s.json")]
            base_clip(base); json.dump(SCRIPT, open(sp, "w"))
            n = ror.render(base, sp, out, codec="ffv1")
            self.assertEqual(n, FPS * SECS)
            self.assertEqual(ror.probe(out)[:3], (W, H, float(FPS)))
            a, b = frames(base), frames(out)
            self.assertEqual(a.shape, b.shape)
            outside = [i for i in range(len(a)) if not (25 <= i <= 74 or 100 <= i <= 137)]
            self.assertTrue(all(np.array_equal(a[i], b[i]) for i in outside))   # diff 0 outside beats
            self.assertTrue(all((a[i] != b[i]).any() for i in (40, 55, 70, 115, 125)))
            ad = subprocess.run(["ffprobe", "-v", "error", "-select_streams", "a", "-show_entries", "stream=codec_name", "-of", "csv=p=0", out],
                                capture_output=True, text=True).stdout.strip()
            self.assertTrue(ad)  # audio kept
if __name__ == "__main__": unittest.main()
