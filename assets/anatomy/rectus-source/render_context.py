import json,struct,numpy as np
from PIL import Image,ImageDraw,ImageFont
from pathlib import Path
p=Path('/tmp/deep-research/rectus');b=(p/'muscles.glb').read_bytes();n=struct.unpack_from('<I',b,12)[0];j=json.loads(b[20:20+n]);o=20+n;size,kind=struct.unpack_from('<II',b,o);data=b[o+8:o+8+size]
def arr(i):
 a=j['accessors'][i];v=j['bufferViews'][a['bufferView']];typ={5126:'<f4',5125:'<u4',5123:'<u2',5121:'u1'}[a['componentType']];k={'VEC3':3,'VEC4':4,'SCALAR':1,'VEC2':2}[a['type']];return np.frombuffer(data,dtype=typ,count=a['count']*k,offset=v.get('byteOffset',0)+a.get('byteOffset',0)).reshape(-1,k)
tris=[];depths=[];colors=[]
for node in j['nodes']:
 if 'mesh' not in node:continue
 for prim in j['meshes'][node['mesh']]['primitives']:
  v=arr(prim['attributes']['POSITION']);f=arr(prim['indices']).reshape(-1,3);t=v[f]
  keep=(t[:,:,1].max(1)<.68)&(t[:,:,1].min(1)>-.14)
  t=t[keep];nf=arr(prim['attributes']['NORMAL'])[f][keep]
  shade=.40+.60*np.maximum(nf@np.array([.25,.4,.88]),0)
  ao=arr(prim['attributes']['COLOR_0'])[f][keep,:,:3].mean(2)/65535.
  shade*=.55+.45*ao
  base=np.array([245,76,59]) if node['name']=='rectus_abdominis' else np.array([184,194,204])
  tris.append(t);depths.append(t[:,:,2].mean(1));colors.append(np.minimum(base[None,None,:]*shade[:,:,None],255))
t=np.concatenate(tris);z=np.concatenate(depths);colors=np.concatenate(colors)
scale=1650.;pts=np.stack([t[:,:,0]*scale+700,160+(0.66-t[:,:,1])*scale],axis=2)
rgba=np.zeros((1600,1400,4),dtype=np.uint8);zb=np.full((1600,1400),-np.inf)
for idx in np.argsort(z):
 xy=pts[idx];x0=max(0,int(np.floor(xy[:,0].min())));x1=min(1399,int(np.ceil(xy[:,0].max())));y0=max(0,int(np.floor(xy[:,1].min())));y1=min(1599,int(np.ceil(xy[:,1].max())))
 if x1<x0 or y1<y0:continue
 den=(xy[1,1]-xy[2,1])*(xy[0,0]-xy[2,0])+(xy[2,0]-xy[1,0])*(xy[0,1]-xy[2,1])
 if abs(den)<1e-8:continue
 xx,yy=np.meshgrid(np.arange(x0,x1+1)+.5,np.arange(y0,y1+1)+.5)
 w0=((xy[1,1]-xy[2,1])*(xx-xy[2,0])+(xy[2,0]-xy[1,0])*(yy-xy[2,1]))/den
 w1=((xy[2,1]-xy[0,1])*(xx-xy[2,0])+(xy[0,0]-xy[2,0])*(yy-xy[2,1]))/den;w2=1-w0-w1
 zz=w0*t[idx,0,2]+w1*t[idx,1,2]+w2*t[idx,2,2];mask=(w0>=0)&(w1>=0)&(w2>=0)&(zz>zb[y0:y1+1,x0:x1+1])
 col=w0[:,:,None]*colors[idx,0]+w1[:,:,None]*colors[idx,1]+w2[:,:,None]*colors[idx,2]
 rgba[y0:y1+1,x0:x1+1,:3][mask]=col[mask].astype('uint8');rgba[y0:y1+1,x0:x1+1,3][mask]=255;zb[y0:y1+1,x0:x1+1][mask]=zz[mask]
im=Image.fromarray(rgba);d=ImageDraw.Draw(im)
font='/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf';f=ImageFont.truetype(font,38);small=ImageFont.truetype(font,21)
d.rounded_rectangle((110,26,1290,111),18,fill=(17,17,17,240));d.text((180,45),'RECTUS ABDOMINIS | anterior view',font=f,fill='white')
d.rounded_rectangle((28,1465,1372,1586),12,fill=(17,17,17,245))
for i,line in enumerate(['Z-Anatomy / Gauthier Kervyn; BodyParts3D / DBCLS / Kousaku Okubo.', 'Muscle subset: kalibismail/hoik-muscle-model. CC BY-SA 4.0.', 'Modified: gray context, red rectus, front projection, crop and labels. Educational reference.', 'Source: github.com/kalibismail/hoik-muscle-model | creativecommons.org/licenses/by-sa/4.0/']):d.text((45,1474+i*26),line,font=small,fill='white')
im.save(p/'rectus-body-context.png')
# Put whole overlay in a video-ready canvas, to the right of the camera frame.
canvas=Image.new('RGBA',(1920,1080),(0,0,0,0));r=im.resize((840,960),Image.Resampling.LANCZOS);canvas.alpha_composite(r,(1070,50));canvas.save(p/'rectus-camera-overlay.png');print('triangles',len(t))
