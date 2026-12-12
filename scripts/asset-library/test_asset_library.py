import json, os, subprocess, tempfile, unittest, importlib.util
spec = importlib.util.spec_from_file_location("al", os.path.join(os.path.dirname(__file__), "asset_library.py"))
al = importlib.util.module_from_spec(spec); spec.loader.exec_module(al)
def ff(path, args):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    subprocess.run(["ffmpeg", "-v", "error", "-y"] + args + [path], check=True)
class T(unittest.TestCase):
    def setUp(self):
        self.d = tempfile.mkdtemp()
        ff(f"{self.d}/Overlays/Money/cash_rain.mp4", ["-f","lavfi","-i","color=c=green:s=160x90:d=2"])
        ff(f"{self.d}/Overlays/Fire/flame-burst.mp4", ["-f","lavfi","-i","color=c=red:s=160x90:d=3"])
        ff(f"{self.d}/Titles/lowerThird_name.png", ["-f","lavfi","-i","color=c=blue@0.5:s=160x90,format=rgba","-frames:v","1"])
        ff(f"{self.d}/SFX/whoosh.wav", ["-f","lavfi","-i","sine=d=0.5"])
        json.dump({"tags": ["gym","muscle"], "use": "on a hard rep"}, open(f"{self.d}/Overlays/Fire/flame-burst.json","w"))
        self.idx = al.build_index(self.d)
    def test_index(self):
        self.assertEqual(self.idx["count"], 4)
        by = {a["path"].split(os.sep)[-1]: a for a in self.idx["assets"]}
        self.assertEqual(by["lowerThird_name.png"]["role"], "title")
        self.assertTrue(by["lowerThird_name.png"]["alpha"])
        self.assertEqual(by["cash_rain.mp4"]["duration"], 2.0)
        self.assertIn("muscle", by["flame-burst.mp4"]["tags"])
        self.assertIn("lower", by["lowerThird_name.png"]["tags"])
        self.assertEqual(by["whoosh.wav"]["kind"], "audio")
    def test_pick(self):
        segs = [{"start":0,"end":3,"text":"The money keeps coming"},
                {"start":3,"end":5,"text":"Nothing relevant here"},
                {"start":5,"end":8,"text":"hard rep","want":["muscle"]},
                {"start":8,"end":10,"text":"money again"}]
        p = al.pick(self.idx, segs, 2)["placements"]
        self.assertTrue(p[0]["asset"]); self.assertIn("money", p[0]["reason"])
        self.assertIsNone(p[1]["asset"])
        self.assertEqual(p[2]["path"].split(os.sep)[-1], "flame-burst.mp4")
        self.assertEqual(p[2]["use"], "on a hard rep")
        self.assertIsNone(p[3]["asset"])   # same asset was used 3 segments ago, within gap 2: fresh, but only one money asset -> no repeat filler
    def test_no_repeat_gap0(self):
        segs = [{"start":0,"end":1,"text":"money"},{"start":1,"end":2,"text":"money"}]
        p = al.pick(self.idx, segs, 0)["placements"]
        self.assertTrue(p[0]["asset"] and p[1]["asset"])
    def test_role_filter(self):
        p = al.pick(self.idx, [{"start":0,"end":2,"text":"name","role":"title"}], 2)["placements"]
        self.assertEqual(p[0]["role"], "title")
    def test_duration_capped(self):
        p = al.pick(self.idx, [{"start":0,"end":10,"text":"money"}], 2)["placements"]
        self.assertEqual(p[0]["duration"], 2.0)
if __name__ == "__main__": unittest.main()
