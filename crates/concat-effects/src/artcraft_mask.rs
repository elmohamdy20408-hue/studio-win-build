// SPDX-License-Identifier: MIT
// Copyright (c) 2026 ArtCraft Team and the FilmCraft contributors
// Modified for Elmohamdy Studio: std-only bounded flat-polygon adapter.
// See third-party/artcraft-filmcraft-masks/PROVENANCE.json.

//! FilmCraft mask rasterization foundation. Clip-space keyframe/path flattening,
//! editor actions, document fields, compositor textures and GPU paths are NOT wired.
//! Coordinates are working-image pixel edges; evaluation samples pixel centres.
//! Positive expansion grows the polygon. Premultiplied linear RGBA only for mix/scale.

/// Candidate safety limits, not Studio document format or product limits.
pub const MAX_PIXELS: usize = 16_777_216;
pub const MAX_VERTICES: usize = 8192;
pub const MAX_MASKS: usize = 64;
pub const MAX_EDGE_PIXEL_WORK: usize = 134_217_728;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MaskError { Dimensions, WorkBudget, Geometry, PixelData, Allocation }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MaskMode {
    /// Ignored (kept for the user to switch back on).
    None,
    /// Union: `a + m − a·m`.
    Add,
    /// `a · (1 − m)`.
    Subtract,
    /// `a · m`.
    Intersect,
    /// `max(a, m)`.
    Lighten,
    /// `min(a, m)`.
    Darken,
    /// `a + m − 2·a·m`.
    Difference,
}

impl MaskMode {
    /// Combine accumulated coverage `a` with this mask's coverage `m`.
    pub fn combine(self, a: f32, m: f32) -> f32 {
        match self {
            MaskMode::None => a,
            MaskMode::Add => a + m - a * m,
            MaskMode::Subtract => a * (1.0 - m),
            MaskMode::Intersect => a * m,
            MaskMode::Lighten => a.max(m),
            MaskMode::Darken => a.min(m),
            MaskMode::Difference => a + m - 2.0 * a * m,
        }
    }
    /// Starting value when this is the first active mask: additive modes start from nothing,
    /// subtractive ones from the full frame.
    pub fn start(self) -> f32 {
        match self {
            MaskMode::Subtract | MaskMode::Intersect | MaskMode::Darken => 1.0,
            _ => 0.0,
        }
    }
}

/// One mask ready for rasterizing, in working-image pixels.
#[derive(Clone, Debug, PartialEq)]
pub struct FlatMask {
    /// Closed polygon (last vertex connects to the first).
    pub pts: Vec<[f32; 2]>,
    pub feather: f32,
    pub expansion: f32,
    /// 0..1.
    pub opacity: f32,
    pub inverted: bool,
    pub mode: MaskMode,
}

/// The falloff of a signed (expanded) distance for a feather width.
#[inline]
pub fn falloff(s: f32, feather: f32) -> f32 {
    let w = feather.max(1.0);
    let u = (s / w + 0.5).clamp(0.0, 1.0);
    let smooth = u * u * (3.0 - 2.0 * u);
    u + (smooth - u) * feather.min(1.0)
}

/// Distance band beyond which coverage is saturated (0 or 1).
fn band(m: &FlatMask) -> f32 {
    m.expansion.abs() + m.feather.max(1.0) * 0.5 + 1.0
}

#[inline]
fn seg_dist2(px: f32, py: f32, a: [f32; 2], b: [f32; 2]) -> f32 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let (qx, qy) = (px - a[0], py - a[1]);
    let l2 = dx * dx + dy * dy;
    let t = if l2 > 0.0 { ((qx * dx + qy * dy) / l2).clamp(0.0, 1.0) } else { 0.0 };
    let (ex, ey) = (qx - dx * t, qy - dy * t);
    ex * ex + ey * ey
}

