//! Original phrase/keyword preparation for coaching titles.
//!
//! Whole phrases are shaped once by the native text renderer. Keyword changes
//! are fill-only and may cover whole space-delimited tokens, never half an
//! Arabic joining sequence. Explicit half-open tick intervals define the hold;
//! this is not speech recognition or an automatic reading-speed estimate.
use crate::{Fonts, RenderedFrame, TitleRun, TitleStyle, render_frame};
use std::ops::Range;

/// A whole-token character range (Unicode scalar indices, not UTF-8 bytes).
#[derive(Clone, Debug)]
pub struct Keyword {
    /// Characters to recolour. A range can include several complete tokens.
    pub characters: Range<usize>,
    /// Strict opaque RGB fill, `#rrggbb`.
    pub color: String,
}

/// A preparation failure. Invalid input never silently drops a keyword/hold.
#[derive(Debug)]
pub enum PhraseError {
    /// Cue boundaries must be strictly increasing.
    Timing,
    /// A keyword is empty, outside the phrase or splits a non-space token.
    KeywordBoundary,
    /// Keywords overlap; choose one owner for every character.
    KeywordOverlap,
    /// Only `#rrggbb` fills are accepted here.
    Color,
    /// This API expects a single base look; existing style runs are ambiguous.
    ExistingRuns,
    /// Native shaping/rasterisation failed.
    Render(crate::Error),
}

impl std::fmt::Display for PhraseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Render(error) => write!(f, "native text render: {error}"),
            other => write!(f, "phrase preparation: {other:?}"),
        }
    }
}
impl std::error::Error for PhraseError {}

/// Exact tick boundaries. The caller chooses the tick rate (e.g. project frames).
#[derive(Clone, Copy, Debug)]
pub struct CueTiming {
    start: u64,
    hold_start: u64,
    hold_end: u64,
    end: u64,
}

/// The current cue phase. All intervals are half-open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// Before start or at/after end. Do not draw the title.
    Hidden,
    /// Entry may be animated by the host, up to hold_start.
    Entering,
    /// No movement/distortion is allowed by this controller.
    Holding,
    /// Exit may be animated by the host, from hold_end.
    Exiting,
}

impl CueTiming {
    /// Construct a cue with non-empty entry, hold and exit intervals.
    pub fn new(start: u64, hold_start: u64, hold_end: u64, end: u64) -> Result<Self, PhraseError> {
        if !(start < hold_start && hold_start < hold_end && hold_end < end) {
            return Err(PhraseError::Timing);
        }
        Ok(Self { start, hold_start, hold_end, end })
    }

    /// Determine the phase without floating-point boundary decisions.
    pub fn phase(self, tick: u64) -> Phase {
        if tick < self.start || tick >= self.end { Phase::Hidden }
        else if tick < self.hold_start { Phase::Entering }
        else if tick < self.hold_end { Phase::Holding }
        else { Phase::Exiting }
    }

    /// A host motion envelope, 1 at entry start, 0 throughout the hold.
    /// Hidden is also 0; callers must check phase to decide visibility.
    /// The last exit tick approaches 1; the exact end is already hidden.
    pub fn motion_amount(self, tick: u64) -> f64 {
        match self.phase(tick) {
            Phase::Entering => (self.hold_start - tick) as f64 / (self.hold_start - self.start) as f64,
            Phase::Exiting => (tick - self.hold_end) as f64 / (self.end - self.hold_end) as f64,
            Phase::Holding | Phase::Hidden => 0.0,
        }
    }
}

/// A phrase shaped and painted once, never rebuilt a letter at a time.
/// It is a renderer/controller building block, not an editor command or UI.
pub struct PreparedPhrase {
    frame: RenderedFrame,
    timing: CueTiming,
}

/// A reference to one immutable native frame, with a host motion allowance.
pub struct PhraseSample<'a> {
    /// Pixels stay identical for the entire hold (and all other visible phases).
    pub frame: &'a RenderedFrame,
    /// Entry, hold or exit; hidden samples are returned as None.
    pub phase: Phase,
    /// Exactly 0 during every hold tick. The host must honour this allowance.
    pub motion_amount: f64,
}

fn rgb(value: &str) -> bool {
    value.len() == 7 && value.starts_with('#') && value.as_bytes()[1..].iter().all(u8::is_ascii_hexdigit)
}

