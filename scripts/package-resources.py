"""Stage matching native UI resources beside an executable, without installs."""
import argparse,hashlib,json,pathlib,shutil
ROOT=pathlib.Path(__file__).resolve().parents[1]

def main():
 p=argparse.ArgumentParser();p.add_argument('--destination',required=True);a=p.parse_args()
 dest=pathlib.Path(a.destination).resolve()/'resources'/'studio'
 if dest.exists():raise SystemExit('Refusing to replace existing staged resources')
 paths=[ROOT/'crates/concat/ui',ROOT/'crates/concat-text/fonts',ROOT/'assets/icons',ROOT/'tools']
 for source in paths:
  if not source.is_dir():raise SystemExit('Missing source resource directory: '+str(source))
 required=['assets/icons/concat.ico','assets/icons/concat_logo_256.png','crates/concat/ui/assets/checker.png']
 for relative in required:
  if not (ROOT/relative).is_file():raise SystemExit('Missing required resource: '+relative)
 files=[]
 for source in paths:
  for f in sorted(source.rglob('*')):
   if f.is_symlink():raise SystemExit('Symlink resource rejected: '+str(f))
   if not f.is_file():continue
   rel=f.relative_to(ROOT)
   if any(x in rel.parts for x in ('node_modules','__pycache__','full-faces-backup','target','.git')):continue
   if f.suffix.lower() in ('.pyc','.log'):continue
   files.append((f,rel,hashlib.sha256(f.read_bytes()).hexdigest()))
 dest.mkdir(parents=True,exist_ok=False)
 for source,rel,expected in files:
  target=dest/rel;target.parent.mkdir(parents=True,exist_ok=True)
  with source.open('rb') as src,target.open('xb') as dst:shutil.copyfileobj(src,dst)
  if hashlib.sha256(target.read_bytes()).hexdigest()!=expected:raise SystemExit('Source changed while staging: '+str(rel))
 manifest={'layout_version':1,'files':[{'path':str(rel).replace('\\','/'),'bytes':(dest/rel).stat().st_size,'sha256':expected} for source,rel,expected in files]}
 (dest/'RESOURCE-SHA256.json').write_text(json.dumps(manifest,indent=2),encoding='utf-8')
 (dest/'RESOURCE-LAYOUT-V1').write_text('1\n',encoding='utf-8')
 print(json.dumps({'root':str(dest),'files':len(files),'external_runtimes_included':False}))
if __name__=='__main__':main()
