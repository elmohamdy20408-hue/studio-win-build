import argparse,copy,importlib.util,json,pathlib,tempfile,unittest
from unittest.mock import patch
s=importlib.util.spec_from_file_location('adapter',pathlib.Path(__file__).with_name('render.py'));m=importlib.util.module_from_spec(s);s.loader.exec_module(m)
class Validation(unittest.TestCase):
 def setUp(self):
  self.good={'format':{'duration':'4'},'streams':[{'codec_type':'video','width':1080,'height':1920,'codec_name':'h264','avg_frame_rate':'30/1','duration':'4','nb_frames':'120'},{'codec_type':'audio','duration':'4'}]}
 def test_good(self):m.validate_output(self.good,4,True)
 def test_short_picture(self):
  self.good['streams'][0]['duration']='2'
  with self.assertRaises(ValueError):m.validate_output(self.good,4,True)
 def test_missing_frames(self):
  self.good['streams'][0]['nb_frames']='90'
  with self.assertRaises(ValueError):m.validate_output(self.good,4,True)
 def test_missing_audio(self):
  self.good['streams'].pop()
  with self.assertRaises(ValueError):m.validate_output(self.good,4,True)
 def test_short_audio(self):
  self.good['streams'][1]['duration']='1'
  with self.assertRaises(ValueError):m.validate_output(self.good,4,True)
 def test_wrong_codec(self):
  self.good['streams'][0]['codec_name']='hevc'
  with self.assertRaises(ValueError):m.validate_output(self.good,4,True)
 def test_wrong_fps(self):
  self.good['streams'][0]['avg_frame_rate']='24/1'
  with self.assertRaises(ValueError):m.validate_output(self.good,4,True)
 def test_wrong_duration(self):
  with self.assertRaises(ValueError):m.validate_output(self.good,5,True)
 def test_snapshot_symlink(self):
  with tempfile.TemporaryDirectory() as t:
   p=pathlib.Path(t);(p/'real').write_bytes(b'source');(p/'link').symlink_to(p/'real')
   with self.assertRaises(ValueError):m.snapshot(p/'link',p/'out')
 def test_snapshot_hash(self):
  with tempfile.TemporaryDirectory() as t:
   p=pathlib.Path(t);(p/'real').write_bytes(b'source');r=m.snapshot(p/'real',p/'out');self.assertEqual(r['bytes'],6);self.assertEqual((p/'out').read_bytes(),b'source')
 def test_input_boundaries(self):
  base=dict(title='x',subtitle='',video='',logo='',output='/tmp',seconds=1,mode='title')
  for key,value in [('seconds',0),('seconds',45),('title','x'*41),('title',' '),('subtitle','x'*46),('subtitle','x\n'*1001)]:
   a=dict(base);a[key]=value
   with self.assertRaises(ValueError):m.render(argparse.Namespace(**a))
 def test_timebase(self):self.assertEqual(m.stream_seconds({'duration_ts':120,'time_base':'1/30'}),4)
 def test_invalid_frame_rate(self):
  for rate in ['0/0','N/A','bad']:
   self.good['streams'][0]['avg_frame_rate']=rate
   with self.assertRaisesRegex(ValueError,'frame rate'):m.validate_output(self.good,4,True)
 def test_unknown_timebase(self):self.assertIsNone(m.stream_seconds({'duration_ts':120,'time_base':'0/0'}))
 def test_nonfinite_duration(self):
  for value in ['nan','inf','-1','bad']:
   self.assertIsNone(m.stream_seconds({'duration':value}))
 def test_nonfinite_output(self):
  self.good['format']['duration']='nan'
  with self.assertRaises(ValueError):m.validate_output(self.good,4,True)
 def test_cover_art_ignored(self):
  self.good['streams'].insert(0,{'codec_type':'video','disposition':{'attached_pic':1}})
  m.validate_output(self.good,4,True)
if __name__=='__main__':unittest.main()
