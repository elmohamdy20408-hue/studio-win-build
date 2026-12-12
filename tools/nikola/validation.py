"""Strict local annotation subset, no executable or path-bearing fields."""
import math

def validate(data):
 def obj(x,keys):
  if not isinstance(x,dict) or set(x)-set(keys):raise ValueError('Unexpected annotation fields')
 def integer(x,lo,hi):
  if type(x) is not int or not lo<=x<=hi:raise ValueError('Annotation integer out of bounds')
 def text(x):
  if not isinstance(x,str) or len(x)>500:raise ValueError('Annotation text invalid')
 obj(data,['sceneId','canvas','sceneDurationMs','elements']);text(data.get('sceneId',''));ms=data.get('sceneDurationMs');integer(ms,1000,10000)
 canvas=data.get('canvas');obj(canvas,['width','height']);w=canvas.get('width');h=canvas.get('height');integer(w,16,4096);integer(h,16,4096)
 if w*h>8000000:raise ValueError('Canvas too large')
 def rect(r):
  obj(r,['x','y','width','height']);integer(r.get('x'),0,w);integer(r.get('y'),0,h);integer(r.get('width'),1,w);integer(r.get('height'),1,h)
  if r['x']+r['width']>w or r['y']+r['height']>h:raise ValueError('Region outside canvas')
 elements=data.get('elements')
 if not isinstance(elements,list) or not 1<=len(elements)<=40:raise ValueError('Choose1..40elements')
 for e in elements:
  obj(e,['id','label','sequence','narrativeRole','subtitle','type','region','reveal','handPath'])
  for k in ['id','label','narrativeRole','subtitle','type']:text(e.get(k,''))
  integer(e.get('sequence'),1,40);rect(e.get('region'));r=e.get('reveal');obj(r,['direction','startMs','durationMs','maskPaddingPx','protectedRegions']);text(r.get('direction',''));integer(r.get('startMs'),0,ms);integer(r.get('durationMs'),1,ms)
  if r['startMs']+r['durationMs']>ms:raise ValueError('Reveal beyond scene duration')
  integer(r.get('maskPaddingPx',0),0,100);protected=r.get('protectedRegions',[])
  if not isinstance(protected,list) or len(protected)>40:raise ValueError('Protected regions invalid')
  for p in protected:rect(p)
  if 'handPath' in e:
   p=e['handPath'];obj(p,['start','end','easing']);text(p.get('easing',''))
   for k in ['start','end']:
    v=p.get(k)
    if not isinstance(v,list) or len(v)!=2:raise ValueError('Hand coordinates invalid')
    integer(v[0],0,w);integer(v[1],0,h)
 return w,h,ms
