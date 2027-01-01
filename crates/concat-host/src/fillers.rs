// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Jareer Abdullah and Concat contributors

//! Where a take drags a vowel.
//!
//! The silence cut looks for the level to fall and stay down, which is what a
//! pause does. A dragged «آآآه» never falls: the vowel is held at a level close
//! to the speech around it, so no threshold sees it and it stays in the
//! finished take.
//!
//! What a dragged vowel does have is flatness. For a third of a second or
//! more the level barely moves, where a real word is consonants and vowels
//! taking turns and its level moves with them. So the detector looks for a
//! stretch that is flat - the whole of it, and then a window of it on its own,
//! because a run stops at the first frame that would spread it past the bar
//! while a window ending a frame earlier can still be flat enough - and
//! refuses either unless three things hold:
//!
//! - no consonant inside it: a frame whose zero-crossing rate jumps is a
//!   consonant, and a consonant inside the stretch means the stretch is a
//!   real word held together, not a filler;
//! - it is audible: room tone and a hum are flat too, and a take is not
//!   improved by cutting its air;
//! - it stands between two gaps: the sound on each side of it has to be well
//!   below it, so a filler laid straight against a word - no pause at all -
//!   is left alone with the word it touches.
//!
//! Every one of those is a reason to keep the audio. A missed filler is a
//! small annoyance; a cut consonant inside a real word is a defect on a
//! client's video, so when the detector is unsure it keeps what it heard.
//! Nothing here touches a project: it reports spans, and the caller cuts them
//! the way it cuts silence - one ripple cut, one undo step.

use std::path::Path;

use concat_media::samples::{AudioDecoder, AudioOptions, SampleFormat};

use super::silence::Span;

/// A window of the sound, and what it measured.
#[derive(Clone, Copy, Debug)]
struct Frame {
    /// The level of the window in dBFS.
    level_db: f64,
    /// Zero crossings a sample: near zero for a held vowel, high for a
    /// consonant or a hiss.
    zcr: f64,
}

/// What counts as a dragged vowel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FillerSettings {
    /// How long the flat stretch has to be, in seconds. A dragged «آآآه» runs
    /// past a third of a second; anything shorter is a vowel inside a word.
    pub min_flat: f64,
    /// How much the level may move across the stretch: the standard deviation
    /// of its frames, in dB.
    pub max_flat_db: f64,
    /// Above this many zero crossings a sample, a frame is a consonant. A
    /// held vowel at a speaking pitch sits far below it; fricatives and stops
    /// sit far above.
    pub zcr_bar: f64,
    /// How far below the stretch the sound on each side has to be, in dB, for
    /// the stretch to count as standing between two gaps.
    pub gap_db: f64,
    /// How long that quieter sound has to last on each side, in seconds.
    pub gap_seconds: f64,
    /// Below this the stretch is air, not a voice, and is kept.
    pub min_level_db: f64,
    /// Air kept on each side of the cut, so the consonant of the word after a
    /// filler is not clipped by a window boundary.
    pub padding: f64,
}

impl Default for FillerSettings {
    fn default() -> Self {
        FillerSettings {
            min_flat: 0.36,
            max_flat_db: 2.4,
            zcr_bar: 0.15,
            gap_db: 6.0,
            gap_seconds: 0.06,
            min_level_db: -45.0,
            padding: 0.05,
        }
    }
}

impl FillerSettings {
    /// Whether these numbers are ones the detector can work with.
    pub fn is_sane(&self) -> bool {
        self.min_flat.is_finite()
            && (0.1..=5.0).contains(&self.min_flat)
            && self.max_flat_db.is_finite()
            && (0.1..=20.0).contains(&self.max_flat_db)
            && self.zcr_bar.is_finite()
            && (0.001..=0.5).contains(&self.zcr_bar)
            && self.gap_db.is_finite()
            && (0.0..=40.0).contains(&self.gap_db)
            && self.gap_seconds.is_finite()
            && (0.0..=1.0).contains(&self.gap_seconds)
            && self.min_level_db.is_finite()
            && (-90.0..=0.0).contains(&self.min_level_db)
            && self.padding.is_finite()
            && (0.0..=0.5).contains(&self.padding)
    }
}

