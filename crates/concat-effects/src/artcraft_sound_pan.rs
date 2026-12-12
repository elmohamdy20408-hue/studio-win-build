// SPDX-License-Identifier: MIT
// Copyright (c) 2026 ArtCraft Team and the SoundCraft contributors
//! Mono-to-stereo pan laws and the surround (multichannel) panner.

use std::f32::consts::FRAC_PI_4;

/// Attenuation of a centered signal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum PanLaw {
    /// Constant power: -3 dB at center.
    #[default]
    Minus3,
    /// Compromise: -4.5 dB at center.
    Minus4_5,
    /// Constant voltage: -6 dB at center.
    Minus6,
    /// Balance: 0 dB at center, the far side fades out linearly.
    Zero,
}

impl PanLaw {
    /// Center attenuation in dB (negative).
    pub fn center_db(self) -> f32 {
        match self {
            PanLaw::Minus3 => -3.0,
            PanLaw::Minus4_5 => -4.5,
            PanLaw::Minus6 => -6.0,
            PanLaw::Zero => 0.0,
        }
    }
}

/// Left/right gains for `pan` in -1 (hard left) ..= 1 (hard right). NaN pans center.
pub fn gains(pan: f32, law: PanLaw) -> (f32, f32) {
    let pan = if pan.is_nan() { 0.0 } else { pan.clamp(-1.0, 1.0) };
    if law == PanLaw::Zero {
        return ((1.0 - pan).min(1.0), (1.0 + pan).min(1.0));
    }
    let theta = (pan + 1.0) * FRAC_PI_4;
    let (l, r) = (theta.cos().max(0.0), theta.sin().max(0.0));
    // cos(pi/4) = -3.0103 dB; raise to a power to reach the requested center level.
    let exp = law.center_db() / -3.010_3;
    let l = if pan <= -1.0 { 1.0 } else { l.powf(exp) };
    let r = if pan >= 1.0 { 1.0 } else { r.powf(exp) };
    (l, r)
}


#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum PanError { Size,NonFinite,WorkBudget }
/// Caller explicitly opts into MONO-to-interleaved-STEREO, never balance on existing stereo.
/// Entire input validated first. No allocation/host/plugin/decode work here.
pub fn mono_to_stereo(input:&[f32],out:&mut [f32],pan:f32,law:PanLaw)->Result<(),PanError> {
    if input.len()>1_048_576 {return Err(PanError::WorkBudget);}
    if input.len().checked_mul(2)!=Some(out.len()) {return Err(PanError::Size);}
    if input.iter().any(|v|!v.is_finite()) {return Err(PanError::NonFinite);}
    let (l,r)=gains(pan,law);
    for (v,p) in input.iter().zip(out.chunks_exact_mut(2)) {p[0]=v*l;p[1]=v*r;}
    Ok(())
}
#[cfg(test)] mod tests {
    use super::*;
    #[test] fn four_laws_center_and_hard_edges() {for law in [PanLaw::Minus3,PanLaw::Minus4_5,PanLaw::Minus6,PanLaw::Zero] {let(l,r)=gains(0.0,law);assert!((20.0*l.log10()-law.center_db()).abs()<0.02);assert!((l-r).abs()<1e-6);let(l,r)=gains(-1.0,law);assert!((l-1.0).abs()<1e-6&&r.abs()<1e-6);}}
    #[test] fn nan_pan_centers_and_infinite_clamps() {assert_eq!(gains(f32::NAN,PanLaw::Minus3),gains(0.0,PanLaw::Minus3));let(l,r)=gains(f32::INFINITY,PanLaw::Zero);assert_eq!((l,r),(0.0,1.0));}
    #[test] fn stereo_sample_order_not_summed_or_normalized() {let mut out=[0.0;4];mono_to_stereo(&[0.5,-0.5],&mut out,-1.0,PanLaw::Zero).unwrap();assert_eq!(out,[0.5,0.0,-0.5,0.0]);}
    #[test] fn invalid_does_not_partially_write() {let mut out=[9.0;4];assert_eq!(mono_to_stereo(&[0.5,f32::NAN],&mut out,0.0,PanLaw::Zero),Err(PanError::NonFinite));assert_eq!(out,[9.0;4]);}
}
