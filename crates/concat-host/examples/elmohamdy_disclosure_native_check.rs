//! Local-only reuse of native Editor/TextStyle/keys/Titles for a disclosure plate.
//! Original text and generated flat test background, no reference/client asset.
use concat_core::frame::Frame;
use concat_host::{dirs::AppDirs,titles::Titles};
use concat_project::{Editor,Command,DocumentSettings,model::{TextStyle,KeyProperty}};
use concat_render::{Compositor,FramePlan,PlannedLayer,WgpuCompositor,detached_clip};
use std::{path::Path,sync::Arc};
fn png(path:impl AsRef<Path>,f:&Frame) {let mut p=png::Encoder::new(std::fs::File::create(path).unwrap(),f.width(),f.height());p.set_color(png::ColorType::Rgba);p.set_depth(png::BitDepth::Eight);p.write_header().unwrap().write_image_data(f.pixels()).unwrap();}
fn main(){
 let out=std::env::args().nth(1).expect("OUT");let out=Path::new(&out);std::fs::create_dir_all(out).unwrap();let dirs=AppDirs{config:out.join("scratch-config"),data:out.join("scratch-data")};
 let mut e=Editor::new();let settings=DocumentSettings{name:"Original disclosure probe".into(),width:360,height:640,rate_num:30,rate_den:1,canvas:[15,23,36,255]};let before=e.to_document(&settings);
 let text=TextStyle{content:"ملاحظة تدريبية\nهذا مثال بصري أصلي\nاقرأ الفكرة كاملة\nثم راجع الخطوة التالية".into(),font_family:"Noto Sans Arabic UI".into(),font_size:0.04,font_weight:700.,color:"#ffffff".into(),background:"#163d4dbb".into(),background_radius:0.025,background_padding_x:0.025,background_padding_y:0.025,line_height:1.4,max_width:0.86,shadow:false,..TextStyle::default()};
 let id=e.apply(Command::AddTextClip{above:true,track_id:None,start:0.,style:Some(text),duration:Some(3.),offset_y:Some(0.)}).unwrap().created_id.unwrap();let added=e.to_document(&settings);
 let commands=[(0.,0.),(0.1,1.),(0.9,1.),(1.,0.)].map(|(at,value)|Command::SetClipKey{clip_id:id.clone(),property:KeyProperty::Opacity,at,value,ease:Default::default()}).to_vec();e.apply(Command::Batch{commands}).unwrap();let finaldoc=e.to_document(&settings);
 assert!(e.undo());assert_eq!(e.to_document(&settings),added);assert!(e.undo());assert_eq!(e.to_document(&settings),before);assert!(e.redo());assert_eq!(e.to_document(&settings),added);assert!(e.redo());assert_eq!(e.to_document(&settings),finaldoc);
 let bytes=serde_json::to_vec_pretty(&finaldoc).unwrap();std::fs::write(out.join("original-disclosure-project.json"),&bytes).unwrap();let json:serde_json::Value=serde_json::from_slice(&bytes).unwrap();let reopened=Editor::from_document(&json).unwrap();assert_eq!(reopened.to_document(&settings),finaldoc);
 let painter=Titles::new(&dirs);let titles=painter.clips_live(reopened.project(),360,640);assert_eq!(titles.len(),1);assert_eq!(titles[0].clip.animation.len(),4);let title=titles[0].frame.clone().unwrap();assert!(title.pixels().chunks_exact(4).any(|p|p[3]>0&&p[3]<255));assert!(title.pixels().chunks_exact(4).any(|p|p[3]==0));
 let clip=reopened.project().active().clip(&id).unwrap();assert_eq!(clip.value_at(KeyProperty::Opacity,0.5),1.);
 let mut gpu=WgpuCompositor::software().unwrap();assert!(gpu.on_software_adapter());
 for (i,at) in [0.,0.05,0.1,0.5,0.9,0.95,1.].iter().enumerate(){let alpha=clip.value_at(KeyProperty::Opacity,*at);assert!((0.0..=1.0).contains(&alpha));let mut layer=PlannedLayer::picture(detached_clip(),Arc::clone(&title));layer.opacity=alpha as f32;let mut plan=FramePlan::empty(360,640);plan.canvas=[15,23,36,255];plan.layers.push(layer);let got=gpu.render(&plan);assert!(!gpu.lost());png(out.join(format!("frame-{i:02}.png")),&got);}
 let again=painter.clips_live(reopened.project(),360,640);assert_eq!(again[0].frame.as_ref().unwrap().pixels(),title.pixels());
 println!("PASSnativeAddTextClip+4opacitykeysinBatch;undo2redo2documentequality;byteJSONreopen;liveTitlepaintcacheidentity;7model-key-sampledsoftwareVulkanframes;notGUI/fullplayback/exportqualification");
}
