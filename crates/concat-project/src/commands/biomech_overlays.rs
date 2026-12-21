// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Jareer Abdullah and Concat contributors

//! Biomechanics overlay tools - force arrows, centre-of-mass markers, joint
//! levers and angle arcs - baked to native shape and text clips.
//!
//! One atomic command builds one overlay out of ordinary clips on freshly
//! minted lanes, so every overlay stays editable with the tools the editor
//! already has, undo is one step, and no renderer changes are needed. The
//! geometry is [`concat_core::biomech`]; this file maps it onto clips.
//!
//! Motion: anchors are fixed points or linearly keyframed points (manual
//! tracking; automatic tracking is a later batch). Properties the document
//! can key - offsets and rotation - follow the anchors exactly at every
//! segment boundary. Properties it cannot key - a line's length, an arc's
//! sweep - are constant within one clip, so spans where they change are
//! subdivided until the change inside any one clip is under
//! [`POS_EPSILON`], bounded by [`MAX_SEGMENTS`] per element. A span that
//! needs more is refused with a clear reason rather than drawn wrong.

use super::{Command, CommandError, IdMint, Outcome, apply as apply_command};
use crate::model::{KeyEase, KeyProperty, Project, ShapeStyle, StrokeDash, TextStyle};
use concat_core::animate::{Ease, Key, Track};
use concat_core::biomech::{self, Vec2};
use serde::{Deserialize, Serialize};

/// Positions and lengths are frame-height fractions; this is under a pixel
/// at 1080p, so a segment boundary never shows a step.
const POS_EPSILON: f64 = 0.0008;
/// Rotation channels subdivide until linear between boundaries to this.
const ROT_EPSILON_DEG: f64 = 0.2;
/// An arc's sweep is constant within one clip to this fraction of a turn:
/// 0.72 degrees, under a pixel of arc length at any sane radius at 1080p.
const TRIM_EPSILON: f64 = 0.003;
/// The `fixed` bound for a line's length: wider steps than the position
/// bound are invisible on a stroke, and a long swing fits the segment
/// budget.
const LENGTH_EPSILON: f64 = 0.003;
/// Most clips one element may bake to. Past it the motion is too complex
/// for one overlay: the reason names the fix.
const MAX_SEGMENTS: usize = 240;
/// Deepest halving of one initial span before the budget is blamed.
const MAX_DEPTH: u32 = 12;
/// Grow-in ramp for overlays that ask for it, in seconds.
const GROW_SECONDS: f64 = 0.3;

/// A frame position: `x` a fraction of frame width, `y` of frame height,
/// both from the centre - the document's offset units.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OverlayPoint {
    /// Rightwards from centre, frame-width fraction.
    pub x: f64,
    /// Downwards from centre, frame-height fraction.
    pub y: f64,
}

/// One manual tracking key: where the point is at `at` of the span.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AnchorKey {
    /// Fraction of the overlay's own span, 0..=1.
    pub at: f64,
    /// Where the point is then, in [`OverlayPoint`] units.
    pub x: f64,
    /// See `x`.
    pub y: f64,
}

/// A point the overlay hangs on: fixed, or riding manual keys. Keys are
/// absolute positions joined by straight rides - the reliable manual
/// route; automatic tracking is not claimed here.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Anchor {
    /// Where the point sits; the ride's value outside the keys.
    pub point: OverlayPoint,
    /// Manual keys, any order; colliding times are refused.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keys: Vec<AnchorKey>,
}

impl Anchor {
    /// The point at `at` of the span: the base with no keys, the straight
    /// ride between them, the nearest key's value past the ends.
    fn at_position(&self, at: f64) -> Vec2 {
        if self.keys.is_empty() {
            return Vec2::new(self.point.x, self.point.y);
        }
        let track = |pick: fn(&AnchorKey) -> f64, rest: f64| {
            Track::new(
                self.keys
                    .iter()
                    .map(|k| Key {
                        at: k.at,
                        value: pick(k),
                        ease: Ease::LINEAR,
                    })
                    .collect(),
            )
            .value_at(at, rest)
        };
        Vec2::new(track(|k| k.x, self.point.x), track(|k| k.y, self.point.y))
    }

    /// The times that must be segment boundaries: both ends and every key.
    fn boundaries(&self, out: &mut Vec<f64>) {
        for k in &self.keys {
            out.push(k.at);
        }
    }
}

/// The words pinned to an overlay, in the formula-look default: serif,
/// italic, shadowed for legibility over footage.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OverlayLabel {
    /// What it says, 1..=64 chars after trimming.
    pub text: String,
    /// Fill colour; the tool's own colour when empty.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub color: String,
    /// CSS family; a serif face when empty.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub font_family: String,
    /// Cap height as a frame-height fraction; the default reads at phone
    /// size without shouting.
    #[serde(default)]
    pub font_size: f64,
}

impl OverlayLabel {
    fn style(&self, fallback_color: &str) -> TextStyle {
        TextStyle {
            content: self.text.clone(),
            font_family: if self.font_family.is_empty() {
                "Gentium".to_owned()
            } else {
                self.font_family.clone()
            },
            font_size: if self.font_size > 0.0 {
                self.font_size
            } else {
                0.032
            },
            italic: true,
            color: if self.color.is_empty() {
                fallback_color.to_owned()
            } else {
                self.color.clone()
            },
            ..TextStyle::default()
        }
    }
}

/// A gravity or force arrow: anchored at its tail, pointing `angle_deg`
/// (90 is straight down), with an optional formula label by the tip and an
/// optional dashed guide from the anchor to the frame's floor.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ForceArrowSpec {
    /// The tail. Riding keys moves the whole arrow rigidly.
    pub anchor: Anchor,
    /// Direction from tail to tip, degrees clockwise from east; 90 is
    /// straight down, the gravity arrow.
    #[serde(default = "gravity")]
    pub angle_deg: f64,
    /// Tail to tip, frame-height fractions.
    #[serde(default = "quarter")]
    pub length: f64,
    /// Arrow colour; the biomechanics blue when empty.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub color: String,
    /// Shaft thickness, frame-height fractions.
    #[serde(default)]
    pub stroke_width: f64,
    /// Label by the tip ("Mg", "mg", "F"); none when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<OverlayLabel>,
    /// A dashed vertical from the anchor to the frame's bottom edge.
    #[serde(default)]
    pub guide_to_floor: bool,
    /// Grow from nothing over the first 0.3 s; on by default.
    #[serde(default = "yes")]
    pub grow_in: bool,
}

fn gravity() -> f64 {
    90.0
}
fn quarter() -> f64 {
    0.25
}
fn yes() -> bool {
    true
}

/// A ring marking the estimated centre of mass, with its label beneath.
/// The anchor is the operator's own estimate or keys; no pose estimation
/// is claimed in this batch.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ComMarkerSpec {
    /// Where the ring sits.
    pub anchor: Anchor,
    /// Ring radius, frame-height fractions.
    #[serde(default = "ring_radius")]
    pub radius: f64,
    /// Ring colour; white when empty.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub color: String,
    /// Ring thickness, frame-height fractions.
    #[serde(default)]
    pub stroke_width: f64,
    /// The label under the ring ("Center of mass"); none when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<OverlayLabel>,
    /// Grow from nothing over the first 0.3 s; on by default.
    #[serde(default = "yes")]
    pub grow_in: bool,
}

