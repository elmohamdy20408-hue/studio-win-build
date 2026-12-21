// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Jareer Abdullah and Concat contributors

//! Three small text cards in one style: option cards (2 to 4 typed
//! choices, one optionally marked), numbered section chips, and a footnote
//! strip. All sit inside the safe margins of `split_layout`, shrink their
//! text to fit rather than overflow (and refuse text that cannot fit), and
//! lay out right to left, mirrored, when the typed text is Arabic or
//! another right-to-left script.
//!
//! Only typed words appear. Option letters (A, B, C, D) and chip numbers
//! are positions in the list, not facts. Chip numbers can be Arabic-Indic.
//! Text width is estimated, so fit on real fonts needs the render check.

use super::kinetic_captions::is_rtl;
use super::split_layout::{SAFE_BOTTOM, SAFE_X};
use super::strength_curve::{Paint, Piece, bake, disc, invalid_card, text};
use super::{CommandError, IdMint, Outcome};
use crate::model::{Project, ShapeKind, ShapeStyle};
use serde::{Deserialize, Serialize};

const GLYPH_W: f64 = 0.6;
const CARD: &str = "#15231c";
const CARD_ON: &str = "#3a2a14";
const ACCENT: &str = "#ff8a1f";
const INK: &str = "#f3f1e8";
const STAGGER: f64 = 0.15;

fn font_for(s: &str) -> &'static str {
    if is_rtl(s) {
        "Noto Sans Arabic UI"
    } else {
        "Gentium"
    }
}

fn rounded(w: f64, h: f64, fill: &str, stroke: &str, stroke_w: f64) -> ShapeStyle {
    ShapeStyle {
        kind: ShapeKind::Square,
        width: w,
        height: h,
        corner_radius: 0.5,
        fill: fill.to_owned(),
        stroke: stroke.to_owned(),
        stroke_width: stroke_w,
        ..ShapeStyle::default()
    }
}

/// Largest font size in `lo..=hi` at which `chars` fits `room`, or None.
fn fit(chars: usize, room: f64, hi: f64, lo: f64) -> Option<f64> {
    let size = (room / (chars.max(1) as f64 * GLYPH_W)).min(hi);
    (size >= lo).then_some(size)
}

struct Frame {
    aspect: f64,
}

fn frame(project: &Project) -> Result<Frame, CommandError> {
    let v = project.active().video;
    if v.width == 0 || v.height == 0 {
        return Err(invalid_card("timeline frame size unknown"));
    }
    Ok(Frame {
        aspect: v.width as f64 / v.height as f64,
    })
}

fn span_ok(start: f64, duration: f64) -> Result<(), CommandError> {
    if (0.0..=86400.0).contains(&start) && (0.5..=600.0).contains(&duration) {
        Ok(())
    } else {
        Err(invalid_card(
            "start or duration out of range (duration 0.5 to 600)",
        ))
    }
}

/// Option cards.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OptionCardsSpec {
    /// 2 to 4 choices, each up to 40 characters.
    pub options: Vec<String>,
    /// Index of the marked choice, if any.
    #[serde(default)]
    pub marked: Option<usize>,
    /// Centre height from the frame centre, frame-height fraction.
    #[serde(default)]
    pub center_y: f64,
    /// Where it starts, seconds.
    pub start: f64,
    /// How long it stays, seconds.
    pub duration: f64,
}

impl OptionCardsSpec {
    pub(super) fn has_non_finite(&self) -> bool {
        ![self.center_y, self.start, self.duration]
            .iter()
            .all(|v| v.is_finite())
    }
}

