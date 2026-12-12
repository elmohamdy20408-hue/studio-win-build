"""Private sequential content queue. No publishing, generation, downloads or account access."""
import argparse,datetime,hashlib,json,os,pathlib,subprocess,sys,uuid

def validate(data):
 if not isinstance(data,dict) or set(data)!={'version','jobs'} or data['version']!=1:raise ValueError('Unsupported queue')
 jobs=data['jobs']
 if not isinstance(jobs,list) or not 1<=len(jobs)<=3:raise ValueError('Choose1..3jobs')
 for j in jobs:
  if not isinstance(j,dict) or set(j)!={'title','cards','brief','channel','planned_date','seconds','mode'}:raise ValueError('Unexpected job fields')
  for k,n in [('title',40),('cards',2000),('brief',2000),('channel',60),('planned_date',10)]:
   if not isinstance(j[k],str) or len(j[k])>n:raise ValueError('Invalid '+k)
  if not j['title'].strip() or any(len(x)>45 for x in j['cards'].splitlines()):raise ValueError('Title required; cards45characters per line')
  if type(j['seconds']) is not int or not 1<=j['seconds']<=10 or j['mode'] not in ['title','split']:raise ValueError('Choose1..10whole seconds and title/split')
  if j['planned_date']:
   d=datetime.date.fromisoformat(j['planned_date'])
   if d.isoformat()!=j['planned_date']:raise ValueError('Use YYYY-MM-DD')
 return jobs

def run(a):
 source=pathlib.Path(a.queue).expanduser()
 if source.is_symlink():raise ValueError('Symlink queue rejected')
 source=source.resolve(strict=True);out=pathlib.Path(a.output).expanduser().resolve(strict=True)
 if not source.is_file() or source.stat().st_size>32768 or not out.is_dir():raise ValueError('Queue32KB maximum and existing output folder required')
 raw=source.read_bytes();jobs=validate(json.loads(raw.decode('utf-8')))
 root=pathlib.Path(__file__).resolve().parent.parent;renderer=root/'remotion/render.py'
 if not renderer.is_file():raise ValueError('Existing reviewed motion adapter required')
 folder=out/('studio-queue-'+datetime.datetime.now().strftime('%Y%m%d-%H%M%S')+'-'+uuid.uuid4().hex[:8]);folder.mkdir()
 (folder/'queue.json').write_bytes(raw)
 state={'status':'running','queue_sha256':hashlib.sha256(raw).hexdigest(),'renderer_sha256':hashlib.sha256(renderer.read_bytes()).hexdigest(),'jobs':[],'publishing':'disabled, manual review required','calendar_timezone':'Africa/Cairo, date-only planning, no scheduled action'}
 def save():(folder/'state.json').write_text(json.dumps(state,ensure_ascii=False,indent=2),encoding='utf-8')
 save()
 try:
  for i,j in enumerate(jobs):
   job=folder/f'job-{i+1:02}';job.mkdir();item={'number':i+1,'title':j['title'],'channel':j['channel'],'planned_date':j['planned_date'],'status':'rendering'};state['jobs'].append(item);save()
   c=[sys.executable,'-I',str(renderer),'--title',j['title'],'--subtitle',j['cards'],'--seconds',str(j['seconds']),'--mode',j['mode'],'--output',str(job)]
   with (job/'adapter.log').open('w',encoding='utf-8') as log:r=subprocess.run(c,stdout=log,stderr=subprocess.STDOUT,timeout=600)
   if r.returncode:raise RuntimeError('Job'+str(i+1)+' failed; queue stopped, earlier output retained')
   results=list(job.glob('studio-motion-*/state.json'))
   if len(results)!=1 or json.loads(results[0].read_text(encoding='utf-8')).get('status')!='validated':raise ValueError('Unverified motion result')
   video=results[0].parent/'render.mp4'
   subprocess.run(['ffmpeg','-v','error','-threads','1','-i',str(video),'-f','null','-'],capture_output=True,check=True,timeout=45)
   item.update(status='draft-rendered',output=str(video));save()
  if hashlib.sha256(source.read_bytes()).hexdigest()!=state['queue_sha256'] or hashlib.sha256(renderer.read_bytes()).hexdigest()!=state['renderer_sha256']:raise ValueError('Queue or renderer changed during run')
  state['status']='drafts-ready';save();print(json.dumps({'ok':True,'manifest':str(folder/'state.json'),'draft_outputs':[j['output'] for j in state['jobs']],'publishing':'disabled, human review required'},ensure_ascii=False))
 except Exception as e:
  state.update(status='failed',error=str(e))
  try:save()
  except OSError:pass
  raise RuntimeError(str(e)+'; retained evidence: '+str(folder)) from e

if __name__=='__main__':
 p=argparse.ArgumentParser();p.add_argument('--queue',required=True);p.add_argument('--output',required=True);a=p.parse_args()
 try:run(a)
 except Exception as e:
  detail=str(e)
  if 'retained evidence:' not in detail:
   try:
    f=pathlib.Path(a.output).expanduser()/('studio-queue-failed-'+uuid.uuid4().hex[:12]);f.mkdir();(f/'state.json').write_text(json.dumps({'status':'failed','error':detail}),encoding='utf-8');detail+='; retained evidence: '+str(f)
   except OSError:pass
  print(detail,file=sys.stderr);sys.exit(1)