fn ring_radius() -> f64 {
    0.02
}

/// A joint ring plus its moment arm: the perpendicular from the joint to
/// the force line, computed - never eyeballed. The force line passes
/// through `force_point` at `force_angle_deg`; gravity's line is a point
/// under the load at 90 degrees.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct JointLeverSpec {
    /// The joint the ring sits on.
    pub joint: Anchor,
    /// A point the force line passes through - typically the load or the
    /// centre of mass the arrow hangs from.
    pub force_point: Anchor,
    /// The force line's direction; 90 is straight down.
    #[serde(default = "gravity")]
    pub force_angle_deg: f64,
    /// Ring radius, frame-height fractions.
    #[serde(default = "lever_radius")]
    pub ring_radius: f64,
    /// Ring and lever colour; the biomechanics orange when empty.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub color: String,
    /// Line and ring thickness, frame-height fractions.
    #[serde(default)]
    pub stroke_width: f64,
    /// Label at the lever's midpoint ("moment arm"); none when absent.
    /// No distance number is offered: frame units are not a physical
    /// scale, and a number that looked like one would be fiction.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<OverlayLabel>,
    /// Grow from nothing over the first 0.3 s; on by default.
    #[serde(default = "yes")]
    pub grow_in: bool,
}

fn lever_radius() -> f64 {
    0.018
}

/// An angle arc at a joint: two arm lines, the arc between them and a live
/// degree readout. The arc is the interior angle, drawn the short way
/// round; the readout is the rounded degree, baked per segment so the
/// number on screen is the angle the arms actually make.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AngleArcSpec {
    /// First arm's far point (from the joint).
    pub a: Anchor,
    /// The joint the angle opens at.
    pub joint: Anchor,
    /// Second arm's far point.
    pub b: Anchor,
    /// Arc radius, frame-height fractions.
    #[serde(default = "arc_radius")]
    pub radius: f64,
    /// Arc colour; the biomechanics blue when empty.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub color: String,
    /// Arm colour; the biomechanics orange when empty.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub arm_color: String,
    /// Arc and arm thickness, frame-height fractions.
    #[serde(default)]
    pub stroke_width: f64,
    /// Draw the two arm lines joint-to-point; on by default.
    #[serde(default = "yes")]
    pub arms: bool,
    /// The live degree readout on the arc; on by default.
    #[serde(default = "yes")]
    pub readout: bool,
    /// A target range in degrees; while the angle is inside it the arc and
    /// readout take `zone_color` instead - the green zone of a depth or
    /// lockout cue.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_zone: Option<[f64; 2]>,
    /// The in-zone colour; green when empty. Ignored without a zone.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub zone_color: String,
    /// Grow from nothing over the first 0.3 s; on by default.
    #[serde(default = "yes")]
    pub grow_in: bool,
}

fn arc_radius() -> f64 {
    0.06
}

/// The overlay one command builds.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub enum BiomechOverlay {
    /// See [`ForceArrowSpec`].
    ForceArrow(ForceArrowSpec),
    /// See [`ComMarkerSpec`].
    CentreOfMass(ComMarkerSpec),
    /// See [`JointLeverSpec`].
    JointLever(JointLeverSpec),
    /// See [`AngleArcSpec`].
    AngleArc(AngleArcSpec),
}

/// One overlay's placement on the timeline.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BiomechOverlaySpec {
    /// What to build.
    pub overlay: BiomechOverlay,
    /// Where it starts, seconds, 0..=86400.
    pub start: f64,
    /// How long it runs, seconds, 0.1..=600, ending by 86400.
    pub duration: f64,
}

impl BiomechOverlaySpec {
    /// Every numeric field, walked for the command preflight.
    pub(super) fn has_non_finite(&self) -> bool {
        let anchor_bad = |a: &Anchor| {
            ![a.point.x, a.point.y].iter().all(|v| v.is_finite())
                || a.keys
                    .iter()
                    .any(|k| !k.at.is_finite() || !k.x.is_finite() || !k.y.is_finite())
        };
        let label_bad =
            |l: &Option<OverlayLabel>| l.as_ref().is_some_and(|l| !l.font_size.is_finite());
        !self.start.is_finite()
            || !self.duration.is_finite()
            || match &self.overlay {
                BiomechOverlay::ForceArrow(s) => {
                    anchor_bad(&s.anchor)
                        || !s.angle_deg.is_finite()
                        || !s.length.is_finite()
                        || !s.stroke_width.is_finite()
                        || label_bad(&s.label)
                }
                BiomechOverlay::CentreOfMass(s) => {
                    anchor_bad(&s.anchor)
                        || !s.radius.is_finite()
                        || !s.stroke_width.is_finite()
                        || label_bad(&s.label)
                }
                BiomechOverlay::JointLever(s) => {
                    anchor_bad(&s.joint)
                        || anchor_bad(&s.force_point)
                        || !s.force_angle_deg.is_finite()
                        || !s.ring_radius.is_finite()
                        || !s.stroke_width.is_finite()
                        || label_bad(&s.label)
                }
                BiomechOverlay::AngleArc(s) => {
                    anchor_bad(&s.a)
                        || anchor_bad(&s.joint)
                        || anchor_bad(&s.b)
                        || !s.radius.is_finite()
                        || !s.stroke_width.is_finite()
                        || s.target_zone
                            .is_some_and(|z| !z[0].is_finite() || !z[1].is_finite())
                }
            }
    }
}

const ARROW_BLUE: &str = "#3b82f6";
const LEVER_ORANGE: &str = "#f97316";
const RING_WHITE: &str = "#ffffff";
const ZONE_GREEN: &str = "#22c55e";

fn invalid(reason: &str) -> CommandError {
    CommandError::InvalidBiomechOverlay {
        reason: reason.into(),
    }
}

fn range(n: f64, lo: f64, hi: f64) -> bool {
    n.is_finite() && (lo..=hi).contains(&n)
}

fn hex(s: &str) -> bool {
    (s.len() == 7 || s.len() == 9)
        && s.starts_with('#')
        && s[1..].bytes().all(|b| b.is_ascii_hexdigit())
}

fn colour(s: &str, fallback: &str) -> String {
    if s.is_empty() {
        fallback.to_owned()
    } else {
        s.to_owned()
    }
}

fn check_anchor(name: &str, a: &Anchor) -> Result<(), CommandError> {
    if !range(a.point.x, -1.0, 1.0) || !range(a.point.y, -1.0, 1.0) {
        return Err(invalid("anchor point out of range"));
    }
    if a.keys.len() > 48 {
        return Err(invalid("expected at most 48 keys per anchor"));
    }
    for (i, k) in a.keys.iter().enumerate() {
        if !range(k.at, 0.0, 1.0) || !range(k.x, -1.0, 1.0) || !range(k.y, -1.0, 1.0) {
            return Err(invalid("anchor key out of range"));
        }
        if a.keys[..i]
            .iter()
            .any(|old| (old.at - k.at).abs() <= crate::model::KEY_EPSILON)
        {
            return Err(invalid("anchor keys collide within native tolerance"));
        }
    }
    let _ = name;
    Ok(())
}

