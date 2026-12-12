//! Original abstract coaching mannequin, editable native shape specifications.
//! Not anatomical or exercise-form guidance. No competitor artwork used.
use crate::{Figure, ShapeStyle};
#[derive(Clone, Copy, Debug, PartialEq)]
/// Point in a square local frame, with y increasing downwards.
pub struct Point {
    /// Horizontal coordinate, normalized to the square.
    pub x: f64,
    /// Vertical coordinate, normalized to the square.
    pub y: f64,
}
#[derive(Clone, Debug)]
/// One independently placeable native shape layer.
pub struct Part {
    /// Unique semantic label within the returned layer list.
    pub name: &'static str,
    /// Native editable shape specification.
    pub style: ShapeStyle,
    /// Layer center in square coordinates.
    pub center: Point,
    /// Clockwise rotation about the center.
    pub rotation_degrees: f64,
}
#[derive(Clone, Copy, Debug)]
/// Editable arm joint positions; torso and legs remain fixed.
pub struct Pose {
    /// Left elbow joint.
    pub left_elbow: Point,
    /// Left hand center.
    pub left_hand: Point,
    /// Right elbow joint.
    pub right_elbow: Point,
    /// Right hand center.
    pub right_hand: Point,
}
#[derive(Clone, Copy, Debug, PartialEq)]
/// Why a proposed pose cannot produce safe finite parts.
pub enum RigError {
    /// A supplied coordinate is NaN or infinite.
    NonFinite,
    /// A supplied joint lies outside 0.1 through 0.9.
    OutsideSafeBox,
    /// A limb segment is shorter than 0.04 square widths.
    CollapsedSegment,
}
impl Pose {
    /// Resting arm pose.
    pub fn neutral() -> Self {
        Self {
            left_elbow: Point { x: 0.30, y: 0.48 },
            left_hand: Point { x: 0.27, y: 0.65 },
            right_elbow: Point { x: 0.70, y: 0.48 },
            right_hand: Point { x: 0.73, y: 0.65 },
        }
    }
    /// Symmetric raised-hand explainer pose.
    pub fn explain() -> Self {
        Self {
            left_elbow: Point { x: 0.26, y: 0.43 },
            left_hand: Point { x: 0.17, y: 0.30 },
            right_elbow: Point { x: 0.74, y: 0.43 },
            right_hand: Point { x: 0.83, y: 0.30 },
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
            width: len,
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
pub fn parts(p: Pose) -> Result<Vec<Part>, RigError> {
    for q in [p.left_elbow, p.left_hand, p.right_elbow, p.right_hand] {
        safe(q)?;
    }
    let ls = Point { x: 0.39, y: 0.32 };
    let rs = Point { x: 0.61, y: 0.32 };
    let mut out = vec![];
    for (name, a, b, c) in [
        ("left-upper-arm", ls, p.left_elbow, "#63cbb9"),
        ("left-forearm", p.left_elbow, p.left_hand, "#91e0d0"),
        ("right-upper-arm", rs, p.right_elbow, "#63cbb9"),
        ("right-forearm", p.right_elbow, p.right_hand, "#91e0d0"),
        (
            "left-thigh",
            Point { x: 0.44, y: 0.56 },
            Point { x: 0.40, y: 0.70 },
            "#3b6c93",
        ),
        (
            "left-shin",
            Point { x: 0.40, y: 0.70 },
            Point { x: 0.38, y: 0.85 },
            "#568db2",
        ),
        (
            "right-thigh",
            Point { x: 0.56, y: 0.56 },
            Point { x: 0.60, y: 0.70 },
            "#3b6c93",
        ),
        (
            "right-shin",
            Point { x: 0.60, y: 0.70 },
            Point { x: 0.62, y: 0.85 },
            "#568db2",
        ),
    ] {
        out.push(segment(name, a, b, c)?);
    }
    out.push(disc("left-elbow", p.left_elbow, 0.056, "#63cbb9"));
    out.push(disc("right-elbow", p.right_elbow, 0.056, "#63cbb9"));
    out.push(disc(
        "left-knee",
        Point { x: 0.40, y: 0.70 },
        0.056,
        "#568db2",
    ));
    out.push(disc(
        "right-knee",
        Point { x: 0.60, y: 0.70 },
        0.056,
        "#568db2",
    ));
    out.push(Part {
        name: "torso",
        center: Point { x: 0.5, y: 0.435 },
        rotation_degrees: 0.,
        style: ShapeStyle {
            figure: Figure::Square,
            width: 0.24,
            height: 0.29,
            corner_radius: 0.28,
            fill: "#21485f".into(),
            ..ShapeStyle::default()
        },
    });
    out.push(disc("head", Point { x: 0.5, y: 0.205 }, 0.16, "#edbf80"));
    out.push(disc("left-hand", p.left_hand, 0.065, "#edbf80"));
    out.push(disc("right-hand", p.right_hand, 0.065, "#edbf80"));
    out.push(Part {
        name: "chest-mark",
        center: Point { x: 0.5, y: 0.385 },
        rotation_degrees: 0.,
        style: ShapeStyle {
            figure: Figure::Circle,
            width: 0.05,
            height: 0.05,
            fill: "#91e0d0".into(),
            ..ShapeStyle::default()
        },
    });
    Ok(out)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn poses_are_independent_finite_native_layers() {
        for p in [Pose::neutral(), Pose::explain()] {
            let v = parts(p).unwrap();
            assert_eq!(v.len(), 17);
            let mut names = std::collections::HashSet::new();
            for a in v {
                assert!(names.insert(a.name));
                assert!(a.rotation_degrees.is_finite());
                safe(a.center).unwrap();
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