pub(super) fn apply_options(
    project: &mut Project,
    mint: &mut IdMint,
    spec: OptionCardsSpec,
) -> Result<Outcome, CommandError> {
    let n = spec.options.len();
    if !(2..=4).contains(&n)
        || spec
            .options
            .iter()
            .any(|o| o.trim().is_empty() || o.chars().count() > 40)
        || spec.marked.is_some_and(|m| m >= n)
        || !(-0.25..=0.25).contains(&spec.center_y)
    {
        return Err(invalid_card(
            "2 to 4 options of 1 to 40 characters; marked must be one of them",
        ));
    }
    span_ok(spec.start, spec.duration)?;
    let f = frame(project)?;
    let width = (1.0 - 2.0 * SAFE_X) * f.aspect;
    let (h, gap) = (0.09, 0.02);
    let end = spec.start + spec.duration;
    let rtl = is_rtl(&spec.options.concat());
    let total = n as f64 * h + (n as f64 - 1.0) * gap;
    let mut pieces = Vec::new();
    for (i, o) in spec.options.iter().enumerate() {
        let y = spec.center_y - total / 2.0 + h / 2.0 + i as f64 * (h + gap);
        let on = spec.marked == Some(i);
        let when = spec.start + i as f64 * STAGGER;
        let badge_x = if rtl {
            width / 2.0 - 0.06
        } else {
            -width / 2.0 + 0.06
        };
        let text_room = width - 0.2;
        let size = fit(o.chars().count(), text_room, 0.036, 0.012)
            .ok_or_else(|| invalid_card("an option is too long for its card; shorten it"))?;
        let mk = |name, paint, x: f64, y: f64| Piece {
            name,
            paint,
            start: when,
            end,
            x: x / f.aspect,
            y,
            rot: 0.0,
            bottom: false,
            extra: Vec::new(),
            ride: Vec::new(),
        };
        pieces.push(mk(
            "Option card",
            Paint::Shape(rounded(
                width,
                h,
                if on { CARD_ON } else { CARD },
                if on { ACCENT } else { "#35483e" },
                0.004,
            )),
            0.0,
            y,
        ));
        pieces.push(mk(
            "Option badge",
            Paint::Shape(disc(0.03, if on { ACCENT } else { "#35483e" })),
            badge_x,
            y,
        ));
        let letter = ["A", "B", "C", "D"][i];
        pieces.push(mk(
            "Option letter",
            Paint::Text(text(letter, 0.032, INK, true)),
            badge_x,
            y,
        ));
        let mut t = text(o, size, INK, on);
        t.font_family = font_for(o).to_owned();
        let shift = if rtl { -0.03 } else { 0.03 };
        pieces.push(mk("Option text", Paint::Text(t), shift, y));
    }
    bake(project, mint, &pieces)
}

/// Numbered section chips.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SectionChipsSpec {
    /// 1 to 6 section titles, each up to 32 characters.
    pub titles: Vec<String>,
    /// Number the chips with Arabic-Indic digits.
    #[serde(default)]
    pub arabic_digits: bool,
    /// Centre height from the frame centre, frame-height fraction.
    #[serde(default)]
    pub center_y: f64,
    /// Where it starts, seconds.
    pub start: f64,
    /// How long it stays, seconds.
    pub duration: f64,
}

impl SectionChipsSpec {
    pub(super) fn has_non_finite(&self) -> bool {
        ![self.center_y, self.start, self.duration]
            .iter()
            .all(|v| v.is_finite())
    }
}

/// A chip number in the asked digits.
pub fn chip_number(i: usize, arabic: bool) -> String {
    let n = (i + 1).to_string();
    if arabic {
        n.chars()
            .map(|c| char::from_u32('\u{0660}' as u32 + c.to_digit(10).unwrap()).unwrap())
            .collect()
    } else {
        n
    }
}

