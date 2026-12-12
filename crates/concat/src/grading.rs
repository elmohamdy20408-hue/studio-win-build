// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Jareer Abdullah

//! The colour wheels and curves, as the document holds them.
//!
//! A wheel is three numbers of its link's knobs - its puck, `<key>.x` and
//! `<key>.y` in the unit disc, and its master, `<key>.m` - keyed together as
//! one knob. A curve is its points, `<key>.<n>.x` and `<key>.<n>.y` in the
//! unit square, numbered from 0 with no gaps; a curve with none stored is
//! the line from black to white. What the shader makes of them is
//! concat-effects' `grade_wheels` and `grade_curves`; here is only how the
//! inspector reads and edits them.

use std::collections::BTreeMap;

use concat_effects::manifest::MAX_CURVE_POINTS;
use concat_effects::shader::{curve_points, curve_value, monotone_slopes};

/// The document keys a wheel is kept under: its puck across and up, and
/// its master.
pub fn wheel_keys(key: &str) -> [String; 3] {
    [format!("{key}.x"), format!("{key}.y"), format!("{key}.m")]
}

/// The points a curve holds, each with the number it is stored under, in
/// that order; none when the curve is the straight line.
pub fn stored_points(params: &BTreeMap<String, f64>, key: &str) -> Vec<(usize, f64, f64)> {
    (0..MAX_CURVE_POINTS)
        .filter_map(|n| {
            let x = params.get(&format!("{key}.{n}.x"))?;
            let y = params.get(&format!("{key}.{n}.y"))?;
            Some((n, *x, *y))
        })
        .collect()
}

/// The curve drawn in a unit box, y downwards: SVG path commands through
/// 65 steps of what the shader works out, the line from black to white for
/// a curve with no points.
pub fn curve_path(params: &BTreeMap<String, f64>, key: &str) -> String {
    let points = curve_points(params, key);
    let slopes = monotone_slopes(&points);
    let mut path = String::new();
    for step in 0..=64 {
        let x = f64::from(step) / 64.0;
        let y = 1.0 - curve_value(&points, &slopes, x).clamp(0.0, 1.0);
        let verb = if step == 0 { 'M' } else { 'L' };
        path.push_str(&format!("{verb} {x:.4} {y:.4} "));
    }
    path.trim_end().to_owned()
}

/// Puts point `point` of the curve at `(x, y)`, held to the unit square,
/// or a new point there when `point` is negative. A curve that is still the
/// straight line gets its two ends first, so the new point bends it rather
/// than making the whole curve; a curve with every point it may have takes
/// no more. Returns the number the point is stored under.
pub fn set_curve_point(
    params: &mut BTreeMap<String, f64>,
    key: &str,
    point: i32,
    x: f64,
    y: f64,
) -> Option<usize> {
    let (x, y) = (x.clamp(0.0, 1.0), y.clamp(0.0, 1.0));
    let index = match usize::try_from(point) {
        Ok(index) if index < MAX_CURVE_POINTS => index,
        Ok(_) => return None,
        Err(_) => {
            let mut stored = stored_points(params, key);
            if stored.len() < 2 {
                clear_curve(params, key);
                for (n, (px, py)) in [(0.0, 0.0), (1.0, 1.0)].into_iter().enumerate() {
                    params.insert(format!("{key}.{n}.x"), px);
                    params.insert(format!("{key}.{n}.y"), py);
                }
                stored = stored_points(params, key);
            }
            (0..MAX_CURVE_POINTS).find(|n| !stored.iter().any(|(held, ..)| held == n))?
        }
    };
    params.insert(format!("{key}.{index}.x"), x);
    params.insert(format!("{key}.{index}.y"), y);
    Some(index)
}

/// Takes point `point` off the curve and numbers the rest from 0 again, in
/// the order they were stored; a curve left with fewer than two points is
/// the straight line again.
pub fn remove_curve_point(params: &mut BTreeMap<String, f64>, key: &str, point: i32) {
    let kept: Vec<(f64, f64)> = stored_points(params, key)
        .into_iter()
        .filter(|(n, ..)| i32::try_from(*n).ok() != Some(point))
        .map(|(_, x, y)| (x, y))
        .collect();
    clear_curve(params, key);
    if kept.len() < 2 {
        return;
    }
    for (n, (x, y)) in kept.into_iter().enumerate() {
        params.insert(format!("{key}.{n}.x"), x);
        params.insert(format!("{key}.{n}.y"), y);
    }
}