/// One stretch the detector took, and what it measured there.
///
/// A person who says "it cut my word" can be answered with the numbers that
/// let it through: where it was, how flat, how quiet on each side, and which
/// of the two passes - the whole run, or the window inside it - took it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Finding {
    /// The stretch to cut, in the file's own seconds.
    pub span: Span,
    /// The level of the stretch in dBFS.
    pub mean_db: f64,
    /// How far its frames spread, in dB.
    pub spread_db: f64,
    /// The highest zero-crossing rate any frame in it reached.
    pub max_zcr: f64,
    /// True when the window pass took it, false when the run pass did.
    pub from_window: bool,
}

/// How many samples one window holds, and its length in seconds.
const WINDOW_SECONDS: f64 = 0.02;

/// The level of `window` in dBFS: the mean of the squares, in decibels.
fn level_db(window: &[f32]) -> f64 {
    if window.is_empty() {
        return f64::NEG_INFINITY;
    }
    let sum: f64 = window.iter().map(|s| f64::from(*s) * f64::from(*s)).sum();
    let mean = sum / window.len() as f64;
    if mean <= 0.0 {
        f64::NEG_INFINITY
    } else {
        10.0 * mean.log10()
    }
}

/// Zero crossings a sample in `window`: a held vowel turns twice a period, a
/// consonant turns far more often.
fn zero_crossings(window: &[f32]) -> f64 {
    if window.len() < 2 {
        return 0.0;
    }
    let crossings = window
        .windows(2)
        .filter(|pair| (pair[0] < 0.0) != (pair[1] < 0.0))
        .count();
    crossings as f64 / (window.len() - 1) as f64
}

/// One frame per window of `samples`.
fn frames(samples: &[f32], window: usize) -> Vec<Frame> {
    samples
        .chunks(window)
        .map(|chunk| Frame {
            level_db: level_db(chunk),
            zcr: zero_crossings(chunk),
        })
        .collect()
}

/// The dragged vowels in a file's sound, in its own seconds.
///
/// A file with no sound has no fillers: there is nothing to hear and nothing
/// to cut.
pub fn detect(path: &Path, settings: FillerSettings) -> Result<Vec<Span>, String> {
    if !settings.is_sane() {
        return Err("filler settings out of range".to_owned());
    }
    let mut reader = AudioDecoder::open(
        path,
        &AudioOptions {
            start: None,
            duration: None,
            filters: Vec::new(),
            rate: 16_000,
            channels: 1,
            format: SampleFormat::F32,
            stream: None,
        },
    )
    .map_err(|error| format!("could not read {}: {error}", path.display()))?;
    let rate = f64::from(reader.rate().max(1));
    let samples = reader
        .collect_f32()
        .map_err(|error| format!("could not read {}: {error}", path.display()))?;
    if samples.is_empty() {
        return Ok(Vec::new());
    }
    let window = ((rate * WINDOW_SECONDS).round() as usize).max(1);
    Ok(spans_of(&samples, window, rate, settings))
}

/// The dragged vowels in a file's sound with what was measured at each one.
pub fn detect_findings(path: &Path, settings: FillerSettings) -> Result<Vec<Finding>, String> {
    if !settings.is_sane() {
        return Err("filler settings out of range".to_owned());
    }
    let mut reader = AudioDecoder::open(
        path,
        &AudioOptions {
            start: None,
            duration: None,
            filters: Vec::new(),
            rate: 16_000,
            channels: 1,
            format: SampleFormat::F32,
            stream: None,
        },
    )
    .map_err(|error| format!("could not read {}: {error}", path.display()))?;
    let rate = f64::from(reader.rate().max(1));
    let samples = reader
        .collect_f32()
        .map_err(|error| format!("could not read {}: {error}", path.display()))?;
    if samples.is_empty() {
        return Ok(Vec::new());
    }
    let window = ((rate * WINDOW_SECONDS).round() as usize).max(1);
    Ok(findings_of(&samples, window, rate, settings))
}

/// The spans of `samples` that are dragged vowels, measured in windows of
/// `window` samples at `rate` samples a second.
pub fn spans_of(samples: &[f32], window: usize, rate: f64, settings: FillerSettings) -> Vec<Span> {
    findings_of(samples, window, rate, settings)
        .into_iter()
        .map(|finding| finding.span)
        .collect()
}

