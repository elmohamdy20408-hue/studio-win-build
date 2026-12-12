// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Jareer Abdullah and Concat contributors

//! Geometry for the biomechanics overlay tools: force arrows, centre-of-mass
//! markers, joint levers and angle arcs.
//!
//! Everything here is pure two-dimensional arithmetic in one consistent
//! space - the caller's, usually pixels - so the project commands that bake
//! overlay clips and the tests that check them never disagree about a
//! direction, a foot or an angle. No rendering happens here; this module
//! only answers where things are.
//!
//! Conventions: `x` grows right, `y` grows down (screen space). Directions
//! are degrees clockwise from east: 0 east, 90 south, 180 west, 270 north -
//! exactly what `atan2(dy, dx)` returns, normalised into `0..360`. A circle
//! figure's trim runs clockwise from twelve o'clock, so a direction `d`
//! maps to the trim fraction `(d + 90) / 360` modulo one.

/// A point or vector in the caller's space.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Vec2 {
    /// Rightwards.
    pub x: f64,
    /// Downwards.
    pub y: f64,
}

impl Vec2 {
    /// The point `(x, y)`.
    pub const fn new(x: f64, y: f64) -> Vec2 {
        Vec2 { x, y }
    }

    /// `self + other`.
    pub fn add(self, other: Vec2) -> Vec2 {
        Vec2::new(self.x + other.x, self.y + other.y)
    }

    /// `self - other`.
    pub fn sub(self, other: Vec2) -> Vec2 {
        Vec2::new(self.x - other.x, self.y - other.y)
    }

    /// `self * k`.
    pub fn scale(self, k: f64) -> Vec2 {
        Vec2::new(self.x * k, self.y * k)
    }

    /// The dot product with `other`.
    pub fn dot(self, other: Vec2) -> f64 {
        self.x * other.x + self.y * other.y
    }

    /// Euclidean length.
    pub fn len(self) -> f64 {
        self.x.hypot(self.y)
    }

    /// The midpoint of `a` and `b`.
    pub fn mid(a: Vec2, b: Vec2) -> Vec2 {
        Vec2::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0)
    }

    /// Distance between `a` and `b`.
    pub fn dist(a: Vec2, b: Vec2) -> f64 {
        a.sub(b).len()
    }

    /// True when both components are finite.
    pub fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite()
    }
}

/// Normalises degrees into `0..360` (`-90` becomes `270`).
pub fn normalise_deg(deg: f64) -> f64 {
    deg.rem_euclid(360.0)
}

/// The direction from `from` to `to`, degrees clockwise from east, y down.
/// A zero-length segment points east by convention; callers placing an
/// arrow on a point should reject the degenerate case first.
pub fn direction_deg(from: Vec2, to: Vec2) -> f64 {
    normalise_deg(to.sub(from).y.atan2(to.sub(from).x).to_degrees())
}

/// A point `length` away from `origin` in direction `deg`.
pub fn point_at(origin: Vec2, deg: f64, length: f64) -> Vec2 {
    let rad = deg.to_radians();
    origin.add(Vec2::new(rad.cos() * length, rad.sin() * length))
}

/// The interior angle at `joint` between the rays to `a` and `b`, in
/// degrees, `0..=180`. Collinear-opposite rays give 180, the same ray
/// twice gives 0. A degenerate arm (a point exactly on the joint) gives
/// `None`: there is no angle to draw, and the caller leaves that segment
/// out rather than draw a wrong one.
pub fn angle_deg(a: Vec2, joint: Vec2, b: Vec2) -> Option<f64> {
    let u = a.sub(joint);
    let v = b.sub(joint);
    let (lu, lv) = (u.len(), v.len());
    if lu <= 1e-12 || lv <= 1e-12 {
        return None;
    }
    let cos = (u.dot(v) / (lu * lv)).clamp(-1.0, 1.0);
    Some(cos.acos().to_degrees())
}

/// The foot of the perpendicular from `p` onto the line through `la` and
/// `lb`, and the distance from `p` to that foot. A degenerate line (two
/// equal points) answers `la` and the distance to it.
pub fn perpendicular_foot(p: Vec2, la: Vec2, lb: Vec2) -> (Vec2, f64) {
    let d = lb.sub(la);
    let len2 = d.dot(d);
    if len2 <= 1e-24 {
        return (la, Vec2::dist(p, la));
    }
    let t = p.sub(la).dot(d) / len2;
    let foot = la.add(d.scale(t));
    (foot, Vec2::dist(p, foot))
}