pub(super) fn apply_chips(
    project: &mut Project,
    mint: &mut IdMint,
    spec: SectionChipsSpec,
) -> Result<Outcome, CommandError> {
    let n = spec.titles.len();
    if !(1..=6).contains(&n)
        || spec
            .titles
            .iter()
            .any(|t| t.trim().is_empty() || t.chars().count() > 32)
        || !(-0.25..=0.25).contains(&spec.center_y)
    {
        return Err(invalid_card("1 to 6 titles of 1 to 32 characters"));
    }
    span_ok(spec.start, spec.duration)?;
    let f = frame(project)?;
    let half = f.aspect / 2.0 - SAFE_X * f.aspect;
    let rtl = is_rtl(&spec.titles.concat());
    let (h, gap, size) = (0.06, 0.016, 0.028);
    let end = spec.start + spec.duration;
    let total = n as f64 * h + (n as f64 - 1.0) * gap;
    let mut pieces = Vec::new();
    for (i, t) in spec.titles.iter().enumerate() {
        let w = 0.075 + t.chars().count() as f64 * size * GLYPH_W + 0.035;
        if w > 2.0 * half {
            return Err(invalid_card("a title is too long for the safe width"));
        }
        let y = spec.center_y - total / 2.0 + h / 2.0 + i as f64 * (h + gap);
        let (left, right) = (-half, -half + w);
        // The chip hugs the leading safe edge: left, or right for RTL.
        let (cx, badge_x, text_x) = if rtl {
            (
                half - w / 2.0,
                half - 0.0375,
                half - 0.075 - (w - 0.11) / 2.0,
            )
        } else {
            (
                (left + right) / 2.0,
                left + 0.0375,
                left + 0.075 + (w - 0.11) / 2.0,
            )
        };
        let when = spec.start + i as f64 * STAGGER;
        let mk = |name, paint, x: f64| Piece {
            name,
            paint,
            start: when,
            end,
            x: x / f.aspect,
            y,
            rot: 0.0,
            bottom: false,
            extra: Vec::new(),
            ride: Vec::new(),
        };
        pieces.push(mk(
            "Chip",
            Paint::Shape(rounded(w, h, CARD, "#35483e", 0.003)),
            cx,
        ));
        pieces.push(mk("Chip badge", Paint::Shape(disc(0.026, ACCENT)), badge_x));
        pieces.push(mk(
            "Chip number",
            Paint::Text(text(
                &chip_number(i, spec.arabic_digits),
                0.03,
                "#15231c",
                true,
            )),
            badge_x,
        ));
        let mut tt = text(t, size, INK, false);
        tt.font_family = font_for(t).to_owned();
        pieces.push(mk("Chip title", Paint::Text(tt), text_x));
    }
    bake(project, mint, &pieces)
}

/// Footnote strip.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FootnoteSpec {
    /// The note, one line, up to 50 characters.
    pub text: String,
    /// Where it starts, seconds.
    pub start: f64,
    /// How long it stays, seconds.
    pub duration: f64,
}

impl FootnoteSpec {
    pub(super) fn has_non_finite(&self) -> bool {
        ![self.start, self.duration].iter().all(|v| v.is_finite())
    }
}

/// Where the strip sits: centre height, just above the bottom safe margin.
pub const FOOTNOTE_Y: f64 = 0.5 - SAFE_BOTTOM - 0.035;

