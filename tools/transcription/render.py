"""Bounded private local transcription through OpenWhispr's pinned CPU engine."""
import argparse,datetime,hashlib,json,math,os,pathlib,shutil,subprocess,sys,uuid
ENGINE_SHA='5ffe0d29e5053e932e93d7ec7dbc6b09cc506d750428efb711123ee6ace5ff8b'
MODEL_SHA='ae85e4a935d7a567bd102fe55afc16bb595bdb618e11b2fc7591bc08120411bb'

def sha(p):
 h=hashlib.sha256()
 with p.open('rb') as f:
  for b in iter(lambda:f.read(1024*1024),b''):h.update(b)
 return h.hexdigest()

def bounded_segments(data,duration):
 if not math.isfinite(duration) or not 1<=duration<=60:raise ValueError('Audio duration outside1..60sec')
 items=data.get('transcription')
 if not isinstance(items,list) or len(items)>500:raise ValueError('Transcript segment list invalid')
 result=[];warnings=[];last=0
 for s in items:
  a=s.get('offsets',{}).get('from');b=s.get('offsets',{}).get('to');t=s.get('text')
  if type(a) is not int or type(b) is not int or a<0 or b<=a or a<last or not isinstance(t,str) or len(t)>10000:raise ValueError('Transcript segment invalid')
  last=b
  if b>duration*1000:warnings.append('Engine timestamp exceeds audio. Draft bounded to source duration; raw JSON/SRT retained.')
  a=min(a,round(duration*1000));b=min(b,round(duration*1000))
  t=t.replace('\r',' ').replace('\n',' ').strip()
  if b>a and t:result.append((a,b,t))
 return result,list(dict.fromkeys(warnings))

def stamp(ms):
 h,ms=divmod(ms,3600000);m,ms=divmod(ms,60000);s,ms=divmod(ms,1000)
 return f'{h:02}:{m:02}:{s:02},{ms:03}'

def run(args):
 original=pathlib.Path(args.source).absolute()
 if original.is_symlink():raise ValueError('Symlink source rejected')
 src=original.resolve(strict=True);out=pathlib.Path(args.output).resolve(strict=True)
 if src.is_symlink() or not src.is_file() or not out.is_dir():raise ValueError('Choose regular local media and existing output folder')
 if src.stat().st_size>50*1024*1024:raise ValueError('Source limit50MB')
 engine=pathlib.Path(os.environ.get('ELMOHAMDY_WHISPER_ENGINE','')).resolve();model=pathlib.Path(os.environ.get('ELMOHAMDY_WHISPER_MODEL','')).resolve()
 if not engine.is_file() or not model.is_file():raise ValueError('Set existing reviewed local CPU engine and small-q5_1 model. No automatic downloads or cloud fallback.')
 if sha(engine)!=ENGINE_SHA or sha(model)!=MODEL_SHA:raise ValueError('Engine/model differs from reviewed pin')
 ffmpeg=shutil.which('ffmpeg');ffprobe=shutil.which('ffprobe')
 if not ffmpeg or not ffprobe:raise ValueError('Existing FFmpeg/FFprobe runtime required')
 env={k:v for k,v in os.environ.items() if k in ['PATH','HOME','LANG','LC_ALL']};env['OMP_NUM_THREADS']='2'
 folder=out/('studio-transcript-'+datetime.datetime.now().strftime('%Y%m%d-%H%M%S')+'-'+uuid.uuid4().hex[:8]);folder.mkdir()
 state={'status':'preparing','audio_processing':'local CPU only','accuracy':'Unreviewed draft. Names and Egyptian Arabic need human correction.','sources':{},'warnings':[]}
 def save():(folder/'state.json').write_text(json.dumps(state,ensure_ascii=False,indent=2),encoding='utf-8')
 save()
 try:
  source=folder/'source-media';shutil.copyfile(src,source);state['sources']={'original':str(src),'source_sha256':sha(source),'engine_sha256':sha(engine),'model_sha256':sha(model)};save()
  with (folder/'decode.log').open('w') as log:
   subprocess.run([ffmpeg,'-v','error','-threads','1','-protocol_whitelist','file,pipe','-i',str(source),'-vn','-t','60.1','-ar','16000','-ac','1','-c:a','pcm_s16le',str(folder/'audio.wav')],stdout=log,stderr=subprocess.STDOUT,timeout=45,env=env,check=True)
  p=subprocess.run([ffprobe,'-v','error','-show_entries','format=duration:stream=codec_type,codec_name,sample_rate,channels','-of','json',str(folder/'audio.wav')],capture_output=True,text=True,timeout=15,env=env)
  (folder/'audio-probe.txt').write_text(p.stdout+'\n'+p.stderr);p.check_returncode();probe=json.loads(p.stdout);duration=float(probe['format']['duration'])
  streams=probe.get('streams',[])
  if len(streams)!=1 or streams[0].get('codec_name')!='pcm_s16le' or streams[0].get('sample_rate')!='16000' or streams[0].get('channels')!=1:raise ValueError('Decoded audio must be16kHz mono PCM16')
  if not math.isfinite(duration) or not 1<=duration<=60:raise ValueError('Choose1..60sec source, no silent truncation')
  state.update(status='transcribing',duration_seconds=duration);save()
  with (folder/'engine.log').open('w') as log:
   subprocess.run([str(engine),'-m',str(model),'-f',str(folder/'audio.wav'),'-l','ar','-t','2','-ng','-otxt','-osrt','-oj','-of',str(folder/'raw')],stdout=log,stderr=subprocess.STDOUT,timeout=180,env=env,check=True)
  if sha(engine)!=ENGINE_SHA or sha(model)!=MODEL_SHA:raise ValueError('Engine or model changed during run')
  if (folder/'raw.json').stat().st_size>2*1024*1024:raise ValueError('Transcript JSON exceeds2MB')
  items,warnings=bounded_segments(json.loads((folder/'raw.json').read_text(encoding='utf-8')),duration)
  if not items:raise ValueError('No speech segments found, raw evidence retained')
  (folder/'draft.srt').write_text('\n\n'.join(f'{i}\n{stamp(a)} --> {stamp(b)}\n{t}' for i,(a,b,t) in enumerate(items,1))+'\n',encoding='utf-8')
  (folder/'draft.txt').write_text('\n'.join(t for _,_,t in items)+'\n',encoding='utf-8')
  state.update(status='draft-ready',warnings=warnings,segments=len(items),source_unchanged=sha(src)==state['sources']['source_sha256'])
  if not state['source_unchanged']:raise ValueError('Original source changed during transcription')
  save();print(json.dumps({'ok':True,'draft_srt':str(folder/'draft.srt'),'draft_text':str(folder/'draft.txt'),'warnings':warnings,'accuracy':state['accuracy']},ensure_ascii=False))
 except Exception as e:
  state.update(status='failed',error=str(e))
  try:save()
  except OSError:pass
  raise RuntimeError(str(e)+'; retained evidence: '+str(folder)) from e

if __name__=='__main__':
 p=argparse.ArgumentParser();p.add_argument('--source',required=True);p.add_argument('--output',required=True);a=p.parse_args()
 try:run(a)
 except Exception as e:
  detail=str(e)
  if 'retained evidence:' not in detail:
   try:
    f=pathlib.Path(a.output)/('studio-preflight-failed-'+uuid.uuid4().hex[:12]);f.mkdir()
    (f/'state.json').write_text(json.dumps({'status':'failed','stage':'preflight','error':detail},indent=2),encoding='utf-8');detail+='; retained evidence: '+str(f)
   except OSError:pass
  print(detail,file=sys.stderr);sys.exit(1)