/// The trim fraction a direction maps to on a circle figure: zero at
/// twelve o'clock, a quarter at three, growing clockwise.
pub fn trim_of_direction(deg: f64) -> f64 {
    (normalise_deg(deg) + 90.0).rem_euclid(360.0) / 360.0
}

/// The shorter arc between the rays `joint -> a` and `joint -> b` as one
/// or two `(start, end)` trim ranges on a circle figure, each `start <
/// end` inside `0..=1`. Two entries when the arc crosses twelve o'clock,
/// where a single trim range cannot reach. `None` when either arm is
/// degenerate: no angle, no arc.
pub fn arc_trims(a: Vec2, joint: Vec2, b: Vec2) -> Option<Vec<(f64, f64)>> {
    angle_deg(a, joint, b)?;
    let da = direction_deg(joint, a);
    let db = direction_deg(joint, b);
    // Clockwise sweep from a to b, and the other way; the smaller one is
    // the interior arc. A tie (exactly 180 degrees) takes the clockwise
    // one - either is the same arc split differently only at the label.
    let sweep_ab = normalise_deg(db - da);
    let (from_deg, sweep) = if sweep_ab <= 180.0 {
        (da, sweep_ab)
    } else {
        (db, 360.0 - sweep_ab)
    };
    let from = trim_of_direction(from_deg);
    let span = sweep / 360.0;
    let end = from + span;
    if end <= 1.0 {
        Some(vec![(from, end)])
    } else {
        Some(vec![(from, 1.0), (0.0, end - 1.0)])
    }
}

