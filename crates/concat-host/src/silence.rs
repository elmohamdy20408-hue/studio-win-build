// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Jareer Abdullah and Concat contributors

//! Where a take goes quiet.
//!
//! Reads a file's sound through the same decoder the waveform and the
//! transcriber use, measures it in short windows, and reports the stretches
//! that stay under a threshold for longer than a caller cares about. The
//! editor cuts those out of a talking-head take; nothing here touches a
//! project.
//!
//! A window is 20 ms, which is short enough that a word's first consonant is
//! never swallowed by the silence before it, and long enough that a single
//! quiet sample between two loud ones does not read as a pause.

use std::path::Path;

use concat_media::samples::{AudioDecoder, AudioOptions, SampleFormat};

/// A stretch of the file, in the file's own seconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Span {
    /// Where it starts.
    pub start: f64,
    /// Where it ends.
    pub end: f64,
}

impl Span {
    /// How long it is.
    pub fn duration(&self) -> f64 {
        (self.end - self.start).max(0.0)
    }
}

/// What counts as silence.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SilenceSettings {
    /// Below this level, in dBFS, the sound is silence. -35 is a room with a
    /// microphone in it; a hissy take needs -30, a quiet studio -45.
    pub threshold_db: f64,
    /// A stretch shorter than this is a breath, not a pause, and is kept.
    pub min_silence: f64,
    /// Air kept on each side of a cut, so the word before a pause and the
    /// word after it are not clipped by a window boundary.
    pub padding: f64,
}

impl Default for SilenceSettings {
    fn default() -> Self {
        SilenceSettings {
            threshold_db: -35.0,
            min_silence: 0.5,
            padding: 0.1,
        }
    }
}

impl SilenceSettings {
    /// Whether these numbers are ones the detector can work with.
    pub fn is_sane(&self) -> bool {
        self.threshold_db.is_finite()
            && (-90.0..=0.0).contains(&self.threshold_db)
            && self.min_silence.is_finite()
            && (0.05..=10.0).contains(&self.min_silence)
            && self.padding.is_finite()
            && (0.0..=1.0).contains(&self.padding)
    }

    /// The same settings with a longer minimum, for a caller that asks for
    /// more than a whisper of air between sentences.
    pub fn with_min_silence(mut self, seconds: f64) -> Self {
        self.min_silence = seconds;
        self
    }
}

/// How many samples one window holds, and its length in seconds.
const WINDOW_SECONDS: f64 = 0.02;

/// The level of `window` in dBFS: the mean of the squares, in decibels.
/// Silence (every sample zero) is negative infinity, which compares as
/// below any threshold.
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

/// The silent spans of a file's sound, in its own seconds.
///
/// A file with no sound has no silences: there is nothing to cut, and saying
/// "the whole file is silent" would cut all of it.
pub fn detect(path: &Path, settings: SilenceSettings) -> Result<Vec<Span>, String> {
    if !settings.is_sane() {
        return Err("silence settings out of range".to_owned());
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
    let spans = spans_of(&samples, window, rate, settings);
    Ok(spans)
}

/// The spans of `samples` that stay under the threshold, measured in windows
/// of `window` samples at `rate` samples a second.
pub fn spans_of(samples: &[f32], window: usize, rate: f64, settings: SilenceSettings) -> Vec<Span> {
    if samples.is_empty() || window == 0 || rate <= 0.0 {
        return Vec::new();
    }
    let mut spans = Vec::new();
    let mut run: Option<Span> = None;
    for (index, chunk) in samples.chunks(window).enumerate() {
        let start = index as f64 * window as f64 / rate;
        let end = start + chunk.len() as f64 / rate;
        let quiet = level_db(chunk) < settings.threshold_db;
        match (&mut run, quiet) {
            (None, true) => run = Some(Span { start, end }),
            (Some(span), true) => span.end = end,
            (Some(span), false) => {
                let done = *span;
                run = None;
                if let Some(kept) = tighten(done, settings) {
                    spans.push(kept);
                }
            }
            (None, false) => {}
        }
    }
    if let Some(span) = run {
        if let Some(kept) = tighten(span, settings) {
            spans.push(kept);
        }
    }
    spans
}

/// A run as a cut: long enough to be a pause, and pulled in by the padding on
/// each side. None when what is left is too short to be worth a cut.
fn tighten(span: Span, settings: SilenceSettings) -> Option<Span> {
    if span.duration() < settings.min_silence {
        return None;
    }
    let start = span.start + settings.padding;
    let end = span.end - settings.padding;
    if end - start < 0.05 {
        return None;
    }
    Some(Span { start, end })
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f64 = 1000.0;

    /// `loud` seconds of a tone, then `quiet` seconds of nothing, repeated.
    fn take(parts: &[(bool, f64)]) -> Vec<f32> {
        let mut out = Vec::new();
        for (loud, seconds) in parts {
            let count = (RATE * seconds) as usize;
            out.extend(std::iter::repeat(if *loud { 0.5f32 } else { 0.0 }).take(count));
        }
        out
    }

    fn settings() -> SilenceSettings {
        SilenceSettings { threshold_db: -35.0, min_silence: 0.5, padding: 0.1 }
    }

    #[test]
    fn a_long_pause_is_found_and_pulled_in_by_the_padding() {
        let samples = take(&[(true, 1.0), (false, 2.0), (true, 1.0)]);
        let spans = spans_of(&samples, 20, RATE, settings());
        assert_eq!(spans.len(), 1);
        assert!((spans[0].start - 1.1).abs() < 1e-6, "{:?}", spans[0]);
        assert!((spans[0].end - 2.9).abs() < 1e-6, "{:?}", spans[0]);
    }

    #[test]
    fn a_breath_shorter_than_the_minimum_is_kept() {
        let samples = take(&[(true, 1.0), (false, 0.3), (true, 1.0)]);
        assert!(spans_of(&samples, 20, RATE, settings()).is_empty());
    }

    #[test]
    fn a_quiet_take_is_cut_by_its_threshold_not_its_length() {
        // 0.02 of level, about -34 dBFS: above -35, so not silence.
        let mut samples = take(&[(true, 1.0)]);
        samples.extend(std::iter::repeat(0.02f32).take((RATE * 2.0) as usize));
        samples.extend(take(&[(true, 1.0)]));
        assert!(spans_of(&samples, 20, RATE, settings()).is_empty());
        let louder = SilenceSettings { threshold_db: -20.0, ..settings() };
        assert_eq!(spans_of(&samples, 20, RATE, louder).len(), 1);
    }

    #[test]
    fn a_file_with_no_sound_has_no_spans_and_silence_at_the_edges_is_found() {
        assert!(spans_of(&[], 20, RATE, settings()).is_empty());
        let samples = take(&[(false, 1.0), (true, 1.0), (false, 1.0)]);
        let spans = spans_of(&samples, 20, RATE, settings());
        assert_eq!(spans.len(), 2);
        assert!((spans[0].start - 0.1).abs() < 1e-6);
        assert!((spans[1].end - 2.9).abs() < 1e-6);
    }

    #[test]
    fn settings_outside_the_range_are_refused() {
        assert!(SilenceSettings { threshold_db: 3.0, ..settings() }.is_sane() == false);
        assert!(SilenceSettings { min_silence: 0.0, ..settings() }.is_sane() == false);
        assert!(SilenceSettings { padding: 2.0, ..settings() }.is_sane() == false);
        assert!(settings().is_sane());
    }
}
