// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Jareer Abdullah and Concat contributors

//! Strength-curve chart card: a rough, hand-typed picture of how hard an
//! exercise is across its range - 3 to 6 labelled points on a smooth
//! curve, a footnote that says it is an approximation, and an optional
//! "You" dot that rides the curve over a time range.
//!
//! Original art, baked to ordinary shape and text clips on fresh lanes in
//! one atomic command, so the preview is the export (same clips, same
//! renderer), the card is saved in the project and one undo removes it.
//!
//! Honesty rule: the card never prints a number. Point heights are
//! relative shapes the caller typed (0 to 1), not data, and the footnote
//! is mandatory so the card cannot pass as a measurement. Labels are only
//! what the caller typed.
//!
//! Motion: the curve is a polyline of short line clips, each appearing
//! when the drawing reaches its far end, so the whole curve is drawn
//! after exactly [`DRAW_SECONDS`]. Markers and labels appear as the line
//! reaches their point. A line cannot be keyed in length, and lane
//! clips may not overlap, so each curve piece has its own lane.

use super::{Command, CommandError, IdMint, Outcome, apply as apply_command};
use crate::model::{KeyEase, KeyProperty, Project, ShapeKind, ShapeStyle, TextAlign, TextStyle};
use serde::{Deserialize, Serialize};

/// Seconds the curve takes to draw in, from the card's start.
pub const DRAW_SECONDS: f64 = 1.0;
/// Polyline pieces per interval between two points.
const PIECES_PER_INTERVAL: usize = 4;
/// Keys on the "You" dot's ride.
const RIDE_KEYS: usize = 24;
/// Widest label glyph, in font heights: a safe over-estimate so labels
/// never touch.
const GLYPH_W: f64 = 0.6;
/// Smallest label size before labels go on two rows.
const MIN_LABEL: f64 = 0.022;
const MAX_LABEL: f64 = 0.032;
/// Clear space between neighbouring labels, frame-height units.
const LABEL_GAP: f64 = 0.012;

/// One point the caller typed: a label and a relative height.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CurvePoint {
    /// Shown under the point, as typed (any script, right-to-left too).
    pub label: String,
    /// Relative height, 0 (bottom) to 1 (top). A shape, never printed.
    pub height: f64,
}

/// The "You" dot: rides the curve from one place to another.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct YouDot {
    /// Position on the curve at the start of the ride, in points:
    /// 0 is the first point, 1 the second, 0.5 halfway between.
    pub from: f64,
    /// Position at the end of the ride.
    pub to: f64,
    /// Seconds from the card's start when the ride begins; at least
    /// [`DRAW_SECONDS`] so the dot never runs ahead of the line.
    pub ride_start: f64,
    /// Seconds from the card's start when the ride ends.
    pub ride_end: f64,
    /// The dot's caption, as typed; empty for "You".
    #[serde(default)]
    pub label: String,
}

fn default_footnote() -> String {
    "Rough approximation, not measured data".to_owned()
}

/// The card.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StrengthCurveSpec {
    /// 3 to 6 points, left to right.
    pub points: Vec<CurvePoint>,
    /// Optional title, as typed.
    #[serde(default)]
    pub title: String,
    /// The approximation note under the chart. Required, non-empty;
    /// defaults to "Rough approximation, not measured data".
    #[serde(default = "default_footnote")]
    pub footnote: String,
    /// The moving "You" dot, if any.
    #[serde(default)]
    pub you: Option<YouDot>,
    /// Card centre height from the frame centre, frame-height fraction.
    #[serde(default)]
    pub center_y: f64,
    /// Where it starts, seconds.
    pub start: f64,
    /// How long it stays, seconds, at least 1.5.
    pub duration: f64,
}

impl StrengthCurveSpec {
    /// Every numeric field, for the command preflight.
    pub(super) fn has_non_finite(&self) -> bool {
        !self.points.iter().all(|p| p.height.is_finite())
            || !self.center_y.is_finite()
            || !self.start.is_finite()
            || !self.duration.is_finite()
            || self.you.as_ref().is_some_and(|y| {
                ![y.from, y.to, y.ride_start, y.ride_end]
                    .iter()
                    .all(|v| v.is_finite())
            })
    }
}

