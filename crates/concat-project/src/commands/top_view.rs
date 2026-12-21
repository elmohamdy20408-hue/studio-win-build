// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Jareer Abdullah and Concat contributors

//! "From above" schematic card: a top-down figure (head and shoulders as
//! seen from overhead), editable text labels and an arrow path that draws
//! in over one second. Same card style as the strength curve. Labels and
//! path points are typed by the caller in card coordinates, -1 to 1 on
//! both axes (x right, y down); the card prints nothing else.

use super::strength_curve::{Paint, Piece, bake, disc, invalid_card, stroke_line, text};
use super::{CommandError, IdMint, Outcome};
use crate::model::{Project, ShapeKind, ShapeStyle};
use serde::{Deserialize, Serialize};

const CARD: &str = "#15231c";
const ACCENT: &str = "#ff8a1f";
const INK: &str = "#f3f1e8";
const BEIGE: &str = "#dcc7a4";
const GLYPH_W: f64 = 0.6;
/// Seconds the arrow path takes to draw.
pub const DRAW_SECONDS: f64 = 1.0;

/// A point in card coordinates.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CardPoint {
    /// -1 left to 1 right.
    pub x: f64,
    /// -1 top to 1 bottom.
    pub y: f64,
}

/// One label.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TopLabel {
    /// As typed.
    pub text: String,
    /// Where its centre sits.
    pub at: CardPoint,
}

/// The card.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TopViewSpec {
    /// Optional title, as typed.
    #[serde(default)]
    pub title: String,
    /// Up to 6 labels.
    #[serde(default)]
    pub labels: Vec<TopLabel>,
    /// 2 to 8 points of the arrow path, in order.
    pub path: Vec<CardPoint>,
    /// Card centre height, frame-height fraction from the centre.
    #[serde(default)]
    pub center_y: f64,
    /// Where it starts, seconds.
    pub start: f64,
    /// How long it stays, seconds, at least 1.5.
    pub duration: f64,
}

impl TopViewSpec {
    pub(super) fn has_non_finite(&self) -> bool {
        !self
            .labels
            .iter()
            .all(|l| l.at.x.is_finite() && l.at.y.is_finite())
            || !self.path.iter().all(|p| p.x.is_finite() && p.y.is_finite())
            || ![self.center_y, self.start, self.duration]
                .iter()
                .all(|v| v.is_finite())
    }
}

/// The boxes of the labels, in card coordinates scaled to frame-height
/// units `(left, right, top, bottom)`; shared by the bake's overlap check
/// and the tests.
pub(crate) fn label_box(
    t: &TopLabel,
    size: f64,
    half_w: f64,
    half_h: f64,
    cy: f64,
) -> (f64, f64, f64, f64) {
    let w = t.text.chars().count() as f64 * size * GLYPH_W;
    let (x, y) = (t.at.x * half_w, cy + t.at.y * half_h);
    (x - w / 2.0, x + w / 2.0, y - size * 0.7, y + size * 0.7)
}

