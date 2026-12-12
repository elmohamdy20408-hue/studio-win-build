import copy, importlib.util, json, os, unittest
d = os.path.dirname(__file__)
spec = importlib.util.spec_from_file_location("ac", os.path.join(d, "animal_comedy.py"))
ac = importlib.util.module_from_spec(spec); spec.loader.exec_module(ac)
T = json.load(open(os.path.join(d, "template.json")))
class X(unittest.TestCase):
    def test_ok(self): self.assertEqual(ac.check(T), ([], 8.0))
    def test_missing_beat(self):
        t = copy.deepcopy(T); del t["beats"][3]; self.assertTrue(ac.check(t)[0])
    def test_order(self):
        t = copy.deepcopy(T); t["beats"][1], t["beats"][2] = t["beats"][2], t["beats"][1]; self.assertTrue(ac.check(t)[0])
    def test_dialogue_text(self):
        t = copy.deepcopy(T); t["rules"]["dialogue"] = True; t["rules"]["text_on_screen"] = True; self.assertEqual(len(ac.check(t)[0]), 2)
    def test_length(self):
        t = copy.deepcopy(T); t["beats"][0]["seconds"] = 20; self.assertTrue(any("length" in e for e in ac.check(t)[0]))
    def test_reaction_silent(self):
        t = copy.deepcopy(T); t["sfx"] = [s for s in t["sfx"] if s["cue"] != "silence"]; self.assertTrue(any("silent" in e for e in ac.check(t)[0]))
    def test_sfx_in_beat(self):
        t = copy.deepcopy(T); t["sfx"][0]["at"] = 9; self.assertTrue(any("outside its beat" in e for e in ac.check(t)[0]))
    def test_marker_prop(self):
        t = copy.deepcopy(T); t["marker"] = {}; t["prop"] = {"name": "x"}; self.assertEqual(len(ac.check(t)[0]), 2)
if __name__ == "__main__": unittest.main()
