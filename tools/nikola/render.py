"""Private bounded stroke QA adapter. Existing local runtime only, no TTS."""
from validation import validate
from fractions import Fraction
import math
import argparse,datetime,hashlib,json,os,pathlib,shutil,subprocess,sys,uuid

def run(a):
 source=pathlib.Path(a.image).absolute();annotation=pathlib.Path(a.annotation).absolute();out=pathlib.Path(a.output).absolute()
 if not out.is_dir() or not source.is_file() or not annotation.is_file() or source.is_symlink() or annotation.is_symlink():raise ValueError('Choose regular source/annotation files and existing output folder')
 if source.stat().st_size>20*1024*1024 or annotation.stat().st_size>1024*1024:raise ValueError('Source20MB or annotation1MB limit exceeded')
 data=json.loads(annotation.read_text(encoding='utf-8'));w,h,ms=validate(data)
 env=os.environ.copy()
 for key in ['PYTHONPATH','PYTHONHOME','LD_PRELOAD','LD_LIBRARY_PATH','TMPDIR','NODE_OPTIONS','NODE_PATH']:env.pop(key,None)
 info=json.loads(subprocess.run(['ffprobe','-v','error','-show_streams','-of','json',str(source)],capture_output=True,text=True,check=True,timeout=15,env=env).stdout)
 image=next(x for x in info['streams'] if x.get('codec_type')=='video')
 if image.get('codec_name') not in ['png','mjpeg','webp'] or (image.get('width'),image.get('height'))!=(w,h):raise ValueError('Choose PNG/JPEG/WebP matching canvas dimensions')
 if type(ms) is not int or not 1000<=ms<=10000:raise ValueError('Annotation sceneDurationMs must be1000..10000 for bounded QA')
 engine=pathlib.Path(os.environ.get('ELMOHAMDY_NIKOLA_ROOT',''))/'vendor/srt-whiteboard-animation/scripts/render_stream_whiteboard.py'
 python=pathlib.Path(os.environ.get('ELMOHAMDY_NIKOLA_PYTHON',''))
 if not engine.is_file() or not python.is_file():raise ValueError('Set existing reviewed ELMOHAMDY_NIKOLA_ROOT and ELMOHAMDY_NIKOLA_PYTHON. No automatic installs.')
 folder=out/('studio-stroke-'+datetime.datetime.now().strftime('%Y%m%d-%H%M%S')+'-'+uuid.uuid4().hex[:8]);folder.mkdir()
 state={'status':'preparing','duration_ms':ms,'audio':'none','sources':[]};save=lambda:(folder/'state.json').write_text(json.dumps(state,ensure_ascii=False,indent=2),encoding='utf-8')
 try:
  for p,name in [(source,'source'+source.suffix),(annotation,'annotation.json'),(engine,'engine-entry.py')]:
   b=p.read_bytes();(folder/name).write_bytes(b);state['sources'].append({'path':str(p),'saved':name,'sha256':hashlib.sha256(b).hexdigest(),'bytes':len(b)})
  vendor=engine.parent.parent
  state['vendor_sources']=[{'path':str(p.relative_to(vendor)),'sha256':hashlib.sha256(p.read_bytes()).hexdigest()} for p in sorted(vendor.rglob('*.py')) if p.is_file() and not p.is_symlink()]
  save();state['status']='rendering';save()
  c=subprocess.run([str(python),'-I',str(engine),str(folder/('source'+source.suffix)),str(folder/'annotation.json'),str(folder/'raw.mp4'),'--bare-tip','--ink-path','skeleton','--cap-long-edge','640','--fps','24','--grid-edge','10'],capture_output=True,text=True,encoding='utf-8',errors='replace',timeout=180,env=env)
  (folder/'renderer.log').write_text(c.stdout+'\n'+c.stderr,encoding='utf-8')
  if c.returncode:raise RuntimeError('Stroke engine failed; inspect renderer.log')
  shutil.copy2(folder/'raw.mp4',folder/'render.mp4')
  p=subprocess.run(['ffprobe','-v','error','-show_streams','-show_format','-of','json',str(folder/'render.mp4')],capture_output=True,text=True,check=True,timeout=30,env=env);probe=json.loads(p.stdout);(folder/'probe.json').write_text(p.stdout,encoding='utf-8');v=next(s for s in probe['streams'] if s['codec_type']=='video')
  scale=640/max(w,h);expected=(max(10,round(w*scale)//10*10),max(10,round(h*scale)//10*10))
  if (v.get('width'),v.get('height'))!=expected:raise ValueError('Output aspect or dimensions incorrect')
  if v['codec_name']!='h264' or Fraction(v.get('avg_frame_rate','0/1'))!=24 or max(v.get('width',0),v.get('height',0))>640 or min(v.get('width',0),v.get('height',0))<=0 or not math.isfinite(float(v.get('duration','nan'))) or abs(float(v.get('duration',0))-float(probe['format']['duration']))>.1 or abs(int(v.get('nb_frames',0))/24-float(v.get('duration',0)))>.05 or not ms/1000<=float(probe['format']['duration'])<=ms/1000+1 or any(s['codec_type']=='audio' for s in probe['streams']):raise ValueError('Output validation failed')
  subprocess.run(['ffmpeg','-v','error','-i',str(folder/'render.mp4'),'-f','null','-'],check=True,capture_output=True,timeout=30,env=env)
  state['actual_duration_seconds']=float(probe['format']['duration']);state['timing_note']='Upstream adds a complete-source end hold; output duration may exceed annotation. No trimming or speed change.'
  state['status']='validated';save();print(json.dumps({'ok':True,'output':str(folder/'render.mp4'),'audio':'none: silent stroke QA','actual_duration_seconds':state['actual_duration_seconds'],'timing_note':state['timing_note']}))
 except Exception as e:
  state.update(status='failed',error=str(e))
  try:save()
  except OSError:pass
  raise RuntimeError(str(e)+'; retained evidence: '+str(folder)) from e

if __name__=='__main__':
 p=argparse.ArgumentParser();p.add_argument('--image',required=True);p.add_argument('--annotation',required=True);p.add_argument('--output',required=True)
 args=p.parse_args()
 try:run(args)
 except Exception as e:
  detail=str(e)
  if 'retained evidence:' not in detail:
   try:
    folder=pathlib.Path(args.output)/('studio-preflight-failed-'+uuid.uuid4().hex[:12]);folder.mkdir()
    (folder/'state.json').write_text(json.dumps({'status':'failed','stage':'preflight','error':detail},indent=2),encoding='utf-8')
    detail+='; retained evidence: '+str(folder)
   except OSError:pass
  print(detail,file=sys.stderr);sys.exit(1)
