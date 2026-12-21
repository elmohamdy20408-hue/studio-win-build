// SPDX-License-Identifier: AGPL-3.0-or-later
//! ES-WT-0003 source candidate: timed fill changes on complete phrase spans.
//! Not a per-word reveal. This planner has no GUI binding yet.
//! It does not route through InsertKeyedTitles, which intentionally rejects runs.
use concat_project::Command;
use concat_project::model::{RunStyle, TextAlign, TextCase, TextRun, TextStyle};
use concat_text::elmohamdy_semantic_emphasis::{Change, PreparedEmphasis};
use concat_text::elmohamdy_staged_callouts::Schedule;
use concat_text::{Align, Fonts, TitleStyle};

pub const CARD_ID: &str = "elmohamdy_working_titles.timed_emphasis";
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    Input,
    Timing,
    NativeValidation,
}
/// Each complete phrase is a separate native title span. Highlight indexes are
/// authored changes, not inferred speech/word alignment. Gaps use plain text.
#[derive(Clone, Debug)]
pub struct Span {
    pub start_tick: u64,
    pub end_tick: u64,
    pub active_change: Option<usize>,
}
#[derive(Debug)]
pub struct Plan {
    pub command: Command,
    pub spans: Vec<Span>,
}

fn native(s: &TextStyle) -> TitleStyle {
    TitleStyle {
        content: s.content.clone(),
        font_family: s.font_family.clone(),
        font_size: s.font_size,
        font_weight: s.font_weight,
        italic: s.italic,
        underline: s.underline,
        strikethrough: s.strikethrough,
        color: s.color.clone(),
        align: match s.align {
            TextAlign::Left => Align::Left,
            TextAlign::Right => Align::Right,
            _ => Align::Center,
        },
        stroke_width: s.stroke_width,
        stroke_color: s.stroke_color.clone(),
        shadow: s.shadow,
        background: s.background.clone(),
        background_radius: s.background_radius,
        background_padding_x: s.background_padding_x,
        background_padding_y: s.background_padding_y,
        line_height: s.line_height,
        tracking: s.tracking,
        max_width: s.max_width,
        max_height: s.max_height,
        runs: vec![],
    }
}