impl PreparedPhrase {
    /// Validate whole-token ranges, then use native bidi, shaping and rasterisation.
    /// Space/newline boundaries are deliberately conservative: punctuation within
    /// a token must be included, so a colour boundary cannot split Arabic joining.
    pub fn new(fonts: &Fonts, base: &TitleStyle, keywords: &[Keyword], timing: CueTiming, width: u32, height: u32) -> Result<Self, PhraseError> {
        if !base.runs.is_empty() { return Err(PhraseError::ExistingRuns); }
        let chars: Vec<char> = base.content.chars().collect();
        let mut ordered: Vec<&Keyword> = keywords.iter().collect();
        ordered.sort_by_key(|k| k.characters.start);
        let mut previous_end = 0;
        let mut style = base.clone();
        for keyword in ordered {
            let r = &keyword.characters;
            if r.start >= r.end || r.end > chars.len()
                || chars[r.start].is_whitespace() || chars[r.end - 1].is_whitespace()
                || (r.start > 0 && !chars[r.start - 1].is_whitespace())
                || (r.end < chars.len() && !chars[r.end].is_whitespace()) {
                return Err(PhraseError::KeywordBoundary);
            }
            if r.start < previous_end { return Err(PhraseError::KeywordOverlap); }
            if !rgb(&keyword.color) { return Err(PhraseError::Color); }
            previous_end = r.end;
            style.runs.push(TitleRun { start: r.start, end: r.end, color: Some(keyword.color.clone()), ..TitleRun::default() });
        }
        let frame = render_frame(fonts, &style, width, height).map_err(PhraseError::Render)?;
        Ok(Self { frame, timing })
    }

