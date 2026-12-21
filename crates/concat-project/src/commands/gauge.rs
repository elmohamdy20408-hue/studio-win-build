// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Jareer Abdullah and Concat contributors

//! Gauge widget: a ring that fills to a number the caller typed, with that
//! number in the middle, optionally riding a tracked point.
//!
//! Honesty rule: the only number on screen is the caller's `value`, shown
//! with the decimals asked for. Nothing is measured or computed from the
//! picture.
//!
//! Following without jitter: tracker samples are noisy, so the ride is a
//! smoothed path. Two passes of a centred moving average take out the
//! noise, a dead band holds the gauge perfectly still when the point
//! never really moves ([`DEAD_BAND`]), and the result is thinned to the fewest keys that stay
//! within [`KEY_EPSILON`] of the smoothed path, so the baked keys carry no
//! tremor. [`smooth_track`] is that pipeline, pure and tested on its own.

use super::strength_curve::{Paint, Piece, bake, invalid_card, text};
use super::{CommandError, IdMint, Outcome};
use crate::model::{Project, ShapeKind, ShapeStyle};
use serde::{Deserialize, Serialize};

/// A track whose smoothed path spans less than this (frame-height units)
/// in both directions is held perfectly still.
pub const DEAD_BAND: f64 = 0.004;
/// Largest distance a thinned key may sit from the smoothed path.
pub const KEY_EPSILON: f64 = 0.002;
const MAX_SAMPLES: usize = 2000;
const MAX_KEYS: usize = 60;

/// One tracker sample: where the point is at `at` of the span.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TrackSample {
    /// Fraction of the span, 0 to 1, increasing.
    pub at: f64,
    /// Frame-width fraction from the centre.
    pub x: f64,
    /// Frame-height fraction from the centre.
    pub y: f64,
}

/// The gauge.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GaugeSpec {
    /// The number the caller typed; the ring fills to its share of the
    /// range and the middle shows it.
    pub value: f64,
    /// The bottom of the range.
    pub min: f64,
    /// The top of the range.
    pub max: f64,
    /// Decimals to show, 0 to 3.
    #[serde(default)]
    pub decimals: u8,
    /// Caption under the number, as typed; may be empty.
    #[serde(default)]
    pub caption: String,
    /// Where the gauge sits when it has no track, or its offset from the
    /// tracked point: width fraction.
    #[serde(default)]
    pub x: f64,
    /// Same, height fraction.
    #[serde(default)]
    pub y: f64,
    /// Tracker samples to follow; empty for a still gauge.
    #[serde(default)]
    pub track: Vec<TrackSample>,
    /// Where it starts, seconds.
    pub start: f64,
    /// How long it stays, seconds, at least 0.5.
    pub duration: f64,
}

impl GaugeSpec {
    pub(super) fn has_non_finite(&self) -> bool {
        !self
            .track
            .iter()
            .all(|s| [s.at, s.x, s.y].iter().all(|v| v.is_finite()))
            || ![
                self.value,
                self.min,
                self.max,
                self.x,
                self.y,
                self.start,
                self.duration,
            ]
            .iter()
            .all(|v| v.is_finite())
    }
}

/// The text the gauge shows for `value`.
pub fn shown(value: f64, decimals: u8) -> String {
    format!("{:.*}", decimals as usize, value)
}

