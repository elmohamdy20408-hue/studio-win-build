// SPDX-License-Identifier: AGPL-3.0-or-later
// Elmohamdy Studio additive adapter. Kernel attribution in artcraft_mask.rs.

//! Adapter into Studio's existing alpha-matte Frame contract.
//! No RGB/transfer conversion: white RGB and linear alpha encode coverage.
//! These are NOT FilmCraft clip-space project paths. The caller must first
//! resolve polygons into final picture-space pixel coordinates (PlannedLayer
//! mask is sampled by in.pic, not source in.uv). It must account for crop,
//! warp, flips and fitted-picture geometry before calling this function.
//! No keyframes, document fields or editor callbacks are added here.

use std::sync::Arc;
use concat_core::frame::{Depth, Frame, MAX_SIDE};
use crate::artcraft_mask::{self, FlatMask, MaskError, MAX_PIXELS};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MatteError { Dimensions, ExistingDepth, ExistingSize, Kernel(MaskError), Allocation }

/// Produce a matte for `PlannedLayer.mask`, multiplying a prior alpha matte.
/// Existing analytical ShapeMask remains separate and must be left untouched.
/// An existing matte with a different size is refused, not silently resampled.
/// Deep matte input is refused; this function never tone-maps an HDR source.
/// None/no-active returns the same existing Arc without allocation or ID changes.
pub fn picture_space_matte(
    masks: &[FlatMask], width: u32, height: u32, existing: Option<&Arc<Frame>>,
) -> Result<Option<Arc<Frame>>, MatteError> {
    if width==0 || height==0 || width>MAX_SIDE || height>MAX_SIDE {return Err(MatteError::Dimensions);}
    let size=(width as usize).checked_mul(height as usize).filter(|n| *n<=MAX_PIXELS).ok_or(MatteError::Dimensions)?;
    if let Some(old)=existing {
        if old.depth()!=Depth::Eight {return Err(MatteError::ExistingDepth);}
        if old.width()!=width || old.height()!=height || old.pixels().len()!=size*4 {
            return Err(MatteError::ExistingSize);
        }
    }
    let Some(cov)=artcraft_mask::coverage(masks,width as usize,height as usize).map_err(MatteError::Kernel)? else {
        return Ok(existing.cloned());
    };
    let mut bytes=Vec::new();
    bytes.try_reserve_exact(size*4).map_err(|_|MatteError::Allocation)?;
    for (i,c) in cov.iter().enumerate() {
        let old=existing.map_or(1.0,|f|f.pixels()[i*4+3] as f32/255.0);
        // Alpha is not gamma encoded; preserve straight RGB representation.
        let alpha=(c*old*255.0).round().clamp(0.0,255.0) as u8;
        bytes.extend_from_slice(&[255,255,255,alpha]);
    }
    Frame::from_rgba(width,height,bytes).map(|f|Some(Arc::new(f))).ok_or(MatteError::Dimensions)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::artcraft_mask::{FlatMask,MaskMode};
    fn full() -> FlatMask {FlatMask{pts:vec![[-10.0,-10.0],[10.0,-10.0],[10.0,10.0],[-10.0,10.0]],feather:0.0,expansion:0.0,opacity:1.0,inverted:false,mode:MaskMode::Add}}
    #[test] fn neutral_retains_identity_and_pixels() {
        let old=Arc::new(Frame::black(2,2));
        let got=picture_space_matte(&[],2,2,Some(&old)).unwrap().unwrap();
        assert!(Arc::ptr_eq(&old,&got));assert_eq!(old.id(),got.id());
        assert!(picture_space_matte(&[],2,2,None).unwrap().is_none());
    }
    #[test] fn writes_coverage_to_alpha_only() {
        let mut m=full();m.opacity=0.5;
        let got=picture_space_matte(&[m],2,2,None).unwrap().unwrap();
        for p in got.pixels().chunks_exact(4) {assert_eq!(p,&[255,255,255,128]);}
    }
    #[test] fn old_alpha_multiplied_once_and_never_modified() {
        let old=Arc::new(Frame::from_rgba(2,1,vec![10,20,30,128,40,50,60,0]).unwrap());let id=old.id();let saved=old.pixels().to_vec();
        let mut m=full();m.opacity=0.5;
        let got=picture_space_matte(&[m],2,1,Some(&old)).unwrap().unwrap();
        assert_eq!(got.pixels(),&[255,255,255,64,255,255,255,0]);
        assert_eq!(old.pixels(),saved);assert_eq!(old.id(),id);assert_ne!(got.id(),id);
    }
    #[test] fn dimensions_and_existing_mismatch_refused() {
        assert_eq!(picture_space_matte(&[],0,1,None),Err(MatteError::Dimensions));
        let old=Arc::new(Frame::black(1,1));
        assert_eq!(picture_space_matte(&[],2,1,Some(&old)),Err(MatteError::ExistingSize));
    }
    #[test] fn deep_matte_refused_not_reinterpreted() {
        use concat_core::frame::Signal;
        let old=Arc::new(Frame::from_rgba64(1,1,vec![0;8],Signal::Pq).unwrap());
        assert_eq!(picture_space_matte(&[],1,1,Some(&old)),Err(MatteError::ExistingDepth));
    }
    #[test] fn corrupt_geometry_leaves_old_untouched() {
        let old=Arc::new(Frame::black(2,2));let saved=old.pixels().to_vec();let id=old.id();let mut m=full();m.opacity=f32::NAN;
        assert_eq!(picture_space_matte(&[m],2,2,Some(&old)),Err(MatteError::Kernel(MaskError::Geometry)));
        assert_eq!(old.pixels(),saved);assert_eq!(old.id(),id);
    }
}
