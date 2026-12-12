import {registerRoot,Composition,AbsoluteFill,Img,staticFile,useCurrentFrame,useVideoConfig,spring,interpolate,Easing,Audio} from 'remotion';
import React from 'react';
const theme={bg:'#160b0d',red:'#962b35',gold:'#edb843',fg:'#fff4dc',ease:Easing.bezier(.16,1,.3,1)};
const motion=(f:number,s:number,e:number,x:number,y:number)=>interpolate(f,[s,e],[x,y],{easing:theme.ease,extrapolateLeft:'clamp',extrapolateRight:'clamp'});
const Film=({title,subtitle,mode,hasLogo,hasVideo,hasAudio,seconds}:any)=>{const f=useCurrentFrame(),{fps}=useVideoConfig();const en=spring({frame:f,fps,config:{damping:24,stiffness:100}});const beat=Math.floor(f/(fps*4));const local=f%(fps*4);const reveal=spring({frame:local,fps,config:{damping:24}});const lines=subtitle.split('\n').filter(Boolean);const line=lines[beat%Math.max(1,lines.length)]||'';
return <AbsoluteFill style={{background:theme.bg,color:theme.fg,fontFamily:'Cairo',overflow:'hidden'}}><style>{`@font-face{font-family:Cairo;src:url(${staticFile('font.ttf')})}`}</style>
<AbsoluteFill style={{background:`radial-gradient(ellipse at ${65+Math.sin(f/fps)*9}% 25%,${theme.red}aa,transparent 65%)`}}/>
{hasVideo&&<div style={{position:'absolute',top:mode==='title'?440:630,left:55,width:mode==='split'?570:970,height:mode==='title'?1000:850,borderRadius:26,overflow:'hidden'}}><Img src={staticFile(`frames/${String(f+1).padStart(5,'0')}.jpg`)} style={{width:'100%',height:'100%',objectFit:'contain'}}/></div>}
{hasAudio&&<Audio src={staticFile('source.mp4')}/> }
<div dir="rtl" style={{position:'absolute',left:65,right:65,top:260,fontSize:76,fontWeight:800,lineHeight:1.5,opacity:en,transform:`translateY(${(1-en)*45}px) scale(${.95+.05*en})`}}>{title}</div>
<div style={{position:'absolute',left:65,top:520,width:motion(f,0,fps,0,600),height:4,background:theme.gold}}/>
{line&&(mode==='split'?<div dir="rtl" style={{position:'absolute',left:665,top:700,width:350,height:620,background:'#2a1619',border:`2px solid ${theme.gold}`,borderRadius:28,display:'flex',alignItems:'center',justifyContent:'center',textAlign:'center',fontSize:49,padding:25,boxSizing:'border-box',opacity:reveal,transform:`translateX(${(1-reveal)*90}px) scale(${.92+.08*reveal})`}}>{line}</div>:<div dir="rtl" style={{position:'absolute',left:65,right:65,bottom:250,padding:'25px 30px',borderRadius:18,background:'#160b0de8',fontSize:52,lineHeight:1.55,textAlign:'center',opacity:reveal,transform:`translateY(${(1-reveal)*35}px)`}}>{line}</div>)}
{hasLogo&&<Img src={staticFile('logo.png')} style={{position:'absolute',left:45,top:35,width:160,height:160,objectFit:'contain'}}/>}
<div style={{position:'absolute',bottom:160,left:65,right:65,height:3,background:'#ffffff22'}}><div style={{height:3,background:theme.gold,width:`${f/(seconds*fps)*100}%`}}/></div>
<div style={{position:'absolute',bottom:100,left:65,fontSize:23,letterSpacing:4,color:theme.gold}}>ELMOHAMDY STUDIO</div>
<AbsoluteFill style={{pointerEvents:'none',boxShadow:'inset 0 0 130px #0008'}}/>
</AbsoluteFill>};
const Root=()=> <Composition id="StudioMotion" component={Film} durationInFrames={300} fps={30} width={1080} height={1920} defaultProps={{title:'Elmohamdy Studio',subtitle:'Motion graphics',mode:'split',hasVideo:false,hasLogo:false,seconds:10}} calculateMetadata={({props})=>({durationInFrames:Math.round(props.seconds*30)})}/>;registerRoot(Root);