/// Every point of the curve taken off: the straight line.
pub fn clear_curve(params: &mut BTreeMap<String, f64>, key: &str) {
    let prefix = format!("{key}.");
    params.retain(|held, _| {
        !(held.starts_with(&prefix)
            && held[prefix.len()..]
                .split_once('.')
                .is_some_and(|(n, _)| n.parse::<usize>().is_ok()))
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A first point bends a straight curve between its two ends; a moved
    /// point stays where it was stored; a removed one leaves the rest
    /// numbered from 0; and a curve left with one point is straight again.
    #[test]
    fn a_curve_is_edited_point_by_point() {
        let mut params = BTreeMap::from([("gain.m".to_owned(), 0.5)]);
        assert_eq!(set_curve_point(&mut params, "luma", -1, 0.5, 0.7), Some(2));
        assert_eq!(
            stored_points(&params, "luma"),
            [(0, 0.0, 0.0), (1, 1.0, 1.0), (2, 0.5, 0.7)]
        );
        assert_eq!(set_curve_point(&mut params, "luma", 1, 1.2, 0.9), Some(1));
        assert_eq!(
            stored_points(&params, "luma")[1],
            (1, 1.0, 0.9),
            "held to the square"
        );
        remove_curve_point(&mut params, "luma", 0);
        assert_eq!(
            stored_points(&params, "luma"),
            [(0, 1.0, 0.9), (1, 0.5, 0.7)],
            "numbered from 0 again"
        );
        remove_curve_point(&mut params, "luma", 1);
        assert!(stored_points(&params, "luma").is_empty(), "straight again");
        assert_eq!(
            params.get("gain.m"),
            Some(&0.5),
            "the other knobs untouched"
        );
        for _ in 0..MAX_CURVE_POINTS {
            set_curve_point(&mut params, "red", -1, 0.3, 0.3);
        }
        assert_eq!(stored_points(&params, "red").len(), MAX_CURVE_POINTS);
        assert_eq!(
            set_curve_point(&mut params, "red", -1, 0.4, 0.4),
            None,
            "full"
        );
    }

    /// A curve is drawn as the shader works it out: from black to white
    /// when straight, through its points when bent.
    #[test]
    fn a_curve_is_drawn_as_the_shader_draws_it() {
        let straight = curve_path(&BTreeMap::new(), "luma");
        assert!(straight.starts_with("M 0.0000 1.0000 "), "{straight}");
        assert!(straight.ends_with("L 1.0000 0.0000"), "{straight}");
        let mut params = BTreeMap::new();
        set_curve_point(&mut params, "luma", -1, 0.5, 0.75);
        assert!(curve_path(&params, "luma").contains("L 0.5000 0.2500"));
        assert_eq!(wheel_keys("lift"), ["lift.x", "lift.y", "lift.m"]);
    }
}

/// Manifest-selected LUT domain, not a key-name heuristic. Old packages return None.
pub fn lut_domain(package_id:&str,key:&str)->Option<concat_effects::manifest::CurveLut> {
    concat_effects::Catalogue::builtin().packages().find(|p|p.answers_to(package_id))
        .and_then(|p|p.manifest.params.iter().find(|p|p.key==key).and_then(|p|p.curve_lut))
}
/// Display exactly the same sampled FilmCraft LUT that the shader consumes.
pub fn lut_curve_path(params:&BTreeMap<String,f64>,key:&str,domain:concat_effects::manifest::CurveLut)->String {
    let lut=concat_effects::artcraft_curve_uniform::lut_for_map(params,key,domain);
    let mut path=String::new();
    for step in 0..=64 {
        let x=step as f32/64.0;let p=x*1023.0;let i=p as usize;let j=(i+1).min(1023);
        let y=1.0-(lut[i]+(lut[j]-lut[i])*(p-i as f32)).clamp(0.0,1.0);
        path.push_str(&format!("{} {x:.4} {y:.4} ",if step==0 {"M"} else {"L"}));
    }
    path.trim_end().to_owned()
}
/// Hue curves deliberately do not seed diagonal tonal endpoints. A first
/// point at0.5 is neutral; a first point elsewhere shifts the whole wheel.
/// A seam is canonically x=0, never separate contradictory0/1 endpoints.
/// Interior insertion retains stored order/wire keys. No schema migration.
pub fn set_hue_curve_point(params:&mut BTreeMap<String,f64>,key:&str,point:i32,x:f64,y:f64)->Option<usize> {
    if !x.is_finite() || !y.is_finite() {return None;}
    let x=x.clamp(0.0,1.0);let x=if x>=1.0-1e-6 || x<1e-6 {0.0}else{x};
    let stored=stored_points(params,key);
    let seam=stored.iter().find(|(_,px,_)|*px<1e-6 || *px>1.0-1e-6).map(|(i,_,_)|*i);
    // A point already under the pointer keeps its stored index throughout
    // the gesture. Never delete/reindex a repeated point while it is pressed.
    let held=usize::try_from(point).ok().filter(|i|*i<MAX_CURVE_POINTS);
    let index=held.or_else(||if x==0.0 {seam}else{None})
        .or_else(||(0..MAX_CURVE_POINTS).find(|i|!stored.iter().any(|(n,_,_)|n==i)))?;
    // Coincident seam points share coordinates/output until a later drag
    // separates them. This costs a slot but avoids destroying a live Slint
    // CurvePoint during model republish, which otherwise changes its identity.
    // New clicks at the seam reuse its first slot, so repeated clicks do not
    // consume capacity. The kernel deduplicates coincident equal points.
    if x==0.0 {for (n,px,_) in &stored {if *px<1e-6 || *px>1.0-1e-6 {
        params.insert(format!("{key}.{n}.x"),0.0);
        params.insert(format!("{key}.{n}.y"),y.clamp(0.0,1.0));
    }}}
    params.insert(format!("{key}.{index}.x"),x);params.insert(format!("{key}.{index}.y"),y.clamp(0.0,1.0));Some(index)
}
/// A single remaining hue point remains a valid constant curve; no points is neutral0.5.
pub fn remove_hue_curve_point(params:&mut BTreeMap<String,f64>,key:&str,point:i32) {
    let kept:Vec<_>=stored_points(params,key).into_iter().filter(|(n,_,_)|i32::try_from(*n).ok()!=Some(point)).collect();
    clear_curve(params,key);
    for (n,(_,x,y)) in kept.into_iter().enumerate() {params.insert(format!("{key}.{n}.x"),x);params.insert(format!("{key}.{n}.y"),y);}
}
#[cfg(test)] mod artcraft_hue_tests {
    use super::*;
    #[test] fn first_hue_point_does_not_seed_diagonal() {
        let mut p=BTreeMap::new();set_hue_curve_point(&mut p,"h",-1,0.2,0.5);assert_eq!(stored_points(&p,"h").len(),1);
        let path=lut_curve_path(&p,"h",concat_effects::manifest::CurveLut::Hue);assert!(path.starts_with("M 0.0000 0.5000"));
    }
    #[test] fn hue_seam_is_one_point() {
        let mut p=BTreeMap::new();set_hue_curve_point(&mut p,"h",-1,0.0,0.3);set_hue_curve_point(&mut p,"h",-1,1.0,0.7);
        assert_eq!(stored_points(&p,"h"),vec![(0,0.0,0.7)]);
    }
    #[test] fn hue_remove_keeps_one_then_neutral_empty() {
        let mut p=BTreeMap::new();set_hue_curve_point(&mut p,"h",-1,0.2,0.3);set_hue_curve_point(&mut p,"h",-1,0.6,0.7);
        remove_hue_curve_point(&mut p,"h",1);assert_eq!(stored_points(&p,"h").len(),1);remove_hue_curve_point(&mut p,"h",0);
        assert!(stored_points(&p,"h").is_empty());assert!(lut_curve_path(&p,"h",concat_effects::manifest::CurveLut::Hue).starts_with("M 0.0000 0.5000"));
    }
    #[test] fn old_tone_keeps_original_seeding() {
        let mut p=BTreeMap::new();set_curve_point(&mut p,"c",-1,0.5,0.7);assert_eq!(stored_points(&p,"c").len(),3);
    }
}

