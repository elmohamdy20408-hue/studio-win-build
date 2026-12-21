// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Jareer Abdullah and Concat contributors

//! Kinetic caption pack: each transcript word pops in at its own time,
//! one text clip per word, with accent colour on the key words. Lines are
//! packed by estimated width and laid out left to right, or right to left
//! for Arabic and other right-to-left scripts, so the first word sits at
//! the right edge. A line stays until just after its last word ends.
//!
//! The words and their times are the caller's transcript; nothing is
//! invented or reworded. Width is estimated (a glyph is a fixed share of
//! the font size), so placement of a word within its line needs a render
//! check on real fonts.

use super::strength_curve::{Paint, Piece, bake, invalid_card};
use super::{CommandError, IdMint, Outcome};
use crate::model::{KeyProperty, Project, TextAlign, TextCase, TextStyle};
use serde::{Deserialize, Serialize};

const GLYPH_W: f64 = 0.58;
const SPACE_W: f64 = 0.30;
/// Seconds a line lingers after its last word ends.
const HOLD: f64 = 0.3;
/// Seconds of pop-in.
const POP: f64 = 0.15;
const MAX_WORDS: usize = 100;

/// One transcript word with its time on the timeline, seconds.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CaptionWord {
    /// The word as spoken.
    pub text: String,
    /// When it is said.
    pub start: f64,
    /// When it ends.
    pub end: f64,
}

/// The caption pack.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct KineticSpec {
    /// The transcript words, in time order.
    pub words: Vec<CaptionWord>,
    /// Indexes into `words` that wear the accent colour.
    #[serde(default)]
    pub accent: Vec<usize>,
    /// Font size, frame-height fraction, 0.03 to 0.1; 0 for 0.055.
    #[serde(default)]
    pub font_size: f64,
    /// Line centre height from the frame centre; 0 for 0.28 (above the
    /// bottom safe zone).
    #[serde(default)]
    pub center_y: f64,
    /// Widest a line may be, as a share of the frame width; 0 for 0.84.
    #[serde(default)]
    pub max_line_width: f64,
    /// A named look from [`CAPTION_STYLES`]; empty is `pop`.
    #[serde(default)]
    pub style: String,
}

/// How a word arrives.
#[derive(Clone, Copy, PartialEq)]
enum Anim {
    Pop,
    Fade,
    Slide,
    None,
}

/// What shows of a line while it is spoken.
#[derive(Clone, Copy, PartialEq)]
enum Mode {
    /// Words appear one by one and stay to the end of the line.
    Build,
    /// The whole line shows from its first word; the word being said
    /// is drawn again over it in the `active` look.
    Highlight,
}

struct Look {
    id: &'static str,
    color: &'static str,
    /// Accent-word colour (Build) or the word being said (Highlight).
    active: &'static str,
    /// Background plate behind the word being said; empty for none.
    active_plate: &'static str,
    stroke: &'static str,
    stroke_w: f64,
    weight: f64,
    plate: &'static str,
    upper: bool,
    anim: Anim,
    mode: Mode,
}

/// The caption styles, by name.
pub const CAPTION_STYLES: [&str; 12] = [
    "pop",
    "highlight-yellow",
    "highlight-red",
    "highlight-box",
    "karaoke",
    "fade",
    "slide-up",
    "white-box",
    "neon",
    "impact",
    "minimal",
    "red-keyword",
];

