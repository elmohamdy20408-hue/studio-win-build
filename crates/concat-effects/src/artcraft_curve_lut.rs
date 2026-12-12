// SPDX-License-Identifier: MIT
// Copyright (c) 2026 ArtCraft Team and the FilmCraft contributors
// Modified for Elmohamdy Studio: bounded validation and explicit Studio
// parameter-map adapter. No existing curve serialization/evaluation replaced.
// See third-party/artcraft-filmcraft-curves/PROVENANCE.json.

//! FilmCraft's monotone, periodic hue, and straight-axis saturation LUT kernels.
//! This module is a port foundation, not a wired grading tool or UI restoration.
//! Existing Studio curves use f64/slopes and linear out-of-range extension;
//! these LUTs use f32 and flat endpoints. Do not silently substitute one for the other.

use std::collections::BTreeMap;

/// Maximum LUT samples accepted from a caller.
pub const MAX_SAMPLES: usize = 65_536;
/// Maximum control points, bounding hue expansion and sorting work.
pub const MAX_POINTS: usize = 1024;
/// Invalid inputs are refused before allocation or upstream evaluation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CurveError {
    /// A LUT needs at least two samples and cannot exceed MAX_SAMPLES.
    SampleCount,
    /// More than MAX_POINTS control points.
    PointCount,
    /// A point or coordinate is not finite or cannot fit in f32.
    NonFinite,
    /// Finite y is outside the adapter safety range (-1e6..=1e6).
    NumericRange,
    /// Input x coordinates must be in the normalized unit interval.
    Domain,
    /// One x/y field of a Studio parameter-map pair is absent.
    MissingCoordinate,
}
fn validate(points: &[[f32; 2]], n: usize) -> Result<(), CurveError> {
    if !(2..=MAX_SAMPLES).contains(&n) { return Err(CurveError::SampleCount); }
    if points.len() > MAX_POINTS { return Err(CurveError::PointCount); }
    for p in points {
        if !p[0].is_finite() || !p[1].is_finite() { return Err(CurveError::NonFinite); }
        if p[1].abs() > 1.0e6 { return Err(CurveError::NumericRange); }
        if !(0.0..=1.0).contains(&p[0]) { return Err(CurveError::Domain); }
    }
    Ok(())
}
/// Tone/RGB LUT: empty means identity; one point means a flat curve.
pub fn curve_lut(points: &[[f32; 2]], n: usize) -> Result<Vec<f32>, CurveError> {
    validate(points, n)?;
    Ok(curve_lut_unchecked(points, n))
}
/// Hue LUT: empty means no adjustment. Both end samples represent red.
pub fn hue_lut(points: &[[f32; 2]], n: usize) -> Result<Option<Vec<f32>>, CurveError> {
    validate(points, n)?;
    // x=0 and x=1 denote the same hue. Refuse contradictory seam values.
    for a in points.iter().filter(|p| p[0] < 1e-6) {
        for b in points.iter().filter(|p| p[0] > 1.0-1e-6) {
            if (a[1]-b[1]).abs()>1e-6 { return Err(CurveError::Domain); }
        }
    }
    Ok(hue_lut_unchecked(points, n))
}
/// Straight-axis Luma/Saturation-vs-Saturation LUT; empty means no adjustment.
pub fn vs_sat_lut(points: &[[f32; 2]], n: usize) -> Result<Option<Vec<f32>>, CurveError> {
    validate(points, n)?;
    Ok(vs_sat_lut_unchecked(points, n))
}
/// Read Studio's `<key>.<i>.x/y` pairs without writing or migrating the map.
/// max_points must come from the accepted Studio schema (currently 8), not
/// this module's larger computational bound. Stored order and values remain
/// intact until the upstream kernel sorts/deduplicates its private copy.
/// Unlike Studio's curve_points, zero/one point is NOT normalized to identity.
/// The caller must explicitly select the desired semantics before wiring.
pub fn points_from_studio(
    values: &BTreeMap<String, f64>, key: &str, max_points: usize,
) -> Result<Vec<[f32; 2]>, CurveError> {
    if max_points > MAX_POINTS { return Err(CurveError::PointCount); }
    let mut points = Vec::new();
    for i in 0..max_points {
        let x = values.get(&format!("{key}.{i}.x"));
        let y = values.get(&format!("{key}.{i}.y"));
        match (x,y) {
            (None,None) => {},
            (Some(x),Some(y)) => {
                let p = [*x as f32,*y as f32];
                if !x.is_finite() || !y.is_finite() || !p[0].is_finite() || !p[1].is_finite() {
                    return Err(CurveError::NonFinite);
                }
                if !(0.0..=1.0).contains(x) { return Err(CurveError::Domain); }
                points.push(p);
            },
            _ => return Err(CurveError::MissingCoordinate),
        }
    }
    Ok(points)
}