/// The same measurement, with what was measured at each span.
pub fn findings_of(samples: &[f32], window: usize, rate: f64, settings: FillerSettings) -> Vec<Finding> {
    if samples.is_empty() || window == 0 || rate <= 0.0 {
        return Vec::new();
    }
    let measured = frames(samples, window);
    let frame_seconds = window as f64 / rate;
    let min_frames = ((settings.min_flat / frame_seconds).round() as usize).max(1);
    let mut spans = Vec::new();
    let mut first = 0;
    while first + min_frames <= measured.len() {
        // The longest flat run that starts here. A run is flat while the
        // spread of its levels stays under the bar, so one vowel that swells
        // and settles is still one stretch and a word's rise and fall is not.
        let mut end = first;
        let (mut sum, mut sum_squares) = (0.0, 0.0);
        let mut count = 0usize;
        while end < measured.len() {
            let level = measured[end].level_db;
            // A window of digital silence has no level; it cannot be part of
            // a stretch of voice, and it ends the run.
            if !level.is_finite() {
                break;
            }
            let next_count = count + 1;
            let next_sum = sum + level;
            let next_squares = sum_squares + level * level;
            let mean = next_sum / next_count as f64;
            let variance = (next_squares / next_count as f64 - mean * mean).max(0.0);
            if variance.sqrt() > settings.max_flat_db {
                break;
            }
            sum = next_sum;
            sum_squares = next_squares;
            count = next_count;
            end += 1;
        }
        let span = if count >= min_frames {
            judge(&measured, first, end, frame_seconds, settings)
        } else {
            None
        };
        match span {
            Some(span) => {
                let run = &measured[first..end];
                spans.push(Finding {
                    span,
                    mean_db: mean_of(run),
                    spread_db: spread_of(run),
                    max_zcr: run.iter().map(|frame| frame.zcr).fold(0.0, f64::max),
                    from_window: false,
                });
                first = end;
            }
            None => first += 1,
        }
    }
    // A flat window the run rule walked past. The run stops at the first
    // frame that would spread its levels past the bar, and a window ending a
    // frame or two earlier can still be flat enough to be a held vowel - the
    // same three tests, the same gap on both sides, only measured over less.
    // Never fewer spans than before: nothing the run found is removed here.
    for finding in windows_of(&measured, frame_seconds, settings) {
        if spans.iter().any(|kept| {
            finding.span.start < kept.span.end && kept.span.start < finding.span.end
        }) {
            continue;
        }
        spans.push(finding);
    }
    spans.sort_by(|a, b| a.span.start.total_cmp(&b.span.start));
    spans
}

/// The mean level of a stretch of frames.
fn mean_of(frames: &[Frame]) -> f64 {
    frames.iter().map(|frame| frame.level_db).sum::<f64>() / frames.len().max(1) as f64
}

/// How far a stretch of frames spreads, in dB: the standard deviation of
/// their levels.
fn spread_of(frames: &[Frame]) -> f64 {
    let mean = mean_of(frames);
    (frames
        .iter()
        .map(|frame| (frame.level_db - mean) * (frame.level_db - mean))
        .sum::<f64>()
        / frames.len().max(1) as f64)
        .sqrt()
}

/// The judged window on its own: `min_flat` seconds that are flat and
/// vowel-like, standing between two gaps, as a cut. Each window is taken or
/// left whole, and the scan moves on by a window after taking one.
fn windows_of(frames: &[Frame], frame_seconds: f64, settings: FillerSettings) -> Vec<Finding> {
    let min_frames = ((settings.min_flat / frame_seconds).round() as usize).max(1);
    let mut spans: Vec<Finding> = Vec::new();
    let mut first = 0;
    while first + min_frames <= frames.len() {
        let window = &frames[first..first + min_frames];
        let mean = window.iter().map(|frame| frame.level_db).sum::<f64>() / window.len() as f64;
        let spread = (window
            .iter()
            .map(|frame| (frame.level_db - mean) * (frame.level_db - mean))
            .sum::<f64>()
            / window.len() as f64)
            .sqrt();
        let held = window.iter().all(|frame| frame.level_db.is_finite())
            && mean >= settings.min_level_db
            && spread <= settings.max_flat_db
            && window.iter().all(|frame| frame.zcr <= settings.zcr_bar)
            && stands_between_gaps(frames, first, first + min_frames, mean, frame_seconds, settings);
        if held {
            let start = first as f64 * frame_seconds + settings.padding;
            let end = (first + min_frames) as f64 * frame_seconds - settings.padding;
            if end - start >= 0.1 {
                spans.push(Finding {
                    span: Span { start, end },
                    mean_db: mean,
                    spread_db: spread,
                    max_zcr: window.iter().map(|frame| frame.zcr).fold(0.0, f64::max),
                    from_window: true,
                });
            }
            first += min_frames;
        } else {
            first += 1;
        }
    }
    spans
}

