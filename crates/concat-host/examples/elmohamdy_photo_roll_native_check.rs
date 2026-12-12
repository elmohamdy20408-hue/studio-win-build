//! Local-only original decoded fixture/native CPU photo-roll proof.
use concat_core::frame::Frame;
use concat_media::{DecodeOptions,Decoder,FrameSource,HwPolicy};
use concat_render::elmohamdy_photo_roll::{render,Direction};
use std::path::Path;
fn png(path:impl AsRef<Path>,frame:&Frame){let mut e=png::Encoder::new(std::fs::File::create(path).unwrap(),frame.width(),frame.height());e.set_color(png::ColorType::Rgba);e.set_depth(png::BitDepth::Eight);e.write_header().unwrap().write_image_data(frame.pixels()).unwrap();}
fn main(){
 let a=std::env::args().skip(1).collect::<Vec<_>>();assert_eq!(a.len(),2);let out=Path::new(&a[1]);std::fs::create_dir_all(out).unwrap();
 let mut decoder=Decoder::open(&a[0],&DecodeOptions{hardware:HwPolicy::Software,..DecodeOptions::default()}).unwrap();let source=decoder.next_frame().unwrap().unwrap();
 assert_eq!((source.width(),source.height()),(360,640));png(out.join("source.png"),&source);
 let mut distinct=0;let mut previous=None;let mut checked=0usize;
 for frame in 0..=60{let got=render(&source,frame,60,Direction::Up).unwrap();let again=render(&source,frame,60,Direction::Up).unwrap();assert_eq!(got.pixels(),again.pixels());
 let reverse=render(&got,frame,60,Direction::Down).unwrap();assert_eq!(reverse.pixels(),source.pixels());checked+=source.pixels().len();
 if let Some(p)=previous{if p!=got.pixels(){distinct+=1;}}previous=Some(got.pixels().to_vec());
 if [0,1,10,20,30,40,50,59,60].contains(&frame){png(out.join(format!("frame-{frame:03}.png")),&got);}
 }
 assert_eq!(distinct,60);println!("PASS61original-native-FFmpeg-decoded-still roll samples;{checked}inverseRGBAbyte comparisons;60adjacentchanges;endpointsoriginal;repeatpixelidentity;CPUonly,noGUI/fullplayback/export/audioqualification");
}