fn invalid(reason: &str) -> CommandError {
    CommandError::InvalidChartCard {
        reason: reason.into(),
    }
}

fn validate(spec: &StrengthCurveSpec) -> Result<(), CommandError> {
    let n = spec.points.len();
    if !(3..=6).contains(&n) {
        return Err(invalid("a strength curve needs 3 to 6 points"));
    }
    for p in &spec.points {
        if !(0.0..=1.0).contains(&p.height) {
            return Err(invalid("point heights run from 0 to 1"));
        }
        let len = p.label.chars().count();
        if p.label.trim().is_empty() || len > 24 {
            return Err(invalid("each point needs a label of 1 to 24 characters"));
        }
    }
    if spec.title.chars().count() > 60 {
        return Err(invalid("the title is capped at 60 characters"));
    }
    if spec.footnote.trim().is_empty() || spec.footnote.chars().count() > 80 {
        return Err(invalid(
            "the approximation footnote is required, 1 to 80 characters",
        ));
    }
    if !(-0.3..=0.3).contains(&spec.center_y) {
        return Err(invalid("the card centre must keep the card in frame"));
    }
    if !(0.0..=86400.0).contains(&spec.start)
        || !(DRAW_SECONDS + 0.5..=600.0).contains(&spec.duration)
        || spec.start + spec.duration > 86400.0
    {
        return Err(invalid(
            "start or duration out of range (duration 1.5 to 600)",
        ));
    }
    if let Some(y) = &spec.you {
        let top = (n - 1) as f64;
        if !(0.0..=top).contains(&y.from) || !(0.0..=top).contains(&y.to) {
            return Err(invalid(
                "the You dot stays between the first and last point",
            ));
        }
        if y.ride_start < DRAW_SECONDS || y.ride_end <= y.ride_start || y.ride_end > spec.duration {
            return Err(invalid(
                "the ride starts after the curve is drawn and ends inside the card",
            ));
        }
        if y.label.chars().count() > 12 {
            return Err(invalid("the You caption is capped at 12 characters"));
        }
    }
    Ok(())
}

/// Monotone cubic (Fritsch-Carlson) through `ys` at integer x: smooth,
/// and never overshoots a point's height, so the curve cannot invent a
/// peak the caller did not type. `x` runs 0 to `ys.len() - 1`.
pub(crate) fn pchip(ys: &[f64], x: f64) -> f64 {
    let n = ys.len();
    let x = x.clamp(0.0, (n - 1) as f64);
    let d: Vec<f64> = ys.windows(2).map(|w| w[1] - w[0]).collect();
    let mut m = vec![0.0; n];
    m[0] = d[0];
    m[n - 1] = d[n - 2];
    for i in 1..n - 1 {
        m[i] = if d[i - 1] * d[i] <= 0.0 {
            0.0
        } else {
            (d[i - 1] + d[i]) / 2.0
        };
    }
    for i in 0..n - 1 {
        if d[i] == 0.0 {
            m[i] = 0.0;
            m[i + 1] = 0.0;
        } else {
            let a = m[i] / d[i];
            let b = m[i + 1] / d[i];
            let s = a * a + b * b;
            if s > 9.0 {
                let t = 3.0 / s.sqrt();
                m[i] = t * a * d[i];
                m[i + 1] = t * b * d[i];
            }
        }
    }
    let i = (x.floor() as usize).min(n - 2);
    let t = x - i as f64;
    let (t2, t3) = (t * t, t * t * t);
    (2.0 * t3 - 3.0 * t2 + 1.0) * ys[i]
        + (t3 - 2.0 * t2 + t) * m[i]
        + (-2.0 * t3 + 3.0 * t2) * ys[i + 1]
        + (t3 - t2) * m[i + 1]
}