/// Smooths tracker samples (x, y in frame-height units, `at` 0 to 1) into
/// a short list of keys that ride without tremor. See the module note.
pub fn smooth_track(samples: &[(f64, f64, f64)]) -> Vec<(f64, f64, f64)> {
    let n = samples.len();
    if n <= 2 {
        return samples.to_vec();
    }
    // Two passes of a centred moving average (window 9, shrinking at the
    // ends so the first and last samples are kept), a triangular blur
    // that takes tracker tremor down to a fraction of itself.
    let mut held: Vec<(f64, f64, f64)> = samples.to_vec();
    for _ in 0..2 {
        let prev = held.clone();
        for i in 0..n {
            let r = 4.min(i).min(n - 1 - i);
            let (mut sx, mut sy) = (0.0, 0.0);
            for s in &prev[i - r..=i + r] {
                sx += s.1;
                sy += s.2;
            }
            let c = (2 * r + 1) as f64;
            held[i] = (samples[i].0, sx / c, sy / c);
        }
    }
    // Dead band: a point that never really moves gives a gauge that does
    // not move at all.
    let (mut lo, mut hi) = ((f64::MAX, f64::MAX), (f64::MIN, f64::MIN));
    for s in &held {
        lo = (lo.0.min(s.1), lo.1.min(s.2));
        hi = (hi.0.max(s.1), hi.1.max(s.2));
    }
    if hi.0 - lo.0 < DEAD_BAND && hi.1 - lo.1 < DEAD_BAND {
        let mx = held.iter().map(|s| s.1).sum::<f64>() / n as f64;
        let my = held.iter().map(|s| s.2).sum::<f64>() / n as f64;
        return vec![(samples[0].0, mx, my), (samples[n - 1].0, mx, my)];
    }
    // Thin: Douglas-Peucker on (x, y) against time-aware interpolation.
    let mut keep = vec![false; n];
    keep[0] = true;
    keep[n - 1] = true;
    let mut stack = vec![(0usize, n - 1)];
    while let Some((a, b)) = stack.pop() {
        let mut worst = (0.0, 0usize);
        for i in a + 1..b {
            let f = (held[i].0 - held[a].0) / (held[b].0 - held[a].0).max(1e-12);
            let ix = held[a].1 + (held[b].1 - held[a].1) * f;
            let iy = held[a].2 + (held[b].2 - held[a].2) * f;
            let d = ((held[i].1 - ix).powi(2) + (held[i].2 - iy).powi(2)).sqrt();
            if d > worst.0 {
                worst = (d, i);
            }
        }
        if worst.0 > KEY_EPSILON {
            keep[worst.1] = true;
            stack.push((a, worst.1));
            stack.push((worst.1, b));
        }
    }
    held.into_iter()
        .zip(keep)
        .filter(|(_, k)| *k)
        .map(|(s, _)| s)
        .collect()
}