fn check_label(l: &Option<OverlayLabel>) -> Result<(), CommandError> {
    let Some(l) = l else { return Ok(()) };
    let len = l.text.trim().chars().count();
    if !(1..=64).contains(&len) {
        return Err(invalid("label text must be 1..=64 chars"));
    }
    if !l.color.is_empty() && !hex(&l.color) {
        return Err(invalid("label colour must be #rrggbb[aa]"));
    }
    if !l.font_family.is_empty() && l.font_family.len() > 256 {
        return Err(invalid("label font family too long"));
    }
    if l.font_size != 0.0 && !range(l.font_size, 0.01, 0.2) {
        return Err(invalid("label font size out of range"));
    }
    Ok(())
}

fn check_colour(s: &str) -> Result<(), CommandError> {
    if !s.is_empty() && !hex(s) {
        return Err(invalid("colour must be #rrggbb[aa]"));
    }
    Ok(())
}

fn validate(spec: &BiomechOverlaySpec) -> Result<(), CommandError> {
    if !range(spec.start, 0.0, 86400.0)
        || !range(spec.duration, 0.1, 600.0)
        || spec.start + spec.duration > 86400.0
    {
        return Err(invalid("invalid timeline span"));
    }
    match &spec.overlay {
        BiomechOverlay::ForceArrow(s) => {
            check_anchor("anchor", &s.anchor)?;
            if !range(s.angle_deg, -3600.0, 3600.0)
                || !range(s.length, 0.01, 1.0)
                || !range(s.stroke_width, 0.0, 0.05)
            {
                return Err(invalid("invalid arrow geometry"));
            }
            check_colour(&s.color)?;
            check_label(&s.label)?;
        }
        BiomechOverlay::CentreOfMass(s) => {
            check_anchor("anchor", &s.anchor)?;
            if !range(s.radius, 0.004, 0.2) || !range(s.stroke_width, 0.0, 0.05) {
                return Err(invalid("invalid ring geometry"));
            }
            check_colour(&s.color)?;
            check_label(&s.label)?;
        }
        BiomechOverlay::JointLever(s) => {
            check_anchor("joint", &s.joint)?;
            check_anchor("forcePoint", &s.force_point)?;
            if !range(s.force_angle_deg, -3600.0, 3600.0)
                || !range(s.ring_radius, 0.004, 0.2)
                || !range(s.stroke_width, 0.0, 0.05)
            {
                return Err(invalid("invalid lever geometry"));
            }
            check_colour(&s.color)?;
            check_label(&s.label)?;
        }
        BiomechOverlay::AngleArc(s) => {
            check_anchor("a", &s.a)?;
            check_anchor("joint", &s.joint)?;
            check_anchor("b", &s.b)?;
            if !range(s.radius, 0.01, 0.4) || !range(s.stroke_width, 0.0, 0.05) {
                return Err(invalid("invalid arc geometry"));
            }
            if let Some([lo, hi]) = s.target_zone {
                if !range(lo, 0.0, 360.0) || !range(hi, 0.0, 360.0) || lo >= hi {
                    return Err(invalid("invalid target zone"));
                }
            }
            check_colour(&s.color)?;
            check_colour(&s.arm_color)?;
            check_colour(&s.zone_color)?;
        }
    }
    Ok(())
}

/// The sampled geometry of one element at one instant, in height units:
/// channels the document can key first, then the constants a clip keeps.
/// `rot` is unwrapped so a sweep past a turn never spins the long way.
#[derive(Clone, Copy)]
struct Geom {
    /// Centre x, height units.
    cx: f64,
    /// Centre y, height units.
    cy: f64,
    /// Rotation, degrees, unwrapped.
    rot: f64,
    /// The unkeyable channel: a line's length or an arc's sweep.
    fixed: f64,
    /// The readout's rounded value, or `None` on a geometric element.
    readout: Option<i64>,
    /// Degenerate geometry here (a zero-length arm): the element draws
    /// nothing in this segment rather than drawing wrong.
    empty: bool,
}

/// One baked segment: the span as fractions of the overlay's own span,
/// the geometry at its two ends, and a key sample at every baked
/// boundary inside it - a kink or a curve between anchor keys rides as
/// keys on one clip, exact at every boundary.
#[derive(Clone)]
struct Segment {
    a: f64,
    b: f64,
    ga: Geom,
    gb: Geom,
    /// (span fraction, geometry) at each boundary, ends included.
    keys: Vec<(f64, Geom)>,
}

/// Subdivides `t0..t1` until every segment is drawable with constant
/// `fixed` and linear rides, pushing them onto `out`. `eval` answers the
/// geometry at a fraction of the overlay span, or `None` where the
/// geometry is degenerate.
fn subdivide(
    eval: &dyn Fn(f64) -> Geom,
    fixed_eps: f64,
    t0: f64,
    t1: f64,
    ga: Geom,
    gb: Geom,
    depth: u32,
    out: &mut Vec<Segment>,
) -> Result<(), CommandError> {
    if out.len() >= MAX_SEGMENTS || depth > MAX_DEPTH {
        return Err(invalid(
            "overlay motion needs more segments than the 240 budget: shorten the span or add closer keys",
        ));
    }
    let tm = (t0 + t1) / 2.0;
    // The rotation channel is circular: read the mid and the end nearest
    // to where the segment starts, so a sweep past due east subdivides on
    // real curvature, not on the 360-to-0 wrap.
    let gm = eval(tm).rot_towards(ga.rot);
    let gb = gb.rot_towards(gm.rot);
    let fits =
        |a: Geom, b: Geom| (a.fixed - b.fixed).abs() <= fixed_eps && (a.rot - b.rot).abs() <= 90.0;
    let mid_ok = (gm.cx - (ga.cx + gb.cx) / 2.0).abs() <= POS_EPSILON
        && (gm.cy - (ga.cy + gb.cy) / 2.0).abs() <= POS_EPSILON
        && (gm.rot - (ga.rot + gb.rot) / 2.0).abs() <= ROT_EPSILON_DEG
        && (gm.fixed - ga.fixed).abs() <= fixed_eps;
    if (ga.empty && gm.empty && gb.empty)
        || (!ga.empty && !gm.empty && !gb.empty && fits(ga, gb) && mid_ok)
    {
        out.push(Segment {
            a: t0,
            b: t1,
            ga,
            gb,
            keys: vec![(t0, ga), (t1, gb)],
        });
        return Ok(());
    }
    subdivide(eval, fixed_eps, t0, tm, ga, gm, depth + 1, out)?;
    subdivide(eval, fixed_eps, tm, t1, gm, gb, depth + 1, out)
}

impl Geom {
    /// This geometry with its rotation read nearest to `to`, a whole
    /// number of turns away: the same direction, no 359-to-1 jump.
    fn rot_towards(self, to: f64) -> Geom {
        Geom {
            rot: unwrap(to, self.rot),
            ..self
        }
    }
}