/// Label size and row for each label so no two boxes on one row touch.
/// Shrinks first; then alternates two rows; otherwise refuses.
pub(crate) fn plan_labels(labels: &[String], spacing: f64) -> Result<(f64, Vec<u8>), CommandError> {
    let widths = |size: f64| -> Vec<f64> {
        labels
            .iter()
            .map(|l| l.chars().count() as f64 * size * GLYPH_W)
            .collect()
    };
    let fits = |size: f64, step: usize| -> bool {
        let w = widths(size);
        (0..labels.len().saturating_sub(step))
            .all(|i| (w[i] + w[i + step]) / 2.0 + LABEL_GAP <= spacing * step as f64)
    };
    let mut size = MAX_LABEL;
    while size >= MIN_LABEL {
        if fits(size, 1) {
            return Ok((size, vec![0; labels.len()]));
        }
        size -= 0.001;
    }
    if fits(MIN_LABEL, 2) {
        return Ok((
            MIN_LABEL,
            (0..labels.len()).map(|i| (i % 2) as u8).collect(),
        ));
    }
    Err(invalid(
        "the labels are too long to sit apart; shorten them",
    ))
}

struct Palette {
    card: &'static str,
    accent: &'static str,
    ink: &'static str,
    axis: &'static str,
}
const PALETTE: Palette = Palette {
    card: "#15231c",
    accent: "#ff8a1f",
    ink: "#f3f1e8",
    axis: "#8fa398",
};

pub(super) enum Paint {
    Shape(ShapeStyle),
    Text(TextStyle),
}

/// One clip to place: lane, geometry in frame units (offset_x a width
/// fraction, offset_y a height fraction) and optional keyed ride.
pub(super) struct Piece {
    pub name: &'static str,
    pub paint: Paint,
    pub start: f64,
    pub end: f64,
    pub x: f64,
    pub y: f64,
    pub rot: f64,
    /// Put the lane under every other lane (a backdrop).
    pub bottom: bool,
    /// Extra keys: property, fraction of the clip, value.
    pub extra: Vec<(KeyProperty, f64, f64)>,
    /// `(fraction of clip, x, y)`; empty for a still clip.
    pub ride: Vec<(f64, f64, f64)>,
}

pub(super) fn text(content: &str, size: f64, color: &str, bold: bool) -> TextStyle {
    TextStyle {
        content: content.to_owned(),
        font_family: "Gentium".to_owned(),
        font_size: size,
        font_weight: if bold { 700.0 } else { 400.0 },
        color: color.to_owned(),
        align: TextAlign::Center,
        ..TextStyle::default()
    }
}

pub(super) fn disc(r: f64, color: &str) -> ShapeStyle {
    ShapeStyle {
        kind: ShapeKind::Circle,
        width: r * 2.0,
        height: r * 2.0,
        fill: color.to_owned(),
        stroke_width: 0.0,
        ..ShapeStyle::default()
    }
}

pub(super) fn stroke_line(len: f64, color: &str, w: f64) -> ShapeStyle {
    ShapeStyle {
        kind: ShapeKind::Line,
        width: len,
        fill: String::new(),
        stroke: color.to_owned(),
        stroke_width: w,
        ..ShapeStyle::default()
    }
}