/// Coverage of one mask for row `y` into `out` (length = width). Reference per-row algorithm:
/// winding from the row's sorted edge crossings, distance only against edges within the band.
fn mask_row(m: &FlatMask, y: usize, out: &mut [f32]) {
    let n = m.pts.len();
    let py = y as f32 + 0.5;
    let b = band(m);
    let value = |sd: f32| {
        let c = falloff(sd + m.expansion, m.feather);
        m.opacity * if m.inverted { 1.0 - c } else { c }
    };
    if n < 3 {
        out.fill(value(-b));
        return;
    }
    // crossings of the scanline with the polygon edges (x, direction)
    let mut cross: Vec<(f32, i32)> = Vec::new();
    // edges within the band of this row: (a, b, min x, max x)
    let mut near: Vec<([f32; 2], [f32; 2], f32, f32)> = Vec::new();
    for i in 0..n {
        let a = m.pts[i];
        let c = m.pts[(i + 1) % n];
        if (a[1] <= py) != (c[1] <= py) {
            let t = (py - a[1]) / (c[1] - a[1]);
            cross.push((a[0] + (c[0] - a[0]) * t, if c[1] > a[1] { 1 } else { -1 }));
        }
        if py >= a[1].min(c[1]) - b && py <= a[1].max(c[1]) + b {
            near.push((a, c, a[0].min(c[0]) - b, a[0].max(c[0]) + b));
        }
    }
    cross.sort_by(|p, q| p.0.total_cmp(&q.0));
    let mut ci = 0;
    let mut wind = 0;
    let b2 = b * b;
    for (x, o) in out.iter_mut().enumerate() {
        let px = x as f32 + 0.5;
        while ci < cross.len() && cross[ci].0 < px {
            wind += cross[ci].1;
            ci += 1;
        }
        let inside = wind != 0;
        let mut d2 = b2;
        for (a, c, x0, x1) in &near {
            if px >= *x0 && px <= *x1 {
                d2 = d2.min(seg_dist2(px, py, *a, *c));
            }
        }
        let d = d2.sqrt();
        *o = value(if inside { d } else { -d });
    }
}

/// Combined coverage of `masks` over a `w`×`h` image, or `None` when there is no active mask
/// (the effect applies everywhere).
fn coverage_unchecked(masks: &[FlatMask], w: usize, h: usize) -> Option<Vec<f32>> {
    let first = masks.iter().find(|m| m.mode != MaskMode::None)?;
    let start = first.mode.start();
    let mut acc = Vec::new();
    acc.try_reserve_exact(w * h).ok()?;
    acc.resize(w * h, start);
    if w == 0 {
        return Some(acc);
    }
    for (y, row) in acc.chunks_mut(w).enumerate() {
        let mut tmp = vec![0.0f32; w];
        for m in masks.iter().filter(|m| m.mode != MaskMode::None) {
            mask_row(m, y, &mut tmp);
            for (a, v) in row.iter_mut().zip(&tmp) {
                *a = m.mode.combine(*a, *v).clamp(0.0, 1.0);
            }
        }
    }
    Some(acc)
}

/// Brute-force coverage of one pixel (every edge; the definition the row algorithm and the WGSL
/// shader implement). For tests and documentation.
fn coverage_at_unchecked(masks: &[FlatMask], x: f32, y: f32) -> Option<f32> {
    let first = masks.iter().find(|m| m.mode != MaskMode::None)?;
    let mut acc = first.mode.start();
    for m in masks.iter().filter(|m| m.mode != MaskMode::None) {
        let n = m.pts.len();
        let mut wind = 0;
        let mut d2 = f32::INFINITY;
        for i in 0..n {
            let a = m.pts[i];
            let c = m.pts[(i + 1) % n];
            if (a[1] <= y) != (c[1] <= y) {
                let t = (y - a[1]) / (c[1] - a[1]);
                if a[0] + (c[0] - a[0]) * t < x {
                    wind += if c[1] > a[1] { 1 } else { -1 };
                }
            }
            d2 = d2.min(seg_dist2(x, y, a, c));
        }
        let d = if n < 3 { band(m) } else { d2.sqrt().min(band(m)) };
        let sd = if wind != 0 && n >= 3 { d } else { -d };
        let c = falloff(sd + m.expansion, m.feather);
        let v = m.opacity * if m.inverted { 1.0 - c } else { c };
        acc = m.mode.combine(acc, v).clamp(0.0, 1.0);
    }
    Some(acc)
}


