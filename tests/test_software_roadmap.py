"""Requirements registry checks, not vendor-equivalence qualification."""
from pathlib import Path
import json,re,unittest
ROOT=Path(__file__).resolve().parents[1]
class SoftwareRoadmap(unittest.TestCase):
 def test_exact_requested_inventory(self):
  rows=json.loads((ROOT/'assets/software-library/requested-programs.json').read_text())['entries']
  self.assertEqual([r['id'] for r in rows],list(range(1,81)))
  self.assertEqual(len(set(r['category'] for r in rows)),10)
  self.assertEqual(sum(r['name']=='Cinema 4D' for r in rows),2)
  self.assertTrue(all(r['status']=='not_audited' and not r['gui_export_verified'] and not r['native_equivalence_verified'] for r in rows))
 def test_visible_ui_copies_match_registry(self):
  rows=json.loads((ROOT/'assets/software-library/requested-programs.json').read_text())['entries']
  s=(ROOT/'crates/concat/ui/dialogs/software-roadmap.slint').read_text()
  matches=re.findall(r'index: (\d+), name: ("(?:[^"\\]|\\.)*"), category: (\d+)',s)
  expected=[(str(r['id']),r['name']) for r in rows]
  actual=[(i,json.loads(n)) for i,n,c in matches]
  self.assertEqual(actual,expected+expected)
  self.assertIn('not finished tools',s)
  self.assertIn('Not audited',s)
if __name__=='__main__':unittest.main()