fn look(id: &str) -> Option<Look> {
    let l = |id, color, active, active_plate, stroke, stroke_w, weight, plate, upper, anim, mode| Look {
        id,
        color,
        active,
        active_plate,
        stroke,
        stroke_w,
        weight,
        plate,
        upper,
        anim,
        mode,
    };
    use Anim::None as NoAnim;
    use Anim::{Fade, Pop, Slide};
    use Mode::{Build, Highlight};
    Some(match id {
        "" | "pop" => l("pop", "#ffffff", "#ff8a1f", "", "#000000", 0.004, 800.0, "", false, Pop, Build),
        "highlight-yellow" => l("highlight-yellow", "#ffffff", "#ffe14d", "", "#000000", 0.005, 800.0, "", false, NoAnim, Highlight),
        "highlight-red" => l("highlight-red", "#ffffff", "#ff2d2d", "", "#000000", 0.005, 800.0, "", false, NoAnim, Highlight),
        "highlight-box" => l("highlight-box", "#ffffff", "#000000", "#ffe14dff", "#000000", 0.004, 800.0, "", false, NoAnim, Highlight),
        "karaoke" => l("karaoke", "#9a9a9a", "#ffffff", "", "#000000", 0.004, 800.0, "", false, NoAnim, Highlight),
        "fade" => l("fade", "#ffffff", "#ff8a1f", "", "#000000", 0.003, 700.0, "", false, Fade, Build),
        "slide-up" => l("slide-up", "#ffffff", "#ff8a1f", "", "#000000", 0.004, 800.0, "", false, Slide, Build),
        "white-box" => l("white-box", "#111111", "#d81f26", "", "#ffffff", 0.0, 800.0, "#ffffffee", false, Pop, Build),
        "neon" => l("neon", "#3df0ff", "#ff3df0", "", "#6a00ff", 0.004, 800.0, "", false, Pop, Build),
        "impact" => l("impact", "#ffffff", "#ffe14d", "", "#000000", 0.008, 900.0, "", true, Pop, Build),
        "minimal" => l("minimal", "#ffffff", "#ffffff", "", "#000000", 0.0, 500.0, "", false, Fade, Build),
        "red-keyword" => l("red-keyword", "#ffffff", "#ff2d2d", "", "#000000", 0.006, 900.0, "", false, NoAnim, Build),
        _ => return None,
    })
}

impl KineticSpec {
    pub(super) fn has_non_finite(&self) -> bool {
        !self
            .words
            .iter()
            .all(|w| w.start.is_finite() && w.end.is_finite())
            || ![self.font_size, self.center_y, self.max_line_width]
                .iter()
                .all(|v| v.is_finite())
    }
}

/// Whether most letters of `s` run right to left.
pub(crate) fn is_rtl(s: &str) -> bool {
    let (mut rtl, mut other) = (0, 0);
    for c in s.chars().filter(|c| c.is_alphabetic()) {
        if matches!(c as u32, 0x0590..=0x08FF | 0xFB1D..=0xFDFF | 0xFE70..=0xFEFF) {
            rtl += 1;
        } else {
            other += 1;
        }
    }
    rtl > other
}