/// Prepare immutable whole-phrase states using the existing semantic module,
/// checking equal geometry and alpha before planning native TextRun spans.
/// At most eight changes and seventeen adjacent spans; exact frame boundaries.
/// No enter/exit motion or fade is claimed. Each span shows the whole phrase.
/// Native AddTextClip placement remains authoritative and may choose lanes.
/// Frame-rate numerator/denominator are explicit; no rounded NTSC timestamps.
pub fn prepare(
    fonts: &Fonts,
    base: TextStyle,
    changes: &[Change],
    schedule: Schedule,
    rate: (u32, u32),
    width: u32,
    height: u32,
    offset_y: f64,
) -> Result<Plan, Error> {
    if changes.is_empty()
        || changes.len() > 8
        || !base.runs.is_empty()
        || base.text_case != TextCase::Original
        || base.opacity != 1.0
        || !offset_y.is_finite()
        || !(-1.0..=1.0).contains(&offset_y)
        || rate.0 == 0
        || rate.1 == 0
        || rate.0 > 240000
        || rate.1 > 10000
    {
        return Err(Error::Input);
    }
    let fps = f64::from(rate.0) / f64::from(rate.1);
    if !(1.0..=240.0).contains(&fps) || schedule.bounds().len() != 1 {
        return Err(Error::Timing);
    }
    let b = schedule.bounds()[0];
    let seconds = |tick: u64| tick as f64 / fps;
    if seconds(b.end) > 86400.0 {
        return Err(Error::Timing);
    }
    let prepared = PreparedEmphasis::new(fonts, &native(&base), schedule, changes, width, height)
        .map_err(|_| Error::NativeValidation)?;
    // Reject blank or edge-clipped base ink and no-op recolors as well as
    // geometry differences. Equal alpha alone cannot prove visible emphasis.
    let plain = concat_text::render_frame(fonts, &native(&base), width, height)
        .map_err(|_| Error::NativeValidation)?;
    if plain.width != width || plain.height != height {
        return Err(Error::NativeValidation);
    }
    let mut ink = false;
    for (i, pixel) in plain.rgba.chunks_exact(4).enumerate() {
        if pixel[3] > 0 {
            ink = true;
            let x = i % width as usize;
            let y = i / width as usize;
            if x < 2 || y < 2 || x + 2 >= width as usize || y + 2 >= height as usize {
                return Err(Error::NativeValidation);
            }
        }
    }
    if !ink {
        return Err(Error::NativeValidation);
    }
    for c in changes {
        let changed = prepared.sample(c.start).ok_or(Error::Timing)?;
        if changed.phrase.frame.rgba == plain.rgba {
            return Err(Error::Input);
        }
    }
    let mut spans = Vec::new();
    let mut cursor = b.start;
    for (i, c) in changes.iter().enumerate() {
        if cursor < c.start {
            spans.push(Span {
                start_tick: cursor,
                end_tick: c.start,
                active_change: None,
            });
        }
        spans.push(Span {
            start_tick: c.start,
            end_tick: c.end,
            active_change: Some(i),
        });
        cursor = c.end;
    }
    if cursor < b.end {
        spans.push(Span {
            start_tick: cursor,
            end_tick: b.end,
            active_change: None,
        });
    }
    let mut commands = Vec::with_capacity(spans.len());
    for span in &spans {
        let duration = seconds(span.end_tick - span.start_tick);
        if duration < 1.0 / 60.0 || duration > 3600.0 {
            return Err(Error::Timing);
        }
        let sample = prepared.sample(span.start_tick).ok_or(Error::Timing)?;
        if sample.active_change != span.active_change {
            return Err(Error::Timing);
        }
        let mut style = base.clone();
        if let Some(i) = span.active_change {
            style.runs = changes[i]
                .keywords
                .iter()
                .map(|k| TextRun {
                    start: k.characters.start,
                    end: k.characters.end,
                    style: RunStyle {
                        color: Some(k.color.clone()),
                        ..RunStyle::default()
                    },
                })
                .collect();
        }
        commands.push(Command::AddTextClip {
            track_id: None,
            above: true,
            start: seconds(span.start_tick),
            style: Some(style),
            duration: Some(duration),
            offset_y: Some(offset_y),
        });
    }
    Ok(Plan {
        command: Command::Batch { commands },
        spans,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use concat_project::{DocumentSettings, Editor};
    use concat_text::elmohamdy_phrase::Keyword;
    fn style() -> TextStyle {
        TextStyle {
            content: "Start with a clear step".into(),
            font_family: "Hanken Grotesk".into(),
            font_size: 0.075,
            font_weight: 700.0,
            color: "#ffffff".into(),
            shadow: false,
            max_width: 0.85,
            line_height: 1.3,
            ..TextStyle::default()
        }
    }
    fn schedule() -> Schedule {
        Schedule::new(30, 0, 1, 6, 78, 6).unwrap()
    }
    fn changes() -> Vec<Change> {
        vec![
            Change {
                start: 45,
                end: 60,
                keywords: vec![Keyword {
                    characters: 0..5,
                    color: "#ffd24a".into(),
                }],
            },
            Change {
                start: 75,
                end: 90,
                keywords: vec![Keyword {
                    characters: 13..18,
                    color: "#58d2d0".into(),
                }],
            },
        ]
    }
    #[test]
    fn full_phrase_segments_plain_gaps_and_undo_reopen() {
        let p = prepare(
            &Fonts::new(),
            style(),
            &changes(),
            schedule(),
            (30, 1),
            640,
            360,
            0.0,
        )
        .unwrap();
        assert_eq!(
            p.spans
                .iter()
                .map(|s| (s.start_tick, s.end_tick, s.active_change))
                .collect::<Vec<_>>(),
            vec![
                (30, 45, None),
                (45, 60, Some(0)),
                (60, 75, None),
                (75, 90, Some(1)),
                (90, 120, None)
            ]
        );
        let mut e = Editor::new();
        let settings = DocumentSettings {
            name: "Emphasis fixture".into(),
            width: 640,
            height: 360,
            rate_num: 30,
            rate_den: 1,
            canvas: [0, 0, 0, 255],
                    ..Default::default()
        };
        let before = e.to_document(&settings);
        e.apply(p.command).unwrap();
        let after = e.to_document(&settings);
        assert_eq!(e.project().active().clips.len(), 5);
        for (i, c) in e.project().active().clips.iter().enumerate() {
            let s = c.text.as_ref().unwrap();
            assert_eq!(s.content, style().content);
            assert_eq!(s.runs.len(), usize::from(i == 1 || i == 3));
            assert!((c.start - [1.0, 1.5, 2.0, 2.5, 3.0][i]).abs() < 1e-10);
        }
        assert!(e.undo());
        assert_eq!(e.to_document(&settings), before);
        assert!(!e.can_undo());
        assert!(e.redo());
        assert_eq!(e.to_document(&settings), after);
        let value = serde_json::from_str(&after.to_string()).unwrap();
        assert_eq!(
            Editor::from_document(&value)
                .unwrap()
                .to_document(&settings),
            after
        );
    }
    #[test]
    fn arabic_whole_tokens_use_scalar_ranges() {
        let mut base = style();
        base.content = "ابدأ بخطوة واضحة".into();
        base.font_family = "Noto Sans Arabic UI".into();
        let change = vec![Change {
            start: 45,
            end: 75,
            keywords: vec![Keyword {
                characters: 5..10,
                color: "#ffd24a".into(),
            }],
        }];
        let plan = prepare(
            &Fonts::new(),
            base.clone(),
            &change,
            schedule(),
            (30000, 1001),
            640,
            360,
            0.0,
        )
        .unwrap();
        if let Command::Batch { commands } = plan.command {
            assert_eq!(commands.len(), 3);
            if let Command::AddTextClip {
                style: Some(style),
                start,
                duration: Some(duration),
                ..
            } = &commands[1]
            {
                assert_eq!(style.content, base.content);
                assert_eq!((style.runs[0].start, style.runs[0].end), (5, 10));
                assert!((*start - 1.5015).abs() < 1e-10);
                assert!((*duration - 1.001).abs() < 1e-10);
            } else {
                panic!("native whole-phrase span expected");
            }
        } else {
            panic!("one native batch expected");
        }
    }

    #[test]
    fn refuse_partial_tokens_overlap_noop_and_bad_rate() {
        let fonts = Fonts::new();
        let mut bad = changes();
        bad[0].keywords[0].characters = 1..5;
        assert!(matches!(
            prepare(&fonts, style(), &bad, schedule(), (30, 1), 640, 360, 0.0),
            Err(Error::NativeValidation)
        ));
        bad = changes();
        bad[1].start = 50;
        assert!(matches!(
            prepare(&fonts, style(), &bad, schedule(), (30, 1), 640, 360, 0.0),
            Err(Error::NativeValidation)
        ));
        bad = changes();
        bad[0].keywords[0].color = "#ffffff".into();
        assert!(matches!(
            prepare(&fonts, style(), &bad, schedule(), (30, 1), 640, 360, 0.0),
            Err(Error::Input)
        ));
        assert!(matches!(
            prepare(
                &fonts,
                style(),
                &changes(),
                schedule(),
                (0, 1),
                640,
                360,
                0.0
            ),
            Err(Error::Input)
        ));
    }
}
