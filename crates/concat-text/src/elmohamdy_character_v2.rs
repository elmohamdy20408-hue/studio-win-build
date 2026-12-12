//! Original editorial coaching character, editable native shape specifications.
//! Not anatomical or exercise-form guidance. No competitor artwork used.
use crate::{Figure, ShapeStyle};
#[derive(Clone, Copy, Debug, PartialEq)]
/// Normalized point in a square local frame.
pub struct Point {
    /// Horizontal coordinate.
    pub x: f64,
    /// Vertical coordinate, positive down.
    pub y: f64,
}
#[derive(Clone, Debug)]
/// Named editable native shape and placement.
pub struct Part {
    /// Unique layer name.
    pub name: &'static str,
    /// Editable native shape.
    pub style: ShapeStyle,
    /// Center in square-local coordinates.
    pub center: Point,
    /// Clockwise rotation about the center.
    pub rotation_degrees: f64,
}
#[derive(Clone, Copy, Debug)]
/// Arm joints for the authored editorial character.
pub struct Pose {
    /// Left elbow.
    pub left_elbow: Point,
    /// Left hand.
    pub left_hand: Point,
    /// Right elbow.
    pub right_elbow: Point,
    /// Right hand.
    pub right_hand: Point,
}
#[derive(Clone, Copy, Debug, PartialEq)]
/// Invalid geometric pose input.
pub enum RigError {
    /// NaN or infinite coordinate.
    NonFinite,
    /// Arm joint outside 0.1 through 0.9.
    OutsideSafeBox,
    /// Limb shorter than 0.04 local units.
    CollapsedSegment,
}
impl Pose {
    /// Authored resting pose.
    pub fn neutral() -> Self {
        Self {
            left_elbow: Point { x: 0.30, y: 0.48 },
            left_hand: Point { x: 0.27, y: 0.65 },
            right_elbow: Point { x: 0.70, y: 0.48 },
            right_hand: Point { x: 0.73, y: 0.65 },
        }
    }
    /// Authored asymmetric raised-hand pose.
    pub fn explain() -> Self {
        Self {
            left_elbow: Point { x: 0.31, y: 0.48 },
            left_hand: Point { x: 0.41, y: 0.54 },
            right_elbow: Point { x: 0.72, y: 0.43 },
            right_hand: Point { x: 0.77, y: 0.29 },
        }
    }
}
fn safe(p: Point) -> Result<(), RigError> {
    if !p.x.is_finite() || !p.y.is_finite() {
        return Err(RigError::NonFinite);
    }
    if !(0.10..=0.90).contains(&p.x) || !(0.10..=0.90).contains(&p.y) {
        return Err(RigError::OutsideSafeBox);
    }
    Ok(())
}
fn segment(name: &'static str, a: Point, b: Point, colour: &str) -> Result<Part, RigError> {
    safe(a)?;
    safe(b)?;
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let len = dx.hypot(dy);
    if len < 0.04 {
        return Err(RigError::CollapsedSegment);
    }
    Ok(Part {
        name,
        center: Point {
            x: (a.x + b.x) / 2.,
            y: (a.y + b.y) / 2.,
        },
        rotation_degrees: dy.atan2(dx).to_degrees(),
        style: ShapeStyle {
            figure: Figure::Line,
            width: len + 0.02,
            height: 0.06,
            stroke: colour.into(),
            stroke_width: 0.055,
            ..ShapeStyle::default()
        },
    })
}
fn disc(name: &'static str, center: Point, size: f64, colour: &str) -> Part {
    Part {
        name,
        center,
        rotation_degrees: 0.,
        style: ShapeStyle {
            figure: Figure::Circle,
            width: size,
            height: size,
            fill: colour.into(),
            ..ShapeStyle::default()
        },
    }
}
/// All coordinates and sizes are normalized to a SQUARE local frame. Host must
/// fit the square without stretching and preserve these independent layers.
/// Rotation is about each part's center, using downward-positive screen y.
fn shape(
    name: &'static str,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    round: f64,
    fill: &str,
    shade: &str,
) -> Part {
    Part {
        name,
        center: Point { x, y },
        rotation_degrees: 0.,
        style: ShapeStyle {
            figure: Figure::Square,
            width: w,
            height: h,
            corner_radius: round,
            fill: fill.into(),
            gradient: if shade.is_empty() {
                None
            } else {
                Some(crate::Gradient {
                    radial: false,
                    color: shade.into(),
                    angle: 30.,
                })
            },
            ..ShapeStyle::default()
        },
    }
}
/// A warm original editorial illustration, retained as independent native layers.
pub fn parts(p: Pose) -> Result<Vec<Part>, RigError> {
    for q in [p.left_elbow, p.left_hand, p.right_elbow, p.right_hand] {
        safe(q)?;
    }
    let ls = Point { x: 0.405, y: 0.345 };
    let rs = Point { x: 0.595, y: 0.345 };
    let mut out = vec![];
    let mut shadow = disc(
        "ground-shadow",
        Point { x: 0.50, y: 0.912 },
        0.31,
        "#102c3b55",
    );
    shadow.style.height = 0.033;
    out.push(shadow);
    // Weight is slightly offset between legs, avoiding a perfectly mirrored pose.
    for (name, a, b, c) in [
        (
            "left-trouser",
            Point { x: 0.45, y: 0.57 },
            Point { x: 0.41, y: 0.875 },
            "#263b57",
        ),
        (
            "right-trouser",
            Point { x: 0.55, y: 0.57 },
            Point { x: 0.61, y: 0.875 },
            "#263b57",
        ),
    ] {
        let mut v = segment(name, a, b, c)?;
        v.style.stroke_width = 0.075;
        out.push(v);
    }

    out.push(shape(
        "left-shoe",
        0.396,
        0.884,
        0.11,
        0.052,
        0.7,
        "#16293c",
        "#29445c",
    ));
    out.push(shape(
        "right-shoe",
        0.624,
        0.884,
        0.11,
        0.052,
        0.7,
        "#16293c",
        "#29445c",
    ));
    out.push(shape(
        "left-sole",
        0.395,
        0.907,
        0.112,
        0.012,
        0.3,
        "#d8e7e5",
        "",
    ));
    out.push(shape(
        "right-sole",
        0.625,
        0.907,
        0.112,
        0.012,
        0.3,
        "#d8e7e5",
        "",
    ));
    for (name, a, b, c) in [
        ("left-sleeve", ls, p.left_elbow, "#298f92"),
        ("right-sleeve", rs, p.right_elbow, "#298f92"),
        ("left-forearm", p.left_elbow, p.left_hand, "#d79769"),
        ("right-forearm", p.right_elbow, p.right_hand, "#d79769"),
    ] {
        let mut v = segment(name, a, b, c)?;
        v.style.stroke_width = if name.contains("sleeve") {
            0.077
        } else {
            0.055
        };
        out.push(v);
    }
    out.push(disc("left-elbow", p.left_elbow, 0.058, "#d79769"));
    out.push(disc("right-elbow", p.right_elbow, 0.058, "#d79769"));
    out.push(shape(
        "shirt", 0.5, 0.46, 0.234, 0.29, 0.38, "#35a3a5", "#14717b",
    ));
    out.push(shape(
        "shirt-side-shade",
        0.598,
        0.47,
        0.025,
        0.22,
        0.7,
        "#14636e66",
        "",
    ));
    out.push(shape(
        "shirt-hem",
        0.5,
        0.598,
        0.205,
        0.018,
        0.4,
        "#145a69",
        "",
    ));
    out.push(shape(
        "neck", 0.5, 0.317, 0.063, 0.07, 0.4, "#d59668", "#edb58a",
    ));
    out.push(shape("collar", 0.5, 0.348, 0.09, 0.028, 0.8, "#145965", ""));
    out.push(disc(
        "left-ear",
        Point { x: 0.423, y: 0.228 },
        0.035,
        "#dc9e75",
    ));
    out.push(disc(
        "right-ear",
        Point { x: 0.577, y: 0.228 },
        0.035,
        "#dc9e75",
    ));
    let mut head = disc("face", Point { x: 0.5, y: 0.222 }, 0.15, "#efbe93");
    head.style.height = 0.182;
    head.style.gradient = Some(crate::Gradient {
        radial: false,
        color: "#d99365".into(),
        angle: 40.,
    });
    out.push(head);
    out.push(shape(
        "hair", 0.5, 0.148, 0.157, 0.065, 0.8, "#263243", "#172433",
    ));
    out.push(shape(
        "hair-left",
        0.431,
        0.185,
        0.023,
        0.068,
        0.5,
        "#203043",
        "",
    ));
    out.push(shape(
        "left-brow",
        0.472,
        0.212,
        0.031,
        0.007,
        0.8,
        "#493e3c",
        "",
    ));
    out.push(shape(
        "right-brow",
        0.531,
        0.212,
        0.031,
        0.007,
        0.8,
        "#493e3c",
        "",
    ));
    out.push(disc(
        "left-eye",
        Point { x: 0.472, y: 0.229 },
        0.011,
        "#25384a",
    ));
    out.push(disc(
        "right-eye",
        Point { x: 0.531, y: 0.229 },
        0.011,
        "#25384a",
    ));
    out.push(shape(
        "nose", 0.502, 0.245, 0.011, 0.025, 0.8, "#c58862", "",
    ));
    out.push(shape(
        "smile", 0.503, 0.273, 0.038, 0.008, 0.8, "#9c5c4f", "",
    ));
    let mut hand = disc("left-hand", p.left_hand, 0.049, "#e8ae80");
    hand.style.height = 0.068;
    out.push(hand);
    let mut hand = disc("right-hand", p.right_hand, 0.049, "#e8ae80");
    hand.style.height = 0.068;
    out.push(hand);
    out.push(disc(
        "left-thumb",
        Point {
            x: p.left_hand.x + 0.022,
            y: p.left_hand.y - 0.008,
        },
        0.026,
        "#e8ae80",
    ));
    out.push(disc(
        "right-thumb",
        Point {
            x: p.right_hand.x - 0.022,
            y: p.right_hand.y - 0.008,
        },
        0.026,
        "#e8ae80",
    ));
    out.push(disc(
        "chest-badge",
        Point { x: 0.554, y: 0.405 },
        0.028,
        "#bfebe1",
    ));
    out.push(shape(
        "badge-stripe",
        0.554,
        0.405,
        0.014,
        0.004,
        0.,
        "#1c7f85",
        "",
    ));
    Ok(out)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn poses_are_independent_finite_native_layers() {
        for p in [Pose::neutral(), Pose::explain()] {
            let v = parts(p).unwrap();
            assert!(v.len() >= 35);
            let mut names = std::collections::HashSet::new();
            for a in v {
                assert!(names.insert(a.name));
                assert!(a.rotation_degrees.is_finite());
                assert!((0.0..=1.0).contains(&a.center.x) && (0.0..=1.0).contains(&a.center.y));
                assert!(a.style.width > 0. && a.style.height > 0.);
            }
        }
    }
    #[test]
    fn rejects_nonfinite_outside_and_collapsed() {
        let mut p = Pose::neutral();
        p.left_hand.x = f64::NAN;
        assert_eq!(parts(p).unwrap_err(), RigError::NonFinite);
        p = Pose::neutral();
        p.left_hand.x = 0.99;
        assert_eq!(parts(p).unwrap_err(), RigError::OutsideSafeBox);
        p = Pose::neutral();
        p.left_hand = p.left_elbow;
        assert_eq!(parts(p).unwrap_err(), RigError::CollapsedSegment);
    }
    #[test]
    fn all_parts_render_natively_and_are_repeatable() {
        for p in [Pose::neutral(), Pose::explain()] {
            for part in parts(p).unwrap() {
                let a = crate::render_shape_frame(&part.style, 480, 480).unwrap();
                let b = crate::render_shape_frame(&part.style, 480, 480).unwrap();
                assert_eq!(a.rgba, b.rgba);
                assert!(a.rgba.chunks_exact(4).any(|p| p[3] > 0));
                assert_eq!(a.width, 480);
                assert_eq!(a.height, 480);
            }
        }
    }
      }
