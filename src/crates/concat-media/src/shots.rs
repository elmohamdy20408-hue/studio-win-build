// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Jareer Abdullah

//! Finding the shots in a file.
//!
//! One pass over the picture, on a small grid, through
//! [`concat_core::shots`]: the detector there is pure arithmetic over frames,
//! and this is the half that has a decoder. Every frame is read at the file's
//! own rate - a cut lasts one frame, and a detector that skipped frames would
//! report the skipped ones as a shot - scaled to a grid wide enough to see a
//! change of scene and far too narrow to be slowed by 4K.
//!
//! What comes back is a shot list in the file's own clock. Nothing is cut
//! here: the caller decides whether to mark the shots, split clips at them, or
//! show them and let the user choose. A file with no cut in it is one shot.

use std::path::Path;

use concat_core::shots::{Boundary, Shot, ShotDetector, ShotOptions};
use concat_core::time::Rational;

use crate::decode::{DecodeOptions, Decoder, FrameSource};
use crate::probe::probe;

/// How wide the picture is sampled. A cut is a change of the whole frame, so
/// 160 across is plenty, and the score is taken on the same grid whatever the
/// source's size - which is what lets one threshold mean the same thing on a
/// phone clip and a 4K master.
const GRID: u32 = 160;

/// What one run found.
#[derive(Clone, Debug)]
pub struct Report {
    /// The shots, in order, covering the file end to end.
    pub shots: Vec<Shot>,
    /// The cuts that opened them, without the first shot's.
    pub cuts: Vec<Boundary>,
    /// How many frames were read.
    pub frames: u64,
    /// The file's length, seconds, as its container states it.
    pub seconds: f64,
    /// The settings the run used.
    pub options: ShotOptions,
}

impl Report {
    /// The cut times alone, in seconds.
    pub fn cut_times(&self) -> Vec<f64> {
        self.cuts.iter().map(|cut| cut.at).collect()
    }
}

/// Reads `path` and reports its shots. `progress` is told how far along the
/// read is, 0 to 1; `cancelled` is asked between frames, and a run that is
/// cancelled returns an error rather than a partial shot list.
pub fn detect(
    path: impl AsRef<Path>,
    options: ShotOptions,
    mut progress: impl FnMut(f32),
    cancelled: &dyn Fn() -> bool,
) -> Result<Report, String> {
    let path = path.as_ref();
    let info = probe(path).map_err(|error| error.to_string())?;
    let video = info
        .video
        .as_ref()
        .ok_or_else(|| format!("{} has no picture to read", path.display()))?;
    let (width, height) = (video.width.max(1), video.height.max(1));
    let grid_height = ((GRID as u64 * height as u64) / width as u64).max(2) as u32;
    let seconds = info
        .duration
        .map(|duration| duration.as_f64())
        .unwrap_or(0.0)
        .max(0.0);
    let fps = video.frame_rate.fps().as_f64().max(1.0);
    let decode = DecodeOptions::default().scaled_to(GRID, grid_height);
    let mut decoder = Decoder::open(path, &decode).map_err(|error| error.to_string())?;
    let mut detector = ShotDetector::new(options);
    let mut frames = 0_u64;
    let mut last_at = 0.0_f64;
    loop {
        if cancelled() {
            return Err("shot detection cancelled".to_owned());
        }
        let Some(frame) = decoder.next_frame().map_err(|error| error.to_string())? else {
            break;
        };
        // The frame's own presentation time when the container states one;
        // otherwise the count at the stream's rate, which is what a file
        // without timestamps means.
        let at = decoder
            .position()
            .map(|position: Rational| position.as_f64())
            .unwrap_or(frames as f64 / fps);
        last_at = at;
        detector.push(&frame, at);
        frames += 1;
        if seconds > 0.0 {
            progress((at / seconds).clamp(0.0, 1.0) as f32);
        }
    }
    // The container's stated length, or - when it states none - the end of the
    // last frame read.
    let end = if seconds > 0.0 {
        seconds
    } else {
        last_at + 1.0 / fps
    };
    let cuts = detector.cuts().to_vec();
    let shots = detector.finish(end);
    progress(1.0);
    Ok(Report {
        shots,
        cuts,
        frames,
        seconds: end,
        options,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_report_with_no_cuts_is_one_shot() {
        let report = Report {
            shots: vec![Shot {
                start: 0.0,
                end: 4.0,
                score: 0.0,
            }],
            cuts: Vec::new(),
            frames: 120,
            seconds: 4.0,
            options: ShotOptions::default(),
        };
        assert!(report.cut_times().is_empty());
        assert_eq!(report.shots.len(), 1);
    }

    /// Reads a real clip when one is named, so the decode half can be proved
    /// on a machine with FFmpeg and footage:
    /// `CONCAT_SHOTS_CLIP=../clip.mp4 cargo test -p concat-media shots -- --nocapture`.
    #[test]
    fn a_real_clip_reports_its_shots() {
        let Ok(path) = std::env::var("CONCAT_SHOTS_CLIP") else {
            return;
        };
        let report =
            detect(&path, ShotOptions::default(), |_| {}, &|| false).expect("read the clip");
        eprintln!(
            "shots {} frames {} seconds {:.3} cuts {:?}",
            report.shots.len(),
            report.frames,
            report.seconds,
            report.cut_times()
        );
        assert!(report.frames > 0, "no frame was read");
        assert!(!report.shots.is_empty(), "a file is always at least one shot");
        let covered: f64 = report.shots.iter().map(|shot| shot.duration()).sum();
        assert!(
            (covered - report.seconds).abs() < 0.1,
            "the shots do not cover the file: {covered} of {}",
            report.seconds
        );
    }
}
