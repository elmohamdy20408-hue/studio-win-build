// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bounded Frame -> EffectCraft sparse KLT/RANSAC engine adapter.
//! No project keyframes, track application, editor action, masks or decoder IO.
//! Full-frame pixel-edge coordinates only, identical dimensions in both frames.
//! Input Frame RGBA8 SDR BT1886 converted to premultiplied linear Rec709 luma.
//! Not upstream/HDR tracking parity; deep frames deliberately refused.
mod plane;
mod klt;
mod fit;
mod solve;
pub use fit::Model;
use concat_core::frame::{Depth,Frame,Signal,MAX_SIDE};
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum TrackError { Dimensions,Depth,Signal }
#[derive(Clone,Debug)]
pub struct Motion {
    /// Source-to-destination full-frame pixel homography, not a Studio Warp.
    pub matrix:[[f64;3];3],
    pub detected:usize,pub tracked:usize,pub inliers:usize,pub rms:f64,
    pub source:Vec<[f64;2]>,pub destination:Vec<[f64;2]>,
}
fn dimensions(f:&Frame)->Result<(),TrackError> {
    let (w,h)=(f.width(),f.height());
    if w<16 || h<16 || w>MAX_SIDE || h>MAX_SIDE || w as u64*h as u64>16_777_216 {return Err(TrackError::Dimensions);}
    if f.depth()!=Depth::Eight {return Err(TrackError::Depth);}
    if f.signal()!=Signal::Sdr {return Err(TrackError::Signal);}
    if f.pixels().len()!=w as usize*h as usize*4 {return Err(TrackError::Dimensions);}
    Ok(())
}
fn linear_premul_luma(px:&[u8])->f32 {
    let a=px[3] as f32/255.0;
    (0.2126*(px[0] as f32/255.0).powf(2.4)
    +0.7152*(px[1] as f32/255.0).powf(2.4)
    +0.0722*(px[2] as f32/255.0).powf(2.4))*a
}
fn pyramid(f:&Frame)->klt::GrayPyramid {
    let factor=klt::analysis_factor(f.width(),f.height(),512);
    let (w,h)=(f.width() as usize,f.height() as usize);
    let (aw,ah)=(w.div_ceil(factor),h.div_ceil(factor));
    let mut p=plane::Plane::new(aw,ah,1);
    for y in 0..ah {for x in 0..aw {
        let(mut sum,mut n)=(0.0,0usize);
        for yy in y*factor..((y+1)*factor).min(h) {for xx in x*factor..((x+1)*factor).min(w) {
            let i=(yy*w+xx)*4;sum+=linear_premul_luma(&f.pixels()[i..i+4]);n+=1;
        }}
        p.data[y*aw+x]=sum/n as f32;
    }}
    klt::GrayPyramid::from_plane(p,[0.0,0.0],factor as f64,3)
}
/// Detect <=160 corners,3extra pyramid levels, fixed bounded LK20iterations,
/// FB1analysispx, RANSAC256iterations/2sourcepx. None means insufficient fit.
/// This does not mutate Frame, timeline or any tracking/animation state.
pub fn track_frames(a:&Frame,b:&Frame,model:Model)->Result<Option<Motion>,TrackError> {
    dimensions(a)?;dimensions(b)?;
    if !a.same_size_as(b) {return Err(TrackError::Dimensions);}
    let pa=pyramid(a);let pb=pyramid(b);
    let opts=klt::CornerOpts{max_features:160,..Default::default()};
    let pts=klt::good_features(&pa,&opts,None);
    let detected=pts.len();
    if detected<model.min_points() {return Ok(None);}
    let found=klt::track(&pa,&pb,&pts,None,&klt::LkOpts::default());
    let(src,dst):(Vec<_>,Vec<_>)=pts.iter().zip(found).filter_map(|(p,q)|q.map(|q|(pa.to_layer(*p),pb.to_layer(q)))).unzip();
    let Some(f)=fit::ransac(model,&src,&dst,2.0,256,0x456c6d6f68616d64) else {return Ok(None);};
    if f.inlier_count()<model.min_points() || !f.rms.is_finite() {return Ok(None);}
    Ok(Some(Motion{matrix:f.h.0,detected,tracked:src.len(),inliers:f.inlier_count(),rms:f.rms,source:src,destination:dst}))
}
#[cfg(test)] mod tests {
    use super::*;
    #[test] fn frame_conversion_obeys_alpha_and_bt1886() {
        assert_eq!(linear_premul_luma(&[255,0,255,0]),0.0);
        assert!((linear_premul_luma(&[128,128,128,255])-(128.0f32/255.0).powf(2.4)).abs()<1e-6);
    }
    #[test] fn deep_and_dimensions_refused_without_writes() {
        let a=Frame::black(16,16);let b=Frame::black(17,16);let id=a.id();
        assert_eq!(track_frames(&a,&b,Model::Translation).unwrap_err(),TrackError::Dimensions);
        let d=Frame::from_rgba64(16,16,vec![0;16*16*8],Signal::Pq).unwrap();
        assert_eq!(track_frames(&d,&d,Model::Translation).unwrap_err(),TrackError::Depth);assert_eq!(a.id(),id);
    }
    #[test] fn flat_or_invisible_frames_have_no_track() {
        let a=Frame::black(32,32);assert!(track_frames(&a,&a,Model::Similarity).unwrap().is_none());
        let a=Frame::from_rgba(32,32,(0..32*32).flat_map(|i|[(i%255) as u8,255,0,0]).collect()).unwrap();
        assert!(track_frames(&a,&a,Model::Translation).unwrap().is_none());
    }
    #[test] fn textured_identity_has_identity_fit() {
        let mut a=Frame::black(96,96);
        for y in 0..96 {for x in 0..96 {
            let v=(128.0+40.0*((x as f32)*0.37).sin()*((y as f32)*0.29).cos()+30.0*((x+y) as f32*0.19).sin()).clamp(0.0,255.0) as u8;
            a.set_pixel(x,y,[v,v,v,255]);
        }}
        let m=track_frames(&a,&a,Model::Translation).unwrap().expect("textured identity fit");
        assert!(m.inliers>=4);assert!(m.rms<1e-5);assert!(m.matrix[0][2].abs()<1e-5&&m.matrix[1][2].abs()<1e-5);
    }
}
