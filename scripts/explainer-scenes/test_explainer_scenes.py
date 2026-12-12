import importlib.util, os, unittest
spec = importlib.util.spec_from_file_location("es", os.path.join(os.path.dirname(__file__), "explainer_scenes.py"))
es = importlib.util.module_from_spec(spec); spec.loader.exec_module(es)
class T(unittest.TestCase):
    def test_norm(self):
        self.assertEqual(es.norm("أَوَّل"), es.norm("اول"))
    def test_aligned_and_gap_filled(self):
        heard = [("اول", 0.0, 0.4), ("خطوه", 0.4, 0.9), ("فكره", 2.0, 2.5), ("واحده", 2.5, 3.0)]
        t, m, c = es.align(["أول خطوة إنك تختار فكرة واحدة"], heard, 3.2)
        self.assertEqual(m, "aligned"); self.assertEqual(len(t), 6)
        self.assertEqual(t[0], (0.0, 0.4)); self.assertGreaterEqual(t[2][0], 0.9); self.assertLessEqual(t[3][1], 2.0 + 1e-9)
        self.assertEqual(t[5], (2.5, 3.0))
    def test_fallback_proportional(self):
        t, m, c = es.align(["كلمة اولى", "كلمة ثانيه"], [("xyz", 0, 1)], 10.0)
        self.assertEqual(m, "proportional"); self.assertAlmostEqual(t[-1][1], 10.0)
        self.assertTrue(all(t[i][1] <= t[i + 1][0] + 1e-9 for i in range(len(t) - 1)))
if __name__ == "__main__": unittest.main()
