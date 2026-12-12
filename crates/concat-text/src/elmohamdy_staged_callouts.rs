//! Staged whole-phrase callouts using the existing native text painter.
//! Explicit frame ticks, fixed slots and a shared exit. No ASR, face avoidance,
//! desktop command, footage decoder, copied asset or recovered reference easing.
use crate::elmohamdy_phrase::{CueTiming, Keyword, Phase, PreparedPhrase};
use crate::{Fonts, TitleStyle};
use tiny_skia::{Pixmap, PixmapPaint, PremultipliedColorU8, Transform};

/// Exact integer boundaries, all intervals half-open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bounds {
    pub start: u64,
    pub hold_start: u64,
    pub exit_start: u64,
    pub end: u64,
}
/// Bounded staged entries, each holding until one common exit.
#[derive(Clone, Debug)]
pub struct Schedule {
    cues: Vec<Bounds>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    Count,
    Timing,
    Layout,
    Text,
    Style,
    Native,
    InkOverflow,
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "staged callouts: {self:?}")
    }
}
impl std::error::Error for Error {}
impl Schedule {
    /// 1..=8 cues; nonzero entry, shared hold and exit. Stagger may be zero.
    /// Overflow is an error, never a wrap or saturated timing substitution.
    pub fn new(
        start: u64,
        stagger: u64,
        count: usize,
        entry: u64,
        hold: u64,
        exit: u64,
    ) -> Result<Self, Error> {
        if !(1..=8).contains(&count) {
            return Err(Error::Count);
        }
        if entry == 0 || hold == 0 || exit == 0 {
            return Err(Error::Timing);
        }
        let last = start
            .checked_add(
                stagger
                    .checked_mul((count - 1) as u64)
                    .ok_or(Error::Timing)?,
            )
            .ok_or(Error::Timing)?;
        let exit_start = last
            .checked_add(entry)
            .and_then(|v| v.checked_add(hold))
            .ok_or(Error::Timing)?;
        let end = exit_start.checked_add(exit).ok_or(Error::Timing)?;
        let mut cues = Vec::with_capacity(count);
        for index in 0..count {
            let start = start
                .checked_add(stagger.checked_mul(index as u64).ok_or(Error::Timing)?)
                .ok_or(Error::Timing)?;
            let hold_start = start.checked_add(entry).ok_or(Error::Timing)?;
            cues.push(Bounds {
                start,
                hold_start,
                exit_start,
                end,
            });
        }
        Ok(Self { cues })
    }
    pub fn bounds(&self) -> &[Bounds] {
        &self.cues
    }
}
impl Bounds {
    fn timing(self) -> CueTiming {
        CueTiming::new(self.start, self.hold_start, self.exit_start, self.end)
            .expect("validated schedule")
    }
}
/// Explicit stack rectangle. Rows have equal height; no automatic tracking.
#[derive(Clone, Copy, Debug)]
pub struct Layout {
    pub width: u32,
    pub height: u32,
    pub left: u32,
    pub top: u32,
    pub row_width: u32,
    pub row_height: u32,
    pub gap: u32,
    /// Nonnegative downward offset at entry/exit; zero throughout the hold.
    pub slide: u32,
}
struct Item {
    phrase: PreparedPhrase,
    pixels: Pixmap,
}
/// Immutable native phrases and explicit frame scheduling. Rendering returns
/// tiny-skia premultiplied RGBA; use PNG or unpremultiply for straight-RGBA APIs.
pub struct PreparedStack {
    items: Vec<Item>,
    schedule: Schedule,
    layout: Layout,
}
impl PreparedStack {
    /// Prepare every row atomically. Existing native style sanitization applies.
    /// Each complete phrase is shaped once, never revealed a character at a time.
    /// At most 8 rows, 256 characters each, 4M output pixels and 4M row pixels.
    /// These are selected-field/output caps, not a general input or process-memory
    /// bound: font/color string lengths and caller allocations are not capped.
    /// Keyword count is capped at256 but its colors are validated only natively.
    /// The painter may allocate transient overscan before this wrapper rejects it.
    pub fn new(
        fonts: &Fonts,
        rows: &[(TitleStyle, Vec<Keyword>)],
        schedule: Schedule,
        layout: Layout,
    ) -> Result<Self, Error> {
        let n = rows.len();
        if n != schedule.cues.len() || !(1..=8).contains(&n) {
            return Err(Error::Count);
        }
        let l = layout;
        // Bound every side before multiplying by row count.
        if l.row_width > 4096 || l.row_height > 4096 {
            return Err(Error::Layout);
        }
        let area = u64::from(l.width) * u64::from(l.height);
        let row_area = u64::from(l.row_width) * u64::from(l.row_height) * n as u64;
        let bottom = u64::from(l.top)
            + (u64::from(l.row_height) + u64::from(l.gap)) * (n - 1) as u64
            + u64::from(l.row_height)
            + u64::from(l.slide);
        if l.width == 0
            || l.height == 0
            || l.row_width == 0
            || l.row_height == 0
            || l.width > 4096
            || l.height > 4096
            || area > 4_000_000
            || row_area > 4_000_000
            || u64::from(l.left) + u64::from(l.row_width) > u64::from(l.width)
            || bottom > u64::from(l.height)
        {
            return Err(Error::Layout);
        }
        if rows.iter().any(|(s, keywords)| {
            keywords.len() > 256 || s.content.trim().is_empty() || s.content.chars().count() > 256
        }) {
            return Err(Error::Text);
        }
        for (s, _) in rows {
            if !s.font_size.is_finite()
                || !(0.01..=0.5).contains(&s.font_size)
                || s.font_size * f64::from(l.row_height) < 12.0
                || !s.font_weight.is_finite()
                || !(100.0..=900.0).contains(&s.font_weight)
                || !s.stroke_width.is_finite()
                || !(0.0..=0.02).contains(&s.stroke_width)
                || !s.background_radius.is_finite()
                || !(0.0..=0.25).contains(&s.background_radius)
                || !s.background_padding_x.is_finite()
                || !(0.0..=0.1).contains(&s.background_padding_x)
                || !s.background_padding_y.is_finite()
                || !(0.0..=0.1).contains(&s.background_padding_y)
                || !s.line_height.is_finite()
                || !(1.0..=2.0).contains(&s.line_height)
                || s.tracking != 0.0
                || !s.max_width.is_finite()
                || !(0.1..=0.9).contains(&s.max_width)
                || s.max_height != 0.0
                || s.align != crate::Align::Center
            {
                return Err(Error::Style);
            }
        }
        let mut items = Vec::with_capacity(n);
        for ((style, keywords), bounds) in rows.iter().zip(&schedule.cues) {
            let phrase = PreparedPhrase::new(
                fonts,
                style,
                keywords,
                bounds.timing(),
                l.row_width,
                l.row_height,
            )
            .map_err(|_| Error::Native)?;
            let sample = phrase.sample(bounds.hold_start).ok_or(Error::Native)?;
            let frame = sample.frame;
            if frame.width != l.row_width || frame.height != l.row_height {
                return Err(Error::InkOverflow);
            }
            let mut pixels = Pixmap::new(frame.width, frame.height).ok_or(Error::Layout)?;
            let mut ink = false;
            for (i, (src, dst)) in frame
                .rgba
                .chunks_exact(4)
                .zip(pixels.pixels_mut())
                .enumerate()
            {
                let a = src[3];
                let x = i % frame.width as usize;
                let y = i / frame.width as usize;
                if a > 0 {
                    ink = true;
                    if x < 2
                        || y < 2
                        || x + 2 >= frame.width as usize
                        || y + 2 >= frame.height as usize
                    {
                        return Err(Error::InkOverflow);
                    }
                }
                *dst = PremultipliedColorU8::from_rgba(
                    (u16::from(src[0]) * u16::from(a) / 255) as u8,
                    (u16::from(src[1]) * u16::from(a) / 255) as u8,
                    (u16::from(src[2]) * u16::from(a) / 255) as u8,
                    a,
                )
                .ok_or(Error::Native)?;
            }
            if !ink {
                return Err(Error::Text);
            }
            items.push(Item { phrase, pixels });
        }
        Ok(Self {
            items,
            schedule,
            layout: l,
        })
    }
    pub fn schedule(&self) -> &Schedule {
        &self.schedule
    }
    /// Native layer composition. Linear opacity/slide, not reconstructed easing.
    /// Hold pixels and slot positions are unchanged across every hold tick.
    pub fn render(&self, tick: u64) -> Pixmap {
        let l = self.layout;
        let mut out = Pixmap::new(l.width, l.height).expect("validated layout");
        for (i, item) in self.items.iter().enumerate() {
            if let Some(sample) = item.phrase.sample(tick) {
                debug_assert_ne!(sample.phase, Phase::Hidden);
                let motion = sample.motion_amount;
                let paint = PixmapPaint {
                    opacity: (1.0 - motion) as f32,
                    ..PixmapPaint::default()
                };
                let y = (u64::from(l.top) + i as u64 * (u64::from(l.row_height) + u64::from(l.gap)))
                    as u32;
                out.draw_pixmap(
                    l.left as i32,
                    y as i32,
                    item.pixels.as_ref(),
                    &paint,
                    Transform::from_translate(0.0, (l.slide as f64 * motion) as f32),
                    None,
                );
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn style(s: &str) -> TitleStyle {
        TitleStyle {
            content: s.into(),
            font_family: "Noto Sans Arabic UI".into(),
            font_size: 0.22,
            font_weight: 700.0,
            italic: false,
            underline: false,
            strikethrough: false,
            color: "#ffffff".into(),
            align: crate::Align::Center,
            stroke_width: 0.0,
            stroke_color: "#000000".into(),
            shadow: false,
            background: "#123746cc".into(),
            background_radius: 0.06,
            background_padding_x: 0.08,
            background_padding_y: 0.04,
            line_height: 1.3,
            tracking: 0.0,
            max_width: 0.8,
            max_height: 0.0,
            runs: vec![],
        }
    }
    fn layout() -> Layout {
        Layout {
            width: 360,
            height: 640,
            left: 20,
            top: 200,
            row_width: 320,
            row_height: 100,
            gap: 10,
            slide: 12,
        }
    }
    #[test]
    fn exact_shared_exit_and_overflow() {
        let s = Schedule::new(10, 6, 3, 4, 20, 5).unwrap();
        assert_eq!(
            s.bounds(),
            &[
                Bounds {
                    start: 10,
                    hold_start: 14,
                    exit_start: 46,
                    end: 51
                },
                Bounds {
                    start: 16,
                    hold_start: 20,
                    exit_start: 46,
                    end: 51
                },
                Bounds {
                    start: 22,
                    hold_start: 26,
                    exit_start: 46,
                    end: 51
                }
            ]
        );
        assert_eq!(s.cues[0].timing().phase(10), Phase::Entering);
        assert_eq!(s.cues[0].timing().phase(14), Phase::Holding);
        assert_eq!(s.cues[0].timing().phase(46), Phase::Exiting);
        assert_eq!(s.cues[0].timing().phase(51), Phase::Hidden);
        for n in [0, 9, usize::MAX] {
            assert_eq!(Schedule::new(0, 1, n, 1, 1, 1).unwrap_err(), Error::Count);
        }
        for args in [
            (u64::MAX, 1, 1, 1, 1),
            (0, u64::MAX, 1, 1, 1),
            (0, 1, 0, 1, 1),
            (0, 1, 1, 0, 1),
            (0, 1, 1, 1, 0),
        ] {
            assert!(Schedule::new(args.0, args.1, 3, args.2, args.3, args.4).is_err());
        }
        let high = Schedule::new(u64::MAX - 3, 0, 1, 1, 1, 1).unwrap();
        assert_eq!(high.bounds()[0].end, u64::MAX);
    }
    #[test]
    fn native_pixels_staging_hold_and_hidden() {
        let rows = vec![
            (style("ابدأ بخطوة"), vec![]),
            (style("ثم راجع النتيجة"), vec![]),
            (style("اختر بوضوح"), vec![]),
        ];
        let p = PreparedStack::new(
            &Fonts::with_system(false),
            &rows,
            Schedule::new(10, 6, 3, 4, 20, 5).unwrap(),
            layout(),
        )
        .unwrap();
        let alpha = |f: &Pixmap| f.pixels().iter().map(|p| u64::from(p.alpha())).sum::<u64>();
        for t in [0, 9, 10, 51, u64::MAX] {
            assert_eq!(alpha(&p.render(t)), 0);
        }
        assert!(alpha(&p.render(12)) > 0);
        assert!(alpha(&p.render(14)) < alpha(&p.render(20)));
        assert!(alpha(&p.render(20)) < alpha(&p.render(26)));
        let held = p.render(26);
        for t in 26..46 {
            assert_eq!(p.render(t).data(), held.data());
        }
        assert!(alpha(&p.render(50)) < alpha(&p.render(46)));
        for t in 10..51 {
            let f = p.render(t);
            assert!(
                f.pixels().iter().all(|c| c.red() <= c.alpha()
                    && c.green() <= c.alpha()
                    && c.blue() <= c.alpha())
            );
        }
    }
    #[test]
    fn rejects_count_layout_empty_and_overscan() {
        let f = Fonts::with_system(false);
        let s = Schedule::new(0, 1, 1, 1, 1, 1).unwrap();
        let good = vec![(style("اختبار"), vec![])];
        assert!(matches!(
            PreparedStack::new(&f, &[], s.clone(), layout()),
            Err(Error::Count)
        ));
        for l in [
            Layout {
                width: u32::MAX,
                ..layout()
            },
            Layout {
                top: u32::MAX,
                ..layout()
            },
            Layout {
                left: u32::MAX,
                ..layout()
            },
            Layout {
                slide: u32::MAX,
                ..layout()
            },
            Layout {
                row_height: 0,
                ..layout()
            },
        ] {
            assert!(matches!(
                PreparedStack::new(&f, &good, s.clone(), l),
                Err(Error::Layout)
            ));
        }
        for text in [String::new(), " ".into(), "ا".repeat(257)] {
            assert!(matches!(
                PreparedStack::new(&f, &[(style(&text), vec![])], s.clone(), layout()),
                Err(Error::Text)
            ));
        }
        let mut huge = style("اختبار");
        huge.font_size = 8.0;
        assert!(PreparedStack::new(&f, &[(huge, vec![])], s, layout()).is_err());
    }
    #[test]
    fn native_keyword_and_mixed_text_validation() {
        let f = Fonts::with_system(false);
        let schedule = Schedule::new(0, 0, 1, 2, 3, 2).unwrap();
        let mut mixed = style("خطوة 2 Practice");
        mixed.font_size = 0.18;
        let p = PreparedStack::new(
            &f,
            &[(
                mixed.clone(),
                vec![Keyword {
                    characters: 0..4,
                    color: "#ffd24a".into(),
                }],
            )],
            schedule.clone(),
            layout(),
        )
        .unwrap();
        assert!(
            p.render(3)
                .pixels()
                .iter()
                .any(|p| p.red() > p.blue() && p.alpha() > 0)
        );
        for k in [
            Keyword {
                characters: 0..1,
                color: "#ffd24a".into(),
            },
            Keyword {
                characters: 0..4,
                color: "yellow".into(),
            },
        ] {
            assert!(matches!(
                PreparedStack::new(&f, &[(mixed.clone(), vec![k])], schedule.clone(), layout()),
                Err(Error::Native)
            ));
        }
        for value in [f64::NAN, f64::INFINITY, -1.0, 8.0] {
            let mut bad = mixed.clone();
            bad.font_size = value;
            assert!(matches!(
                PreparedStack::new(&f, &[(bad, vec![])], schedule.clone(), layout()),
                Err(Error::Style)
            ));
        }
        let l = Layout {
            gap: u32::MAX,
            ..layout()
        };
        assert!(
            PreparedStack::new(&f, &[(mixed, vec![])], schedule, l)
                .unwrap()
                .render(3)
                .pixels()
                .iter()
                .any(|p| p.alpha() > 0)
        );
    }
    #[test]
    fn oversized_multirow_layout_returns_error_without_overflow() {
        let f = Fonts::with_system(false);
        for n in [2, 8] {
            let rows = (0..n)
                .map(|_| (style("اختبار"), vec![]))
                .collect::<Vec<_>>();
            let s = Schedule::new(0, 1, n, 1, 1, 1).unwrap();
            assert!(matches!(
                PreparedStack::new(
                    &f,
                    &rows,
                    s,
                    Layout {
                        row_width: u32::MAX,
                        row_height: u32::MAX,
                        ..layout()
                    }
                ),
                Err(Error::Layout)
            ));
        }
    }
    #[test]
    fn exhaustive_small_schedule_oracle() {
        for start in 0..4 {
            for stagger in 0..4 {
                for n in 1..=8 {
                    for entry in 1..4 {
                        for hold in 1..4 {
                            for exit in 1..4 {
                                let s =
                                    Schedule::new(start, stagger, n, entry, hold, exit).unwrap();
                                for (i, b) in s.bounds().iter().enumerate() {
                                    assert_eq!(b.start, start + stagger * i as u64);
                                    assert_eq!(b.hold_start - b.start, entry);
                                    assert_eq!(b.end - b.exit_start, exit);
                                    assert!(b.exit_start - b.hold_start >= hold);
                                    assert_eq!(b.end, s.cues[0].end);
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
