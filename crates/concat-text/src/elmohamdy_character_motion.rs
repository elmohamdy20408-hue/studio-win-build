//! Deterministic native character motion over the original v2 shape layers.
//! Tick-addressable and stateless: seeking, pausing and out-of-order rendering
//! give the same layer specifications. No tracking, IK or biomechanical claim.
use super::elmohamdy_character_v2::{Part, Point, Pose, RigError, parts};
use std::f64::consts::TAU;

/// A time base whose rate is validated before any arithmetic.
#[derive(Clone, Copy, Debug)]
pub struct MotionClock {
    fps: u32,
}
/// Unsupported frame rate or a pose rejected by the native rig.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MotionError {
    /// Supported integer rates are 1 through 240 frames per second.
    FrameRate,
    /// The native rig refused the computed pose.
    Rig(RigError),
}
/// One sampled collection of independent native parts and diagnostic values.
pub struct MotionSample {
    /// Original v2 parts with animated styles, centers and rotations.
    pub parts: Vec<Part>,
    /// Smooth blend from neutral (0) to explain (1).
    pub explain_weight: f64,
    /// Eye opening: 0.08 closed, 1 open. No zero-size geometry.
    pub eye_open: f64,
    /// Subtle whole-body scale about the feet, excluding the ground shadow.
    pub breath_scale: f64,
    /// Whole-body horizontal shift in square-local coordinates.
    pub sway: f64,
}
// Interpolate limb directions and lengths, not Cartesian endpoints: a hand
// crossing its elbow during a straight-line blend would collapse the forearm.
fn limb(origin: Point, a_origin: Point, a: Point, b_origin: Point, b: Point, t: f64) -> Point {
    let (ax, ay) = (a.x - a_origin.x, a.y - a_origin.y);
    let (bx, by) = (b.x - b_origin.x, b.y - b_origin.y);
    let from = ay.atan2(ax);
    let to = by.atan2(bx);
    let delta = (to - from).sin().atan2((to - from).cos());
    let angle = from + delta * t;
    let length = ax.hypot(ay) + (bx.hypot(by) - ax.hypot(ay)) * t;
    Point {
        x: origin.x + angle.cos() * length,
        y: origin.y + angle.sin() * length,
    }
}
impl MotionClock {
    /// An integer tick rate, never inferred from wall time.
    pub fn new(fps: u32) -> Result<Self, MotionError> {
        if !(1..=240).contains(&fps) {
            return Err(MotionError::FrameRate);
        }
        Ok(Self { fps })
    }
    /// The exact 8-second loop length, including the pose, idle and blink.
    pub fn loop_ticks(self) -> u64 {
        u64::from(self.fps) * 8
    }
    /// Sample a tick without mutable state or accumulated deltas. All cycles
    /// share the 8-second loop, so the wrap is seamless. Blinks happen around
    /// 1 and 5 seconds; native parts keep their names and draw order.
    pub fn sample(self, tick: u64) -> Result<MotionSample, MotionError> {
        let t = (tick % self.loop_ticks()) as f64 / f64::from(self.fps);
        let explain_weight = 0.5 - 0.5 * (TAU * t / 8.0).cos();
        let a = Pose::neutral();
        let b = Pose::explain();
        let ls = Point { x: 0.405, y: 0.345 };
        let rs = Point { x: 0.595, y: 0.345 };
        let le = limb(ls, ls, a.left_elbow, ls, b.left_elbow, explain_weight);
        let re = limb(rs, rs, a.right_elbow, rs, b.right_elbow, explain_weight);
        let mut pose = Pose {
            left_elbow: le,
            left_hand: limb(
                le,
                a.left_elbow,
                a.left_hand,
                b.left_elbow,
                b.left_hand,
                explain_weight,
            ),
            right_elbow: re,
            right_hand: limb(
                re,
                a.right_elbow,
                a.right_hand,
                b.right_elbow,
                b.right_hand,
                explain_weight,
            ),
        };
        // A small gesture rides only the raised arm and fades to zero at
        // neutral. This is a bounded authored gesture, not physical solving.
        let wave = (TAU * t / 2.0).sin() * 0.018 * explain_weight;
        pose.right_hand.x += wave;
        pose.right_hand.y += 0.5 * wave;
        let mut layers = parts(pose).map_err(MotionError::Rig)?;
        let blink_phase = t % 4.0;
        let distance = (blink_phase - 1.0).abs();
        let pulse = if distance < 0.16 {
            0.5 + 0.5 * (std::f64::consts::PI * distance / 0.16).cos()
        } else {
            0.0
        };
        let eye_open = 1.0 - 0.92 * pulse;
        let breath_scale = 1.0 + 0.006 * (TAU * t / 4.0).sin();
        let sway = 0.006 * (TAU * t / 8.0).sin();
        for part in &mut layers {
            if part.name == "ground-shadow" {
                continue;
            }
            part.center.x = (part.center.x - 0.5) * breath_scale + 0.5 + sway;
            part.center.y = (part.center.y - 0.88) * breath_scale + 0.88;
            part.style.width *= breath_scale;
            part.style.height *= breath_scale;
            part.style.stroke_width *= breath_scale;
            if part.name == "left-eye" || part.name == "right-eye" {
                part.style.height *= eye_open;
            }
        }
        Ok(MotionSample {
            parts: layers,
            explain_weight,
            eye_open,
            breath_scale,
            sway,
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn same(a: &MotionSample, b: &MotionSample) {
        assert_eq!(a.parts.len(), b.parts.len());
        for (x, y) in a.parts.iter().zip(&b.parts) {
            assert_eq!(x.name, y.name);
            assert_eq!(x.center, y.center);
            assert_eq!(x.rotation_degrees, y.rotation_degrees);
            assert_eq!(x.style, y.style);
        }
    }
    #[test]
    fn rate_guard_and_large_ticks() {
        assert_eq!(MotionClock::new(0).unwrap_err(), MotionError::FrameRate);
        assert_eq!(MotionClock::new(241).unwrap_err(), MotionError::FrameRate);
        let c = MotionClock::new(30).unwrap();
        same(
            &c.sample(u64::MAX).unwrap(),
            &c.sample(u64::MAX % c.loop_ticks()).unwrap(),
        );
    }
    #[test]
    fn exact_repeat_and_seek_order_independence() {
        let c = MotionClock::new(30).unwrap();
        for tick in [0, 1, 30, 60, 120, 239, 17, 0] {
            same(
                &c.sample(tick).unwrap(),
                &c.sample(tick + c.loop_ticks() * 100).unwrap(),
            );
        }
    }
    #[test]
    fn neutral_explain_and_blink_land_at_named_ticks() {
        let c = MotionClock::new(30).unwrap();
        assert_eq!(c.sample(0).unwrap().explain_weight, 0.0);
        assert_eq!(c.sample(120).unwrap().explain_weight, 1.0);
        assert_eq!(c.sample(0).unwrap().eye_open, 1.0);
        assert!((c.sample(30).unwrap().eye_open - 0.08).abs() < 1e-12);
        assert_eq!(c.sample(40).unwrap().eye_open, 1.0);
    }
    #[test]
    fn full_loop_keeps_names_finite_sizes_and_bounded_centers() {
        let c = MotionClock::new(60).unwrap();
        let first = c.sample(0).unwrap();
        for tick in 0..c.loop_ticks() {
            let s = c.sample(tick).unwrap();
            assert_eq!(s.parts.len(), first.parts.len());
            assert!((0.994..=1.006).contains(&s.breath_scale));
            assert!(s.sway.abs() <= 0.0061);
            for (p, original) in s.parts.iter().zip(&first.parts) {
                assert_eq!(p.name, original.name);
                assert!(p.center.x.is_finite() && p.center.y.is_finite());
                assert!((0.0..=1.0).contains(&p.center.x));
                assert!((0.0..=1.0).contains(&p.center.y));
                assert!(p.style.width > 0.0 && p.style.height > 0.0);
                assert!(p.rotation_degrees.is_finite());
            }
        }
    }
    #[test]
    fn adjacent_pose_samples_do_not_jump_at_loop_wrap() {
        let c = MotionClock::new(60).unwrap();
        let mut previous = c.sample(c.loop_ticks() - 1).unwrap();
        for tick in 0..c.loop_ticks() {
            let next = c.sample(tick).unwrap();
            for (a, b) in previous.parts.iter().zip(&next.parts) {
                assert!((a.center.x - b.center.x).abs() < 0.004);
                assert!((a.center.y - b.center.y).abs() < 0.004);
                assert!((a.rotation_degrees - b.rotation_degrees).abs() < 2.0);
            }
            previous = next;
        }
    }
}
