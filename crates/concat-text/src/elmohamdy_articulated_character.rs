//! Generic 2D articulated rig and keyframe sampler. No image assets or pose inference.
//! Angles use radians in screen coordinates. Coordinates are caller-defined pixels.
use std::f64::consts::PI;
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}
impl Point {
    pub fn distance(self, b: Self) -> f64 {
        (self.x - b.x).hypot(self.y - b.y)
    }
    fn add(self, b: Self) -> Self {
        Self {
            x: self.x + b.x,
            y: self.y + b.y,
        }
    }
}
#[derive(Clone, Debug)]
pub struct Bone {
    pub parent: Option<usize>,
    pub length: f64,
}
#[derive(Clone, Debug)]
pub struct Rig {
    bones: Vec<Bone>,
}
#[derive(Clone, Debug)]
pub struct Pose {
    pub root: Point,
    pub angles: Vec<f64>,
}
#[derive(Clone, Copy, Debug)]
pub struct Segment {
    pub start: Point,
    pub end: Point,
    pub angle: f64,
}
#[derive(Clone, Debug)]
pub struct Keyframe {
    pub time: f64,
    pub pose: Pose,
}
#[derive(Clone, Copy, Debug)]
pub enum Easing {
    Linear,
    Smooth,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Error {
    Empty,
    NonFinite,
    InvalidLength,
    InvalidParent,
    InvalidPose,
    InvalidTime,
    Unreachable,
}
impl Rig {
    pub fn bones(&self) -> &[Bone] {
        &self.bones
    }
    pub fn new(bones: Vec<Bone>) -> Result<Self, Error> {
        if bones.is_empty() {
            return Err(Error::Empty);
        }
        for (i, b) in bones.iter().enumerate() {
            if !b.length.is_finite() {
                return Err(Error::NonFinite);
            }
            if b.length <= 0. {
                return Err(Error::InvalidLength);
            }
            if let Some(p) = b.parent {
                if p >= i {
                    return Err(Error::InvalidParent);
                }
            }
        }
        Ok(Self { bones })
    }
    pub fn validate(&self, p: &Pose) -> Result<(), Error> {
        if p.angles.len() != self.bones.len() {
            return Err(Error::InvalidPose);
        }
        if !p.root.x.is_finite() || !p.root.y.is_finite() || p.angles.iter().any(|x| !x.is_finite())
        {
            return Err(Error::NonFinite);
        }
        Ok(())
    }
    pub fn solve(&self, p: &Pose) -> Result<Vec<Segment>, Error> {
        self.validate(p)?;
        let mut out: Vec<Segment> = Vec::with_capacity(self.bones.len());
        for (i, b) in self.bones.iter().enumerate() {
            let (start, base) = if let Some(parent) = b.parent {
                (out[parent].end, out[parent].angle)
            } else {
                (p.root, 0.)
            };
            let angle = base + p.angles[i];
            let end = start.add(Point {
                x: b.length * angle.cos(),
                y: b.length * angle.sin(),
            });
            if !end.x.is_finite() || !end.y.is_finite() || !angle.is_finite() {
                return Err(Error::NonFinite);
            }
            out.push(Segment { start, end, angle });
        }
        Ok(out)
    }
    /// Explicit foot/hand lock on a two-bone chain. Nothing tracks footage automatically.
    /// Rejects unreachable targets, rather than silently stretching bones.
    pub fn lock_two_bone(
        &self,
        p: &Pose,
        upper: usize,
        lower: usize,
        target: Point,
        bend: f64,
    ) -> Result<Pose, Error> {
        if upper >= self.bones.len()
            || lower >= self.bones.len()
            || self.bones[lower].parent != Some(upper)
        {
            return Err(Error::InvalidParent);
        }
        if !target.x.is_finite() || !target.y.is_finite() || !bend.is_finite() {
            return Err(Error::NonFinite);
        }
        let solved = self.solve(p)?;
        let start = solved[upper].start;
        let a = self.bones[upper].length;
        let b = self.bones[lower].length;
        let d = start.distance(target);
        if d > a + b + 1e-9 || d < (a - b).abs() - 1e-9 || d < 1e-10 {
            return Err(Error::Unreachable);
        }
        let direction = (target.y - start.y).atan2(target.x - start.x);
        let cos = ((a * a + d * d - b * b) / (2. * a * d)).clamp(-1., 1.);
        let ua = direction + if bend >= 0. { cos.acos() } else { -cos.acos() };
        let joint = start.add(Point {
            x: a * ua.cos(),
            y: a * ua.sin(),
        });
        let la = (target.y - joint.y).atan2(target.x - joint.x);
        let parent_angle = self.bones[upper]
            .parent
            .map(|n| solved[n].angle)
            .unwrap_or(0.);
        let mut out = p.clone();
        out.angles[upper] = ua - parent_angle;
        out.angles[lower] = la - ua;
        Ok(out)
    }
}
#[derive(Clone, Debug)]
pub struct Track {
    keys: Vec<Keyframe>,
    easing: Easing,
}
fn delta(a: f64, b: f64) -> f64 {
    (b - a + PI).rem_euclid(2. * PI) - PI
}
impl Track {
    pub fn new(rig: &Rig, keys: Vec<Keyframe>, easing: Easing) -> Result<Self, Error> {
        if keys.is_empty() {
            return Err(Error::Empty);
        }
        let mut prev = f64::NEG_INFINITY;
        for k in &keys {
            rig.validate(&k.pose)?;
            if !k.time.is_finite() {
                return Err(Error::NonFinite);
            }
            if k.time <= prev {
                return Err(Error::InvalidTime);
            }
            prev = k.time;
        }
        Ok(Self { keys, easing })
    }
    /// Times outside keys hold endpoints. No hidden looping or timebase conversion.
    pub fn sample(&self, time: f64) -> Result<Pose, Error> {
        if !time.is_finite() {
            return Err(Error::NonFinite);
        }
        if time <= self.keys[0].time {
            return Ok(self.keys[0].pose.clone());
        }
        for pair in self.keys.windows(2) {
            let a = &pair[0];
            let b = &pair[1];
            if time <= b.time {
                let mut q = (time - a.time) / (b.time - a.time);
                if matches!(self.easing, Easing::Smooth) {
                    q = q * q * (3. - 2. * q)
                }
                return Ok(Pose {
                    root: Point {
                        x: a.pose.root.x + (b.pose.root.x - a.pose.root.x) * q,
                        y: a.pose.root.y + (b.pose.root.y - a.pose.root.y) * q,
                    },
                    angles: a
                        .pose
                        .angles
                        .iter()
                        .zip(&b.pose.angles)
                        .map(|(x, y)| x + delta(*x, *y) * q)
                        .collect(),
                });
            }
        }
        Ok(self.keys.last().unwrap().pose.clone())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn rig() -> Rig {
        Rig::new(vec![
            Bone {
                parent: None,
                length: 60.,
            },
            Bone {
                parent: Some(0),
                length: 50.,
            },
            Bone {
                parent: Some(1),
                length: 12.,
            },
        ])
        .unwrap()
    }
    fn pose(a: f64) -> Pose {
        Pose {
            root: Point { x: 30., y: 30. },
            angles: vec![a, 0.5, 0.],
        }
    }
    #[test]
    fn rejects_cycles_and_lengths() {
        assert_eq!(
            Rig::new(vec![Bone {
                parent: Some(0),
                length: 1.
            }])
            .unwrap_err(),
            Error::InvalidParent
        );
        assert_eq!(
            Rig::new(vec![Bone {
                parent: None,
                length: 0.
            }])
            .unwrap_err(),
            Error::InvalidLength
        )
    }
    #[test]
    fn continuous_fixed_lengths_and_joins() {
        let r = rig();
        let t = Track::new(
            &r,
            vec![
                Keyframe {
                    time: 0.,
                    pose: pose(0.),
                },
                Keyframe {
                    time: 1.,
                    pose: pose(1.5),
                },
            ],
            Easing::Smooth,
        )
        .unwrap();
        let mut previous = None;
        for n in 0..=240 {
            let s = r.solve(&t.sample(n as f64 / 240.).unwrap()).unwrap();
            for (i, b) in s.iter().enumerate() {
                assert!((b.start.distance(b.end) - r.bones[i].length).abs() < 1e-10);
                if i > 0 {
                    assert!(b.start.distance(s[i - 1].end) < 1e-10)
                }
            }
            if let Some(p) = previous {
                assert!(s[2].end.distance(p) < 2.)
            }
            previous = Some(s[2].end);
        }
    }
    #[test]
    fn planted_endpoint_over_moving_root() {
        let r = rig();
        let target = Point { x: 90., y: 90. };
        for n in 0..240 {
            let mut p = pose(0.);
            p.root.x += 10. * (n as f64 / 40.).sin();
            let p = r.lock_two_bone(&p, 0, 1, target, 1.).unwrap();
            let s = r.solve(&p).unwrap();
            assert!(s[1].end.distance(target) < 1e-8);
            assert!((s[0].start.distance(s[0].end) - 60.).abs() < 1e-8)
        }
    }
    #[test]
    fn shortest_rotation() {
        let r = rig();
        let t = Track::new(
            &r,
            vec![
                Keyframe {
                    time: 0.,
                    pose: pose(179f64.to_radians()),
                },
                Keyframe {
                    time: 1.,
                    pose: pose(-179f64.to_radians()),
                },
            ],
            Easing::Linear,
        )
        .unwrap();
        assert!((t.sample(0.5).unwrap().angles[0] - PI).abs() < 1e-9)
    }
    #[test]
    fn endpoint_holds() {
        let r = rig();
        let t = Track::new(
            &r,
            vec![
                Keyframe {
                    time: 0.,
                    pose: pose(0.),
                },
                Keyframe {
                    time: 1.,
                    pose: pose(1.),
                },
            ],
            Easing::Linear,
        )
        .unwrap();
        assert_eq!(t.sample(-1.).unwrap().angles, pose(0.).angles);
        assert_eq!(t.sample(2.).unwrap().angles, pose(1.).angles)
    }
    #[test]
    fn unreachable_does_not_stretch() {
        assert_eq!(
            rig()
                .lock_two_bone(&pose(0.), 0, 1, Point { x: 500., y: 500. }, 1.)
                .unwrap_err(),
            Error::Unreachable
        )
    }
    #[test]
    fn invalid_inputs() {
        let r = rig();
        assert!(
            r.solve(&Pose {
                root: Point { x: f64::NAN, y: 0. },
                angles: vec![0.; 3]
            })
            .is_err()
        );
        assert!(
            Track::new(
                &r,
                vec![
                    Keyframe {
                        time: 0.,
                        pose: pose(0.)
                    },
                    Keyframe {
                        time: 0.,
                        pose: pose(1.)
                    }
                ],
                Easing::Smooth
            )
            .is_err()
        )
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Motion {
    Hinge,
    Squat,
    Curl,
    Hold,
}
/// Explicit geometry: thigh/shin/foot, trunk/neck/head axis, upper arm/forearm.
pub fn character_rig() -> Rig {
    Rig::new(vec![
        Bone {
            parent: None,
            length: 112.,
        },
        Bone {
            parent: Some(0),
            length: 112.,
        },
        Bone {
            parent: Some(1),
            length: 32.,
        },
        Bone {
            parent: None,
            length: 142.,
        },
        Bone {
            parent: Some(3),
            length: 22.,
        },
        Bone {
            parent: Some(4),
            length: 30.,
        },
        Bone {
            parent: Some(3),
            length: 66.,
        },
        Bone {
            parent: Some(6),
            length: 79.,
        },
    ])
    .unwrap()
}
/// Procedural demonstration, not motion capture. Four-second cycles; negative time rejected.
pub fn sample(seconds: f64, motion: Motion) -> Result<Pose, Error> {
    if !seconds.is_finite() {
        return Err(Error::NonFinite);
    }
    if seconds < 0. {
        return Err(Error::InvalidTime);
    }
    let q = if matches!(motion, Motion::Hold) {
        0.6
    } else {
        0.5 - 0.5 * (seconds * PI / 2.).cos()
    };
    let active = matches!(motion, Motion::Hinge | Motion::Squat);
    let root = Point {
        x: 290. - if active { 66. * q } else { 0. },
        y: 300.
            + if active {
                if matches!(motion, Motion::Squat) {
                    95. * q
                } else {
                    67. * q
                }
            } else {
                0.
            },
    };
    let trunk = -PI / 2.
        + if active {
            q * if matches!(motion, Motion::Squat) {
                0.55
            } else {
                0.85
            }
        } else {
            0.
        };
    let mut p = Pose {
        root,
        angles: vec![PI / 2., 0., 0., trunk, 0., 0., PI / 2. - trunk, 0.],
    };
    let r = character_rig();
    p = r.lock_two_bone(&p, 0, 1, Point { x: 294., y: 522. }, -1.)?;
    let s = r.solve(&p)?;
    p.angles[2] = -s[1].angle;
    let shoulder = s[3].end;
    if matches!(motion, Motion::Curl | Motion::Hold) {
        p.angles[6] = PI / 2. - trunk;
        p.angles[7] = -q * 2.4;
    } else if matches!(motion, Motion::Squat) {
        p = r.lock_two_bone(
            &p,
            6,
            7,
            Point {
                x: shoulder.x - 30.,
                y: shoulder.y - 8.,
            },
            -1.,
        )?;
    } else {
        p = r.lock_two_bone(
            &p,
            6,
            7,
            Point {
                x: shoulder.x - 5.,
                y: shoulder.y + 144.,
            },
            1.,
        )?;
    }
    Ok(p)
}
/// Normalized cycle phase in [0,1], no implicit clamping of caller mistakes.
pub fn sample_normalized(phase: f64, motion: Motion) -> Result<Pose, Error> {
    if !(0.0..=1.0).contains(&phase) {
        return Err(Error::InvalidTime);
    }
    sample(phase * 4., motion)
}
fn path(points: &[Point], closed: bool) -> Option<tiny_skia::Path> {
    let mut b = tiny_skia::PathBuilder::new();
    let p = points.first()?;
    b.move_to(p.x as f32, p.y as f32);
    for p in &points[1..] {
        b.line_to(p.x as f32, p.y as f32)
    }
    if closed {
        b.close()
    }
    b.finish()
}
fn paint(c: [u8; 4]) -> tiny_skia::Paint<'static> {
    let mut p = tiny_skia::Paint::default();
    p.set_color_rgba8(c[0], c[1], c[2], c[3]);
    p.anti_alias = true;
    p
}
const BONE: [u8; 4] = [220, 196, 145, 255];
const EDGE: [u8; 4] = [104, 85, 57, 255];
/// Transparent frame; PNG export uses straight alpha as the PNG format defines.
/// Raw Pixmap pixels are premultiplied RGBA as tiny-skia defines. Use PNG for interchange.
pub fn render(pose: &Pose, size: (u32, u32)) -> Result<tiny_skia::Pixmap, Error> {
    let rig = character_rig();
    let s = rig.solve(pose)?;
    let (w, h) = size;
    if w == 0 || h == 0 || w > 4096 || h > 4096 {
        return Err(Error::InvalidPose);
    }
    let mut pix = tiny_skia::Pixmap::new(w, h).ok_or(Error::InvalidPose)?;
    let scale = (w as f32 / 540.).min(h as f32 / 600.);
    let tr = tiny_skia::Transform::from_scale(scale, scale).post_translate(
        (w as f32 - 540. * scale) / 2.,
        (h as f32 - 600. * scale) / 2.,
    );
    fn stroke(
        p: &mut tiny_skia::Pixmap,
        a: &[Point],
        width: f32,
        color: [u8; 4],
        tr: tiny_skia::Transform,
    ) {
        if let Some(path) = path(a, false) {
            p.stroke_path(
                &path,
                &paint(color),
                &tiny_skia::Stroke {
                    width,
                    line_cap: tiny_skia::LineCap::Round,
                    line_join: tiny_skia::LineJoin::Round,
                    ..Default::default()
                },
                tr,
                None,
            );
        }
    }
    fn fill(p: &mut tiny_skia::Pixmap, a: &[Point], color: [u8; 4], tr: tiny_skia::Transform) {
        if let Some(path) = path(a, true) {
            p.fill_path(&path, &paint(color), tiny_skia::FillRule::Winding, tr, None);
        }
    }
    let bone = |pix: &mut tiny_skia::Pixmap, a: Point, b: Point, width: f32| {
        stroke(pix, &[a, b], width + 2., EDGE, tr);
        stroke(pix, &[a, b], width, BONE, tr);
    };
    // Far limbs are explicit drawing offsets, not extra independent motion channels.
    for off in [-12., 0.] {
        for (i, width) in [(0, 9.), (1, 7.), (2, 5.), (6, 5.), (7, 4.)] {
            let a = Point {
                x: s[i].start.x + off,
                y: s[i].start.y,
            };
            let b = Point {
                x: s[i].end.x + off,
                y: s[i].end.y,
            };
            bone(&mut pix, a, b, width);
        }
    }
    let hip = pose.root;
    let u = Point {
        x: s[3].angle.cos(),
        y: s[3].angle.sin(),
    };
    let n = Point { x: -u.y, y: u.x };
    let local = |z: f64, x: f64| Point {
        x: hip.x + u.x * z + n.x * x,
        y: hip.y + u.y * z + n.y * x,
    };
    for j in 0..19 {
        let pt = local(12. + j as f64 * 7., 0.);
        let end = pt.add(Point {
            x: u.x * 3.,
            y: u.y * 3.,
        });
        bone(&mut pix, pt, end, 5.);
    }
    for j in 0..8 {
        let z = 73. + j as f64 * 7.;
        let span = 18. + 8. * ((j as f64 + 1.) / 9. * PI).sin();
        let points: Vec<_> = (0..=40)
            .map(|k| {
                let v = k as f64 / 40.;
                local(
                    z - 12. * (PI * v).sin() + 3. * v,
                    span * (PI * v / 2.).sin(),
                )
            })
            .collect();
        stroke(&mut pix, &points, 5., EDGE, tr);
        stroke(&mut pix, &points, 3., BONE, tr);
    }
    bone(&mut pix, local(82., 25.), local(127., 24.), 3.);
    bone(&mut pix, local(129., 0.), local(132., 24.), 4.);
    let pelvis = [
        local(0., -15.),
        local(23., -23.),
        local(32., -15.),
        local(24., -3.),
        local(11., 0.),
        local(24., 6.),
        local(25., 18.),
        local(10., 24.),
        local(-9., 11.),
        local(-11., -3.),
    ];
    fill(&mut pix, &pelvis, BONE, tr);
    let mut outline = pelvis.to_vec();
    outline.push(pelvis[0]);
    stroke(&mut pix, &outline, 2., EDGE, tr);
    bone(&mut pix, local(24., 0.), hip, 5.);
    bone(&mut pix, s[4].start, s[5].end, 5.);
    let head = s[5].end;
    let mut skull = Vec::new();
    for j in 0..=64 {
        let a = j as f64 / 64. * 2. * PI;
        skull.push(Point {
            x: head.x + 20. * a.cos(),
            y: head.y + 25. * a.sin(),
        });
    }
    fill(&mut pix, &skull, BONE, tr);
    stroke(&mut pix, &skull, 2., EDGE, tr);
    let eye = head.add(Point { x: 10., y: 2. });
    stroke(
        &mut pix,
        &[eye, eye.add(Point { x: 1., y: 2. })],
        5.,
        EDGE,
        tr,
    );
    // Hand-held dumbbell stays attached to the sampled wrist.
    let wrist = s[7].end;
    stroke(
        &mut pix,
        &[
            wrist.add(Point { x: -20., y: 0. }),
            wrist.add(Point { x: 20., y: 0. }),
        ],
        4.,
        [100, 106, 110, 255],
        tr,
    );
    for x in [-21., 21.] {
        stroke(
            &mut pix,
            &[
                wrist.add(Point { x, y: -12. }),
                wrist.add(Point { x, y: 12. }),
            ],
            8.,
            [49, 53, 58, 255],
            tr,
        );
    }
    Ok(pix)
}
#[cfg(test)]
mod character_tests {
    use super::*;
    #[test]
    fn preset_contacts_and_lengths() {
        let r = character_rig();
        for motion in [Motion::Hinge, Motion::Squat, Motion::Curl, Motion::Hold] {
            for i in 0..=240 {
                let p = sample(i as f64 / 60., motion).unwrap();
                let s = r.solve(&p).unwrap();
                assert!(s[1].end.distance(Point { x: 294., y: 522. }) < 1e-8);
                assert!((s[2].end.y - 522.).abs() < 1e-8);
                for (b, l) in s.iter().zip(&r.bones) {
                    assert!((b.start.distance(b.end) - l.length).abs() < 1e-8)
                }
            }
        }
    }
    #[test]
    fn render_changes_with_pose_and_has_alpha() {
        let a = render(&sample(0., Motion::Hinge).unwrap(), (540, 600)).unwrap();
        let b = render(&sample(2., Motion::Hinge).unwrap(), (540, 600)).unwrap();
        assert_ne!(a.data(), b.data());
        assert_eq!(a.pixel(0, 0).unwrap().alpha(), 0);
        assert_eq!(
            a.data(),
            render(&sample(0., Motion::Hinge).unwrap(), (540, 600))
                .unwrap()
                .data()
        )
    }
    #[test]
    fn hold_is_constant() {
        assert_eq!(
            sample(0., Motion::Hold).unwrap().angles,
            sample(3., Motion::Hold).unwrap().angles
        )
    }
}

#[cfg(test)]
mod extra_tests {
    use super::*;
    #[test]
    fn normalized_matches_seconds() {
        for m in [Motion::Hinge, Motion::Squat, Motion::Curl, Motion::Hold] {
            for i in 0..=20 {
                let q = i as f64 / 20.;
                assert_eq!(
                    sample_normalized(q, m).unwrap().angles,
                    sample(q * 4., m).unwrap().angles
                )
            }
        }
    }
    #[test]
    fn rejects_bad_render_sizes_and_times() {
        let p = sample(0., Motion::Hinge).unwrap();
        assert!(render(&p, (0, 10)).is_err());
        assert!(render(&p, (8192, 10)).is_err());
        assert!(sample_normalized(f64::NAN, Motion::Curl).is_err());
        assert!(sample(-1., Motion::Curl).is_err())
    }
    #[test]
    fn limbs_do_not_jump() {
        let r = character_rig();
        for m in [Motion::Hinge, Motion::Squat, Motion::Curl] {
            let mut last = r.solve(&sample(0., m).unwrap()).unwrap();
            for i in 1..=960 {
                let now = r.solve(&sample(i as f64 / 240., m).unwrap()).unwrap();
                for (a, b) in now.iter().zip(last) {
                    assert!(a.end.distance(b.end) < 3.)
                }
                last = now;
            }
        }
    }
  }