    /// Return the same frame throughout a visible cue. No partial glyph reveals.
    pub fn sample(&self, tick: u64) -> Option<PhraseSample<'_>> {
        let phase = self.timing.phase(tick);
        (phase != Phase::Hidden).then(|| PhraseSample { frame: &self.frame, phase, motion_amount: self.timing.motion_amount(tick) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn style(text: &str) -> TitleStyle {
        TitleStyle { content: text.into(), font_family: "Noto Sans Arabic UI".into(), font_size: 0.09, font_weight: 700.0, italic: false, underline: false, strikethrough: false, color: "#ffffff".into(), align: crate::Align::Center, stroke_width: 0.003, stroke_color: "#000000".into(), shadow: false, background: String::new(), background_radius: 0.0, background_padding_x: 0.0, background_padding_y: 0.0, line_height: 1.4, tracking: 0.0, max_width: 0.85, max_height: 0.0, runs: vec![] }
    }
    fn timing() -> CueTiming { CueTiming::new(10, 20, 80, 90).unwrap() }
    #[test]
    fn exact_boundaries_and_overflow_resistance() {
        let t = timing();
        for (tick, phase) in [(0,Phase::Hidden),(9,Phase::Hidden),(10,Phase::Entering),(19,Phase::Entering),(20,Phase::Holding),(79,Phase::Holding),(80,Phase::Exiting),(89,Phase::Exiting),(90,Phase::Hidden),(u64::MAX,Phase::Hidden)] { assert_eq!(t.phase(tick),phase); }
        let t = CueTiming::new(u64::MAX-100,u64::MAX-90,u64::MAX-20,u64::MAX).unwrap();
        assert_eq!(t.motion_amount(u64::MAX-50),0.0);
        assert!(CueTiming::new(1,1,2,3).is_err());
        assert!(CueTiming::new(1,3,2,4).is_err());
        assert!(CueTiming::new(1,2,2,4).is_err());
    }
    #[test]
    fn every_hold_tick_has_identical_native_pixels() {
        let fonts = Fonts::with_system(false);
        let p = PreparedPhrase::new(&fonts,&style("ركز على التحكم"),&[Keyword {characters:8..14,color:"#ffd24a".into()}],timing(),720,1280).unwrap();
        let first = p.sample(20).unwrap();
        for tick in 20..80 { let s = p.sample(tick).unwrap(); assert_eq!(s.phase,Phase::Holding); assert_eq!(s.motion_amount,0.0); assert!(std::ptr::eq(s.frame,first.frame)); assert_eq!(s.frame.rgba,first.frame.rgba); }
        assert!(p.sample(9).is_none()); assert!(p.sample(90).is_none());
    }
    #[test]
    fn reject_partial_joining_byte_offsets_overlap_and_bad_colors() {
        let f=Fonts::with_system(false); let s=style("ركز على التحكم");
        for r in [0..1,1..3,8..13,0..40,3..4] { assert!(PreparedPhrase::new(&f,&s,&[Keyword{characters:r,color:"#ff0000".into()}],timing(),640,360).is_err()); }
        let k=Keyword{characters:0..3,color:"#ff0000".into()};
        assert!(matches!(PreparedPhrase::new(&f,&s,&[k.clone(),k],timing(),640,360),Err(PhraseError::KeywordOverlap)));
        assert!(matches!(PreparedPhrase::new(&f,&s,&[Keyword{characters:0..3,color:"red".into()}],timing(),640,360),Err(PhraseError::Color)));
    }
    #[test]
    fn arabic_keyword_fill_preserves_native_layout_and_alpha() {
        let f=Fonts::with_system(false); let s=style("ركز على التحكم");
        let plain=render_frame(&f,&s,720,1280).unwrap();
        let p=PreparedPhrase::new(&f,&s,&[Keyword{characters:0..3,color:"#ff0000".into()}],timing(),720,1280).unwrap();
        let colored=p.sample(40).unwrap();
        assert_eq!(plain.words,colored.frame.words);
        assert_eq!((plain.width,plain.height),(colored.frame.width,colored.frame.height));
        assert!(plain.rgba.chunks_exact(4).zip(colored.frame.rgba.chunks_exact(4)).all(|(a,b)|a[3]==b[3]));
        let xs:Vec<usize>=colored.frame.rgba.chunks_exact(4).enumerate().filter(|(_,p)|p[0]>180 && p[1]<60 && p[2]<60 && p[3]>200).map(|(i,_)|i%colored.frame.width as usize).collect();
        assert!(xs.len()>100);
        assert!(xs.iter().sum::<usize>() / xs.len() > colored.frame.width as usize / 2,"first Arabic token must be on the right");
    }
    #[test]
    fn real_arabic_contextual_shaping_not_reversed_character_paint() {
        let bytes=include_bytes!("../fonts/NotoSansArabicUI-Concat.ttf");
        let face=rustybuzz::Face::from_slice(bytes,0).unwrap();
        let shape=|s:&str| { let mut b=rustybuzz::UnicodeBuffer::new();b.push_str(s);b.guess_segment_properties();rustybuzz::shape(&face,&[],b).glyph_infos().iter().map(|g|g.glyph_id).collect::<Vec<_>>() };
        assert!(shape("لا").len()<2,"lam-alef must form a ligature");
        let joined=shape("كتب");
        let isolated:Vec<u32>="كتب".chars().rev().flat_map(|c|shape(&c.to_string())).collect();
        assert_ne!(joined,isolated,"joining changes glyph forms");
        assert!(joined.iter().all(|g|*g!=0));
    }
    #[test]
    fn mixed_digits_diacritics_and_multiline_render_with_coverage() {
        let f=Fonts::with_system(false);
        for text in ["خطوة 2: ركز على التحكم", "رَكِّزْ على الحركة", "ركز على التحكم\nPractice 2 ببطء"] {
            let s=style(text);let arabic: String = text.chars().filter(|c| !c.is_ascii_alphabetic()).collect(); let face = ttf_parser::Face::parse(include_bytes!("../fonts/NotoSansArabicUI-Concat.ttf"), 0).unwrap(); assert!(arabic.chars().filter(|c| !c.is_whitespace() && !c.is_ascii_punctuation()).all(|c| face.glyph_index(c).is_some())); // Latin uses the native bundled fallback.
            let latin = ttf_parser::Face::parse(include_bytes!("../fonts/Inter-Regular.ttf"), 0).unwrap(); assert!("Practice".chars().all(|c| latin.glyph_index(c).is_some()));
            let p=PreparedPhrase::new(&f,&s,&[],timing(),720,1280).unwrap();
            assert!(p.sample(30).unwrap().frame.rgba.chunks_exact(4).any(|p|p[3]>200));
        }
    }
}