fn plan(spec: &StrengthCurveSpec, aspect: f64) -> Result<Vec<Piece>, CommandError> {
    let n = spec.points.len();
    let ys: Vec<f64> = spec.points.iter().map(|p| p.height).collect();
    let end = spec.start + spec.duration;
    // Layout, all in frame-height units with y down; x converts to the
    // document's width fraction at the end (divide by aspect).
    let half_w = 0.36 * aspect;
    let (cy, top, base) = (spec.center_y, spec.center_y - 0.12, spec.center_y + 0.11);
    let xs: Vec<f64> = (0..n)
        .map(|i| -half_w + 2.0 * half_w * i as f64 / (n - 1) as f64)
        .collect();
    let spacing = 2.0 * half_w / (n - 1) as f64;
    let at = |u: f64| -> (f64, f64) {
        let x = -half_w + 2.0 * half_w * u / (n - 1) as f64;
        let y = base - pchip(&ys, u) * (base - top);
        (x, y)
    };
    let labels: Vec<String> = spec.points.iter().map(|p| p.label.clone()).collect();
    let (label_size, rows) = plan_labels(&labels, spacing)?;
    let mut out: Vec<Piece> = Vec::new();
    let still = |name, paint, x: f64, y: f64, rot, s, e| Piece {
        name,
        paint,
        start: s,
        end: e,
        x: x / aspect,
        y,
        rot,
        bottom: false,
        ride: Vec::new(),
        extra: Vec::new(),
    };

    let mut card = ShapeStyle {
        kind: ShapeKind::Square,
        width: 0.92 * aspect,
        height: 0.52,
        corner_radius: 0.08,
        fill: PALETTE.card.to_owned(),
        stroke_width: 0.0,
        ..ShapeStyle::default()
    };
    card.corner_radius = 0.08;
    out.push(still(
        "Chart card",
        Paint::Shape(card),
        0.0,
        cy,
        0.0,
        spec.start,
        end,
    ));
    if !spec.title.trim().is_empty() {
        out.push(still(
            "Chart title",
            Paint::Text(text(&spec.title, 0.034, PALETTE.ink, true)),
            0.0,
            cy - 0.215,
            0.0,
            spec.start,
            end,
        ));
    }
    // Axes: floor line and a left rule.
    let floor_len = 2.0 * half_w + 0.04;
    out.push(still(
        "Axis floor",
        Paint::Shape(stroke_line(floor_len, PALETTE.axis, 0.003)),
        0.0,
        base,
        0.0,
        spec.start,
        end,
    ));
    out.push(still(
        "Axis rule",
        Paint::Shape(stroke_line(base - top + 0.02, PALETTE.axis, 0.003)),
        -half_w - 0.02,
        (base + top) / 2.0 - 0.0,
        90.0,
        spec.start,
        end,
    ));

    // Curve pieces.
    let m = (n - 1) * PIECES_PER_INTERVAL;
    let pts: Vec<(f64, f64)> = (0..=m)
        .map(|k| at(k as f64 / PIECES_PER_INTERVAL as f64))
        .collect();
    let mut cum = vec![0.0; m + 1];
    for k in 0..m {
        cum[k + 1] =
            cum[k] + ((pts[k + 1].0 - pts[k].0).powi(2) + (pts[k + 1].1 - pts[k].1).powi(2)).sqrt();
    }
    let total = cum[m];
    let reach = |len: f64| spec.start + DRAW_SECONDS * (len / total);
    for k in 0..m {
        let (a, b) = (pts[k], pts[k + 1]);
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let len = (dx * dx + dy * dy).sqrt();
        if len < 1e-9 {
            continue;
        }
        out.push(still(
            "Curve",
            Paint::Shape(stroke_line(len, PALETTE.accent, 0.009)),
            (a.0 + b.0) / 2.0,
            (a.1 + b.1) / 2.0,
            dy.atan2(dx).to_degrees(),
            reach(cum[k + 1]).min(end - 0.05),
            end,
        ));
    }
    // Markers and labels, as the line reaches each point.
    for i in 0..n {
        let when = reach(cum[i * PIECES_PER_INTERVAL]);
        let (px, py) = at(i as f64);
        out.push(still(
            "Point",
            Paint::Shape(disc(0.014, PALETTE.ink)),
            px,
            py,
            0.0,
            when,
            end,
        ));
        let row_y = base + 0.045 + rows[i] as f64 * (label_size * 1.5);
        out.push(still(
            "Point label",
            Paint::Text(text(&spec.points[i].label, label_size, PALETTE.ink, false)),
            xs[i],
            row_y,
            0.0,
            when,
            end,
        ));
    }
    out.push(still(
        "Footnote",
        Paint::Text(text(&spec.footnote, 0.021, PALETTE.axis, false)),
        0.0,
        cy + 0.225,
        0.0,
        spec.start,
        end,
    ));

    // The You dot and its caption ride the curve.
    if let Some(you) = &spec.you {
        let s = spec.start + you.ride_start;
        let e = spec.start + you.ride_end;
        let caption = if you.label.trim().is_empty() {
            "You".to_owned()
        } else {
            you.label.clone()
        };
        let ride = |dy: f64| -> Vec<(f64, f64, f64)> {
            (0..=RIDE_KEYS)
                .map(|k| {
                    let f = k as f64 / RIDE_KEYS as f64;
                    let (x, y) = at(you.from + (you.to - you.from) * f);
                    (f, x / aspect, y + dy)
                })
                .collect()
        };
        let first = ride(0.0);
        out.push(Piece {
            name: "You dot",
            paint: Paint::Shape(disc(0.02, "#ffffff")),
            start: s,
            end: e,
            x: first[0].1,
            y: first[0].2,
            rot: 0.0,
            bottom: false,
            ride: first,
            extra: Vec::new(),
        });
        let cap = ride(-0.045);
        out.push(Piece {
            name: "You caption",
            paint: Paint::Text(text(&caption, 0.028, PALETTE.accent, true)),
            start: s,
            end: e,
            x: cap[0].1,
            y: cap[0].2,
            rot: 0.0,
            bottom: false,
            ride: cap,
            extra: Vec::new(),
        });
    }
    Ok(out)
}