pub(super) fn apply(
    project: &mut Project,
    mint: &mut IdMint,
    spec: TopViewSpec,
) -> Result<Outcome, CommandError> {
    if !(2..=8).contains(&spec.path.len()) {
        return Err(invalid_card("the arrow path needs 2 to 8 points"));
    }
    let inside = |p: &CardPoint| (-1.0..=1.0).contains(&p.x) && (-1.0..=1.0).contains(&p.y);
    if !spec.path.iter().all(inside) || !spec.labels.iter().all(|l| inside(&l.at)) {
        return Err(invalid_card(
            "points and labels stay inside the card (-1 to 1)",
        ));
    }
    if spec.labels.len() > 6
        || spec
            .labels
            .iter()
            .any(|l| l.text.trim().is_empty() || l.text.chars().count() > 24)
        || spec.title.chars().count() > 60
    {
        return Err(invalid_card(
            "up to 6 labels of 1 to 24 characters; title up to 60",
        ));
    }
    if !(-0.3..=0.3).contains(&spec.center_y)
        || !(0.0..=86400.0).contains(&spec.start)
        || !(DRAW_SECONDS + 0.5..=600.0).contains(&spec.duration)
    {
        return Err(invalid_card("card position or span out of range"));
    }
    let v = project.active().video;
    if v.width == 0 || v.height == 0 {
        return Err(invalid_card("timeline frame size unknown"));
    }
    let aspect = v.width as f64 / v.height as f64;
    let (half_w, half_h, cy) = (0.36 * aspect, 0.17, spec.center_y);
    let size = 0.028;
    let boxes: Vec<_> = spec
        .labels
        .iter()
        .map(|l| label_box(l, size, half_w, half_h, cy))
        .collect();
    for i in 0..boxes.len() {
        for j in i + 1..boxes.len() {
            let (a, b) = (boxes[i], boxes[j]);
            if a.0 < b.1 && b.0 < a.1 && a.2 < b.3 && b.2 < a.3 {
                return Err(invalid_card("two labels overlap; move one apart"));
            }
        }
        let a = boxes[i];
        if a.0 < -half_w - 0.04 || a.1 > half_w + 0.04 {
            return Err(invalid_card("a label runs off the card"));
        }
    }
    let end = spec.start + spec.duration;
    let still = |name, paint, x: f64, y: f64, rot, s: f64| Piece {
        name,
        paint,
        start: s,
        end,
        x: x / aspect,
        y,
        rot,
        bottom: false,
        extra: Vec::new(),
        ride: Vec::new(),
    };
    let mut pieces = vec![still(
        "Top view card",
        Paint::Shape(ShapeStyle {
            kind: ShapeKind::Square,
            width: 0.92 * aspect,
            height: 0.52,
            corner_radius: 0.08,
            fill: CARD.to_owned(),
            stroke_width: 0.0,
            ..ShapeStyle::default()
        }),
        0.0,
        cy,
        0.0,
        spec.start,
    )];
    if !spec.title.trim().is_empty() {
        pieces.push(still(
            "Top view title",
            Paint::Text(text(&spec.title, 0.034, INK, true)),
            0.0,
            cy - 0.215,
            0.0,
            spec.start,
        ));
    }
    // The figure from above: shoulders as an ellipse, head as a disc.
    pieces.push(still(
        "Top view shoulders",
        Paint::Shape(ShapeStyle {
            kind: ShapeKind::Circle,
            width: 0.20,
            height: 0.07,
            fill: BEIGE.to_owned(),
            stroke_width: 0.0,
            ..ShapeStyle::default()
        }),
        0.0,
        cy,
        0.0,
        spec.start,
    ));
    pieces.push(still(
        "Top view head",
        Paint::Shape(disc(0.03, "#c6ad86")),
        0.0,
        cy,
        0.0,
        spec.start,
    ));
    for l in &spec.labels {
        pieces.push(still(
            "Top view label",
            Paint::Text(text(&l.text, size, INK, false)),
            l.at.x * half_w,
            cy + l.at.y * half_h,
            0.0,
            spec.start,
        ));
    }
    // The arrow path: pieces appear as the drawing reaches their far end;
    // the last piece is an arrow.
    let pts: Vec<(f64, f64)> = spec
        .path
        .iter()
        .map(|p| (p.x * half_w, cy + p.y * half_h))
        .collect();
    let lens: Vec<f64> = pts
        .windows(2)
        .map(|w| ((w[1].0 - w[0].0).powi(2) + (w[1].1 - w[0].1).powi(2)).sqrt())
        .collect();
    let total: f64 = lens.iter().sum();
    if total < 0.02 {
        return Err(invalid_card("the arrow path is too short to draw"));
    }
    let mut run = 0.0;
    for (k, w) in pts.windows(2).enumerate() {
        let (dx, dy) = (w[1].0 - w[0].0, w[1].1 - w[0].1);
        run += lens[k];
        if lens[k] < 1e-9 {
            continue;
        }
        let last = k == pts.len() - 2;
        let mut style = stroke_line(lens[k], ACCENT, 0.009);
        if last {
            style.kind = ShapeKind::Arrow;
        }
        pieces.push(still(
            "Top view path",
            Paint::Shape(style),
            (w[0].0 + w[1].0) / 2.0,
            (w[0].1 + w[1].1) / 2.0,
            dy.atan2(dx).to_degrees(),
            (spec.start + DRAW_SECONDS * run / total).min(end - 0.05),
        ));
    }
    bake(project, mint, &pieces)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::VideoSettings;
    use crate::{Command, DocumentSettings, Editor};

    fn settings() -> DocumentSettings {
        DocumentSettings {
            name: "Top view tests".into(),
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

    fn p(x: f64, y: f64) -> CardPoint {
        CardPoint { x, y }
    }

    fn spec() -> TopViewSpec {
        TopViewSpec {
            title: "Bar path from above".into(),
            labels: vec![
                TopLabel {
                    text: "Start".into(),
                    at: p(-0.7, 0.6),
                },
                TopLabel {
                    text: "Finish".into(),
                    at: p(0.7, -0.6),
                },
            ],
            path: vec![p(-0.6, 0.4), p(-0.1, 0.1), p(0.6, -0.4)],
            center_y: 0.0,
            start: 0.0,
            duration: 5.0,
        }
    }

    #[test]
    fn path_draws_in_one_second_and_ends_in_an_arrow() {
        let mut e = editor();
        e.apply(Command::InsertTopViewCard { spec: spec() })
            .unwrap();
        let tl = e.project().active();
        let path: Vec<_> = tl
            .clips
            .iter()
            .filter(|c| c.name == "Top view path")
            .collect();
        assert_eq!(path.len(), 2);
        let last = path.iter().map(|c| c.start).fold(0.0, f64::max);
        assert!((last - 1.0).abs() < 1e-6);
        let arrows = path
            .iter()
            .filter(|c| c.shape.as_ref().unwrap().kind == ShapeKind::Arrow)
            .count();
        assert_eq!(arrows, 1);
    }

    #[test]
    fn only_typed_words_appear() {
        let mut e = editor();
        e.apply(Command::InsertTopViewCard { spec: spec() })
            .unwrap();
        let typed = ["Bar path from above", "Start", "Finish"];
        for c in &e.project().active().clips {
            if let Some(t) = &c.text {
                assert!(typed.contains(&t.content.as_str()), "{}", t.content);
            }
        }
    }

    #[test]
    fn overlapping_or_off_card_labels_are_refused() {
        let mut s = spec();
        s.labels[1].at = p(-0.7, 0.62);
        assert!(
            editor()
                .apply(Command::InsertTopViewCard { spec: s })
                .is_err()
        );
        let mut s = spec();
        s.labels[0].at = p(1.5, 0.0);
        assert!(
            editor()
                .apply(Command::InsertTopViewCard { spec: s })
                .is_err()
        );
        let mut s = spec();
        s.path.truncate(1);
        assert!(
            editor()
                .apply(Command::InsertTopViewCard { spec: s })
                .is_err()
        );
    }

    #[test]
    fn atomic_undo_redo_reopen() {
        let mut e = editor();
        let before = e.to_document(&settings());
        e.apply(Command::InsertTopViewCard { spec: spec() })
            .unwrap();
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