/// The stretch `frames[first..end]` as a cut, or `None` when anything about
/// it says it is a real word.
fn judge(
    frames: &[Frame],
    first: usize,
    end: usize,
    frame_seconds: f64,
    settings: FillerSettings,
) -> Option<Span> {
    let run = &frames[first..end];
    let count = run.len();
    let mean = run.iter().map(|frame| frame.level_db).sum::<f64>() / count as f64;
    // Air is flat too, and cutting it improves nothing.
    if mean < settings.min_level_db {
        return None;
    }
    // A consonant inside the stretch: this is a word held together, not a
    // filler, and it is kept whatever the rest says.
    if run.iter().any(|frame| frame.zcr > settings.zcr_bar) {
        return None;
    }
    // A filler sits between two gaps. A stretch laid straight against a word
    // has no gap on that side, and is left alone with the word it touches -
    // the whole thing stays.
    if !stands_between_gaps(frames, first, end, mean, frame_seconds, settings) {
        return None;
    }
    let start = first as f64 * frame_seconds + settings.padding;
    let finish = end as f64 * frame_seconds - settings.padding;
    if finish - start < 0.1 {
        return None;
    }
    Some(Span {
        start,
        end: finish,
    })
}

/// Whether `frames[first..end]` stands between two gaps: quieter sound on
/// each side, by `gap_db` for `gap_seconds`, and neither side the edge of the
/// file. The edge is not a gap - a word the take opens on has nothing before
/// it, and it is not a filler for that reason.
fn stands_between_gaps(
    frames: &[Frame],
    first: usize,
    end: usize,
    mean: f64,
    frame_seconds: f64,
    settings: FillerSettings,
) -> bool {
    let gap = settings_frames(settings, frame_seconds);
    if first < gap || end + gap > frames.len() {
        return false;
    }
    let quiet = mean - settings.gap_db;
    frames[first - gap..first]
        .iter()
        .all(|frame| frame.level_db < quiet)
        && frames[end..end + gap]
            .iter()
            .all(|frame| frame.level_db < quiet)
}