pub(super) fn emit(
    project: &mut Project,
    mint: &mut IdMint,
    pieces: &[Piece],
) -> Result<Option<String>, CommandError> {
    let mut first = None;
    for p in pieces {
        let lane = apply_command(project, mint, Command::AddTrack { bottom: p.bottom })?
            .created_id
            .ok_or_else(|| invalid("lane minting returned no ID"))?;
        let dur = (p.end - p.start).max(1.0 / 240.0);
        let made = match &p.paint {
            Paint::Shape(style) => apply_command(
                project,
                mint,
                Command::AddShapeClip {
                    track_id: Some(lane),
                    above: false,
                    start: p.start,
                    style: Some(style.clone()),
                    duration: Some(dur),
                    name: p.name.to_owned(),
                },
            )?,
            Paint::Text(style) => apply_command(
                project,
                mint,
                Command::AddTextClip {
                    track_id: Some(lane),
                    above: false,
                    start: p.start,
                    style: Some(style.clone()),
                    duration: Some(dur),
                    offset_y: None,
                },
            )?,
        };
        let id = made
            .created_id
            .ok_or_else(|| invalid("clip insertion returned no ID"))?;
        apply_command(
            project,
            mint,
            Command::SetClipTransform {
                clip_id: id.clone(),
                scale: None,
                offset_x: Some(p.x),
                offset_y: Some(p.y),
                rotation: Some(p.rot),
                stretch_x: None,
                stretch_y: None,
            },
        )?;
        for (property, pick) in [(KeyProperty::OffsetX, 0usize), (KeyProperty::OffsetY, 1)] {
            if p.ride.is_empty() {
                break;
            }
            for (f, x, y) in &p.ride {
                apply_command(
                    project,
                    mint,
                    Command::SetClipKey {
                        clip_id: id.clone(),
                        property,
                        at: *f,
                        value: if pick == 0 { *x } else { *y },
                        ease: KeyEase::LINEAR,
                    },
                )?;
            }
        }
        for (property, f, value) in &p.extra {
            apply_command(
                project,
                mint,
                Command::SetClipKey {
                    clip_id: id.clone(),
                    property: *property,
                    at: *f,
                    value: *value,
                    ease: KeyEase::LINEAR,
                },
            )?;
        }
        first.get_or_insert(id);
    }
    Ok(first)
}

pub(super) fn bake(
    project: &mut Project,
    mint: &mut IdMint,
    pieces: &[Piece],
) -> Result<Outcome, CommandError> {
    if pieces.is_empty() || pieces.len() > 120 {
        return Err(invalid("card would bake to no clips or more than 120"));
    }
    let mut staged = project.clone();
    let mut staged_mint = mint.clone();
    let created = emit(&mut staged, &mut staged_mint, pieces)?;
    *project = staged;
    *mint = staged_mint;
    Ok(Outcome {
        created_id: created,
        applied: true,
    })
}

pub(super) fn invalid_card(reason: &str) -> CommandError {
    invalid(reason)
}

