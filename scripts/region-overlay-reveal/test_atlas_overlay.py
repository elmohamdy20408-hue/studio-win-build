import os, sys, unittest
import numpy as np
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import atlas_overlay as ao, atlas_warp as aw

class T(unittest.TestCase):
    def test_regions(self):
        self.assertEqual(ao.split_region("biceps_R"), ("biceps", "R"))
        self.assertEqual(ao.split_region("chest"), ("chest", None))
        with self.assertRaises(ValueError): ao.split_region("nonsense")
    def test_check(self):
        ok = {"beats": [{"start": 0, "end": 2, "regions": ["chest"], "label_main": "x"}]}
        self.assertEqual(ao.check(ok, 5), [])
        bad = {"beats": [{"start": 0, "end": 9, "regions": ["chest"]}, {"start": 1, "end": 3, "regions": ["zzz"]}]}
        self.assertTrue(len(ao.check(bad, 5)) >= 2)
    def test_sprite_and_side_cut(self):
        s = ao.beat_sprite(["biceps_R"], "front")
        self.assertGreater(int((s[:, :, 3] > 0).sum()), 1000)
        self.assertEqual(int((s[:, ao.MID:, 3] > 0).sum()), 0)       # person's right = image-left in front view
    def test_facing(self):
        lm = np.zeros((33, 3), np.float32); lm[11, 0], lm[12, 0] = 0.7, 0.3
        self.assertEqual(aw.facing(lm), "front")
        lm[11, 0], lm[12, 0] = 0.3, 0.7
        self.assertEqual(aw.facing(lm), "back")
    def test_warp_identity_like(self):
        lm = np.zeros((33, 3), np.float32); lm[:, 2] = 1
        for i, (x, y) in aw.CANON["front"].items(): lm[i] = [x / 817, y / 1777, 1]
        spr = ao.beat_sprite(["chest"], "front")
        out = aw.warp_sprite(spr, aw.CANON["front"], lm, 817, 1777, "front")
        a, b = spr[:, :, 3] > 0, out[:, :, 3] > 0
        inter = (a & b).sum() / max((a | b).sum(), 1)
        self.assertGreater(inter, 0.7)
if __name__ == "__main__": unittest.main()