/// Monotone cubic (Fritsch–Carlson) interpolation through sorted control points, as a LUT of `n`
/// entries over x ∈ [0, 1]. Monotone curves never overshoot, which keeps tone curves well-behaved.
fn curve_lut_unchecked(points: &[[f32; 2]], n: usize) -> Vec<f32> {
    let mut pts: Vec<[f32; 2]> = points.to_vec();
    pts.sort_by(|a, b| a[0].total_cmp(&b[0]));
    pts.dedup_by(|a, b| (a[0] - b[0]).abs() < 1e-6);
    if pts.len() < 2 {
        let y = pts.first().map_or(0.0, |p| p[1]);
        return if pts.is_empty() { (0..n).map(|i| i as f32 / (n - 1) as f32).collect() } else { vec![y; n] };
    }
    let m = pts.len();
    let d: Vec<f32> = (0..m - 1).map(|i| (pts[i + 1][1] - pts[i][1]) / (pts[i + 1][0] - pts[i][0]).max(1e-6)).collect();
    let mut t = vec![0f32; m];
    t[0] = d[0];
    t[m - 1] = d[m - 2];
    for i in 1..m - 1 {
        t[i] = if d[i - 1] * d[i] <= 0.0 { 0.0 } else { (d[i - 1] + d[i]) / 2.0 };
    }
    for i in 0..m - 1 {
        if d[i].abs() < 1e-9 {
            t[i] = 0.0;
            t[i + 1] = 0.0;
            continue;
        }
        let a = t[i] / d[i];
        let b = t[i + 1] / d[i];
        let h = a * a + b * b;
        if h > 9.0 {
            let k = 3.0 / h.sqrt();
            t[i] = k * a * d[i];
            t[i + 1] = k * b * d[i];
        }
    }
    (0..n)
        .map(|j| {
            let x = j as f32 / (n - 1) as f32;
            if x <= pts[0][0] {
                return pts[0][1];
            }
            if x >= pts[m - 1][0] {
                return pts[m - 1][1];
            }
            let i = pts.partition_point(|p| p[0] <= x) - 1;
            let hh = pts[i + 1][0] - pts[i][0];
            let u = (x - pts[i][0]) / hh;
            let (h00, h10, h01, h11) = (2.0 * u * u * u - 3.0 * u * u + 1.0, u * u * u - 2.0 * u * u + u, -2.0 * u * u * u + 3.0 * u * u, u * u * u - u * u);
            h00 * pts[i][1] + h10 * hh * t[i] + h01 * pts[i + 1][1] + h11 * hh * t[i + 1]
        })
        .collect()
}

/// Periodic (hue) curve: points around the colour wheel, neutral 0.5 where there are none.
/// Entry `i` of the `n` entries is the curve at hue `i / (n - 1)`, so the first and last entries
/// are both red and equal.
fn hue_lut_unchecked(points: &[[f32; 2]], n: usize) -> Option<Vec<f32>> {
    if points.is_empty() {
        return None;
    }
    // wrap: repeat points one period left and right, map -1..2 onto 0..1 and sample it with
    // 3n - 2 entries, whose spacing is exactly one n-entry step over 0..1: entries n-1 ..= 2n-2
    // are hues 0 ..= 1
    let mut ext = Vec::new();
    for off in [-1.0f32, 0.0, 1.0] {
        for p in points {
            ext.push([(p[0] + off + 1.0) / 3.0, p[1]]);
        }
    }
    let lut = curve_lut_unchecked(&ext, 3 * n - 2);
    Some(lut[n - 1..2 * n - 1].to_vec())
}

/// Color Grading's other "vs Sat" curves (Luma vs Sat, Sat vs Sat): neutral 0.5 where there are no
/// points, like the hue curves, but over a straight 0..1 axis. Black and white are not neighbours,
/// so the curve does not wrap; it stays flat beyond its outermost points.
fn vs_sat_lut_unchecked(points: &[[f32; 2]], n: usize) -> Option<Vec<f32>> {
    (!points.is_empty()).then(|| curve_lut_unchecked(points, n))
}


