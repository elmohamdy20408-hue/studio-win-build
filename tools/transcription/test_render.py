import unittest
from render import bounded_segments,stamp
class Validation(unittest.TestCase):
 def test_valid(self):self.assertEqual(bounded_segments({'transcription':[{'offsets':{'from':0,'to':1000},'text':'test'}]},2)[0],[(0,1000,'test')])
 def test_bounds(self):
  v,w=bounded_segments({'transcription':[{'offsets':{'from':0,'to':32640},'text':'draft'}]},29.9);self.assertEqual(v[0][1],29900);self.assertTrue(w)
 def test_overlap(self):
  with self.assertRaises(ValueError):bounded_segments({'transcription':[{'offsets':{'from':0,'to':1000},'text':'x'},{'offsets':{'from':900,'to':1200},'text':'x'}]},2)
 def test_bool(self):
  with self.assertRaises(ValueError):bounded_segments({'transcription':[{'offsets':{'from':False,'to':1000},'text':'x'}]},2)
 def test_nonfinite(self):
  with self.assertRaises(ValueError):bounded_segments({'transcription':[]},float('nan'))
 def test_stamp(self):self.assertEqual(stamp(3723456),'01:02:03,456')
if __name__=='__main__':unittest.main()
