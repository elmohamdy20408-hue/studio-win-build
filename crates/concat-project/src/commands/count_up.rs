// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Jareer Abdullah and Concat contributors

//! A count-up counter pill: a typed label and a number that climbs from a
//! typed start value to a typed end value over the clip, shown on a rounded
//! pill. The numbers are exactly the ones typed (with an optional typed
//! prefix and suffix, such as a currency sign); nothing is looked up or
//! estimated. Each step is its own short text clip, so the result stays
//! editable and undoes as one step. Width of the pill is estimated, so
//! real-font fit needs the render check.

use super::strength_curve::{Paint, Piece, bake, invalid_card, text};
use super::{CommandError, IdMint, Outcome};
use crate::model::{Project, ShapeKind, ShapeStyle};
use serde::{Deserialize, Serialize};

const GLYPH_W: f64 = 0.62;

/// A climbing counter with a label.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CountUpSpec {
    /// Typed label shown above the number, up to 30 characters.
    pub label: String,
    /// Typed text before the number, such as "$". May be empty.
    #[serde(default)]
    pub prefix: String,
    /// Typed text after the number. May be empty.
    #[serde(default)]
    pub suffix: String,
    /// Typed start value.
    pub from: f64,
    /// Typed end value.
    pub to: f64,
    /// Digits after the point, 0 to 3.
    #[serde(default)]
    pub decimals: u8,
    /// Number of steps between start and end, 2 to 40.
    pub steps: u32,
    /// Pill colour as a hex string.
    #[serde(default = "default_tone")]
    pub tone: String,
    /// Centre height from the frame centre, frame-height fraction.
    #[serde(default)]
    pub center_y: f64,
    /// Where it starts, seconds.
    pub start: f64,
    /// How long it runs, seconds.
    pub duration: f64,
}

fn default_tone() -> String {
    "#e8442f".to_owned()
}

impl CountUpSpec {
    pub(super) fn has_non_finite(&self) -> bool {
        ![self.from, self.to, self.center_y, self.start, self.duration]
            .iter()
            .all(|v| v.is_finite())
    }
}

/// The number as typed text for step `k` of `steps` (0 is the start value,
/// `steps` is the end value, exactly).
pub fn step_value(spec: &CountUpSpec, k: u32) -> String {
    let v = if k >= spec.steps {
        spec.to
    } else {
        spec.from + (spec.to - spec.from) * k as f64 / spec.steps as f64
    };
    format!("{}{:.*}{}", spec.prefix, spec.decimals as usize, v, spec.suffix)
}