pub(super) fn apply(
    project: &mut Project,
    mint: &mut IdMint,
    spec: GaugeSpec,
) -> Result<Outcome, CommandError> {
    if spec.max <= spec.min || !(spec.min..=spec.max).contains(&spec.value) {
        return Err(invalid_card("the typed value must sit inside min to max"));
    }
    if spec.decimals > 3 || spec.caption.chars().count() > 24 {
        return Err(invalid_card("decimals 0 to 3; caption up to 24 characters"));
    }
    if !(-0.5..=0.5).contains(&spec.x)
        || !(-0.5..=0.5).contains(&spec.y)
        || !(0.0..=86400.0).contains(&spec.start)
        || !(0.5..=600.0).contains(&spec.duration)
    {
        return Err(invalid_card("gauge position or span out of range"));
    }
    if spec.track.len() > MAX_SAMPLES {
        return Err(invalid_card("a track takes up to 2000 samples"));
    }
    let mut prev = -1.0;
    for s in &spec.track {
        if !(0.0..=1.0).contains(&s.at) || s.at <= prev || s.x.abs() > 1.0 || s.y.abs() > 1.0 {
            return Err(invalid_card(
                "track samples run forward in 0 to 1 and stay near the frame",
            ));
        }
        prev = s.at;
    }
    let v = project.active().video;
    if v.width == 0 || v.height == 0 {
        return Err(invalid_card("timeline frame size unknown"));
    }
    let aspect = v.width as f64 / v.height as f64;
    let end = spec.start + spec.duration;
    // Ride keys, as offsets: the gauge's own offset plus the smoothed point.
    let ride: Vec<(f64, f64, f64)> = if spec.track.len() >= 2 {
        let samples: Vec<_> = spec
            .track
            .iter()
            .map(|s| (s.at, s.x * aspect, s.y))
            .collect();
        let mut keys = smooth_track(&samples);
        keys[0].0 = 0.0;
        let last = keys.len() - 1;
        keys[last].0 = 1.0;
        if keys.len() > MAX_KEYS {
            return Err(invalid_card(
                "the track still needs more than 60 keys after smoothing; trim it",
            ));
        }
        keys.into_iter()
            .map(|(f, x, y)| (f, (x + spec.x * aspect) / aspect, y + spec.y))
            .collect()
    } else {
        Vec::new()
    };
    let (x0, y0) = ride.first().map(|k| (k.1, k.2)).unwrap_or((spec.x, spec.y));
    let shifted = |dy: f64| -> Vec<(f64, f64, f64)> {
        ride.iter().map(|(f, x, y)| (*f, *x, *y + dy)).collect()
    };
    let radius = 0.07;
    let frac = (spec.value - spec.min) / (spec.max - spec.min);
    let ring = |color: &str, trim: f64| ShapeStyle {
        kind: ShapeKind::Circle,
        width: radius * 2.0,
        height: radius * 2.0,
        fill: String::new(),
        stroke: color.to_owned(),
        stroke_width: 0.014,
        trim_start: 0.0,
        trim_end: trim,
        ..ShapeStyle::default()
    };
    let piece = |name, paint, y: f64, rot: f64, ride: Vec<(f64, f64, f64)>| Piece {
        name,
        paint,
        start: spec.start,
        end,
        x: x0,
        y: y0 + y,
        rot,
        bottom: false,
        extra: Vec::new(),
        ride,
    };
    let mut pieces = vec![
        piece(
            "Gauge track",
            Paint::Shape(ring("#35483e", 1.0)),
            0.0,
            -90.0,
            shifted(0.0),
        ),
        piece(
            "Gauge fill",
            Paint::Shape(ring("#ff8a1f", frac)),
            0.0,
            -90.0,
            shifted(0.0),
        ),
        piece(
            "Gauge value",
            Paint::Text(text(
                &shown(spec.value, spec.decimals),
                0.04,
                "#f3f1e8",
                true,
            )),
            0.0,
            0.0,
            shifted(0.0),
        ),
    ];
    if !spec.caption.trim().is_empty() {
        pieces.push(piece(
            "Gauge caption",
            Paint::Text(text(&spec.caption, 0.022, "#8fa398", false)),
            radius + 0.03,
            0.0,
            shifted(radius + 0.03),
        ));
    }
    bake(project, mint, &pieces)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{KeyProperty, VideoSettings};
    use crate::{Command, DocumentSettings, Editor};

    fn settings() -> DocumentSettings {
        DocumentSettings {
            name: "Gauge tests".into(),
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

    fn spec() -> GaugeSpec {
        GaugeSpec {
            value: 72.0,
            min: 0.0,
            max: 100.0,
            decimals: 0,
            caption: "Effort".into(),
            x: 0.0,
            y: -0.1,
            track: vec![],
            start: 0.0,
            duration: 4.0,
        }
    }

    /// A slow drift with a deterministic jitter of about 0.003.
    fn noisy(n: usize) -> Vec<TrackSample> {
        (0..n)
            .map(|i| {
                let f = i as f64 / (n - 1) as f64;
                let j = ((i * 7919 % 13) as f64 - 6.0) / 6.0 * 0.003;
                let k = ((i * 104729 % 11) as f64 - 5.0) / 5.0 * 0.003;
                TrackSample {
                    at: f,
                    x: -0.2 + 0.4 * f + j,
                    y: 0.1 + 0.05 * (f * 6.0).sin() + k,
                }
            })
            .collect()
    }

    fn reversals(path: &[(f64, f64, f64)]) -> usize {
        path.windows(3)
            .filter(|w| (w[1].1 - w[0].1) * (w[2].1 - w[1].1) < 0.0)
            .count()
    }

    #[test]
    fn only_the_typed_number_is_shown() {
        let mut e = editor();
        e.apply(Command::InsertGauge { spec: spec() }).unwrap();
        let texts: Vec<_> = e
            .project()
            .active()
            .clips
            .iter()
            .filter_map(|c| c.text.as_ref().map(|t| t.content.clone()))
            .collect();
        assert!(texts.contains(&"72".to_owned()));
        assert!(texts.contains(&"Effort".to_owned()));
        assert_eq!(texts.len(), 2);
        assert_eq!(shown(72.456, 1), "72.5");
        assert_eq!(shown(72.0, 0), "72");
    }

    #[test]
    fn fill_follows_the_typed_share() {
        let mut e = editor();
        e.apply(Command::InsertGauge { spec: spec() }).unwrap();
        let fill = e
            .project()
            .active()
            .clips
            .iter()
            .find(|c| c.name == "Gauge fill")
            .unwrap()
            .shape
            .clone()
            .unwrap();
        assert!((fill.trim_end - 0.72).abs() < 1e-12);
    }

    #[test]
    fn value_outside_the_range_is_refused() {
        let mut s = spec();
        s.value = 120.0;
        assert!(editor().apply(Command::InsertGauge { spec: s }).is_err());
        let mut s = spec();
        s.max = s.min;
        assert!(editor().apply(Command::InsertGauge { spec: s }).is_err());
    }

    #[test]
    fn smoothing_removes_jitter_and_stays_on_the_path() {
        let aspect = 1080.0 / 1920.0;
        let samples: Vec<(f64, f64, f64)> = noisy(120)
            .iter()
            .map(|s| (s.at, s.x * aspect, s.y))
            .collect();
        let out = smooth_track(&samples);
        assert!(out.len() < 40, "thinned: {}", out.len());
        assert!(reversals(&samples) > 20, "input really jitters");
        assert!(reversals(&out) <= 2, "output reversals {}", reversals(&out));
        // True underlying path: noise-free.
        let truth = |f: f64| ((-0.2 + 0.4 * f) * aspect, 0.1 + 0.05 * (f * 6.0).sin());
        for (f, x, y) in &out {
            let (tx, ty) = truth(*f);
            assert!(
                (x - tx).abs() < 0.006 && (y - ty).abs() < 0.006,
                "off path at {f}"
            );
        }
        assert_eq!(out.first().unwrap().0, 0.0);
        assert_eq!(out.last().unwrap().0, 1.0);
    }

    #[test]
    fn a_still_point_gives_a_still_gauge() {
        let still: Vec<(f64, f64, f64)> = (0..50)
            .map(|i| {
                let j = ((i * 31 % 7) as f64 - 3.0) / 3.0 * 0.001;
                (i as f64 / 49.0, 0.1 + j, 0.2 - j)
            })
            .collect();
        let out = smooth_track(&still);
        assert_eq!(out.len(), 2, "held still: {out:?}");
        assert!((out[0].1 - out[1].1).abs() < 1e-9 && (out[0].2 - out[1].2).abs() < 1e-9);
    }

    #[test]
    fn gauge_rides_the_smoothed_track_together() {
        let mut s = spec();
        s.track = noisy(120);
        let mut e = editor();
        e.apply(Command::InsertGauge { spec: s }).unwrap();
        let tl = e.project().active();
        let value = tl
            .clips
            .iter()
            .find(|c| c.text.as_ref().is_some_and(|t| t.content == "72"))
            .unwrap();
        let fill = tl.clips.iter().find(|c| c.name == "Gauge fill").unwrap();
        for f in [0.0, 0.2, 0.5, 0.8, 1.0] {
            for p in [KeyProperty::OffsetX, KeyProperty::OffsetY] {
                assert!((value.value_at(p, f) - fill.value_at(p, f)).abs() < 1e-12);
            }
        }
        let keys = value
            .keys
            .iter()
            .filter(|k| k.property == KeyProperty::OffsetX)
            .count();
        assert!((2..=60).contains(&keys), "{keys} keys");
    }

    #[test]
    fn atomic_undo_redo_reopen() {
        let mut s = spec();
        s.track = noisy(60);
        let mut e = editor();
        let before = e.to_document(&settings());
        e.apply(Command::InsertGauge { spec: s }).unwrap();
        let after = e.to_document(&settings());
        assert!(e.undo());
        assert_eq!(e.to_document(&settings()), before);
        assert!(e.redo());
        assert_eq!(e.to_document(&settings()), after);
        let bytes = serde_json::to_vec(&after).unwrap();
        let reopened = Editor::from_document(&serde_json::from_slice(&bytes).unwrap()).unwrap();
        assert_eq!(reopened.to_document(&settings()), after);
    }
}
