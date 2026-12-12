// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Jareer Abdullah and Concat contributors

//! Title and thumbnail layouts: a ready arrangement of a backdrop, shapes
//! and text slots on a landscape frame. Seven layouts, adapted in geometry
//! only from Canvix (MIT, see `canvas_layouts.rs`). The sample words that
//! came with them are not kept: the caller types every slot, and only those
//! words are shown. Text shrinks to fit its box and a slot that cannot fit
//! is refused. Real-font fit, including Arabic, needs the render check.

use super::canvas_layouts::{E, LAYOUTS};
use super::kinetic_captions::is_rtl;
use super::strength_curve::{Paint, Piece, bake, invalid_card, stroke_line, text};
use super::{CommandError, IdMint, Outcome};
use crate::model::{Project, ShapeKind, ShapeStyle, TextAlign};
use serde::{Deserialize, Serialize};

const GLYPH_W: f64 = 0.55;
const W: f64 = 1280.0;
const H: f64 = 720.0;

/// A layout with typed words in its text slots.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CanvasTemplateSpec {
    /// Layout name, as listed by [`layout_names`].
    pub layout: String,
    /// One typed text per slot, in order. Use `\n` for line breaks.
    pub texts: Vec<String>,
    /// Where it starts, seconds.
    pub start: f64,
    /// How long it stays, seconds.
    pub duration: f64,
}

impl CanvasTemplateSpec {
    pub(super) fn has_non_finite(&self) -> bool {
        !(self.start.is_finite() && self.duration.is_finite())
    }
}

/// Names of the built-in layouts with their slot counts.
pub fn layout_names() -> Vec<(&'static str, usize)> {
    LAYOUTS.iter().map(|l| (l.slug, l.slots)).collect()
}

fn px_x(cx: f64) -> f64 {
    cx / W - 0.5
}
fn px_y(cy: f64) -> f64 {
    cy / H - 0.5
}