#[cfg(test)]
mod tests {
    use super::*;
    fn near(a: f32,b:f32) { assert!((a-b).abs()<2e-5,"{a} != {b}"); }
    #[test] fn empty_and_single_semantics() {
        let t=curve_lut(&[],5).unwrap(); assert_eq!(t,vec![0.0,0.25,0.5,0.75,1.0]);
        assert_eq!(curve_lut(&[[0.3,0.7]],5).unwrap(),vec![0.7;5]);
        assert_eq!(hue_lut(&[],5).unwrap(),None); assert_eq!(vs_sat_lut(&[],5).unwrap(),None);
    }
    #[test] fn identity_and_reversed_input() {
        let t=curve_lut(&[[1.0,1.0],[0.0,0.0]],257).unwrap();
        for (i,v) in t.iter().enumerate() { near(*v,i as f32/256.0); }
    }
    #[test] fn flat_endpoints_not_hdr_extension() {
        let t=curve_lut(&[[0.25,0.2],[0.75,0.8]],5).unwrap();
        near(t[0],0.2);near(t[4],0.8);near(t[2],0.5);
    }
    #[test] fn monotone_no_overshoot_and_turn() {
        let t=curve_lut(&[[0.0,0.0],[0.2,0.8],[0.8,0.9],[1.0,1.0]],1024).unwrap();
        assert!(t.windows(2).all(|w| w[1]>=w[0]-1e-6));
        assert!(t.iter().all(|x| *x>=0.0 && *x<=1.0));
        let u=curve_lut(&[[0.0,0.2],[0.5,0.8],[1.0,0.2]],1025).unwrap();
        assert!(u.iter().all(|x| *x>=0.2-1e-6 && *x<=0.8+1e-6));
    }
    #[test] fn hue_wrap_and_constant() {
        let t=hue_lut(&[[0.2,0.8],[0.7,0.3]],257).unwrap().unwrap();
        near(t[0],t[256]);
        let u=hue_lut(&[[0.3,0.65]],65).unwrap().unwrap();
        for v in u {near(v,0.65);}
    }
    #[test] fn saturation_axis_does_not_wrap() {
        let t=vs_sat_lut(&[[0.2,0.1],[0.8,0.9]],17).unwrap().unwrap();
        near(t[0],0.1);near(t[16],0.9);
    }
    #[test] fn refuse_bad_and_bound_allocations() {
        assert_eq!(curve_lut(&[],0),Err(CurveError::SampleCount));
        assert_eq!(hue_lut(&[],1),Err(CurveError::SampleCount));
        assert_eq!(curve_lut(&[],MAX_SAMPLES+1),Err(CurveError::SampleCount));
        assert_eq!(curve_lut(&[[f32::NAN,0.0]],2),Err(CurveError::NonFinite));
        assert_eq!(curve_lut(&[[0.0,f32::INFINITY]],2),Err(CurveError::NonFinite));
        assert_eq!(curve_lut(&[[-0.1,0.0]],2),Err(CurveError::Domain));
        assert_eq!(curve_lut(&vec![[0.0,0.0];MAX_POINTS+1],2),Err(CurveError::PointCount));
    }
    #[test] fn duplicate_x_and_periodic_seam_policy() {
        let pts=[[0.0,0.1],[0.0,0.4],[1.0,0.4]];
        assert_eq!(curve_lut(&pts,17).unwrap(),curve_lut_unchecked(&pts,17));
        assert_eq!(hue_lut(&[[0.0,0.1],[1.0,0.9]],17),Err(CurveError::Domain));
        assert_eq!(curve_lut(&[[0.0,f32::MAX]],2),Err(CurveError::NumericRange));
    }
    #[test] fn map_is_readonly_and_holes_remain_explicit() {
        let mut m=BTreeMap::new();m.insert("c.1.x".into(),0.2);m.insert("c.1.y".into(),0.7);
        let saved=m.clone();assert_eq!(points_from_studio(&m,"c",8).unwrap(),vec![[0.2,0.7]]);assert_eq!(m,saved);
        m.remove("c.1.y");assert_eq!(points_from_studio(&m,"c",8),Err(CurveError::MissingCoordinate));
    }
    #[test] fn finite_y_overshoot_is_not_clamped() {
        let t=curve_lut(&[[0.0,-0.2],[1.0,1.2]],3).unwrap();near(t[0],-0.2);near(t[2],1.2);
    }
    #[test] fn wrapper_matches_upstream_for_valid_dense_cases() {
        for n in [2,3,17,1024] {
            let pts=[[0.0,0.0],[0.13,0.6],[0.55,0.2],[1.0,1.0]];
            assert_eq!(curve_lut(&pts,n).unwrap(),curve_lut_unchecked(&pts,n));
            let hue=[[0.1,0.2],[0.6,0.8]];
            assert_eq!(hue_lut(&hue,n).unwrap(),hue_lut_unchecked(&hue,n));
            assert_eq!(vs_sat_lut(&pts,n).unwrap(),vs_sat_lut_unchecked(&pts,n));
        }
    }
}