#[cfg(test)] mod artcraft_seam_drag_tests {
    use super::*;
    #[test] fn pressed_point_keeps_index_and_model_length_at_seam() {
        let mut p=BTreeMap::new();set_hue_curve_point(&mut p,"h",-1,0.0,0.3);set_hue_curve_point(&mut p,"h",-1,0.6,0.7);
        assert_eq!(set_hue_curve_point(&mut p,"h",1,1.0,0.8),Some(1));
        assert_eq!(stored_points(&p,"h").len(),2);
        assert_eq!(p["h.0.y"],0.8);assert_eq!(p["h.1.y"],0.8);
        // Continued move callbacks refer to the same stored index.
        assert_eq!(set_hue_curve_point(&mut p,"h",1,0.9,0.6),Some(1));
        assert_eq!(p["h.0.x"],0.0);assert_eq!(p["h.1.x"],0.9);
    }
    #[test] fn full_capacity_can_drag_to_seam_without_disappearing() {
        let mut p=BTreeMap::new();for i in 0..MAX_CURVE_POINTS {set_hue_curve_point(&mut p,"h",-1,i as f64/8.0,0.5);}
        assert_eq!(stored_points(&p,"h").len(),8);
        assert_eq!(set_hue_curve_point(&mut p,"h",7,1.0,0.7),Some(7));
        assert_eq!(stored_points(&p,"h").len(),8);
        assert!(concat_effects::artcraft_curve_uniform::lut_for_map(&p,"h",concat_effects::manifest::CurveLut::Hue).iter().all(|v|v.is_finite()));
    }
}
