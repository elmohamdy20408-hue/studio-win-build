"""Private code-authored HTML rendering experiment, not a no-code editor or release."""
import argparse,pathlib,subprocess,os,signal,json,uuid,time,ctypes,threading,hashlib,math,shutil,sys,stat
from html.parser import HTMLParser
from fractions import Fraction
import psutil
ROOT=pathlib.Path(os.environ.get('ELMOHAMDY_HYPERFRAMES_RUNTIME','/code/qa/hyperframes-20261123-1639'))
class Composition(HTMLParser):
 def __init__(self):super().__init__();self.items=[]
 def handle_starttag(self,tag,attrs):
  a=dict(attrs)
  if 'data-composition-id' in a:self.items.append(a)
def snapshot(project):
 files={};total=0
 for p in project.rglob('*'):
  if '.hyperframes' in p.relative_to(project).parts:continue
  mode=p.lstat().st_mode
  if not (stat.S_ISREG(mode) or stat.S_ISDIR(mode)):raise ValueError('Only regular files and directories are accepted')
  if p.is_file():
   size=p.stat().st_size;total+=size
   if size>32*1024*1024 or total>128*1024*1024 or len(files)>=1024:raise ValueError('Project exceeds private QA size bounds')
   files[str(p.relative_to(project))]=hashlib.sha256(p.read_bytes()).hexdigest()
 return files
def contract(project):
 parser=Composition();parser.feed((project/'index.html').read_text(encoding='utf-8'))
 if len(parser.items)!=1:raise ValueError('Exactly one declared composition required')
 a=parser.items[0]
 if not all(k in a for k in ('data-width','data-height','data-duration')):raise ValueError('Composition width, height and duration are required')
 w=int(a['data-width']);h=int(a['data-height']);d=float(a['data-duration']);fps=float(a.get('data-fps','30'))
 if not (64<=w<=1920 and 64<=h<=1080 and w%2==0 and h%2==0 and math.isfinite(d) and .1<=d<=10 and fps in (24,25,30)):raise ValueError('Composition outside private QA bounds')
 if abs(d*fps-round(d*fps))>0.0001:raise ValueError('Whole frame duration required')
 return dict(width=w,height=h,duration=d,fps=fps,frames=round(d*fps))