pub(super) fn apply(
    project: &mut Project,
    mint: &mut IdMint,
    spec: KineticSpec,
) -> Result<Outcome, CommandError> {
    let n = spec.words.len();
    let look = look(&spec.style)
        .ok_or_else(|| invalid_card("unknown caption style; see CAPTION_STYLES"))?;
    let per_word = if look.mode == Mode::Highlight { 2 } else { 1 };
    if n == 0 || n * per_word > MAX_WORDS {
        return Err(invalid_card(if per_word == 2 {
            "this caption style takes 1 to 50 words at a time"
        } else {
            "captions take 1 to 100 words"
        }));
    }
    let mut prev = 0.0;
    for w in &spec.words {
        if w.text.trim().is_empty()
            || w.text.chars().count() > 32
            || w.text.contains(char::is_whitespace)
        {
            return Err(invalid_card(
                "each caption word is one word of up to 32 characters",
            ));
        }
        if w.start < prev || w.end <= w.start || w.end > 86400.0 || w.end - w.start > 30.0 {
            return Err(invalid_card(
                "word times must run forward, each ending after it starts",
            ));
        }
        prev = w.start;
    }
    if spec.accent.iter().any(|i| *i >= n) {
        return Err(invalid_card("an accent index points past the last word"));
    }
    let size = if spec.font_size == 0.0 {
        0.055
    } else {
        spec.font_size
    };
    let cy = if spec.center_y == 0.0 {
        0.28
    } else {
        spec.center_y
    };
    let maxw = if spec.max_line_width == 0.0 {
        0.84
    } else {
        spec.max_line_width
    };
    if !(0.03..=0.1).contains(&size)
        || !(-0.4..=0.34).contains(&cy)
        || !(0.3..=0.95).contains(&maxw)
    {
        return Err(invalid_card(
            "font size, position or line width out of range",
        ));
    }
    let v = project.active().video;
    if v.width == 0 || v.height == 0 {
        return Err(invalid_card("timeline frame size unknown"));
    }
    let aspect = v.width as f64 / v.height as f64;
    let limit = maxw * aspect;
    let width = |t: &str| t.chars().count() as f64 * size * GLYPH_W;
    // Pack lines greedily.
    let mut lines: Vec<Vec<usize>> = vec![vec![]];
    let mut used = 0.0;
    for (i, w) in spec.words.iter().enumerate() {
        let ww = width(&w.text);
        if ww > limit {
            return Err(invalid_card("a word is wider than the line"));
        }
        let add = if lines.last().unwrap().is_empty() {
            ww
        } else {
            SPACE_W * size + ww
        };
        if used + add > limit && !lines.last().unwrap().is_empty() {
            lines.push(vec![i]);
            used = ww;
        } else {
            lines.last_mut().unwrap().push(i);
            used += add;
        }
    }
    let rtl = is_rtl(
        &spec
            .words
            .iter()
            .map(|w| w.text.as_str())
            .collect::<String>(),
    );
    let family = if rtl {
        "Noto Sans Arabic UI"
    } else {
        "Gentium"
    };
    let mut pieces: Vec<Piece> = Vec::new();
    for (li, line) in lines.iter().enumerate() {
        let last_end = spec.words[*line.last().unwrap()].end;
        let next_start = lines
            .get(li + 1)
            .map(|l| spec.words[l[0]].start)
            .unwrap_or(f64::MAX);
        let line_end = (last_end + HOLD).min(next_start);
        if line_end <= spec.words[*line.last().unwrap()].start + 0.05 {
            return Err(invalid_card("words are too close together to show a line"));
        }
        let total: f64 = line
            .iter()
            .map(|i| width(&spec.words[*i].text))
            .sum::<f64>()
            + SPACE_W * size * (line.len() as f64 - 1.0);
        let mut cursor = if rtl { total / 2.0 } else { -total / 2.0 };
        for i in line {
            let w = &spec.words[*i];
            let ww = width(&w.text);
            let cx = if rtl {
                cursor - ww / 2.0
            } else {
                cursor + ww / 2.0
            };
            cursor += if rtl {
                -(ww + SPACE_W * size)
            } else {
                ww + SPACE_W * size
            };
            let line_start = spec.words[line[0]].start;
            let dur = line_end - w.start;
            let f = (POP / dur).min(0.9);
            let accent = spec.accent.contains(i);
            let text_of = |color: &str, plate: &str| TextStyle {
                content: w.text.clone(),
                font_family: family.to_owned(),
                font_size: size,
                font_weight: look.weight,
                color: color.to_owned(),
                align: TextAlign::Center,
                stroke_width: look.stroke_w,
                stroke_color: look.stroke.to_owned(),
                text_case: if look.upper { TextCase::Upper } else { TextCase::Original },
                background: plate.to_owned(),
                ..TextStyle::default()
            };
            let (base_color, extra, ride): (&str, Vec<(KeyProperty, f64, f64)>, Vec<(f64, f64, f64)>) =
                if look.mode == Mode::Highlight {
                    (look.color, Vec::new(), Vec::new())
                } else {
                    let color = if accent { look.active } else { look.color };
                    match look.anim {
                        Anim::Pop => (
                            color,
                            vec![
                                (KeyProperty::Scale, 0.0, 0.6),
                                (KeyProperty::Scale, f * 0.6, 1.15),
                                (KeyProperty::Scale, f, 1.0),
                                (KeyProperty::Opacity, 0.0, 0.0),
                                (KeyProperty::Opacity, (f * 0.4).min(0.9), 1.0),
                            ],
                            Vec::new(),
                        ),
                        Anim::Fade => (
                            color,
                            vec![
                                (KeyProperty::Opacity, 0.0, 0.0),
                                ((KeyProperty::Opacity), (f * 2.0).min(0.9), 1.0),
                            ],
                            Vec::new(),
                        ),
                        Anim::Slide => (
                            color,
                            vec![
                                (KeyProperty::Opacity, 0.0, 0.0),
                                (KeyProperty::Opacity, (f * 1.5).min(0.9), 1.0),
                            ],
                            vec![(0.0, cx / aspect, cy - 0.03), ((f * 1.5).min(0.9), cx / aspect, cy)],
                        ),
                        Anim::None => (color, Vec::new(), Vec::new()),
                    }
                };
            if look.mode == Mode::Highlight {
                // Base word: on screen for the whole line.
                pieces.push(Piece {
                    name: "Caption word",
                    paint: Paint::Text(text_of(base_color, look.plate)),
                    start: line_start,
                    end: line_end,
                    x: cx / aspect,
                    y: cy,
                    rot: 0.0,
                    bottom: false,
                    extra,
                    ride,
                    // (kept as a separate lane below the active word)
                });
                // The word being said, drawn over it from its own time.
                pieces.push(Piece {
                    name: "Caption word (active)",
                    paint: Paint::Text(text_of(look.active, look.active_plate)),
                    start: w.start,
                    end: w.end.max(w.start + 0.05).min(line_end),
                    x: cx / aspect,
                    y: cy,
                    rot: 0.0,
                    bottom: false,
                    extra: Vec::new(),
                    ride: Vec::new(),
                });
                if look.id == "karaoke" {
                    // Karaoke keeps spoken words lit to the end of the line.
                    if let Some(last) = pieces.last_mut() {
                        last.end = line_end;
                    }
                }
            } else {
                pieces.push(Piece {
                    name: "Caption word",
                    paint: Paint::Text(text_of(base_color, look.plate)),
                    start: w.start,
                    end: line_end,
                    x: cx / aspect,
                    y: cy,
                    rot: 0.0,
                    bottom: false,
                    extra,
                    ride,
                });
            }
        }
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
            name: "Caption tests".into(),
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

    fn words(list: &[&str]) -> Vec<CaptionWord> {
        list.iter()
            .enumerate()
            .map(|(i, t)| CaptionWord {
                text: (*t).to_owned(),
                start: 1.0 + i as f64 * 0.4,
                end: 1.0 + i as f64 * 0.4 + 0.35,
            })
            .collect()
    }

    fn spec(list: &[&str]) -> KineticSpec {
        KineticSpec {
            words: words(list),
            accent: vec![],
            font_size: 0.0,
            center_y: 0.0,
            max_line_width: 0.0,
            style: String::new(),
        }
    }

    #[test]
    fn each_word_pops_in_at_its_own_time_with_the_accent() {
        let mut s = spec(&["Squat", "deeper", "than", "you", "think"]);
        s.accent = vec![1];
        let mut e = editor();
        e.apply(Command::InsertKineticCaptions { spec: s.clone() })
            .unwrap();
        let tl = e.project().active();
        assert_eq!(tl.clips.len(), 5);
        for (i, w) in s.words.iter().enumerate() {
            let c = tl
                .clips
                .iter()
                .find(|c| c.text.as_ref().unwrap().content == w.text)
                .unwrap();
            assert!((c.start - w.start).abs() < 1e-9);
            assert_eq!(c.value_at(KeyProperty::Scale, 0.0), 0.6);
            assert_eq!(c.value_at(KeyProperty::Opacity, 0.0), 0.0);
            let colour = &c.text.as_ref().unwrap().color;
            assert_eq!(colour == "#ff8a1f", i == 1);
        }
    }

    #[test]
    fn every_named_style_applies_and_an_unknown_one_is_refused() {
        for name in CAPTION_STYLES {
            let mut s = spec(&["Squat", "deeper", "than", "you", "think"]);
            s.style = name.to_owned();
            s.accent = vec![1];
            let mut e = editor();
            e.apply(Command::InsertKineticCaptions { spec: s })
                .unwrap_or_else(|err| panic!("{name}: {err:?}"));
            let n = e.project().active().clips.len();
            let doubled = matches!(name, "highlight-yellow" | "highlight-red" | "highlight-box" | "karaoke");
            assert_eq!(n, if doubled { 10 } else { 5 }, "{name}");
        }
        let mut s = spec(&["a", "b"]);
        s.style = "no-such-style".to_owned();
        assert!(editor().apply(Command::InsertKineticCaptions { spec: s }).is_err());
    }

    #[test]
    fn the_word_being_said_sits_over_the_line_in_highlight_styles() {
        let mut s = spec(&["one", "two", "three"]);
        s.style = "highlight-red".to_owned();
        let mut e = editor();
        e.apply(Command::InsertKineticCaptions { spec: s }).unwrap();
        let tl = e.project().active();
        let red = tl.clips.iter().filter(|c| c.text.as_ref().unwrap().color == "#ff2d2d").count();
        let white = tl.clips.iter().filter(|c| c.text.as_ref().unwrap().color == "#ffffff").count();
        assert_eq!((red, white), (3, 3));
    }

    #[test]
    fn ltr_runs_left_to_right_and_rtl_right_to_left() {
        let mut e = editor();
        e.apply(Command::InsertKineticCaptions {
            spec: spec(&["one", "two", "three"]),
        })
        .unwrap();
        let xs: Vec<f64> = ["one", "two", "three"]
            .iter()
            .map(|w| {
                e.project()
                    .active()
                    .clips
                    .iter()
                    .find(|c| c.text.as_ref().unwrap().content == *w)
                    .unwrap()
                    .offset_x
            })
            .collect();
        assert!(xs[0] < xs[1] && xs[1] < xs[2]);
        let ar = ["مرحبا", "بكم", "في", "القناة"];
        assert!(is_rtl(&ar.concat()));
        let mut e = editor();
        let mut ar_spec = spec(&ar);
        ar_spec.font_size = 0.04;
        e.apply(Command::InsertKineticCaptions { spec: ar_spec })
            .unwrap();
        let xs: Vec<f64> = ar
            .iter()
            .map(|w| {
                e.project()
                    .active()
                    .clips
                    .iter()
                    .find(|c| c.text.as_ref().unwrap().content == *w)
                    .unwrap()
                    .offset_x
            })
            .collect();
        assert!(
            xs[0] > xs[1] && xs[1] > xs[2] && xs[2] > xs[3],
            "first word at the right: {xs:?}"
        );
        let family = &e.project().active().clips[0]
            .text
            .as_ref()
            .unwrap()
            .font_family;
        assert_eq!(family, "Noto Sans Arabic UI");
    }

    #[test]
    fn long_transcripts_wrap_without_leaving_the_line_width() {
        let list: Vec<&str> = vec!["captions"; 14];
        let mut e = editor();
        e.apply(Command::InsertKineticCaptions { spec: spec(&list) })
            .unwrap();
        let aspect = 1080.0 / 1920.0;
        let tl = e.project().active();
        let mut ys: Vec<f64> = tl.clips.iter().map(|c| c.offset_y).collect();
        ys.sort_by(f64::total_cmp);
        ys.dedup();
        assert!(
            ys.len() == 1,
            "all on one line height; lines share it in turn"
        );
        for c in &tl.clips {
            let w = 8.0 * 0.055 * GLYPH_W;
            assert!(c.offset_x.abs() * aspect + w / 2.0 <= 0.84 * aspect / 2.0 + 1e-9);
        }
        // Lines take turns: no two clips on one line height overlap in time
        // unless they are the same line (same words share a hold end).
        let ends: std::collections::BTreeSet<i64> = tl
            .clips
            .iter()
            .map(|c| ((c.start + c.duration) * 1000.0).round() as i64)
            .collect();
        assert!(ends.len() >= 2, "more than one line");
    }

    #[test]
    fn bad_transcripts_are_refused() {
        let mut s = spec(&["a", "b"]);
        s.words[1].start = 0.2;
        assert!(
            editor()
                .apply(Command::InsertKineticCaptions { spec: s })
                .is_err()
        );
        let mut s = spec(&["a", "b"]);
        s.accent = vec![5];
        assert!(
            editor()
                .apply(Command::InsertKineticCaptions { spec: s })
                .is_err()
        );
        let s = spec(&["two words"]);
        assert!(
            editor()
                .apply(Command::InsertKineticCaptions { spec: s })
                .is_err()
        );
        let s = KineticSpec {
            words: vec![],
            ..spec(&["a"])
        };
        assert!(
            editor()
                .apply(Command::InsertKineticCaptions { spec: s })
                .is_err()
        );
    }

    #[test]
    fn atomic_undo_redo_reopen() {
        let mut e = editor();
        let before = e.to_document(&settings());
        e.apply(Command::InsertKineticCaptions {
            spec: spec(&["one", "two", "three"]),
        })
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

#[cfg(test)]
mod asr_output_tests {
    use crate::model::VideoSettings;
    use crate::{Command, Editor};

    /// Real output of `scripts/auto-captions/transcribe.py` on Arabic speech
    /// applies as-is and bakes one caption clip per word group.
    #[test]
    fn transcribed_arabic_words_apply_as_captions() {
        let json = include_str!("../../../../scripts/auto-captions/sample-arabic-transcribed.json");
        let cmd: Command = serde_json::from_str(json).expect("script output reads as a command");
        let mut e = Editor::with_video(VideoSettings {
            width: 1080,
            height: 1920,
            ..VideoSettings::default()
        });
        e.apply(cmd).expect("applies");
        let words: String = e
            .project()
            .active()
            .clips
            .iter()
            .filter_map(|c| c.text.as_ref().map(|t| t.content.clone()))
            .collect::<Vec<_>>()
            .join(" ");
        assert!(words.contains("الفيديو"), "{words}");
    }
}
