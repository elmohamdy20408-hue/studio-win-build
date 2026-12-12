// SPDX-License-Identifier: AGPL-3.0-or-later
//! CPU FilmCraft kernel -> packed shader-uniform adapter for opt-in curves.
use std::collections::BTreeMap;
use crate::manifest::{CurveLut,MAX_CURVE_POINTS};
use crate::artcraft_curve_lut::{curve_lut,hue_lut,points_from_studio};
pub const LUT_SAMPLES:usize=1024;
/// Malformed point pairs/seams are neutral, not a panic or an old tonal fallback.
/// Hue is horizontal0.5; tone is diagonal identity, each explicitly selected.
pub fn lut_for_map(values:&BTreeMap<String,f64>,key:&str,domain:CurveLut)->Vec<f32> {
    let neutral=|| match domain {
        CurveLut::Tone=>(0..LUT_SAMPLES).map(|i|i as f32/(LUT_SAMPLES-1) as f32).collect(),
        CurveLut::Hue=>vec![0.5;LUT_SAMPLES],
    };
    let Ok(p)=points_from_studio(values,key,MAX_CURVE_POINTS) else {return neutral();};
    match domain {
        CurveLut::Tone=>curve_lut(&p,LUT_SAMPLES).unwrap_or_else(|_|neutral()),
        CurveLut::Hue=>hue_lut(&p,LUT_SAMPLES).ok().flatten().unwrap_or_else(neutral),
    }
}
#[cfg(test)] mod tests {
    use super::*;
    #[test] fn neutral_domains_differ() {
        let v=BTreeMap::new();let t=lut_for_map(&v,"c",CurveLut::Tone);let h=lut_for_map(&v,"c",CurveLut::Hue);
        assert_eq!((t[0],t[1023]),(0.0,1.0));assert!(h.iter().all(|v|*v==0.5));
    }
    #[test] fn one_hue_point_is_constant() {
        let v=BTreeMap::from([("c.0.x".into(),0.3),("c.0.y".into(),0.8)]);
        assert!(lut_for_map(&v,"c",CurveLut::Hue).iter().all(|v|(*v-0.8).abs()<1e-6));
    }
    #[test] fn malformed_is_finite_neutral() {
        let v=BTreeMap::from([("c.0.x".into(),f64::NAN)]);
        assert!(lut_for_map(&v,"c",CurveLut::Hue).iter().all(|v|*v==0.5));
    }
}
