//! Whole-phrase semantic emphasis with explicit integer-tick cue changes.
//! Changes are fill-only, on whole whitespace-delimited tokens, using the
//! existing native Arabic phrase painter. No ASR, word alignment, glyph wipe,
//! font-size animation, GUI command or recovered source timing/easing.
use crate::elmohamdy_phrase::{CueTiming, Keyword, PhraseSample, PreparedPhrase};
use crate::elmohamdy_staged_callouts::Schedule;
use crate::{Fonts, TitleStyle};

/// One half-open highlight interval inside the scene. Input order is timeline
/// order; intervals must not overlap. Gaps show the unhighlighted phrase.
#[derive(Clone, Debug)]
pub struct Change {
    /// Inclusive integer tick boundary.
    pub start: u64,
    /// Exclusive integer tick boundary.
    pub end: u64,
    /// Whole-token fill changes. At most8, validated by the native phrase API.
    pub keywords: Vec<Keyword>,
}
/// Invalid count/size/style, cue timing, native text, or a changed ink layout.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    Input,
    Schedule,
    Timing,
    Native,
    LayoutChanged,
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "semantic emphasis: {self:?}")
    }
}
impl std::error::Error for Error {}
struct State {
    start: u64,
    end: u64,
    phrase: PreparedPhrase,
}
/// Immutable full native phrase frames. Selected-field/output caps only:
/// font/color strings and caller allocations are not generally bounded, and
/// native shaping may allocate transient overscan before rejection.
pub struct PreparedEmphasis {
    plain: PreparedPhrase,
    states: Vec<State>,
}
/// An immutable whole-phrase sample and the input change index, if active.
pub struct Sample<'a> {
    /// Whole phrase, visibility phase and original enter/exit motion allowance.
    /// The caller must honor the motion allowance; this API does not composite.
    pub phrase: PhraseSample<'a>,
    /// Zero-based authored change index. None means the plain phrase.
    pub active_change: Option<usize>,
}
impl PreparedEmphasis {
    /// One scene,1..16non-overlapping changes,1..256phrase chars,1..8keywords per
    /// change,1Mrequested pixels at most, each side<=2048. Base style uses no runs.
    /// Every state must have exactly the base frame's geometry and alpha mask;
    /// a native renderer difference is an error, never a silent moving highlight.
    pub fn new(
        fonts: &Fonts,
        base: &TitleStyle,
        schedule: Schedule,
        changes: &[Change],
        width: u32,
        height: u32,
    ) -> Result<Self, Error> {
        if changes.is_empty()
            || changes.len() > 16
            || width == 0
            || height == 0
            || width > 2048
            || height > 2048
            || u64::from(width) * u64::from(height) > 1_000_000
            || base.content.trim().is_empty()
            || base.content.chars().count() > 256
            || !base.runs.is_empty()
            || changes
                .iter()
                .any(|c| c.keywords.is_empty() || c.keywords.len() > 8)
        {
            return Err(Error::Input);
        }
        if schedule.bounds().len() != 1 {
            return Err(Error::Schedule);
        }
        let b = schedule.bounds()[0];
        let timing = CueTiming::new(b.start, b.hold_start, b.exit_start, b.end)
            .map_err(|_| Error::Timing)?;
        let mut previous = b.start;
        for c in changes {
            if c.start < previous || c.start >= c.end || c.end > b.end {
                return Err(Error::Timing);
            }
            previous = c.end;
        }
        // Reject extreme/nonfinite style values before native text preparation.
        if !base.font_size.is_finite()
            || !(0.01..=0.25).contains(&base.font_size)
            || base.font_size * f64::from(height) < 12.0
            || !base.font_weight.is_finite()
            || !(100.0..=900.0).contains(&base.font_weight)
            || !base.stroke_width.is_finite()
            || !(0.0..=0.02).contains(&base.stroke_width)
            || !base.line_height.is_finite()
            || !(1.0..=2.0).contains(&base.line_height)
            || base.tracking != 0.0
            || base.max_height != 0.0
            || !base.max_width.is_finite()
            || !(0.1..=0.9).contains(&base.max_width)
            || !base.background.is_empty()
            || base.shadow
        {
            return Err(Error::Input);
        }
        let plain = PreparedPhrase::new(fonts, base, &[], timing, width, height)
            .map_err(|_| Error::Native)?;
        let reference = plain.sample(b.hold_start).ok_or(Error::Native)?;
        if reference.frame.width != width || reference.frame.height != height {
            return Err(Error::LayoutChanged);
        }
        let mut states = Vec::with_capacity(changes.len());
        for c in changes {
            let phrase = PreparedPhrase::new(fonts, base, &c.keywords, timing, width, height)
                .map_err(|_| Error::Native)?;
            let sample = phrase.sample(b.hold_start).ok_or(Error::Native)?;
            if sample.frame.width != width
                || sample.frame.height != height
                || sample.frame.words != reference.frame.words
                || !sample
                    .frame
                    .rgba
                    .chunks_exact(4)
                    .zip(reference.frame.rgba.chunks_exact(4))
                    .all(|(a, b)| a[3] == b[3])
            {
                return Err(Error::LayoutChanged);
            }
            states.push(State {
                start: c.start,
                end: c.end,
                phrase,
            });
        }
        Ok(Self { plain, states })
    }
    /// Return a full immutable frame, never a substring or partial glyph. Hidden
    /// outside the scene. Exact tick membership is separate from f64motion.
    pub fn sample(&self, tick: u64) -> Option<Sample<'_>> {
        let active_change = self
            .states
            .iter()
            .position(|s| s.start <= tick && tick < s.end);
        let phrase = match active_change {
            Some(i) => self.states[i].phrase.sample(tick),
            None => self.plain.sample(tick),
        }?;
        Some(Sample {
            phrase,
            active_change,
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn style() -> TitleStyle {
        TitleStyle {
            content: "ابدأ بخطوة واضحة".into(),
            font_family: "Noto Sans Arabic UI".into(),
            font_size: 0.075,
            font_weight: 700.0,
            italic: false,
            underline: false,
            strikethrough: false,
            color: "#ffffff".into(),
            align: crate::Align::Center,
            stroke_width: 0.0,
            stroke_color: "#000000".into(),
            shadow: false,
            background: String::new(),
            background_radius: 0.0,
            background_padding_x: 0.0,
            background_padding_y: 0.0,
            line_height: 1.3,
            tracking: 0.0,
            max_width: 0.85,
            max_height: 0.0,
            runs: vec![],
        }
    }
    fn schedule() -> Schedule {
        Schedule::new(10, 0, 1, 4, 30, 4).unwrap()
    }
    fn changes() -> Vec<Change> {
        vec![
            Change {
                start: 14,
                end: 20,
                keywords: vec![Keyword {
                    characters: 0..4,
                    color: "#ffd24a".into(),
                }],
            },
            Change {
                start: 22,
                end: 30,
                keywords: vec![Keyword {
                    characters: 5..10,
                    color: "#58d2d0".into(),
                }],
            },
        ]
    }
    #[test]
    fn exact_membership_gaps_immutable_frames_and_alpha() {
        let p = PreparedEmphasis::new(
            &Fonts::with_system(false),
            &style(),
            schedule(),
            &changes(),
            360,
            640,
        )
        .unwrap();
        assert!(p.sample(9).is_none());
        assert!(p.sample(48).is_none());
        assert!(p.sample(u64::MAX).is_none());
        let plain = p.sample(10).unwrap().phrase.frame;
        for t in 10..48 {
            let sample = p.sample(t).unwrap();
            let expected = if (14..20).contains(&t) {
                Some(0)
            } else if (22..30).contains(&t) {
                Some(1)
            } else {
                None
            };
            assert_eq!(sample.active_change, expected);
            assert!(
                sample
                    .phrase
                    .frame
                    .rgba
                    .chunks_exact(4)
                    .zip(plain.rgba.chunks_exact(4))
                    .all(|(a, b)| a[3] == b[3])
            );
            if expected.is_none() {
                assert!(std::ptr::eq(sample.phrase.frame, plain));
            }
        }
        assert_ne!(p.sample(14).unwrap().phrase.frame.rgba, plain.rgba);
        assert!(std::ptr::eq(
            p.sample(14).unwrap().phrase.frame,
            p.sample(19).unwrap().phrase.frame
        ));
        assert_eq!(p.sample(14).unwrap().phrase.motion_amount, 0.0);
    }
    #[test]
    fn invalid_order_overlap_ranges_counts_and_partial_joining() {
        let f = Fonts::with_system(false);
        let s = style();
        let good = changes();
        for c in [
            vec![],
            vec![good[0].clone(); 17],
            vec![Change {
                start: 9,
                ..good[0].clone()
            }],
            vec![Change {
                end: 14,
                ..good[0].clone()
            }],
            vec![Change {
                end: 49,
                ..good[0].clone()
            }],
            vec![good[1].clone(), good[0].clone()],
            vec![
                good[0].clone(),
                Change {
                    start: 19,
                    ..good[1].clone()
                },
            ],
        ] {
            assert!(PreparedEmphasis::new(&f, &s, schedule(), &c, 360, 640).is_err());
        }
        for c in [
            Change {
                keywords: vec![],
                ..good[0].clone()
            },
            Change {
                keywords: vec![good[0].keywords[0].clone(); 9],
                ..good[0].clone()
            },
            Change {
                keywords: vec![Keyword {
                    characters: 0..1,
                    color: "#ffffff".into(),
                }],
                ..good[0].clone()
            },
        ] {
            assert!(PreparedEmphasis::new(&f, &s, schedule(), &[c], 360, 640).is_err());
        }
        for (w, h) in [(0, 640), (360, 0), (u32::MAX, u32::MAX), (2048, 2048)] {
            assert!(PreparedEmphasis::new(&f, &s, schedule(), &good, w, h).is_err());
        }
    }
    #[test]
    fn maximum_states_and_style_preflight() {
        let f = Fonts::with_system(false);
        let mut base = style();
        base.font_size = 0.12;
        let cs = (0..16)
            .map(|i| Change {
                start: 10 + i * 2,
                end: 11 + i * 2,
                keywords: vec![Keyword {
                    characters: 0..4,
                    color: if i % 2 == 0 {
                        "#ffd24a".into()
                    } else {
                        "#58d2d0".into()
                    },
                }],
            })
            .collect::<Vec<_>>();
        let p = PreparedEmphasis::new(&f, &base, schedule(), &cs, 360, 360).unwrap();
        for t in 0..60 {
            let expected = cs
                .iter()
                .enumerate()
                .filter(|(_, c)| (c.start..c.end).contains(&t))
                .map(|(i, _)| i)
                .next();
            let got = p.sample(t);
            if (10..48).contains(&t) {
                assert_eq!(got.unwrap().active_change, expected);
            } else {
                assert!(got.is_none());
            }
        }
        for value in [f64::NAN, f64::INFINITY, -1.0, 1.0] {
            let mut bad = base.clone();
            bad.font_size = value;
            assert!(matches!(
                PreparedEmphasis::new(&f, &bad, schedule(), &cs, 360, 360),
                Err(Error::Input)
            ));
        }
    }
    #[test]
    fn high_u64_boundary_and_touching_changes() {
        let start = u64::MAX - 40;
        let schedule = Schedule::new(start, 0, 1, 4, 30, 6).unwrap();
        let mut cs = changes();
        cs[0].start = start;
        cs[0].end = start + 10;
        cs[1].start = start + 10;
        cs[1].end = u64::MAX;
        let p = PreparedEmphasis::new(
            &Fonts::with_system(false),
            &style(),
            schedule,
            &cs,
            360,
            640,
        )
        .unwrap();
        assert_eq!(p.sample(start).unwrap().active_change, Some(0));
        assert_eq!(p.sample(start + 10).unwrap().active_change, Some(1));
        assert_eq!(p.sample(u64::MAX - 1).unwrap().active_change, Some(1));
        assert!(p.sample(u64::MAX).is_none());
    }
}
