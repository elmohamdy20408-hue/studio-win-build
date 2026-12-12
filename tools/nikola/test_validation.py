import copy,json,pathlib,unittest
from validation import validate
BASE={'sceneId':'qa','canvas':{'width':360,'height':640},'sceneDurationMs':1200,'elements':[{'id':'main','sequence':1,'region':{'x':40,'y':80,'width':280,'height':500},'reveal':{'startMs':100,'durationMs':900,'protectedRegions':[]}}]}
class Validation(unittest.TestCase):
 def test_good(self):self.assertEqual(validate(BASE),(360,640,1200))
 def test_no_paths(self):
  d=copy.deepcopy(BASE);d['output']='/tmp/x'
  with self.assertRaises(ValueError):validate(d)
 def test_large_canvas(self):
  d=copy.deepcopy(BASE);d['canvas']['width']=99999
  with self.assertRaises(ValueError):validate(d)
 def test_outside_region(self):
  d=copy.deepcopy(BASE);d['elements'][0]['region']['x']=500
  with self.assertRaises(ValueError):validate(d)
 def test_past_end(self):
  d=copy.deepcopy(BASE);d['elements'][0]['reveal']['durationMs']=1200
  with self.assertRaises(ValueError):validate(d)
 def test_bad_type(self):
  d=copy.deepcopy(BASE);d['elements'][0]['sequence']=True
  with self.assertRaises(ValueError):validate(d)
 def test_nested_unknown_fields(self):
  for location in ['canvas','element','region','reveal','handPath']:
   d=copy.deepcopy(BASE);e=d['elements'][0]
   targets={'canvas':d['canvas'],'element':e,'region':e['region'],'reveal':e['reveal'],'handPath':{'start':[1,1],'end':[2,2]}}
   if location=='handPath':e['handPath']=targets[location]
   targets[location]['unexpected']='x'
   with self.assertRaises(ValueError):validate(d)
 def test_long_text(self):
  d=copy.deepcopy(BASE);d['elements'][0]['label']='x'*501
  with self.assertRaises(ValueError):validate(d)
 def test_missing_region(self):
  d=copy.deepcopy(BASE);del d['elements'][0]['region']
  with self.assertRaises(ValueError):validate(d)
 def test_protected_outside(self):
  d=copy.deepcopy(BASE);d['elements'][0]['reveal']['protectedRegions']=[{'x':350,'y':0,'width':20,'height':20}]
  with self.assertRaises(ValueError):validate(d)
 def test_hand_outside(self):
  d=copy.deepcopy(BASE);d['elements'][0]['handPath']={'start':[999,0],'end':[0,0]}
  with self.assertRaises(ValueError):validate(d)
if __name__=='__main__':unittest.main()