pub(super) fn apply_footnote(
    project: &mut Project,
    mint: &mut IdMint,
    spec: FootnoteSpec,
) -> Result<Outcome, CommandError> {
    let chars = spec.text.chars().count();
    if spec.text.trim().is_empty() || chars > 50 || spec.text.contains('\n') {
        return Err(invalid_card(
            "the footnote is one line of 1 to 50 characters",
        ));
    }
    span_ok(spec.start, spec.duration)?;
    let f = frame(project)?;
    let width = (1.0 - 2.0 * SAFE_X) * f.aspect;
    let size = fit(chars, width - 0.06, 0.026, 0.014)
        .ok_or_else(|| invalid_card("the footnote is too long to fit one line; shorten it"))?;
    let end = spec.start + spec.duration;
    let strip_w = (chars as f64 * size * GLYPH_W + 0.06).min(width);
    let mut tt = text(&spec.text, size, INK, false);
    tt.font_family = font_for(&spec.text).to_owned();
    let mk = |name, paint, w: Option<f64>| {
        let _ = w;
        Piece {
            name,
            paint,
            start: spec.start,
            end,
            x: 0.0,
            y: FOOTNOTE_Y,
            rot: 0.0,
            bottom: false,
            extra: Vec::new(),
            ride: Vec::new(),
        }
    };
    let pieces = vec![
        mk(
            "Footnote strip",
            Paint::Shape(rounded(strip_w, size * 2.2, "#0d1511", "", 0.0)),
            Some(strip_w),
        ),
        mk("Footnote text", Paint::Text(tt), None),
    ];
    bake(project, mint, &pieces)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::VideoSettings;
    use crate::{Command, DocumentSettings, Editor};

    fn settings() -> DocumentSettings {
        DocumentSettings {
            name: "Info card tests".into(),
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

    const ASPECT: f64 = 1080.0 / 1920.0;

    fn options(list: &[&str], marked: Option<usize>) -> OptionCardsSpec {
        OptionCardsSpec {
            options: list.iter().map(|s| s.to_string()).collect(),
            marked,
            center_y: 0.0,
            start: 0.0,
            duration: 4.0,
        }
    }

    fn chips(list: &[&str], arabic: bool) -> SectionChipsSpec {
        SectionChipsSpec {
            titles: list.iter().map(|s| s.to_string()).collect(),
            arabic_digits: arabic,
            center_y: 0.0,
            start: 0.0,
            duration: 4.0,
        }
    }

    /// Extent `(left, right)` in height units of a clip with a figure box.
    fn extent(c: &crate::model::Clip) -> (f64, f64) {
        let w = c.shape.as_ref().map(|s| s.figure_box().0).unwrap_or(0.0);
        (c.offset_x * ASPECT - w / 2.0, c.offset_x * ASPECT + w / 2.0)
    }

    #[test]
    fn option_cards_stay_in_safe_width_stack_and_mark_one() {
        let mut e = editor();
        e.apply(Command::InsertOptionCards {
            spec: options(&["Barbell squat", "Goblet squat", "Leg press"], Some(1)),
        })
        .unwrap();
        let tl = e.project().active();
        let cards: Vec<_> = tl
            .clips
            .iter()
            .filter(|c| c.name == "Option card")
            .collect();
        assert_eq!(cards.len(), 3);
        for c in &cards {
            let (l, r) = extent(c);
            assert!(
                l >= -ASPECT / 2.0 + SAFE_X * ASPECT - 1e-9
                    && r <= ASPECT / 2.0 - SAFE_X * ASPECT + 1e-9
            );
        }
        let marked: Vec<_> = cards
            .iter()
            .filter(|c| c.shape.as_ref().unwrap().stroke == ACCENT)
            .collect();
        assert_eq!(marked.len(), 1);
        let mut ys: Vec<f64> = cards.iter().map(|c| c.offset_y).collect();
        ys.sort_by(f64::total_cmp);
        assert!(ys.windows(2).all(|w| (w[1] - w[0] - 0.11).abs() < 1e-9));
        let starts: Vec<f64> = cards.iter().map(|c| c.start).collect();
        assert!(starts.contains(&0.0) && starts.iter().any(|s| (s - 0.15).abs() < 1e-9));
    }

    #[test]
    fn option_text_shrinks_to_fit_or_is_refused() {
        let long = "x".repeat(40);
        let mut e = editor();
        e.apply(Command::InsertOptionCards {
            spec: options(&["Short", &long], None),
        })
        .unwrap();
        let sizes: Vec<f64> = e
            .project()
            .active()
            .clips
            .iter()
            .filter_map(|c| c.text.as_ref())
            .filter(|t| t.content == long || t.content == "Short")
            .map(|t| t.font_size)
            .collect();
        assert!(sizes[0] != sizes[1], "the long one shrank");
        let too_long = "x".repeat(41);
        assert!(
            editor()
                .apply(Command::InsertOptionCards {
                    spec: options(&["a", &too_long], None)
                })
                .is_err()
        );
        assert!(
            editor()
                .apply(Command::InsertOptionCards {
                    spec: options(&["a"], None)
                })
                .is_err()
        );
        assert!(
            editor()
                .apply(Command::InsertOptionCards {
                    spec: options(&["a", "b"], Some(2))
                })
                .is_err()
        );
    }

    #[test]
    fn chips_hug_the_left_edge_and_mirror_for_arabic() {
        let mut e = editor();
        e.apply(Command::InsertSectionChips {
            spec: chips(&["Setup", "Descent", "Drive"], false),
        })
        .unwrap();
        let safe_left = -ASPECT / 2.0 + SAFE_X * ASPECT;
        let tl = e.project().active();
        let chip: Vec<_> = tl.clips.iter().filter(|c| c.name == "Chip").collect();
        for c in &chip {
            assert!((extent(c).0 - safe_left).abs() < 1e-9, "left aligned");
        }
        let nums: Vec<String> = ["1", "2", "3"].iter().map(|s| s.to_string()).collect();
        for n in &nums {
            assert!(
                tl.clips
                    .iter()
                    .any(|c| c.text.as_ref().is_some_and(|t| &t.content == n))
            );
        }
        let mut e = editor();
        e.apply(Command::InsertSectionChips {
            spec: chips(&["الإعداد", "النزول"], true),
        })
        .unwrap();
        let tl = e.project().active();
        let safe_right = ASPECT / 2.0 - SAFE_X * ASPECT;
        for c in tl.clips.iter().filter(|c| c.name == "Chip") {
            assert!(
                (extent(c).1 - safe_right).abs() < 1e-9,
                "right aligned for RTL"
            );
        }
        assert!(
            tl.clips
                .iter()
                .any(|c| c.text.as_ref().is_some_and(|t| t.content == "\u{0661}"))
        );
        assert!(
            tl.clips
                .iter()
                .any(|c| c.text.as_ref().is_some_and(|t| t.content == "\u{0662}"))
        );
        assert_eq!(chip_number(11, true), "\u{0661}\u{0662}");
        assert_eq!(chip_number(11, false), "12");
    }

    #[test]
    fn badge_sits_on_the_leading_side_of_each_chip() {
        let mut e = editor();
        e.apply(Command::InsertSectionChips {
            spec: chips(&["Setup"], false),
        })
        .unwrap();
        let tl = e.project().active();
        let chip = tl.clips.iter().find(|c| c.name == "Chip").unwrap();
        let badge = tl.clips.iter().find(|c| c.name == "Chip badge").unwrap();
        let title = tl
            .clips
            .iter()
            .find(|c| c.text.as_ref().is_some_and(|t| t.content == "Setup"))
            .unwrap();
        assert!(badge.offset_x < title.offset_x);
        let (l, r) = extent(chip);
        assert!(badge.offset_x * ASPECT > l && badge.offset_x * ASPECT < r);
        assert!(title.offset_x * ASPECT > l && title.offset_x * ASPECT < r);
    }

    #[test]
    fn footnote_sits_above_the_bottom_margin_and_inside_the_width() {
        let mut e = editor();
        e.apply(Command::InsertFootnoteStrip {
            spec: FootnoteSpec {
                text: "Rough guide only, your form may differ".into(),
                start: 0.0,
                duration: 4.0,
            },
        })
        .unwrap();
        let tl = e.project().active();
        let strip = tl
            .clips
            .iter()
            .find(|c| c.name == "Footnote strip")
            .unwrap();
        let h = strip.shape.as_ref().unwrap().figure_box().1;
        assert!(
            strip.offset_y + h / 2.0 <= 0.5 - SAFE_BOTTOM + 1e-9,
            "inside safe bottom"
        );
        let (l, r) = extent(strip);
        assert!(
            l >= -ASPECT / 2.0 + SAFE_X * ASPECT - 1e-9
                && r <= ASPECT / 2.0 - SAFE_X * ASPECT + 1e-9
        );
        let long = "y".repeat(50);
        e.apply(Command::InsertFootnoteStrip {
            spec: FootnoteSpec {
                text: long,
                start: 5.0,
                duration: 4.0,
            },
        })
        .unwrap();
        assert!(
            e.apply(Command::InsertFootnoteStrip {
                spec: FootnoteSpec {
                    text: "y".repeat(51),
                    start: 0.0,
                    duration: 4.0
                }
            })
            .is_err()
        );
        assert!(
            e.apply(Command::InsertFootnoteStrip {
                spec: FootnoteSpec {
                    text: "two\nlines".into(),
                    start: 0.0,
                    duration: 4.0
                }
            })
            .is_err()
        );
    }

    #[test]
    fn all_three_are_atomic_undoable_and_reopen() {
        let mut e = editor();
        let before = e.to_document(&settings());
        e.apply(Command::InsertOptionCards {
            spec: options(&["One", "Two"], None),
        })
        .unwrap();
        e.apply(Command::InsertSectionChips {
            spec: chips(&["Setup"], false),
        })
        .unwrap();
        e.apply(Command::InsertFootnoteStrip {
            spec: FootnoteSpec {
                text: "Note".into(),
                start: 0.0,
                duration: 4.0,
            },
        })
        .unwrap();
        let after = e.to_document(&settings());
        for _ in 0..3 {
            assert!(e.undo());
        }
        assert_eq!(e.to_document(&settings()), before);
        for _ in 0..3 {
            assert!(e.redo());
        }
        assert_eq!(e.to_document(&settings()), after);
        let bytes = serde_json::to_vec(&after).unwrap();
        let reopened = Editor::from_document(&serde_json::from_slice(&bytes).unwrap()).unwrap();
        assert_eq!(reopened.to_document(&settings()), after);
    }
}