/// The direction halfway round the shorter arc between the rays to `a`
/// and `b`, for placing a readout on the arc. `None` on a degenerate arm.
pub fn arc_mid_direction(a: Vec2, joint: Vec2, b: Vec2) -> Option<f64> {
    angle_deg(a, joint, b)?;
    let da = direction_deg(joint, a);
    let db = direction_deg(joint, b);
    let sweep_ab = normalise_deg(db - da);
    let (from_deg, sweep) = if sweep_ab <= 180.0 {
        (da, sweep_ab)
    } else {
        (db, 360.0 - sweep_ab)
    };
    Some(normalise_deg(from_deg + sweep / 2.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    const EPS: f64 = 1e-9;

    fn close(a: f64, b: f64) {
        assert!((a - b).abs() < EPS, "{a} != {b}");
    }

    #[test]
    fn direction_reads_clockwise_from_east() {
        let o = Vec2::new(0.0, 0.0);
        close(direction_deg(o, Vec2::new(1.0, 0.0)), 0.0);
        close(direction_deg(o, Vec2::new(0.0, 1.0)), 90.0);
        close(direction_deg(o, Vec2::new(-1.0, 0.0)), 180.0);
        close(direction_deg(o, Vec2::new(0.0, -1.0)), 270.0);
        close(direction_deg(o, Vec2::new(1.0, -1.0)), 315.0);
    }

    #[test]
    fn point_at_round_trips_direction() {
        let o = Vec2::new(2.0, 3.0);
        for deg in [0.0, 45.0, 90.0, 137.5, 180.0, 270.0, 359.9] {
            let p = point_at(o, deg, 5.0);
            close(Vec2::dist(o, p), 5.0);
            close(direction_deg(o, p), deg);
        }
    }

    #[test]
    fn interior_angles_are_exact_on_known_triangles() {
        let o = Vec2::new(0.0, 0.0);
        // Right angle.
        close(
            angle_deg(Vec2::new(3.0, 0.0), o, Vec2::new(0.0, 4.0)).unwrap(),
            90.0,
        );
        // Straight line.
        close(
            angle_deg(Vec2::new(1.0, 0.0), o, Vec2::new(-1.0, 0.0)).unwrap(),
            180.0,
        );
        // Same ray.
        close(
            angle_deg(Vec2::new(1.0, 0.0), o, Vec2::new(2.0, 0.0)).unwrap(),
            0.0,
        );
        // Equilateral triangle corner: 60 degrees.
        close(
            angle_deg(
                Vec2::new(1.0, 0.0),
                o,
                Vec2::new(0.5, 3.0_f64.sqrt() / 2.0),
            )
            .unwrap(),
            60.0,
        );
        // Degenerate arms have no angle.
        assert_eq!(angle_deg(o, o, Vec2::new(1.0, 0.0)), None);
        assert_eq!(angle_deg(Vec2::new(1.0, 0.0), o, o), None);
    }

    #[test]
    fn perpendicular_foot_lands_on_the_line() {
        // Horizontal line, point above it.
        let (foot, dist) =
            perpendicular_foot(Vec2::new(3.0, -4.0), Vec2::new(0.0, 0.0), Vec2::new(10.0, 0.0));
        close(foot.x, 3.0);
        close(foot.y, 0.0);
        close(dist, 4.0);
        // Slanted line through the origin at 45 degrees, point off it.
        let (foot, dist) =
            perpendicular_foot(Vec2::new(0.0, 2.0), Vec2::new(0.0, 0.0), Vec2::new(1.0, 1.0));
        close(foot.x, 1.0);
        close(foot.y, 1.0);
        close(dist, 2.0_f64.sqrt());
        // The foot may fall past the segment's ends - it is the line's,
        // not the segment's.
        let (foot, _) =
            perpendicular_foot(Vec2::new(20.0, 5.0), Vec2::new(0.0, 0.0), Vec2::new(1.0, 0.0));
        close(foot.x, 20.0);
        // Degenerate line answers the point itself and the distance to it.
        let (foot, dist) =
            perpendicular_foot(Vec2::new(3.0, 4.0), Vec2::new(0.0, 0.0), Vec2::new(0.0, 0.0));
        close(foot.x, 0.0);
        close(foot.y, 0.0);
        close(dist, 5.0);
    }

    #[test]
    fn trim_starts_at_twelve_and_runs_clockwise() {
        close(trim_of_direction(270.0), 0.0); // north: twelve o'clock
        close(trim_of_direction(0.0), 0.25); // east: three o'clock
        close(trim_of_direction(90.0), 0.5); // south: six o'clock
        close(trim_of_direction(180.0), 0.75); // west: nine o'clock
    }

    #[test]
    fn arc_trims_span_the_interior_angle() {
        let j = Vec2::new(0.0, 0.0);
        // North to east, a 90-degree arc not crossing twelve: one range.
        let trims =
            arc_trims(Vec2::new(0.0, -1.0), j, Vec2::new(1.0, 0.0)).unwrap();
        assert_eq!(trims.len(), 1);
        close(trims[0].0, 0.0);
        close(trims[0].1, 0.25);
        // Northwest to northeast crosses twelve: two ranges.
        let trims = arc_trims(Vec2::new(-1.0, -1.0), j, Vec2::new(1.0, -1.0))
            .unwrap();
        assert_eq!(trims.len(), 2);
        close(trims[0].1, 1.0);
        close(trims[1].0, 0.0);
        let span = (trims[0].1 - trims[0].0) + (trims[1].1 - trims[1].0);
        close(span, 90.0 / 360.0);
        // The shorter way round is chosen: east to north is 90 degrees,
        // not 270.
        let trims =
            arc_trims(Vec2::new(1.0, 0.0), j, Vec2::new(0.0, -1.0)).unwrap();
        let span: f64 = trims.iter().map(|(s, e)| e - s).sum();
        close(span, 0.25);
        // Degenerate arm: no arc.
        assert_eq!(arc_trims(j, j, Vec2::new(1.0, 0.0)), None);
    }

    #[test]
    fn arc_mid_direction_sits_on_the_arc() {
        let j = Vec2::new(0.0, 0.0);
        // North to east: the mid is northeast.
        close(
            arc_mid_direction(Vec2::new(0.0, -1.0), j, Vec2::new(1.0, 0.0)).unwrap(),
            315.0,
        );
        // East to west: the 180 tie goes clockwise through south.
        close(
            arc_mid_direction(Vec2::new(1.0, 0.0), j, Vec2::new(-1.0, 0.0)).unwrap(),
            90.0,
        );
    }

    #[test]
    fn vec2_basics() {
        let a = Vec2::new(3.0, 4.0);
        close(a.len(), 5.0);
        close(Vec2::dist(a, Vec2::new(0.0, 0.0)), 5.0);
        let m = Vec2::mid(Vec2::new(0.0, 0.0), Vec2::new(2.0, 4.0));
        close(m.x, 1.0);
        close(m.y, 2.0);
        assert!(a.is_finite());
        assert!(!Vec2::new(f64::NAN, 0.0).is_finite());
    }
}
