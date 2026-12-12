// SPDX-License-Identifier: AGPL-3.0-or-later
//! Seven scalar controls -> LightCraft parametric 1024LUT, no project mutation.
use std::collections::BTreeMap;
use crate::artcraft_light_parametric::{ParametricCurve,ToneCurve};
pub fn lut_for_values(v:&BTreeMap<String,f64>)->Vec<f32> {
    let get=|key:&str,default:f64|v.get(key).copied().filter(|v|v.is_finite()).unwrap_or(default);
    ParametricCurve::new(&ToneCurve{shadows:get("shadows",0.0),darks:get("darks",0.0),lights:get("lights",0.0),highlights:get("highlights",0.0),
        split_shadows:get("split_shadows",25.0),split_mid:get("split_mid",50.0),split_highlights:get("split_highlights",75.0)}).to_lut()
}
#[cfg(test)] mod tests {
    use super::*;
    #[test] fn defaults_identity_and_hostile_finite() {let v=BTreeMap::new();let l=lut_for_values(&v);assert_eq!(l.len(),1024);for(i,x) in l.iter().enumerate(){assert!((*x-i as f32/1023.0).abs()<1e-6);}let v=BTreeMap::from([("lights".into(),f64::NAN),("split_mid".into(),f64::INFINITY)]);assert_eq!(l,lut_for_values(&v));}
    #[test] fn all_numeric_bounds_finite_monotone() {for a in [-100.0,100.0] {for s in [0.0,100.0] {let mut v=BTreeMap::new();for k in ["shadows","darks","lights","highlights"] {v.insert(k.into(),a);}for k in ["split_shadows","split_mid","split_highlights"]{v.insert(k.into(),s);}let l=lut_for_values(&v);assert!(l.iter().all(|x|x.is_finite()&&(0.0..=1.0).contains(x)));assert!(l.windows(2).all(|w|w[1]>=w[0]));}}}
}