def _render(project, output, seconds=45, ownership=None):
 project=pathlib.Path(project).resolve(strict=True);output=pathlib.Path(output).resolve()
 if not project.is_dir() or not (project/'index.html').is_file():raise ValueError('Prepared index.html required')
 before=snapshot(project);expected=contract(project)
 if not 0<seconds<=45:raise ValueError('Timeout must be between zero and 45 seconds')
 if output==project or project in output.parents:raise ValueError('Export must be outside the project')
 if not (ROOT/'node_modules/hyperframes/bin/hyperframes.mjs').is_file():raise ValueError('Pinned HyperFrames runtime not found')
 if output.exists():raise FileExistsError('Previous output is never replaced')
 for binary in ('node','ffprobe','ffmpeg'):
  if not shutil.which(binary,path='/usr/bin:/bin:/usr/local/bin'):raise ValueError('Required runtime executable missing: '+binary)
 if not pathlib.Path('/opt/google/chrome/chrome').is_file():raise ValueError('Chrome runtime missing')
 output.mkdir(parents=False)
 if ownership is not None:ownership['created']=True
 state={'status':'incomplete','started_at':time.time(),'source':str(project),'version':'0.9.85','approval':'none','publishing':'unavailable','expected':expected,'source_sha256':before}
 (output/'status.json').write_text(json.dumps(state,indent=2),encoding='utf-8')
 prepared=output/'source-snapshot'
 shutil.copytree(project,prepared,ignore=shutil.ignore_patterns('.hyperframes'))
 if snapshot(project)!=before:raise ValueError('Project changed while copying')
 if snapshot(prepared)!=before:raise ValueError('Prepared copy does not match source hashes')
 # Linux subreaper adopts detached renderer descendants; this dedicated process
 # owns no other work. Record PID birth times to avoid touching reused PIDs.
 if ctypes.CDLL(None,use_errno=True).prctl(36,1,0,0,0)!=0:raise OSError('Could not enable owned-process cleanup')
 owned={};stop=threading.Event()
 def watch():
  while not stop.wait(.05):
   for child in psutil.Process().children(recursive=True):
    try:owned[child.pid]=child.create_time()
    except psutil.Error:pass
 monitor=threading.Thread(target=watch,daemon=True)
 env={'HOME':str(ROOT/'home'),'LANG':'C.UTF-8','LC_ALL':'C.UTF-8','PATH':'/usr/bin:/bin:/usr/local/bin','HYPERFRAMES_NO_TELEMETRY':'1','DO_NOT_TRACK':'1','HYPERFRAMES_NO_UPDATE_CHECK':'1','PUPPETEER_EXECUTABLE_PATH':'/opt/google/chrome/chrome'}
 args=['node',str(ROOT/'node_modules/hyperframes/bin/hyperframes.mjs'),'render',str(prepared),'-o',str(output/'render.mp4'),'-w','1','--strict','--no-best-effort','--no-low-memory-mode','--protocol-timeout','12000']
 with (output/'render.log').open('x') as log:
  monitor.start()
  proc=None;primary_error=None
  try:
   proc=subprocess.Popen(args,env=env,stdout=log,stderr=subprocess.STDOUT,start_new_session=True)
   rc=proc.wait(timeout=seconds)
   if rc:raise RuntimeError('Renderer failed, see retained render.log')
   probe=subprocess.run(['ffprobe','-v','error','-show_entries','stream=codec_type,codec_name,width,height,r_frame_rate,nb_frames,duration:format=duration','-of','json',str(output/'render.mp4')],check=True,capture_output=True,timeout=10)
   subprocess.run(['ffmpeg','-v','error','-i',str(output/'render.mp4'),'-f','null','-'],check=True,capture_output=True,timeout=15)
   metadata=json.loads(probe.stdout);streams=metadata['streams']
   if len(streams)!=1:raise ValueError('Expected one video stream')
   video=streams[0]
   if video.get('codec_type')!='video' or video.get('codec_name')!='h264':raise ValueError('Expected H264 video')
   try:video_duration=float(video.get('duration','nan'))
   except (ValueError,TypeError):raise ValueError('Video stream duration mismatch') from None
   if not math.isfinite(video_duration) or abs(video_duration-expected['duration'])>.05:raise ValueError('Video stream duration mismatch')
   if video['width']!=expected['width'] or video['height']!=expected['height'] or float(Fraction(video['r_frame_rate']))!=expected['fps'] or int(video['nb_frames'])!=expected['frames'] or abs(float(metadata['format']['duration'])-expected['duration'])>.05:raise ValueError('Output differs from composition contract')
   if snapshot(project)!=before:raise ValueError('Project changed during export')
   state.update(status='rendered-private-qa',metadata=metadata,elapsed_seconds=round(time.time()-state['started_at'],2))
  except BaseException as e:
   primary_error=e
   if proc is not None and proc.poll() is None:
    try:
     os.killpg(proc.pid,signal.SIGTERM)
     try:proc.wait(timeout=5)
     except subprocess.TimeoutExpired:os.killpg(proc.pid,signal.SIGKILL);proc.wait(timeout=5)
    except (OSError,subprocess.TimeoutExpired) as cleanup_error:state['process_stop_error']=str(cleanup_error)
   state.update(status='failed',error=type(e).__name__+': '+str(e))
   for record in ('failure.json','status.json'):
    try:(output/record).write_text(json.dumps(state,indent=2),encoding='utf-8')
    except OSError as record_error:
     if hasattr(e,'add_note'):e.add_note('Failure record could not be written: '+str(record_error))
   raise
  finally:
   stop.set();monitor.join(timeout=1)
   for child in psutil.Process().children(recursive=True):
    try:owned[child.pid]=child.create_time()
    except psutil.Error:pass
   live=[]
   for pid,born in list(owned.items()):
    try:
     child=psutil.Process(pid)
     if child.create_time()==born:child.terminate();live.append(child)
    except psutil.Error:pass
   _,remaining=psutil.wait_procs(live,timeout=3)
   for child in remaining:
    try:child.kill()
    except psutil.Error:pass
   psutil.wait_procs(remaining,timeout=3)
   residual=[]
   for child in remaining:
    try:
     if child.is_running() and child.status()!=psutil.STATUS_ZOMBIE:residual.append(child.pid)
    except psutil.Error:pass
   try:(output/'cleanup.json').write_text(json.dumps({'owned_pids':list(owned),'remaining':residual},indent=2),encoding='utf-8')
   except OSError as record_error:
    if primary_error is None:raise
    if hasattr(primary_error,'add_note'):primary_error.add_note('Cleanup record could not be written: '+str(record_error))
   if residual:
    was_success=state['status']=='rendered-private-qa'
    state.update(status='failed',cleanup_error='Owned renderer descendants remain')
    try:(output/'status.json').write_text(json.dumps(state,indent=2),encoding='utf-8')
    except OSError as record_error:
     if primary_error is None:raise
     if hasattr(primary_error,'add_note'):primary_error.add_note('Residual status could not be written: '+str(record_error))
    if was_success:raise RuntimeError('Owned renderer descendants remain; not validated')
 (output/'status.json').write_text(json.dumps(state,indent=2),encoding='utf-8')
 if state['status']=='rendered-private-qa':(output/'verified.json').write_text(json.dumps(state,indent=2),encoding='utf-8')
 return output
def render(project, output, seconds=45):
 output=pathlib.Path(output).resolve()
 ownership={'created':False}
 try:return _render(project,output,seconds,ownership)
 except BaseException as error:
  # Only annotate a folder created by this call. Never touch a prior run.
  if ownership['created'] and output.is_dir() and (output/'status.json').is_file():
   try:
    state=json.loads((output/'status.json').read_text(encoding='utf-8'))
    state.update(status='failed',error=type(error).__name__+': '+str(error))
    (output/'status.json').write_text(json.dumps(state,indent=2),encoding='utf-8')
    (output/'failure.json').write_text(json.dumps(state,indent=2),encoding='utf-8')
   except Exception as record_error:
    if hasattr(error,'add_note'):error.add_note('Failure record could not be written: '+str(record_error))
  raise
if __name__=='__main__':
 p=argparse.ArgumentParser();p.add_argument('project');p.add_argument('output');p.add_argument('--timeout',type=float,default=45);a=p.parse_args()
 try:
  folder=pathlib.Path(a.output).resolve(strict=True)
  if not folder.is_dir():raise ValueError('Choose an existing export folder')
  print(render(a.project,folder/('studio-hyperframes-'+uuid.uuid4().hex),a.timeout))
 except FileNotFoundError:print('Project, export folder or required runtime is missing. Check the paths.',file=sys.stderr);sys.exit(2)
 except subprocess.TimeoutExpired:print('Renderer or validation exceeded its deadline. Partial output and logs retained. No validated export.',file=sys.stderr);sys.exit(2)
 except Exception as error:print(str(error),file=sys.stderr);sys.exit(2)