pub(super) fn apply(
    project: &mut Project,
    mint: &mut IdMint,
    spec: CountUpSpec,
) -> Result<Outcome, CommandError> {
    let hex = |s: &str| s.len() == 7 && s.starts_with('#') && s[1..].chars().all(|c| c.is_ascii_hexdigit());
    if spec.label.trim().is_empty()
        || spec.label.chars().count() > 30
        || !(2..=40).contains(&spec.steps)
        || spec.decimals > 3
        || spec.prefix.chars().count() > 4
        || spec.suffix.chars().count() > 6
        || !hex(&spec.tone)
        || !(-0.4..=0.4).contains(&spec.center_y)
        || !(0.0..=86400.0).contains(&spec.start)
        || !(0.5..=600.0).contains(&spec.duration)
    {
        return Err(invalid_card(
            "label 1 to 30 chars, steps 2 to 40, decimals 0 to 3, hex tone, duration 0.5 to 600",
        ));
    }
    let v = project.active().video;
    if v.width == 0 || v.height == 0 {
        return Err(invalid_card("timeline frame size unknown"));
    }
    let aspect = v.width as f64 / v.height as f64;
    let widest = (0..=spec.steps)
        .map(|k| step_value(&spec, k).chars().count())
        .max()
        .unwrap_or(1);
    let size = 0.045;
    let pill_w = (widest as f64 * size * GLYPH_W / 0.72 + 0.06)
        .max(spec.label.chars().count() as f64 * 0.026 * GLYPH_W / 0.72 + 0.05);
    if pill_w > aspect * 0.9 {
        return Err(invalid_card("the counter is too wide for the frame"));
    }
    let end = spec.start + spec.duration;
    let mk = |name, paint, start, end, y: f64| Piece {
        name,
        paint,
        start,
        end,
        x: 0.0,
        y,
        rot: 0.0,
        bottom: false,
        extra: Vec::new(),
        ride: Vec::new(),
    };
    let mut pieces = vec![
        mk(
            "Counter pill",
            Paint::Shape(ShapeStyle {
                kind: ShapeKind::Square,
                width: pill_w,
                height: 0.12,
                corner_radius: 0.5,
                fill: spec.tone.clone(),
                stroke_width: 0.0,
                ..ShapeStyle::default()
            }),
            spec.start,
            end,
            spec.center_y,
        ),
        mk(
            "Counter label",
            Paint::Text(text(&spec.label, 0.02, "#ffffff", false)),
            spec.start,
            end,
            spec.center_y - 0.04,
        ),
    ];
    let dt = spec.duration / (spec.steps as f64 + 1.0);
    for k in 0..=spec.steps {
        let s = spec.start + k as f64 * dt;
        let e = if k == spec.steps { end } else { s + dt };
        pieces.push(mk(
            "Counter value",
            Paint::Text(text(&step_value(&spec, k), size, "#ffffff", true)),
            s,
            e,
            spec.center_y + 0.015,
        ));
    }
    bake(project, mint, &pieces)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::VideoSettings;
    use crate::{Command, Editor};

    fn spec() -> CountUpSpec {
        CountUpSpec {
            label: "Cost so far".into(),
            prefix: "$".into(),
            suffix: String::new(),
            from: 0.0,
            to: 4.5,
            decimals: 2,
            steps: 9,
            tone: "#e8442f".into(),
            center_y: 0.0,
            start: 0.0,
            duration: 10.0,
        }
    }

    fn editor() -> Editor {
        Editor::with_video(VideoSettings {
            width: 1080,
            height: 1920,
            ..VideoSettings::default()
        })
    }

    #[test]
    fn steps_start_and_end_on_exactly_the_typed_numbers() {
        let s = spec();
        assert_eq!(step_value(&s, 0), "$0.00");
        assert_eq!(step_value(&s, 9), "$4.50");
        assert_eq!(step_value(&s, 3), "$1.50");
    }

    #[test]
    fn it_bakes_one_value_clip_per_step_in_order_and_undoes_whole() {
        let mut e = editor();
        e.apply(Command::InsertCountUp { spec: spec() }).unwrap();
        let tl = e.project().active();
        let mut vals: Vec<_> = tl
            .clips
            .iter()
            .filter_map(|c| {
                c.text
                    .as_ref()
                    .filter(|t| t.content.starts_with('$'))
                    .map(|t| (c.start, t.content.clone()))
            })
            .collect();
        vals.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
        assert_eq!(vals.len(), 10);
        assert_eq!(vals.first().unwrap().1, "$0.00");
        assert_eq!(vals.last().unwrap().1, "$4.50");
        assert!(tl.clips.iter().any(|c| c.text.as_ref().is_some_and(|t| t.content == "Cost so far")));
        assert!(e.undo());
        assert!(e.project().active().clips.is_empty());
    }

    #[test]
    fn bad_input_is_refused() {
        let mut e = editor();
        let mut s = spec();
        s.steps = 1;
        assert!(e.apply(Command::InsertCountUp { spec: s }).is_err());
        let mut s = spec();
        s.tone = "red".into();
        assert!(e.apply(Command::InsertCountUp { spec: s }).is_err());
        let mut s = spec();
        s.label = " ".into();
        assert!(e.apply(Command::InsertCountUp { spec: s }).is_err());
        assert!(e.project().active().clips.is_empty());
    }
}
