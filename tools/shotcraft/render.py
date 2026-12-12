"""Bounded private export of reviewed Shotcraft template, no installs."""
import shutil
import argparse,datetime,hashlib,json,math,os,pathlib,subprocess,sys,uuid,zipfile

def run(a):
 root=pathlib.Path(a.source).absolute();out=pathlib.Path(a.output).absolute()
 if not out.is_dir() or not (root/'src/index.ts').is_file() or not (root/'node_modules/.bin/remotion').is_file():raise ValueError('Choose existing reviewed Shotcraft template with installed runtime and existing output folder')
 if not 1<=a.seconds<=4:raise ValueError('Bounded preview supports1..4whole seconds')
 chrome=pathlib.Path(os.environ.get('ELMOHAMDY_CHROME','/usr/bin/google-chrome'))
 if not chrome.is_file():raise ValueError('Chrome executable missing')
 env=os.environ.copy()
 for key in ['NODE_OPTIONS','NODE_PATH','LD_PRELOAD','LD_LIBRARY_PATH','TMPDIR','PYTHONPATH','PYTHONHOME']:env.pop(key,None)
 folder=out/('studio-shotcraft-'+datetime.datetime.now().strftime('%Y%m%d-%H%M%S')+'-'+uuid.uuid4().hex[:8]);folder.mkdir();state={'status':'preparing','source':str(root),'seconds':a.seconds,'audio':'none: muted template QA','sources':[]};save=lambda:(folder/'state.json').write_text(json.dumps(state,indent=2),encoding='utf-8')
 try:
  total=0
  with zipfile.ZipFile(folder/'source.zip','w',zipfile.ZIP_DEFLATED) as z:
   paths=[]
   for base in [root/'src',root/'public']:
    if base.is_symlink():raise ValueError('Symlink source folder rejected')
    paths.extend(sorted(base.rglob('*')))
   paths.extend(root/name for name in ['package.json','package-lock.json','remotion.config.ts','tsconfig.json'])
   for p in paths:
    if p.is_symlink():raise ValueError('Symlink source rejected')
    if not p.is_file():continue
    if any(part=='.git' or part.lower().startswith('.env') or part.lower() in ['credentials.json','token','id_rsa','.npmrc'] for part in p.relative_to(root).parts) or p.suffix.lower() in ['.pem','.key','.p12','.pfx']:raise ValueError('Potential secret file excluded, review source tree')
    if p.stat().st_size>20*1024*1024:raise ValueError('Source file exceeds20MB')
    total+=p.stat().st_size
    if total>200*1024*1024:raise ValueError('Source total exceeds200MB')
    b=p.read_bytes();name=p.relative_to(root).as_posix();z.writestr(name,b);dest=folder/name;dest.parent.mkdir(parents=True,exist_ok=True);dest.write_bytes(b);state['sources'].append({'path':name,'sha256':hashlib.sha256(b).hexdigest(),'bytes':len(b)})
  (folder/'node_modules').symlink_to(root/'node_modules',target_is_directory=True)
  state['status']='rendering';save()
  cmd=[str(root/'node_modules/.bin/remotion'),'render','src/index.ts','AiflPromo',str(folder/'render.mp4'),'--frames','0-'+str(a.seconds*30-1),'--scale','0.5','--concurrency','1','--muted','--browser-executable',str(chrome)]
  c=subprocess.run(cmd,cwd=folder,capture_output=True,text=True,encoding='utf-8',errors='replace',timeout=180,env=env);(folder/'renderer.log').write_text(c.stdout+'\n'+c.stderr,encoding='utf-8')
  for item in state['sources']:
   if hashlib.sha256((root/item['path']).read_bytes()).hexdigest()!=item['sha256']:raise ValueError('Original template changed during render')
  if c.returncode:raise RuntimeError('Template renderer failed; inspect renderer.log')
  p=subprocess.run(['ffprobe','-v','error','-show_streams','-show_format','-of','json',str(folder/'render.mp4')],capture_output=True,text=True,check=True,timeout=30,env=env);j=json.loads(p.stdout);(folder/'probe.json').write_text(p.stdout,encoding='utf-8');v=next(s for s in j['streams'] if s['codec_type']=='video');d=float(j['format']['duration'])
  if v['codec_name']!='h264' or v['width']!=960 or v['height']!=540 or v['avg_frame_rate']!='30/1' or not math.isfinite(d) or abs(d-a.seconds)>.1 or not math.isfinite(float(v.get('duration','nan'))) or abs(float(v['duration'])-a.seconds)>.1 or int(v.get('nb_frames',-1))!=a.seconds*30 or any(s['codec_type']=='audio' for s in j['streams']):raise ValueError('Output verification failed')
  subprocess.run(['ffmpeg','-v','error','-i',str(folder/'render.mp4'),'-f','null','-'],check=True,capture_output=True,timeout=30,env=env);state['status']='validated';save();print(json.dumps({'ok':True,'output':str(folder/'render.mp4'),'audio':'none: muted template QA','scope':'Template placeholders, not a custom finished film'}))
 except Exception as e:
  state.update(status='failed',error=str(e))
  try:save()
  except OSError:pass
  raise RuntimeError(str(e)+'; retained evidence: '+str(folder)) from e
if __name__=='__main__':
 p=argparse.ArgumentParser();p.add_argument('--source',required=True);p.add_argument('--output',required=True);p.add_argument('--seconds',type=int,required=True)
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