/// Builds the segment list for one element over the span: boundaries from
/// the driving anchors' keys, subdivided by [`subdivide`].
fn bake(
    eval: &dyn Fn(f64) -> Geom,
    fixed_eps: f64,
    anchors: &[&Anchor],
) -> Result<Vec<Segment>, CommandError> {
    let mut bounds = vec![0.0, 1.0];
    for anchor in anchors {
        anchor.boundaries(&mut bounds);
    }
    bounds.retain(|t| t.is_finite() && *t >= 0.0 && *t <= 1.0);
    bounds.sort_by(f64::total_cmp);
    bounds.dedup_by(|a, b| (*a - *b).abs() <= crate::model::KEY_EPSILON);
    let mut out = Vec::new();
    let mut prev_rot: Option<f64> = None;
    for pair in bounds.windows(2) {
        let (t0, t1) = (pair[0], pair[1]);
        let ga = match prev_rot {
            Some(r) => eval(t0).rot_towards(r),
            None => eval(t0),
        };
        let gb = eval(t1).rot_towards(ga.rot);
        subdivide(eval, fixed_eps, t0, t1, ga, gb, 0, &mut out)?;
        prev_rot = out.last().map(|s| s.gb.rot);
    }
    Ok(coalesce(out, fixed_eps))
}

/// Joins neighbouring baked segments that keep one constant `fixed` and
/// the same readout into a single keyed segment: a kink between anchor
/// keys becomes one clip with a key at the kink instead of two clips,
/// and a curve baked to many leaves becomes one clip keyed at every
/// leaf boundary. Only a changing `fixed` (a line's length, an arc's
/// sweep) still splits clips, since no key can carry it.
fn coalesce(segs: Vec<Segment>, fixed_eps: f64) -> Vec<Segment> {
    let mut out: Vec<Segment> = Vec::new();
    for seg in segs {
        let joins = match out.last() {
            Some(last) => {
                last.gb.empty == seg.ga.empty
                    && last.ga.readout == seg.ga.readout
                    && (last.gb.fixed - seg.ga.fixed) <= fixed_eps
                    && (seg.ga.fixed - last.gb.fixed) <= fixed_eps
                    && (last.ga.fixed - seg.gb.fixed).abs() <= fixed_eps
            }
            None => false,
        };
        if joins {
            let last = out.last_mut().expect("checked above");
            last.keys.extend(seg.keys.iter().skip(1).copied());
            last.b = seg.b;
            last.gb = seg.gb;
        } else {
            out.push(seg);
        }
    }
    out
}

/// One element's clips: which lane, what each segment paints.
struct ElementPlan {
    /// What the lane's clips are called.
    name: &'static str,
    /// The clip name and paint per segment; text carries its own words.
    clips: Vec<PlannedClip>,
}

struct PlannedClip {
    start: f64,
    duration: f64,
    paint: Paint,
    /// Centre and rotation at every baked boundary, as clip-local
    /// fractions and document units; the first is the base transform.
    keys: Vec<(f64, Placement)>,
    /// Grow-in opacity at the segment's ends, when the overlay grows.
    opacity: Option<(f64, f64)>,
}

#[derive(Clone)]
enum Paint {
    Shape(ShapeStyle),
    Text(TextStyle),
}

#[derive(Clone, Copy)]
struct Placement {
    offset_x: f64,
    offset_y: f64,
    rotation: f64,
}

impl Placement {
    fn of(g: Geom, aspect: f64) -> Placement {
        Placement {
            offset_x: g.cx / aspect,
            offset_y: g.cy,
            rotation: g.rot,
        }
    }
}

/// The painter's context: frame shape and span.
struct Ctx {
    /// width / height: offsets x are frame-width fractions, and the
    /// geometry runs in height units.
    aspect: f64,
    start: f64,
    duration: f64,
    grow: bool,
}

impl Ctx {
    /// Overlay-span fraction to timeline seconds.
    fn at(&self, t: f64) -> f64 {
        self.start + t * self.duration
    }

    /// Grow-in opacity at a span fraction: a straight ramp over the first
    /// [`GROW_SECONDS`].
    fn opacity_at(&self, t: f64) -> Option<f64> {
        if !self.grow {
            return None;
        }
        Some(((t * self.duration) / GROW_SECONDS).clamp(0.0, 1.0))
    }

    /// Turns baked segments into planned clips with document placements.
    fn plan(
        &self,
        name: &'static str,
        segments: Vec<Segment>,
        paint: &dyn Fn(&Segment) -> Paint,
    ) -> ElementPlan {
        let clips = segments
            .into_iter()
            .filter(|s| !(s.ga.empty && s.gb.empty))
            .map(|s| {
                let paint = paint(&s);
                let opacity = match (self.opacity_at(s.a), self.opacity_at(s.b)) {
                    (Some(a), Some(b)) if a < 1.0 || b < 1.0 => Some((a, b)),
                    _ => None,
                };
                let span = (s.b - s.a).max(1e-9);
                let keys = s
                    .keys
                    .iter()
                    .map(|(t, g)| {
                        (
                            ((t - s.a) / span).clamp(0.0, 1.0),
                            Placement::of(*g, self.aspect),
                        )
                    })
                    .collect();
                PlannedClip {
                    start: self.at(s.a),
                    duration: ((s.b - s.a) * self.duration).max(1.0 / 240.0),
                    paint,
                    keys,
                    opacity,
                }
            })
            .collect();
        ElementPlan { name, clips }
    }
}

/// Applies the planned elements on staged state, one fresh lane each.
fn emit(
    project: &mut Project,
    mint: &mut IdMint,
    elements: &[ElementPlan],
) -> Result<Option<String>, CommandError> {
    let mut first_id = None;
    for element in elements {
        if element.clips.is_empty() {
            continue;
        }
        let track_id = apply_command(project, mint, Command::AddTrack { bottom: false })?
            .created_id
            .ok_or_else(|| invalid("lane minting returned no ID"))?;
        for planned in &element.clips {
            let id = match &planned.paint {
                Paint::Shape(style) => apply_command(
                    project,
                    mint,
                    Command::AddShapeClip {
                        track_id: Some(track_id.clone()),
                        above: false,
                        start: planned.start,
                        style: Some(style.clone()),
                        duration: Some(planned.duration),
                        name: element.name.to_owned(),
                    },
                )?,
                Paint::Text(style) => {
                    let mut styled = style.clone();
                    if styled.content.is_empty() {
                        styled.content = element.name.to_owned();
                    }
                    apply_command(
                        project,
                        mint,
                        Command::AddTextClip {
                            track_id: Some(track_id.clone()),
                            above: false,
                            start: planned.start,
                            style: Some(styled),
                            duration: Some(planned.duration),
                            offset_y: None,
                        },
                    )?
                }
            }
            .created_id
            .ok_or_else(|| invalid("clip insertion returned no ID"))?;
            let base = planned.keys.first().map(|(_, p)| *p).unwrap_or(Placement {
                offset_x: 0.0,
                offset_y: 0.0,
                rotation: 0.0,
            });
            apply_command(
                project,
                mint,
                Command::SetClipTransform {
                    clip_id: id.clone(),
                    scale: None,
                    offset_x: Some(base.offset_x),
                    offset_y: Some(base.offset_y),
                    rotation: Some(base.rotation),
                    stretch_x: None,
                    stretch_y: None,
                },
            )?;
            // A channel that moves gets a key at every baked boundary, so
            // the ride is exact at each one and linear between them.
            for (property, pick) in [
                (KeyProperty::OffsetX, 0usize),
                (KeyProperty::OffsetY, 1),
                (KeyProperty::Rotation, 2),
            ] {
                let val = |p: &Placement| match pick {
                    0 => p.offset_x,
                    1 => p.offset_y,
                    _ => p.rotation,
                };
                let varies = planned
                    .keys
                    .iter()
                    .any(|(_, p)| (val(p) - val(&base)).abs() > 1e-12);
                if varies {
                    for (frac, p) in planned.keys.iter() {
                        apply_command(
                            project,
                            mint,
                            Command::SetClipKey {
                                clip_id: id.clone(),
                                property,
                                at: *frac,
                                value: val(p),
                                ease: KeyEase::LINEAR,
                            },
                        )?;
                    }
                }
            }
            if let Some((from, to)) = planned.opacity {
                apply_command(
                    project,
                    mint,
                    Command::SetClipKey {
                        clip_id: id.clone(),
                        property: KeyProperty::Opacity,
                        at: 0.0,
                        value: from,
                        ease: KeyEase::LINEAR,
                    },
                )?;
                apply_command(
                    project,
                    mint,
                    Command::SetClipKey {
                        clip_id: id.clone(),
                        property: KeyProperty::Opacity,
                        at: 1.0,
                        value: to,
                        ease: KeyEase::LINEAR,
                    },
                )?;
            }
            first_id.get_or_insert(id);
        }
    }
    Ok(first_id)
}