pub(super) fn apply(
    project: &mut Project,
    mint: &mut IdMint,
    spec: StrengthCurveSpec,
) -> Result<Outcome, CommandError> {
    validate(&spec)?;
    let video = project.active().video;
    if video.width == 0 || video.height == 0 {
        return Err(invalid("timeline frame size unknown"));
    }
    let aspect = video.width as f64 / video.height as f64;
    let pieces = plan(&spec, aspect)?;
    // Stage everything: a failure leaves the document and mint untouched.
    let mut staged = project.clone();
    let mut staged_mint = mint.clone();
    let created = emit(&mut staged, &mut staged_mint, &pieces)?;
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
    use crate::model::{ClipKind, VideoSettings};
    use crate::{DocumentSettings, Editor};

    fn settings() -> DocumentSettings {
        DocumentSettings {
            name: "Strength curve tests".into(),
            width: 1080,
            height: 1920,
            rate_num: 30,
            rate_den: 1,
            canvas: [0, 0, 0, 255],
        }
            ..Default::default()
    }

    fn editor() -> Editor {
        Editor::with_video(VideoSettings {
            width: 1080,
            height: 1920,
            ..VideoSettings::default()
        })
    }

    fn pt(label: &str, height: f64) -> CurvePoint {
        CurvePoint {
            label: label.into(),
            height,
        }
    }

    fn spec() -> StrengthCurveSpec {
        StrengthCurveSpec {
            points: vec![
                pt("Bottom", 0.9),
                pt("Halfway", 0.45),
                pt("Almost up", 0.3),
                pt("Lockout", 0.15),
            ],
            title: "Where the lift is hardest".into(),
            footnote: default_footnote(),
            you: Some(YouDot {
                from: 0.0,
                to: 3.0,
                ride_start: 1.5,
                ride_end: 4.5,
                label: String::new(),
            }),
            center_y: 0.0,
            start: 2.0,
            duration: 6.0,
        }
    }

    fn run(spec: StrengthCurveSpec) -> (Editor, Result<Outcome, CommandError>) {
        let mut e = editor();
        let r = e.apply(Command::InsertStrengthCurve { spec });
        (e, r)
    }

    #[test]
    fn card_is_atomic_undoable_and_survives_reopen() {
        let mut e = editor();
        let before = e.to_document(&settings());
        e.apply(Command::InsertStrengthCurve { spec: spec() })
            .unwrap();
        let after = e.to_document(&settings());
        assert_ne!(before, after);
        assert!(e.undo());
        assert_eq!(e.to_document(&settings()), before);
        assert!(e.redo());
        assert_eq!(e.to_document(&settings()), after);
        let bytes = serde_json::to_vec(&after).unwrap();
        let reopened = Editor::from_document(&serde_json::from_slice(&bytes).unwrap()).unwrap();
        assert_eq!(reopened.to_document(&settings()), after);
    }

    #[test]
    fn curve_draws_in_exactly_one_second() {
        let (e, r) = run(spec());
        r.unwrap();
        let tl = e.project().active();
        let curve: Vec<_> = tl.clips.iter().filter(|c| c.name == "Curve").collect();
        assert!(curve.len() >= 12);
        let first = curve.iter().map(|c| c.start).fold(f64::MAX, f64::min);
        let last = curve.iter().map(|c| c.start).fold(0.0, f64::max);
        assert!(first > 2.0 && first < 2.5, "first piece appears early");
        assert!(
            (last - 3.0).abs() < 1e-6,
            "last piece lands at start + 1s: {last}"
        );
        for c in &curve {
            assert!(
                (c.start + c.duration - 8.0).abs() < 1e-6,
                "pieces stay to the end"
            );
        }
    }

    #[test]
    fn labels_never_overlap_at_1080x1920() {
        let (e, r) = run(spec());
        r.unwrap();
        let aspect = 1080.0 / 1920.0;
        let tl = e.project().active();
        let mut boxes: Vec<(f64, f64, f64)> = tl
            .clips
            .iter()
            .filter(|c| {
                c.text.as_ref().is_some_and(|t| {
                    ["Bottom", "Halfway", "Almost up", "Lockout"].contains(&t.content.as_str())
                })
            })
            .map(|c| {
                let t = c.text.as_ref().unwrap();
                let w = t.content.chars().count() as f64 * t.font_size * GLYPH_W;
                (
                    c.offset_y,
                    c.offset_x * aspect - w / 2.0,
                    c.offset_x * aspect + w / 2.0,
                )
            })
            .collect();
        assert_eq!(boxes.len(), 4);
        boxes.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
        for pair in boxes.windows(2) {
            if (pair[0].0 - pair[1].0).abs() < 1e-9 {
                assert!(pair[0].2 < pair[1].1, "labels on one row touch");
            }
            assert!(
                pair[0].1 > -0.5 * aspect * 2.0 && pair[1].2 < aspect,
                "labels inside the frame"
            );
        }
    }

    #[test]
    fn long_labels_go_to_two_rows_or_refuse() {
        let labels: Vec<String> = [
            "Deep bottom position",
            "Sticking point",
            "Mid range",
            "Lockout top",
            "Almost",
            "End",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        let spacing = 0.72 * 1080.0 / 1920.0 * 2.0 / 5.0;
        let (size, rows) = plan_labels(&labels, spacing).unwrap();
        assert!(size >= MIN_LABEL && size <= MAX_LABEL);
        assert!(rows.iter().any(|r| *r == 1));
        let huge: Vec<String> = (0..6).map(|_| "x".repeat(24)).collect();
        assert!(plan_labels(&huge, spacing).is_err());
    }

    #[test]
    fn you_dot_rides_the_curve_exactly() {
        let (e, r) = run(spec());
        r.unwrap();
        let aspect = 1080.0 / 1920.0;
        let tl = e.project().active();
        let dot = tl.clips.iter().find(|c| c.name == "You dot").unwrap();
        assert!((dot.start - 3.5).abs() < 1e-9 && (dot.duration - 3.0).abs() < 1e-9);
        let ys = [0.9, 0.45, 0.3, 0.15];
        let (top, base) = (-0.12, 0.11);
        for k in 0..=RIDE_KEYS {
            let f = k as f64 / RIDE_KEYS as f64;
            let u = 3.0 * f;
            let want_x = (-0.36 * aspect + 2.0 * 0.36 * aspect * u / 3.0) / aspect;
            let want_y = base - pchip(&ys, u) * (base - top);
            assert!((dot.value_at(KeyProperty::OffsetX, f) - want_x).abs() < 1e-9);
            assert!((dot.value_at(KeyProperty::OffsetY, f) - want_y).abs() < 1e-9);
        }
    }

    #[test]
    fn curve_never_overshoots_typed_heights() {
        let ys = [0.2, 0.9, 0.9, 0.1, 0.5];
        for k in 0..=400 {
            let v = pchip(&ys, 4.0 * k as f64 / 400.0);
            assert!((0.1 - 1e-9..=0.9 + 1e-9).contains(&v), "overshoot {v}");
        }
        assert!((pchip(&ys, 1.0) - 0.9).abs() < 1e-12);
    }

    #[test]
    fn no_number_is_printed_unless_typed() {
        let (e, r) = run(spec());
        r.unwrap();
        let typed = "Where the lift is hardest Bottom Halfway Almost up Lockout You Rough approximation, not measured data";
        for c in &e.project().active().clips {
            if c.kind == ClipKind::Text {
                let t = &c.text.as_ref().unwrap().content;
                assert!(!t.chars().any(|ch| ch.is_ascii_digit()), "digit in {t}");
                assert!(typed.contains(t.as_str()), "text not typed by caller: {t}");
            }
        }
    }

    #[test]
    fn rejects_bad_specs() {
        let mut s = spec();
        s.footnote = "  ".into();
        assert!(run(s).1.is_err(), "footnote required");
        let mut s = spec();
        s.points.truncate(2);
        assert!(run(s).1.is_err(), "needs 3 points");
        let mut s = spec();
        s.points[0].height = 1.5;
        assert!(run(s).1.is_err());
        let mut s = spec();
        s.you.as_mut().unwrap().ride_start = 0.5;
        assert!(run(s).1.is_err(), "dot cannot run ahead of the line");
        let mut s = spec();
        s.points[1].height = f64::NAN;
        let (e, r) = run(s);
        assert!(r.is_err());
        assert_eq!(e.project().active().clips.len(), 0, "nothing left behind");
    }

    #[test]
    fn rtl_labels_are_kept_as_typed() {
        let mut s = spec();
        s.points[0].label = "القاع".into();
        s.points[3].label = "القمة".into();
        let (e, r) = run(s);
        r.unwrap();
        let tl = e.project().active();
        assert!(
            tl.clips
                .iter()
                .any(|c| c.text.as_ref().is_some_and(|t| t.content == "القاع"))
        );
    }
}