fn validate(masks: &[FlatMask], w: usize, h: usize) -> Result<usize, MaskError> {
    let size=w.checked_mul(h).filter(|n| *n<=MAX_PIXELS).ok_or(MaskError::Dimensions)?;
    if w>65536 || h>65536 || masks.len()>MAX_MASKS {return Err(MaskError::Dimensions);}
    let mut vertices=0usize;
    for m in masks {
        vertices=vertices.checked_add(m.pts.len()).ok_or(MaskError::WorkBudget)?;
        if vertices>MAX_VERTICES {return Err(MaskError::WorkBudget);}
        if !m.feather.is_finite() || !(0.0..=1e6).contains(&m.feather)
            || !m.expansion.is_finite() || m.expansion.abs()>1e6
            || !m.opacity.is_finite() || !(0.0..=1.0).contains(&m.opacity)
            || m.pts.iter().flatten().any(|v| !v.is_finite() || v.abs()>1e6) {
            return Err(MaskError::Geometry);
        }
    }
    if size.checked_mul(vertices.max(masks.len())).is_none_or(|n| n>MAX_EDGE_PIXEL_WORK) {
        return Err(MaskError::WorkBudget);
    }
    Ok(size)
}
/// Rasterize checked flat masks; None means no active masks (full effect).
/// No changes to any existing serialized mask type or coordinate convention.
pub fn coverage(masks: &[FlatMask], w: usize, h: usize) -> Result<Option<Vec<f32>>,MaskError> {
    validate(masks,w,h)?;
    if !masks.iter().any(|m| m.mode!=MaskMode::None) {return Ok(None);}
    coverage_unchecked(masks,w,h).map(Some).ok_or(MaskError::Allocation)
}
/// Scalar reference at a pixel-space coordinate, not a pixel index.
pub fn coverage_at(masks: &[FlatMask],x:f32,y:f32) -> Result<Option<f32>,MaskError> {
    validate(masks,1,1)?;
    if !x.is_finite() || !y.is_finite() || x.abs()>1e6 || y.abs()>1e6 {return Err(MaskError::Geometry);}
    Ok(coverage_at_unchecked(masks,x,y))
}
fn valid_pixels(p: &[f32], c: &[f32]) -> bool {
    p.len()%4==0 && p.len()/4==c.len() && c.len()<=MAX_PIXELS
        && p.iter().all(|v| v.is_finite())
        && c.iter().all(|v| v.is_finite() && (0.0..=1.0).contains(v))
}
/// Mix original/effected premultiplied linear RGBA. Invalid buffers leave dst untouched.
pub fn mix_premultiplied(dst:&mut [f32], original:&[f32], cov:&[f32]) -> Result<(),MaskError> {
    if dst.len()!=original.len() || !valid_pixels(dst,cov) || !valid_pixels(original,cov) {
        return Err(MaskError::PixelData);
    }
    // Reject potential subtraction overflow before touching dst.
    if dst.iter().zip(original).any(|(a,b)| !(*a-*b).is_finite()) {return Err(MaskError::PixelData);}
    for ((p,o),c) in dst.chunks_exact_mut(4).zip(original.chunks_exact(4)).zip(cov) {
        for k in 0..4 {p[k]=o[k]+(p[k]-o[k])*c;}
    }
    Ok(())
}
/// Scale premultiplied linear RGBA by coverage. Invalid input leaves dst untouched.
pub fn scale_premultiplied(dst:&mut [f32], cov:&[f32]) -> Result<(),MaskError> {
    if !valid_pixels(dst,cov) {return Err(MaskError::PixelData);}
    for (p,c) in dst.chunks_exact_mut(4).zip(cov) {for v in p {*v*=c;}}
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn rect(x0:f32,y0:f32,x1:f32,y1:f32)->FlatMask {
        FlatMask{pts:vec![[x0,y0],[x1,y0],[x1,y1],[x0,y1]],feather:0.0,expansion:0.0,opacity:1.0,inverted:false,mode:MaskMode::Add}
    }
    fn near(a:f32,b:f32) {assert!((a-b).abs()<1e-5,"{a} != {b}");}
    #[test] fn rectangle_edges_and_half_pixel() {
        let c=coverage(&[rect(2.0,2.0,6.5,6.0)],10,10).unwrap().unwrap();
        near(c[33],1.0);near(c[31],0.0);near(c[36],0.5);near(c[83],0.0);
    }
    #[test] fn feather_is_symmetric() {
        let mut m=rect(20.0,-100.0,200.0,200.0);m.feather=10.0;
        let c=coverage(&[m],60,4).unwrap().unwrap();near(c[19]+c[20],1.0);
        for x in 14..26 {assert!(c[x+1]>=c[x]);} near(c[13],0.0);near(c[26],1.0);
    }
    #[test] fn expansion_inverse_opacity() {
        let mut m=rect(10.0,10.0,20.0,20.0);m.expansion=5.0;
        let c=coverage(&[m.clone()],30,30).unwrap().unwrap();near(c[456],1.0);near(c[454],0.0);
        m.inverted=true;m.opacity=0.5;
        let c=coverage(&[m],30,30).unwrap().unwrap();near(c[465],0.0);near(c[2],0.5);
    }
    #[test] fn every_mode_matches_scalar_reference() {
        let modes=[MaskMode::None,MaskMode::Add,MaskMode::Subtract,MaskMode::Intersect,MaskMode::Lighten,MaskMode::Darken,MaskMode::Difference];
        for mode in modes {
            let mut a=rect(1.25,2.0,16.5,18.0);a.feather=3.2;a.opacity=0.7;
            let mut b=rect(7.0,1.0,19.0,15.0);b.pts[1]=[17.1,3.2];b.inverted=true;b.expansion=-1.5;b.mode=mode;
            let masks=[a,b];let c=coverage(&masks,22,21).unwrap().unwrap();
            for y in 0..21 {for x in 0..22 {near(c[y*22+x],coverage_at(&masks,x as f32+0.5,y as f32+0.5).unwrap().unwrap());}}
        }
    }
    #[test] fn first_subtract_starts_full() {
        let mut m=rect(2.0,2.0,6.0,6.0);m.mode=MaskMode::Subtract;
        let c=coverage(&[m],10,10).unwrap().unwrap();near(c[33],0.0);near(c[0],1.0);
    }
    #[test] fn degenerate_and_disabled() {
        assert_eq!(coverage(&[],4,4).unwrap(),None);
        let mut m=rect(0.0,0.0,2.0,2.0);m.mode=MaskMode::None;assert_eq!(coverage(&[m.clone()],4,4).unwrap(),None);
        m.mode=MaskMode::Add;m.pts.clear();assert_eq!(coverage(&[m],4,4).unwrap().unwrap(),vec![0.0;16]);
    }
    #[test] fn winding_is_orientation_independent() {
        let a=rect(1.0,1.0,7.0,7.0);let mut b=a.clone();b.pts.reverse();
        assert_eq!(coverage(&[a],8,8),coverage(&[b],8,8));
    }
    #[test] fn bounded_input_and_dimensions() {
        assert_eq!(coverage(&[],usize::MAX,2),Err(MaskError::Dimensions));
        assert_eq!(coverage(&[],0,2).unwrap(),None);
        assert_eq!(coverage(&[rect(0.0,0.0,2.0,2.0)],0,2).unwrap(),Some(vec![]));
        let mut m=rect(0.0,0.0,2.0,2.0);m.feather=f32::NAN;
        assert_eq!(coverage(&[m],4,4),Err(MaskError::Geometry));
        let m=FlatMask{pts:vec![[0.0,0.0];MAX_VERTICES+1],..rect(0.0,0.0,1.0,1.0)};
        assert_eq!(coverage(&[m],1,1),Err(MaskError::WorkBudget));
    }
    #[test] fn premultiplied_mix_and_scale_all_four_channels() {
        let mut dst=[0.5,0.25,0.0,0.5];let original=[0.0,0.0,0.0,0.0];
        mix_premultiplied(&mut dst,&original,&[0.5]).unwrap();assert_eq!(dst,[0.25,0.125,0.0,0.25]);
        scale_premultiplied(&mut dst,&[0.5]).unwrap();assert_eq!(dst,[0.125,0.0625,0.0,0.125]);
    }
    #[test] fn invalid_buffers_do_not_partially_write() {
        let mut dst=[0.5,0.25,0.0,0.5];let saved=dst;
        assert_eq!(mix_premultiplied(&mut dst,&[0.0;4],&[]),Err(MaskError::PixelData));assert_eq!(dst,saved);
        assert_eq!(scale_premultiplied(&mut dst,&[f32::NAN]),Err(MaskError::PixelData));assert_eq!(dst,saved);
    }
}