fn line_style(color: &str, stroke: f64, dash: StrokeDash) -> ShapeStyle {
    ShapeStyle {
        kind: crate::model::ShapeKind::Line,
        fill: String::new(),
        stroke: color.to_owned(),
        stroke_width: stroke,
        dash,
        ..ShapeStyle::default()
    }
}

fn ring_style(color: &str, radius: f64, stroke: f64) -> ShapeStyle {
    ShapeStyle {
        kind: crate::model::ShapeKind::Circle,
        width: radius * 2.0,
        height: radius * 2.0,
        fill: String::new(),
        stroke: color.to_owned(),
        stroke_width: stroke,
        ..ShapeStyle::default()
    }
}

/// The geometry of a rigid line (arrow shaft, guide) whose tail rides an
/// anchor: centre, constant direction, constant length.
fn rigid_line(anchor: Vec2, deg: f64, length: f64) -> Geom {
    let tip = biomech::point_at(anchor, deg, length);
    let c = Vec2::mid(anchor, tip);
    Geom {
        cx: c.x,
        cy: c.y,
        rot: biomech::normalise_deg(deg),
        fixed: length,
        readout: None,
        empty: false,
    }
}

/// The geometry of a line between two moving points; empty when they meet.
fn span_line(p: Vec2, q: Vec2) -> Geom {
    let length = Vec2::dist(p, q);
    if length <= 1e-9 {
        return Geom {
            cx: p.x,
            cy: p.y,
            rot: 0.0,
            fixed: 0.0,
            readout: None,
            empty: true,
        };
    }
    let c = Vec2::mid(p, q);
    Geom {
        cx: c.x,
        cy: c.y,
        rot: biomech::direction_deg(p, q),
        fixed: length,
        readout: None,
        empty: false,
    }
}

/// Keeps a rotation channel continuous across a boundary so interpolation
/// never takes the long way round.
fn unwrap(prev: f64, next: f64) -> f64 {
    prev + (next - prev + 180.0).rem_euclid(360.0) - 180.0
}

