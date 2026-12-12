from PIL import Image,ImageDraw,ImageFont
from pathlib import Path
import numpy as np,json
from scipy.ndimage import binary_fill_holes
src=Path(__file__).resolve().parent.parent;out=Path(__file__).resolve().parent;(out).mkdir(exist_ok=True)
items=[('triceps','Triceps brachii | posterior','triceps-brachii-posterior-alpha.png'),('biceps','Biceps brachii | anterior','Biceps_brachii_muscle06.png'),('deltoid','Deltoid | posterior','Deltoid_muscle_back2.png'),('lats','Latissimus dorsi | posterior','Latissimus_dorsi_muscle_back.png'),('traps','Trapezius | posterior','Trapezius_back2.png'),('serratus','Serratus anterior | anterior','Serratus_anterior_muscles_frontal.png'),('calf','Gastrocnemius | posterior','Gastrocnemius_muscle_-_posterior_view.png'),('glute-med','Gluteus medius | posterior','Gluteus_medius_muscle03.png'),('glute-min','Gluteus minimus | lateral','Gluteus_minimus_muscle02.png'),('pec-min','Pectoralis minor | anterior','Pectoralis_minor_muscle_frontal.png'),('pec-major','Pectoralis major | anterior','pectoralis-major-anterior.png'),('quads','Quadriceps | anterior','quadriceps-anterior.png'),('hams','Hamstrings | posterior','hamstrings-posterior.png'),('glute-max','Gluteus maximus | posterior','gluteus-maximus-posterior.png'),('forearm','Brachioradialis | anterior','brachioradialis-anterior.png')]
f='/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf';title=ImageFont.truetype(f,34);small=ImageFont.truetype(f,22)
ledger=[]
for slug,label,file in items:
 im=Image.open(src/file).convert('RGBA');im.thumbnail((1500,1500),Image.Resampling.LANCZOS);a=np.array(im);rgb=a[:,:,:3].astype('float32');bg=rgb[0,0];dist=np.linalg.norm(rgb-bg,axis=2)
 # Only background connected to the outer canvas is removed. Enclosed regions are retained.
 foreground=(dist>100) if bg[1]>bg[0]*1.6 and bg[1]>bg[2]*1.6 else binary_fill_holes(dist>32);a[:,:,3]=np.minimum(a[:,:,3],foreground*255).astype('uint8');im=Image.fromarray(a);bbox=im.getbbox();assert bbox,file
 if slug in ('glute-med','glute-min'):
  red=(a[:,:,0]>110)&(a[:,:,0]>a[:,:,1]*1.4)&(a[:,:,0]>a[:,:,2]*1.4);yy,xx=np.where(red);pad=max(int(max(xx.max()-xx.min(),yy.max()-yy.min())*.45),60);bbox=(max(0,int(xx.min())-pad),max(0,int(yy.min())-pad),min(im.width,int(xx.max())+pad),min(im.height,int(yy.max())+pad))
 im=im.crop(bbox)
 if slug in ('glute-med','glute-min'):
  scale=min(720/im.width,850/im.height);im=im.resize((round(im.width*scale),round(im.height*scale)),Image.Resampling.LANCZOS)
 else:im.thumbnail((720,850),Image.Resampling.LANCZOS)
 c=Image.new('RGBA',(1920,1080));c.alpha_composite(im,(1140+(720-im.width)//2,90+(850-im.height)//2));d=ImageDraw.Draw(c)
 d.rounded_rectangle((1060,18,1900,78),12,fill=(17,17,17,235));d.text((1080,29),label,font=title,fill='white')
 d.rectangle((0,953,1920,1080),fill=(15,15,15,240))
 lines=['Anatomography / BodyParts3D (DBCLS Japan). CC BY-SA 2.1 Japan. Educational reference, not clinical advice.', 'Source: lifesciencedb.jp/bp3d/ | License: creativecommons.org/licenses/by-sa/2.1/jp/deed.en', 'Modified by Elmohamdy Studio: background removal, crop, layout and labels. Full source details: accompanying CREDITS.txt.', 'Reference overlay only, not tracking. Anatomy and licensing still require review before any external release.']
 for i,line in enumerate(lines):d.text((25,965+i*27),line,font=small,fill='white')
 c.save(out/f'{slug}.png');ledger.append({'slug':slug,'label':label,'source':file,'overlay':str(out/f'{slug}.png')})
json.dump(ledger,open(out/'manifest.json','w'),indent=2)
# Flatten small previews against checker-gray for review.
c=Image.new('RGB',(1200,5*240),'#333333');d=ImageDraw.Draw(c)
for i,item in enumerate(ledger):
 im=Image.open(item['overlay']);im.thumbnail((400,225));x=i%3*400;y=i//3*240;c.paste(im,(x,y+15),im);d.text((x+5,y),item['slug'],fill='white')
c.save(out/'contact.png')
print('Generated',len(items),'overlays')