pub(super) fn apply(
    project: &mut Project,
    mint: &mut IdMint,
    spec: CanvasTemplateSpec,
) -> Result<Outcome, CommandError> {
    let layout = LAYOUTS
        .iter()
        .find(|l| l.slug == spec.layout)
        .ok_or_else(|| invalid_card("unknown layout name"))?;
    if spec.texts.len() != layout.slots
        || spec
            .texts
            .iter()
            .any(|t| t.trim().is_empty() || t.chars().count() > 80)
    {
        return Err(invalid_card(
            "type every text slot (1 to 80 characters each) for this layout",
        ));
    }
    if !(0.0..=86400.0).contains(&spec.start) || !(0.5..=600.0).contains(&spec.duration) {
        return Err(invalid_card(
            "start or duration out of range (duration 0.5 to 600)",
        ));
    }
    let v = project.active().video;
    if v.width == 0 || v.height == 0 || (v.width as f64 / v.height as f64) < 1.6 {
        return Err(invalid_card("this layout needs a landscape 16:9 frame"));
    }
    let aspect = v.width as f64 / v.height as f64;
    let end = spec.start + spec.duration;
    let mk = |name, paint, cx: f64, cy: f64, rot: f64, bottom: bool| Piece {
        name,
        paint,
        start: spec.start,
        end,
        // Centre as a width fraction. The layout is 16:9, so x maps to the
        // frame width directly and the height units scale with it.
        x: px_x(cx),
        y: px_y(cy),
        rot,
        bottom,
        extra: Vec::new(),
        ride: Vec::new(),
    };
    let unit = H; // pixel size to height units
    let mut pieces = vec![mk(
        "Layout backdrop",
        Paint::Shape(ShapeStyle {
            kind: ShapeKind::Square,
            width: aspect + 0.01,
            height: 1.01,
            fill: layout.bg.to_owned(),
            stroke_width: 0.0,
            ..ShapeStyle::default()
        }),
        W / 2.0,
        H / 2.0,
        0.0,
        true,
    )];
    for e in layout.els {
        match e {
            E::S { kind, x, y, w, h, fill, radius } => {
                let k = match kind {
                    1 => ShapeKind::Circle,
                    2 => ShapeKind::Triangle,
                    _ => ShapeKind::Square,
                };
                let r = if *kind == 0 && *w > 0.0 && *h > 0.0 {
                    (radius / (w.min(*h) / 2.0)).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                pieces.push(mk(
                    "Layout shape",
                    Paint::Shape(ShapeStyle {
                        kind: k,
                        width: w / unit,
                        height: h / unit,
                        corner_radius: r,
                        fill: fill.to_string(),
                        stroke_width: 0.0,
                        ..ShapeStyle::default()
                    }),
                    x + w / 2.0,
                    y + h / 2.0,
                    0.0,
                    false,
                ));
            }
            E::L { x, y, w, h, color, thick } => {
                let vertical = *w < 1.0 && *h > 0.0;
                let len = if vertical { *h } else { *w } / unit;
                pieces.push(mk(
                    "Layout line",
                    Paint::Shape(stroke_line(len, color, thick / unit)),
                    x + w / 2.0,
                    y + h / 2.0,
                    if vertical { 90.0 } else { 0.0 },
                    false,
                ));
            }
            E::T { slot, x, y, w, h, size, color, bold, italic, align, .. } => {
                let typed = &spec.texts[*slot];
                let lines: Vec<&str> = typed.split('\n').collect();
                let longest = lines.iter().map(|l| l.chars().count()).max().unwrap_or(1);
                let mut sz = size * 0.72 / unit; // cap height from CSS pixel size
                let room = w / unit;
                let fits = |s: f64| longest as f64 * s * GLYPH_W / 0.72 <= room;
                if !fits(sz) {
                    sz = room * 0.72 / (longest as f64 * GLYPH_W);
                }
                if sz < size * 0.72 / unit * 0.4
                    || lines.len() as f64 * sz / 0.72 * 1.2 > h / unit * 1.6 + 0.02
                {
                    return Err(invalid_card(
                        "a text slot is too long for its box; shorten it",
                    ));
                }
                let mut t = text(typed, sz, color, *bold);
                t.italic = *italic;
                t.align = match align {
                    0 => TextAlign::Left,
                    2 => TextAlign::Right,
                    _ => TextAlign::Center,
                };
                t.font_family = if is_rtl(typed) {
                    "Noto Sans Arabic UI".into()
                } else {
                    "Gentium".into()
                };
                pieces.push(mk("Layout text", Paint::Text(t), x + w / 2.0, y + h / 2.0, 0.0, false));
            }
        }
    }
    bake(project, mint, &pieces)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::VideoSettings;
    use crate::{Command, Editor};

    fn editor(w: u32, h: u32) -> Editor {
        Editor::with_video(VideoSettings {
            width: w,
            height: h,
            ..VideoSettings::default()
        })
    }

    fn spec(layout: &str, n: usize) -> CanvasTemplateSpec {
        CanvasTemplateSpec {
            layout: layout.into(),
            texts: (0..n).map(|i| format!("Word {}", i + 1)).collect(),
            start: 0.0,
            duration: 3.0,
        }
    }

    #[test]
    fn every_layout_bakes_with_exactly_its_typed_words() {
        for (name, slots) in layout_names() {
            let mut e = editor(1920, 1080);
            e.apply(Command::InsertCanvasTemplate { spec: spec(name, slots) })
                .unwrap_or_else(|err| panic!("{name}: {err:?}"));
            let tl = e.project().active();
            let words: Vec<_> = tl
                .clips
                .iter()
                .filter_map(|c| c.text.as_ref().map(|t| t.content.clone()))
                .collect();
            assert_eq!(words.len(), slots, "{name} shows only the typed slots");
            assert!(words.iter().all(|w| w.starts_with("Word ")), "{name}");
        }
        assert_eq!(layout_names().len(), 7);
    }

    #[test]
    fn wrong_slot_count_empty_text_and_portrait_are_refused() {
        let mut e = editor(1920, 1080);
        let (name, slots) = layout_names()[0];
        assert!(e.apply(Command::InsertCanvasTemplate { spec: spec(name, slots - 1) }).is_err());
        let mut s = spec(name, slots);
        s.texts[0] = "  ".into();
        assert!(e.apply(Command::InsertCanvasTemplate { spec: s }).is_err());
        assert!(e.apply(Command::InsertCanvasTemplate { spec: spec("nope", 1) }).is_err());
        let mut p = editor(1080, 1920);
        assert!(p.apply(Command::InsertCanvasTemplate { spec: spec(name, slots) }).is_err());
    }

    #[test]
    fn a_too_long_slot_is_refused_and_undo_removes_the_whole_layout() {
        let mut e = editor(1920, 1080);
        let (name, slots) = layout_names()[0];
        let mut s = spec(name, slots);
        s.texts[0] = "x".repeat(80);
        assert!(e.apply(Command::InsertCanvasTemplate { spec: s }).is_err());
        assert!(e.project().active().clips.is_empty());
        e.apply(Command::InsertCanvasTemplate { spec: spec(name, slots) }).unwrap();
        assert!(!e.project().active().clips.is_empty());
        assert!(e.undo());
        assert!(e.project().active().clips.is_empty());
    }
}