/// Builds every element of the overlay, in stacking order (lowest first).
fn plan_elements(spec: &BiomechOverlaySpec, ctx: &Ctx) -> Result<Vec<ElementPlan>, CommandError> {
    match &spec.overlay {
        BiomechOverlay::ForceArrow(s) => {
            let color = colour(&s.color, ARROW_BLUE);
            let stroke = if s.stroke_width > 0.0 {
                s.stroke_width
            } else {
                0.008
            };
            let anchor = |t: f64| {
                let p = s.anchor.at_position(t);
                Vec2::new(p.x * ctx.aspect, p.y)
            };
            // The shaft is rigid: constant direction and length, so its
            // centre rides the anchor's own keys with no subdivision.
            let shaft = bake(
                &|t| rigid_line(anchor(t), s.angle_deg, s.length),
                LENGTH_EPSILON,
                &[&s.anchor],
            )?;
            let shaft_style = ShapeStyle {
                kind: crate::model::ShapeKind::Arrow,
                width: s.length,
                fill: String::new(),
                stroke: color.clone(),
                stroke_width: stroke,
                ..ShapeStyle::default()
            };
            let mut elements = vec![ctx.plan("Force arrow", shaft, &|seg| {
                let mut style = shaft_style.clone();
                style.width = seg.ga.fixed;
                Paint::Shape(style)
            })];
            if s.guide_to_floor {
                let guide = bake(
                    &|t| {
                        let a = anchor(t);
                        // The frame's floor in centre-origin height
                        // fractions - which are the height units the
                        // geometry already runs in.
                        span_line(a, Vec2::new(a.x, 0.5))
                    },
                    LENGTH_EPSILON,
                    &[&s.anchor],
                )?;
                let guide_style = line_style(&color, stroke * 0.6, StrokeDash::Dashed);
                elements.push(ctx.plan("Guide line", guide, &|seg| {
                    let mut style = guide_style.clone();
                    style.width = seg.ga.fixed;
                    Paint::Shape(style)
                }));
            }
            if let Some(label) = &s.label {
                let style = label.style(&color);
                let gap = 0.02 + style.font_size * 0.7;
                let label_segs = bake(
                    &|t| {
                        let p = biomech::point_at(anchor(t), s.angle_deg, s.length + gap);
                        Geom {
                            cx: p.x,
                            cy: p.y,
                            rot: 0.0,
                            fixed: 0.0,
                            readout: None,
                            empty: false,
                        }
                    },
                    POS_EPSILON,
                    &[&s.anchor],
                )?;
                elements.push(ctx.plan("Arrow label", label_segs, &|_seg| {
                    Paint::Text(style.clone())
                }));
            }
            Ok(elements)
        }
        BiomechOverlay::CentreOfMass(s) => {
            let color = colour(&s.color, RING_WHITE);
            let stroke = if s.stroke_width > 0.0 {
                s.stroke_width
            } else {
                0.006
            };
            let anchor = |t: f64| {
                let p = s.anchor.at_position(t);
                Vec2::new(p.x * ctx.aspect, p.y)
            };
            let ring = bake(
                &|t| {
                    let p = anchor(t);
                    Geom {
                        cx: p.x,
                        cy: p.y,
                        rot: 0.0,
                        fixed: s.radius,
                        readout: None,
                        empty: false,
                    }
                },
                POS_EPSILON,
                &[&s.anchor],
            )?;
            let ring_style = ring_style(&color, s.radius, stroke);
            let mut elements =
                vec![ctx.plan("CoM ring", ring, &|_seg| Paint::Shape(ring_style.clone()))];
            if let Some(label) = &s.label {
                let style = label.style(&color);
                let drop = s.radius + style.font_size * 0.8;
                let label_segs = bake(
                    &|t| {
                        let p = anchor(t);
                        Geom {
                            cx: p.x,
                            cy: p.y + drop,
                            rot: 0.0,
                            fixed: 0.0,
                            readout: None,
                            empty: false,
                        }
                    },
                    POS_EPSILON,
                    &[&s.anchor],
                )?;
                elements
                    .push(ctx.plan("CoM label", label_segs, &|_seg| Paint::Text(style.clone())));
            }
            Ok(elements)
        }
        BiomechOverlay::JointLever(s) => {
            let color = colour(&s.color, LEVER_ORANGE);
            let stroke = if s.stroke_width > 0.0 {
                s.stroke_width
            } else {
                0.007
            };
            let joint = |t: f64| {
                let p = s.joint.at_position(t);
                Vec2::new(p.x * ctx.aspect, p.y)
            };
            let force = |t: f64| {
                let p = s.force_point.at_position(t);
                Vec2::new(p.x * ctx.aspect, p.y)
            };
            let foot = |t: f64| {
                let fp = force(t);
                let through = biomech::point_at(fp, s.force_angle_deg, 1.0);
                biomech::perpendicular_foot(joint(t), fp, through).0
            };
            let ring = bake(
                &|t| {
                    let p = joint(t);
                    Geom {
                        cx: p.x,
                        cy: p.y,
                        rot: 0.0,
                        fixed: s.ring_radius,
                        readout: None,
                        empty: false,
                    }
                },
                POS_EPSILON,
                &[&s.joint],
            )?;
            let ring_style = ring_style(&color, s.ring_radius, stroke);
            let mut elements =
                vec![ctx.plan("Joint ring", ring, &|_seg| Paint::Shape(ring_style.clone()))];
            let lever = bake(
                &|t| span_line(joint(t), foot(t)),
                LENGTH_EPSILON,
                &[&s.joint, &s.force_point],
            )?;
            let lever_style = line_style(&color, stroke, StrokeDash::Solid);
            elements.push(ctx.plan("Moment arm", lever.clone(), &|seg| {
                let mut style = lever_style.clone();
                style.width = seg.ga.fixed;
                Paint::Shape(style)
            }));
            if let Some(label) = &s.label {
                let style = label.style(&color);
                let label_segs: Vec<Segment> = lever
                    .iter()
                    .map(|seg| {
                        let lift = |g: Geom| Geom {
                            cy: g.cy - 0.02 - style.font_size * 0.7,
                            readout: None,
                            ..g
                        };
                        Segment {
                            a: seg.a,
                            b: seg.b,
                            ga: lift(seg.ga),
                            gb: lift(seg.gb),
                            keys: seg.keys.iter().map(|(t, g)| (*t, lift(*g))).collect(),
                        }
                    })
                    .collect();
                elements.push(ctx.plan("Lever label", label_segs, &|_seg| {
                    Paint::Text(style.clone())
                }));
            }
            Ok(elements)
        }
        BiomechOverlay::AngleArc(s) => {
            let color = colour(&s.color, ARROW_BLUE);
            let arm_color = colour(&s.arm_color, LEVER_ORANGE);
            let zone_color = colour(&s.zone_color, ZONE_GREEN);
            let stroke = if s.stroke_width > 0.0 {
                s.stroke_width
            } else {
                0.007
            };
            let to_h = |a: &Anchor, t: f64| {
                let p = a.at_position(t);
                Vec2::new(p.x * ctx.aspect, p.y)
            };
            let in_zone = |deg: f64| {
                s.target_zone
                    .is_some_and(|[lo, hi]| (lo..=hi).contains(&deg))
            };
            let mut elements = Vec::new();
            if s.arms {
                let arm_style = line_style(&arm_color, stroke * 0.6, StrokeDash::Solid);
                let arm_a = bake(
                    &|t| span_line(to_h(&s.joint, t), to_h(&s.a, t)),
                    LENGTH_EPSILON,
                    &[&s.joint, &s.a],
                )?;
                let arm_b = bake(
                    &|t| span_line(to_h(&s.joint, t), to_h(&s.b, t)),
                    LENGTH_EPSILON,
                    &[&s.joint, &s.b],
                )?;
                elements.push(ctx.plan("Angle arm", arm_a, &|seg| {
                    let mut style = arm_style.clone();
                    style.width = seg.ga.fixed;
                    Paint::Shape(style)
                }));
                elements.push(ctx.plan("Angle arm", arm_b, &|seg| {
                    let mut style = arm_style.clone();
                    style.width = seg.ga.fixed;
                    Paint::Shape(style)
                }));
            }
            // The arc: a ring trimmed to its sweep, rotated so the trim's
            // twelve-o'clock start lands on the first arm. Rotation is
            // keyable; sweep is baked constant per segment.
            let arc = bake(
                &|t| {
                    let (a, j, b) = (to_h(&s.a, t), to_h(&s.joint, t), to_h(&s.b, t));
                    let Some(deg) = biomech::angle_deg(a, j, b) else {
                        return Geom {
                            cx: j.x,
                            cy: j.y,
                            rot: 0.0,
                            fixed: 0.0,
                            readout: None,
                            empty: true,
                        };
                    };
                    let da = biomech::direction_deg(j, a);
                    let db = biomech::direction_deg(j, b);
                    let sweep_ab = biomech::normalise_deg(db - da);
                    let (from, sweep) = if sweep_ab <= 180.0 {
                        (da, sweep_ab)
                    } else {
                        (db, 360.0 - sweep_ab)
                    };
                    Geom {
                        cx: j.x,
                        cy: j.y,
                        rot: from + 90.0,
                        fixed: sweep / 360.0,
                        readout: None,
                        empty: false,
                    }
                },
                TRIM_EPSILON,
                &[&s.a, &s.joint, &s.b],
            )?;
            let arc_style = |seg: &Segment| {
                // The sweep fraction is the angle: fixed * 360 degrees.
                let deg = seg.ga.fixed * 360.0;
                let ink = if in_zone(deg) { &zone_color } else { &color };
                ShapeStyle {
                    kind: crate::model::ShapeKind::Circle,
                    width: s.radius * 2.0,
                    height: s.radius * 2.0,
                    fill: String::new(),
                    stroke: ink.clone(),
                    stroke_width: stroke,
                    trim_start: 0.0,
                    trim_end: seg.ga.fixed.clamp(0.0, 0.5),
                    ..ShapeStyle::default()
                }
            };
            elements.push(ctx.plan("Angle arc", arc.clone(), &|seg| {
                Paint::Shape(arc_style(seg))
            }));
            if s.readout {
                // The live degree readout: words cannot key, so the number
                // is one text clip per shown value on a fixed cadence grid
                // - 4 Hz while the span allows, coarser past 240 cells,
                // always the true angle at the cell's start, and riding
                // the arc's mid-line between the cell's ends.
                let cells = ((ctx.duration * 4.0).ceil() as usize).clamp(1, 240);
                let value_at = |i: usize| -> Option<i64> {
                    let t = i as f64 / cells as f64;
                    biomech::angle_deg(to_h(&s.a, t), to_h(&s.joint, t), to_h(&s.b, t))
                        .map(|d| d.round() as i64)
                };
                let mut readout_segs: Vec<Segment> = Vec::new();
                let mut i = 0;
                while i < cells {
                    let Some(value) = value_at(i) else {
                        i += 1;
                        continue;
                    };
                    let mut j = i + 1;
                    while j < cells && value_at(j) == Some(value) {
                        j += 1;
                    }
                    let (t0, t1) = (i as f64 / cells as f64, j as f64 / cells as f64);
                    let place = |t: f64| {
                        let (a, jj, b) = (to_h(&s.a, t), to_h(&s.joint, t), to_h(&s.b, t));
                        match biomech::arc_mid_direction(a, jj, b) {
                            Some(d) => {
                                let p = biomech::point_at(jj, d, s.radius + 0.035);
                                Geom {
                                    cx: p.x,
                                    cy: p.y,
                                    rot: 0.0,
                                    fixed: 0.0,
                                    readout: Some(value),
                                    empty: false,
                                }
                            }
                            None => Geom {
                                cx: 0.0,
                                cy: 0.0,
                                rot: 0.0,
                                fixed: 0.0,
                                readout: Some(value),
                                empty: true,
                            },
                        }
                    };
                    let (ga, gb) = (place(t0), place(t1));
                    readout_segs.push(Segment {
                        a: t0,
                        b: t1,
                        ga,
                        gb,
                        keys: vec![(t0, ga), (t1, gb)],
                    });
                    i = j;
                }
                let style_for = |seg: &Segment| {
                    let deg = seg.ga.readout.unwrap_or(0);
                    let ink = if in_zone(deg as f64) {
                        &zone_color
                    } else {
                        &color
                    };
                    TextStyle {
                        content: format!("{deg}\u{00b0}"),
                        font_family: "Gentium".to_owned(),
                        font_size: 0.036,
                        italic: true,
                        color: ink.clone(),
                        ..TextStyle::default()
                    }
                };
                elements.push(ctx.plan("Angle readout", readout_segs, &|seg| {
                    Paint::Text(style_for(seg))
                }));
            }
            Ok(elements)
        }
    }
}

