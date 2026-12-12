//! Local-only decoded-original-fixture/native-compositor staged-callout probe.
//! Usage: EXAMPLE OWN_GENERATED_FIXTURE OUT. No reference video is required.
use concat_core::frame::Frame;
use concat_media::{DecodeOptions,Decoder,FrameSource,HwPolicy};
use concat_render::{Compositor,FramePlan,PlannedLayer,WgpuCompositor,detached_clip};
use concat_text::{Align,Fonts,TitleStyle};
use concat_text::elmohamdy_staged_callouts::{Layout,PreparedStack,Schedule};
use std::{sync::Arc,path::Path};
fn style(text:&str)->TitleStyle {TitleStyle{content:text.into(),font_family:"Noto Sans Arabic UI".into(),font_size:0.22,font_weight:700.0,italic:false,underline:false,strikethrough:false,color:"#ffffff".into(),align:Align::Center,stroke_width:0.0,stroke_color:"#000000".into(),shadow:false,background:"#123746dd".into(),background_radius:0.06,background_padding_x:0.08,background_padding_y:0.04,line_height:1.3,tracking:0.0,max_width:0.8,max_height:0.0,runs:vec![]}}
fn png(path:impl AsRef<Path>,frame:&Frame) {
 let mut e=png::Encoder::new(std::fs::File::create(path).unwrap(),frame.width(),frame.height());e.set_color(png::ColorType::Rgba);e.set_depth(png::BitDepth::Eight);e.write_header().unwrap().write_image_data(frame.pixels()).unwrap();
}
fn main() {
 let args=std::env::args().skip(1).collect::<Vec<_>>();assert_eq!(args.len(),2,"OWN_GENERATED_FIXTURE OUT");let out=Path::new(&args[1]);std::fs::create_dir_all(out).unwrap();
 let mut decoder=Decoder::open(&args[0],&DecodeOptions{hardware:HwPolicy::Software,..DecodeOptions::default()}).unwrap();assert_eq!((decoder.width(),decoder.height()),(360,640));
 let rows=vec![(style("ابدأ بخطوة"),vec![]),(style("ثم راجع النتيجة"),vec![]),(style("اختر بوضوح"),vec![])];
 let stack=PreparedStack::new(&Fonts::bundled(),&rows,Schedule::new(10,12,3,6,30,8).unwrap(),Layout{width:360,height:640,left:20,top:250,row_width:320,row_height:90,gap:10,slide:12}).unwrap();
 let mut gpu=WgpuCompositor::software().expect("software compositor");assert!(gpu.on_software_adapter());let mut count=0;let mut protected_pixels=0u64;let mut changed_pixels=0u64;let mut previous=None;
 while let Some(frame)=decoder.next_frame().unwrap() {
  assert!(count<80,"fixture longer than declared80frames");
  let mut plan=FramePlan::empty(360,640);plan.canvas=[0,0,0,255];plan.layers.push(PlannedLayer::picture(detached_clip(),Arc::new(frame)));
  let baseline=gpu.render(&plan);assert!(!gpu.lost());
  let pix=stack.render(count);
  let mut rgba=Vec::with_capacity(pix.data().len());for c in pix.pixels() {let c=c.demultiply();rgba.extend_from_slice(&[c.red(),c.green(),c.blue(),c.alpha()]);}
  plan.layers.push(PlannedLayer::picture(detached_clip(),Arc::new(Frame::from_rgba(360,640,rgba).unwrap())));
  let composed=gpu.render(&plan);assert!(!gpu.lost());
  for ((base,got),alpha) in baseline.pixels().chunks_exact(4).zip(composed.pixels().chunks_exact(4)).zip(pix.pixels()) {
   if alpha.alpha()==0 {assert_eq!(base,got,"changed transparent pixel at frame{count}");protected_pixels+=1;}
   else if base!=got {changed_pixels+=1;}
  }
  if (40..70).contains(&count) {if let Some(p)=&previous {assert_eq!(pix.data(),p,"hold pixels changed");}previous=Some(pix.data().to_vec());}
  if [0,13,16,28,40,55,70,74,78].contains(&count) {png(out.join(format!("frame-{count:03}.png")),&composed);}
  count+=1;
 }
 assert_eq!(count,80);assert!(changed_pixels>1000);println!("PASS80decoded original generated fixture frames;software Vulkan native compositor;{protected_pixels}fully-transparent protected pixel comparisons exact;{changed_pixels}changed overlay pixels;29consecutive hold comparisons;no GUI,camera-footage,hardware or exporter qualification");
}