/// How many frames the gap on each side is measured over.
fn settings_frames(settings: FillerSettings, frame_seconds: f64) -> usize {
    ((settings.gap_seconds / frame_seconds).round() as usize).max(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f64 = 16_000.0;
    const WINDOW: usize = 320;

    fn settings() -> FillerSettings {
        FillerSettings::default()
    }

    /// `seconds` of a tone at `hz` and `amp`, or of nothing when `amp` is 0.
    fn tone(hz: f64, seconds: f64, amp: f32) -> Vec<f32> {
        let count = (RATE * seconds) as usize;
        (0..count)
            .map(|index| {
                let t = index as f64 / RATE;
                (amp as f64 * (std::f64::consts::TAU * hz * t).sin()) as f32
            })
            .collect()
    }

    /// The same tone, its level drifting by `spread` dB over the stretch: a
    /// voice that swells rather than a level nailed flat.
    fn drifting(hz: f64, seconds: f64, amp: f32, spread: f64) -> Vec<f32> {
        let count = (RATE * seconds) as usize;
        (0..count)
            .map(|index| {
                let t = index as f64 / RATE;
                let phase = t / seconds.max(1e-6);
                let gain = 10f64.powf(spread * (phase - 0.5) / 20.0);
                (f64::from(amp) * gain * (std::f64::consts::TAU * hz * t).sin()) as f32
            })
            .collect()
    }

    /// A consonant: `seconds` of a 3 kHz tone, which turns sign far more
    /// often than a held vowel does - a fricative in the crossing rate's
    /// terms, and the thing the consonant test has to see.
    fn fricative(seconds: f64, amp: f32) -> Vec<f32> {
        tone(3_000.0, seconds, amp)
    }

    fn join(parts: Vec<Vec<f32>>) -> Vec<f32> {
        parts.into_iter().flatten().collect()
    }

    #[test]
    fn a_held_vowel_between_two_gaps_is_a_filler() {
        let samples = join(vec![
            tone(180.0, 0.4, 0.3),
            tone(0.0, 0.12, 0.0),
            tone(120.0, 0.6, 0.3),
            tone(0.0, 0.12, 0.0),
            tone(180.0, 0.4, 0.3),
        ]);
        let spans = spans_of(&samples, WINDOW, RATE, settings());
        assert_eq!(spans.len(), 1, "{spans:?}");
        // The cut is the held vowel, pulled in by the padding, and it does
        // not reach the words either side of it.
        assert!(spans[0].start >= 0.5, "{spans:?}");
        assert!(spans[0].end <= 1.14, "{spans:?}");
        assert!(spans[0].duration() > 0.4, "{spans:?}");
    }

    #[test]
    fn a_filler_laid_straight_against_a_word_is_left_alone() {
        // No gap at all: the word runs into the held vowel. Cutting it would
        // cut into the word, so the whole thing stays.
        let samples = join(vec![
            tone(180.0, 0.4, 0.3),
            tone(120.0, 0.6, 0.3),
            tone(0.0, 0.12, 0.0),
            tone(180.0, 0.4, 0.3),
        ]);
        assert!(spans_of(&samples, WINDOW, RATE, settings()).is_empty());
    }

    /// Frames at a level and a crossing rate, as the measurement would have
    /// them, without a signal behind them.
    fn frames_of(parts: &[(f64, usize)]) -> Vec<Frame> {
        let mut out = Vec::new();
        for (level, count) in parts {
            out.extend(std::iter::repeat(Frame {
                level_db: *level,
                zcr: 0.02,
            })
            .take(*count));
        }
        out
    }

    #[test]
    fn a_flat_window_between_two_gaps_is_taken_whole() {
        let measured = frames_of(&[(-60.0, 4), (-12.0, 18), (-60.0, 4)]);
        let found = windows_of(&measured, 0.02, settings());
        assert_eq!(found.len(), 1, "{found:?}");
        let finding = found[0];
        assert!((finding.span.start - 0.13).abs() < 1e-6, "{finding:?}");
        assert!((finding.span.end - 0.39).abs() < 1e-6, "{finding:?}");
        // The numbers a person's complaint can be answered with.
        assert!(finding.from_window);
        assert!((finding.mean_db + 12.0).abs() < 1e-6, "{finding:?}");
        assert!(finding.spread_db < 0.01, "{finding:?}");
        assert!(finding.max_zcr < 0.1, "{finding:?}");
    }

    #[test]
    fn a_run_finding_says_it_came_from_the_run() {
        // A held vowel the run rule takes whole: the finding names that pass,
        // so a complaint about it can be traced to the rule that let it by.
        let samples = join(vec![
            tone(180.0, 0.4, 0.3),
            tone(0.0, 0.12, 0.0),
            tone(120.0, 0.6, 0.3),
            tone(0.0, 0.12, 0.0),
            tone(180.0, 0.4, 0.3),
        ]);
        let found = findings_of(&samples, WINDOW, RATE, settings());
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(!found[0].from_window, "{found:?}");
        assert!(found[0].spread_db < 1.0, "{found:?}");
    }

    #[test]
    fn a_window_with_a_consonant_inside_is_not_taken() {
        let mut measured = frames_of(&[(-60.0, 4), (-12.0, 18), (-60.0, 4)]);
        measured[12].zcr = 0.4;
        assert!(windows_of(&measured, 0.02, settings()).is_empty());
    }

    #[test]
    fn a_window_laid_straight_against_a_word_is_not_taken() {
        // The flat stretch runs on at the same level on its right: there is
        // no gap there, so no window inside it is taken.
        let measured = frames_of(&[(-60.0, 4), (-12.0, 40), (-60.0, 4)]);
        assert!(windows_of(&measured, 0.02, settings()).is_empty());
    }

    #[test]
    fn a_stretch_the_run_finds_is_not_cut_twice() {
        // The run rule takes the whole 0.5 s stretch; the window rule must
        // not add a second, overlapping cut inside it.
        let samples = join(vec![
            tone(180.0, 0.4, 0.3),
            tone(0.0, 0.12, 0.0),
            tone(120.0, 0.5, 0.3),
            tone(0.0, 0.12, 0.0),
            tone(180.0, 0.4, 0.3),
        ]);
        assert_eq!(spans_of(&samples, WINDOW, RATE, settings()).len(), 1);
    }

    #[test]
    fn a_word_the_take_opens_on_is_not_a_filler() {
        // A flat stretch at the very start has nothing before it, and the
        // edge of a file is not a gap: the take opens on a word and it stays.
        let samples = join(vec![tone(120.0, 0.6, 0.3), tone(0.0, 0.12, 0.0), tone(180.0, 0.4, 0.3)]);
        assert!(spans_of(&samples, WINDOW, RATE, settings()).is_empty());
    }

    #[test]
    fn a_consonant_inside_the_stretch_keeps_it() {
        // A flat level with a consonant in the middle is a word, however flat
        // its level looks: the crossing rate is the thing that says so.
        let samples = join(vec![
            tone(180.0, 0.4, 0.3),
            tone(0.0, 0.12, 0.0),
            tone(120.0, 0.25, 0.3),
            fricative(0.06, 0.3),
            tone(120.0, 0.25, 0.3),
            tone(0.0, 0.12, 0.0),
            tone(180.0, 0.4, 0.3),
        ]);
        assert!(spans_of(&samples, WINDOW, RATE, settings()).is_empty());
    }

    #[test]
    fn air_that_never_rises_above_its_surroundings_is_kept() {
        // A steady hum is as flat as a vowel; it is not a voice, and the gap
        // test would not pass it either, but the level says so first.
        let samples = join(vec![
            tone(180.0, 0.4, 0.3),
            tone(0.0, 0.12, 0.0),
            tone(50.0, 0.6, 0.001),
            tone(0.0, 0.12, 0.0),
            tone(180.0, 0.4, 0.3),
        ]);
        assert!(spans_of(&samples, WINDOW, RATE, settings()).is_empty());
    }

    #[test]
    fn a_level_that_moves_is_not_flat_enough() {
        // 12 dB of drift across the stretch is a voice moving, not a vowel
        // held, and a word whose level moves that much is kept.
        let samples = join(vec![
            tone(180.0, 0.4, 0.3),
            tone(0.0, 0.12, 0.0),
            drifting(120.0, 0.6, 0.3, 12.0),
            tone(0.0, 0.12, 0.0),
            tone(180.0, 0.4, 0.3),
        ]);
        assert!(spans_of(&samples, WINDOW, RATE, settings()).is_empty());
    }

    #[test]
    fn a_stretch_shorter_than_the_minimum_is_not_a_filler() {
        let samples = join(vec![
            tone(180.0, 0.4, 0.3),
            tone(0.0, 0.12, 0.0),
            tone(120.0, 0.25, 0.3),
            tone(0.0, 0.12, 0.0),
            tone(180.0, 0.4, 0.3),
        ]);
        assert!(spans_of(&samples, WINDOW, RATE, settings()).is_empty());
    }

    #[test]
    fn a_file_with_no_sound_has_no_fillers() {
        assert!(spans_of(&[], WINDOW, RATE, settings()).is_empty());
        assert!(spans_of(&tone(0.0, 2.0, 0.0), WINDOW, RATE, settings()).is_empty());
    }

    #[test]
    fn settings_outside_the_range_are_refused() {
        assert!(!FillerSettings { min_flat: 0.0, ..settings() }.is_sane());
        assert!(!FillerSettings { max_flat_db: 0.0, ..settings() }.is_sane());
        assert!(!FillerSettings { zcr_bar: 2.0, ..settings() }.is_sane());
        assert!(!FillerSettings { padding: 2.0, ..settings() }.is_sane());
        assert!(settings().is_sane());
    }
}