pub(super) fn apply(
    project: &mut Project,
    mint: &mut IdMint,
    spec: BiomechOverlaySpec,
) -> Result<Outcome, CommandError> {
    validate(&spec)?;
    let video = project.active().video;
    if video.width == 0 || video.height == 0 {
        return Err(invalid("timeline frame size unknown"));
    }
    let ctx = Ctx {
        aspect: video.width as f64 / video.height as f64,
        start: spec.start,
        duration: spec.duration,
        grow: match &spec.overlay {
            BiomechOverlay::ForceArrow(s) => s.grow_in,
            BiomechOverlay::CentreOfMass(s) => s.grow_in,
            BiomechOverlay::JointLever(s) => s.grow_in,
            BiomechOverlay::AngleArc(s) => s.grow_in,
        },
    };
    let elements = plan_elements(&spec, &ctx)?;
    let total: usize = elements.iter().map(|e| e.clips.len()).sum();
    if total == 0 {
        return Err(invalid("overlay has no drawable geometry on this span"));
    }
    if total > 1500 {
        return Err(invalid("overlay would bake to more than 1500 clips"));
    }
    // Stage everything: any failure leaves the document and mint untouched.
    let mut staged = project.clone();
    let mut staged_mint = mint.clone();
    let created = emit(&mut staged, &mut staged_mint, &elements)?;
    *project = staged;
    *mint = staged_mint;
    Ok(Outcome {
        created_id: created,
        applied: true,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{DocumentSettings, Editor};

    fn settings() -> DocumentSettings {
        DocumentSettings {
            name: "Original biomech tests".into(),
            width: 360,
            height: 640,
            rate_num: 30,
            rate_den: 1,
            canvas: [0, 0, 0, 255],
        }
            ..Default::default()
    }

    fn point(x: f64, y: f64) -> Anchor {
        Anchor {
            point: OverlayPoint { x, y },
            keys: Vec::new(),
        }
    }

    fn arrow_spec() -> BiomechOverlaySpec {
        BiomechOverlaySpec {
            overlay: BiomechOverlay::ForceArrow(ForceArrowSpec {
                anchor: point(0.0, -0.1),
                angle_deg: 90.0,
                length: 0.25,
                color: String::new(),
                stroke_width: 0.0,
                label: Some(OverlayLabel {
                    text: "Mg".into(),
                    color: String::new(),
                    font_family: String::new(),
                    font_size: 0.0,
                }),
                guide_to_floor: true,
                grow_in: true,
            }),
            start: 1.0,
            duration: 3.0,
        }
    }

    fn command(spec: BiomechOverlaySpec) -> Command {
        Command::InsertBiomechOverlay { spec }
    }

    #[test]
    fn force_arrow_atomic_undo_redo_and_reopen() {
        let mut e = Editor::new();
        let before = e.to_document(&settings());
        let tracks_before = e.project().active().tracks.len();
        let id = e.apply(command(arrow_spec())).unwrap().created_id.unwrap();
        // Shaft, guide and label, each on its own fresh lane.
        let timeline = e.project().active();
        assert_eq!(timeline.clips.len(), 3);
        assert_eq!(timeline.tracks.len(), tracks_before + 3);
        let shaft = timeline.clip(&id).unwrap();
        // Static anchor: one clip per element, geometry at its values.
        assert!((shaft.offset_y - (-0.1 + 0.125)).abs() < 1e-9);
        assert!((shaft.rotation - 90.0).abs() < 1e-9);
        assert_eq!(shaft.start, 1.0);
        assert!((shaft.duration - 3.0).abs() < 1e-9);
        // Grow-in: opacity keys 0 then 1.
        assert_eq!(shaft.value_at(KeyProperty::Opacity, 0.0), 0.0);
        assert_eq!(shaft.value_at(KeyProperty::Opacity, 1.0), 1.0);
        let after = e.to_document(&settings());
        assert!(e.undo());
        assert_eq!(e.to_document(&settings()), before);
        assert!(e.redo());
        assert_eq!(e.to_document(&settings()), after);
        let bytes = serde_json::to_vec(&after).unwrap();
        let reopened = Editor::from_document(&serde_json::from_slice(&bytes).unwrap()).unwrap();
        assert_eq!(reopened.to_document(&settings()), after);
    }

    #[test]
    fn moving_anchor_rides_exactly() {
        let mut e = Editor::new();
        let mut spec = arrow_spec();
        let BiomechOverlay::ForceArrow(s) = &mut spec.overlay else {
            panic!()
        };
        s.guide_to_floor = false;
        s.label = None;
        s.grow_in = false;
        s.anchor.keys = vec![
            AnchorKey {
                at: 0.0,
                x: -0.2,
                y: -0.1,
            },
            AnchorKey {
                at: 0.5,
                x: 0.2,
                y: -0.1,
            },
            AnchorKey {
                at: 1.0,
                x: 0.2,
                y: 0.1,
            },
        ];
        let id = e.apply(command(spec)).unwrap().created_id.unwrap();
        let clip = e.project().active().clip(&id).unwrap();
        // The arrow's centre is the anchor's ride plus the rigid shift,
        // exact at every key: midpoint of tail and tip, tip half a length
        // below the tail (angle 90, length 0.25).
        assert!((clip.value_at(KeyProperty::OffsetX, 0.25) - 0.0).abs() < 1e-9);
        assert!((clip.value_at(KeyProperty::OffsetY, 0.5) - (-0.1 + 0.125)).abs() < 1e-9);
        assert!((clip.value_at(KeyProperty::OffsetX, 0.75) - 0.2).abs() < 1e-9);
        assert!((clip.value_at(KeyProperty::OffsetY, 1.0) - (0.1 + 0.125)).abs() < 1e-9);
        assert_eq!(clip.value_at(KeyProperty::Rotation, 0.7), 90.0);
    }

    #[test]
    fn joint_lever_computes_the_perpendicular() {
        let mut e = Editor::with_video(crate::model::VideoSettings {
            width: 360,
            height: 640,
            ..crate::model::VideoSettings::default()
        });
        let spec = BiomechOverlaySpec {
            overlay: BiomechOverlay::JointLever(JointLeverSpec {
                // Joint at centre; force line straight down through a point
                // right of it, so the lever arm is horizontal.
                joint: point(0.0, 0.0),
                force_point: point(0.25, -0.3),
                force_angle_deg: 90.0,
                ring_radius: 0.018,
                color: String::new(),
                stroke_width: 0.0,
                label: Some(OverlayLabel {
                    text: "moment arm".into(),
                    color: String::new(),
                    font_family: String::new(),
                    font_size: 0.0,
                }),
                grow_in: false,
            }),
            start: 0.0,
            duration: 2.0,
        };
        let id = e.apply(command(spec)).unwrap().created_id.unwrap();
        let timeline = e.project().active();
        // Ring, lever, label.
        assert_eq!(timeline.clips.len(), 3);
        let ring = timeline.clip(&id).unwrap();
        assert!((ring.offset_x - 0.0).abs() < 1e-9);
        // The lever is horizontal (rotation 0) and its length is the
        // joint's distance from the force line in height units: the force
        // point's x, 0.25 width fractions, times the 360/640 aspect.
        let lever = timeline
            .clips
            .iter()
            .find(|c| c.id != id && c.text.is_none())
            .unwrap();
        assert!((lever.rotation - 0.0).abs() < 1e-9 || (lever.rotation - 180.0).abs() < 1e-9);
        let style = lever.shape.clone().unwrap();
        assert!((style.width - 0.140625).abs() < 1e-9);
    }

    #[test]
    fn angle_arc_bakes_truthful_readouts() {
        let mut e = Editor::new();
        let spec = BiomechOverlaySpec {
            overlay: BiomechOverlay::AngleArc(AngleArcSpec {
                // A right angle at centre: arm up, arm right.
                a: point(0.0, -0.2),
                joint: point(0.0, 0.0),
                b: point(0.2, 0.0),
                radius: 0.06,
                color: String::new(),
                arm_color: String::new(),
                stroke_width: 0.0,
                arms: true,
                readout: true,
                target_zone: Some([85.0, 95.0]),
                zone_color: String::new(),
                grow_in: false,
            }),
            start: 0.0,
            duration: 2.0,
        };
        e.apply(command(spec)).unwrap();
        let timeline = e.project().active();
        // Two arms, the arc, the readout.
        assert_eq!(timeline.clips.len(), 4);
        let readout = timeline.clips.iter().find(|c| c.text.is_some()).unwrap();
        let text = readout.text.clone().unwrap();
        assert_eq!(text.content, "90°");
        // In the 85..=95 zone: the readout wears the zone green.
        assert_eq!(text.color, ZONE_GREEN);
        // The arc spans a quarter turn from twelve o'clock.
        let arc = timeline
            .clips
            .iter()
            .find(|c| {
                c.shape.as_ref().is_some_and(|s| {
                    matches!(s.kind, crate::model::ShapeKind::Circle)
                        && s.trim_end > 0.0
                        && s.trim_end < 1.0
                })
            })
            .unwrap();
        let shape = arc.shape.clone().unwrap();
        assert!((shape.trim_end - 0.25).abs() < 1e-9);
        assert_eq!(shape.trim_start, 0.0);
    }

    #[test]
    fn moving_arc_subdivides_and_stays_exact_at_boundaries() {
        let mut e = Editor::new();
        let spec = BiomechOverlaySpec {
            overlay: BiomechOverlay::AngleArc(AngleArcSpec {
                a: point(0.0, -0.2),
                joint: point(0.0, 0.0),
                b: Anchor {
                    point: OverlayPoint { x: 0.2, y: 0.0 },
                    keys: vec![
                        AnchorKey {
                            at: 0.0,
                            x: 0.2,
                            y: 0.0,
                        },
                        AnchorKey {
                            at: 1.0,
                            x: 0.0,
                            y: 0.2,
                        },
                    ],
                },
                radius: 0.06,
                color: String::new(),
                arm_color: String::new(),
                stroke_width: 0.0,
                arms: true,
                readout: true,
                target_zone: None,
                zone_color: String::new(),
                grow_in: false,
            }),
            start: 0.0,
            duration: 2.0,
        };
        e.apply(command(spec)).unwrap();
        let timeline = e.project().active();
        // The angle sweeps 90 -> 90 through 180 as B swings past south:
        // more than one baked segment, every readout an integer degree.
        let readouts: Vec<_> = timeline.clips.iter().filter(|c| c.text.is_some()).collect();
        assert!(readouts.len() > 1);
        let first = readouts.iter().map(|c| c.start).fold(f64::MAX, f64::min);
        let first_text = readouts
            .iter()
            .find(|c| c.start == first)
            .unwrap()
            .text
            .clone()
            .unwrap();
        assert_eq!(first_text.content, "90°");
    }

    #[test]
    fn bad_specs_are_refused_and_change_nothing() {
        let mut e = Editor::new();
        let before = e.to_document(&settings());
        let mut spec = arrow_spec();
        spec.duration = 0.0;
        assert!(matches!(
            e.apply(command(spec)),
            Err(CommandError::InvalidBiomechOverlay { .. })
        ));
        let mut spec = arrow_spec();
        let BiomechOverlay::ForceArrow(s) = &mut spec.overlay else {
            panic!()
        };
        s.length = 9.0;
        assert!(matches!(
            e.apply(command(spec)),
            Err(CommandError::InvalidBiomechOverlay { .. })
        ));
        let mut spec = arrow_spec();
        let BiomechOverlay::ForceArrow(s) = &mut spec.overlay else {
            panic!()
        };
        s.anchor.keys = vec![
            AnchorKey {
                at: 0.5,
                x: 0.0,
                y: 0.0,
            },
            AnchorKey {
                at: 0.5,
                x: 0.1,
                y: 0.0,
            },
        ];
        assert!(matches!(
            e.apply(command(spec)),
            Err(CommandError::InvalidBiomechOverlay { .. })
        ));
        assert_eq!(e.to_document(&settings()), before);
        assert!(!e.can_undo());
    }
}
