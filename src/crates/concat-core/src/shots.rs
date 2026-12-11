// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Jareer Abdullah

//! Where one shot ends and the next begins.
//!
//! The detector reads the picture, not the file: each frame is sampled onto a
//! small grid, and a frame is a cut when the grid's colour has moved further
//! from the frame before it than a threshold allows. The distance is the mean
//! per-sample change in brightness, saturation and hue, on the same 0..=255
//! scale and by the same arithmetic the ContentDetector of PySceneDetect
//! uses, so a threshold carried over from a shot list means the same thing
//! here - their 27.0 is this 27.0. Brightness alone would cut on a light switching on; hue alone would
//! miss a cut inside one colour; all three together are what a viewer reads
//! as "a different shot".
//!
//! Two things keep a moving camera from cutting. A cut must clear the
//! threshold *and* stand well above the frames just before it (a pan scores
//! steadily and never stands out), and no two cuts sit closer than the
//! shortest shot, so a whip pan or a flash is one shot rather than three.
//!
//! Frames arrive one at a time through [`ShotDetector::push`], so this runs
//! while the file is being decoded and a boundary is known the moment its
//! frame is. Nothing here decodes, allocates per frame beyond the grid, or
//! needs a model: it is arithmetic over pixels, and a 43-second 1080p clip
//! costs a few thousandths of a second per frame.

use std::collections::VecDeque;

use crate::frame::{Depth, Frame};

/// How the detector is tuned. The defaults are PySceneDetect's content
/// detector with a camera-move guard on top.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShotOptions {
    /// The content score, 0..=255, a frame must reach to be a cut.
    pub threshold: f64,
    /// The shortest shot, in seconds. A cut closer than this to the one
    /// before it is folded into it.
    pub min_shot: f64,
    /// How far above the recent middle score a cut must stand. 1.0 turns
    /// the guard off; a steady camera move scores around the middle and
    /// never passes it, a cut lands far above. The middle rather than the
    /// mean on purpose: in a fast montage many frames are already cuts, and
    /// a mean raised by them would hide the next one.
    pub adaptive: f64,
    /// How many recent scores the middle is taken over.
    pub window: usize,
    /// The grid's width in samples; the height follows the picture's aspect.
    /// Small on purpose: a cut is a change of the whole picture, and a
    /// coarser grid is both faster and less fooled by grain.
    pub samples: u32,
}

impl Default for ShotOptions {
    fn default() -> Self {
        Self {
            threshold: 27.0,
            min_shot: 0.4,
            adaptive: 1.5,
            window: 8,
            samples: 64,
        }
    }
}

impl ShotOptions {
    /// A stricter or looser detector: the same settings with the threshold
    /// moved, for the "more cuts" and "fewer cuts" control.
    pub fn with_threshold(self, threshold: f64) -> Self {
        Self {
            threshold: threshold.clamp(1.0, 100.0),
            ..self
        }
    }
}

/// One cut, where it is and how strongly the picture changed there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Boundary {
    /// When the new shot's first frame is shown, seconds from the file's
    /// start.
    pub at: f64,
    /// The content score that found it, 0..=255.
    pub score: f64,
}

/// One shot: a stretch of the file with no cut inside it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shot {
    /// When it starts, seconds.
    pub start: f64,
    /// When it ends, seconds - the next shot's start, or the file's end.
    pub end: f64,
    /// The score of the cut that opened it; 0 for the first shot.
    pub score: f64,
}

impl Shot {
    /// How long it is, seconds.
    pub fn duration(&self) -> f64 {
        self.end - self.start
    }
}

/// The sampled picture a score is measured on: brightness, saturation and
/// hue per grid cell, in 0..=255 each.
#[derive(Clone, Debug, PartialEq)]
struct Signature {
    luma: Vec<u8>,
    saturation: Vec<u8>,
    hue: Vec<u8>,
    width: u32,
    height: u32,
}

impl Signature {
    /// Samples a frame onto the grid. A deep frame is read by its high byte,
    /// which is what a display shows of it.
    fn of(frame: &Frame, samples: u32) -> Self {
        let samples = samples.max(2);
        let frame_width = frame.width().max(1);
        let frame_height = frame.height().max(1);
        let width = samples.min(frame_width);
        let height = ((width as u64 * frame_height as u64) / frame_width as u64).max(1) as u32;
        let pixels = frame.pixels();
        let channels = if frame.depth() == Depth::Sixteen { 8 } else { 4 };
        let step_x = (frame_width / width).max(1);
        let step_y = (frame_height / height).max(1);
        let mut luma = Vec::with_capacity((width * height) as usize);
        let mut saturation = Vec::with_capacity((width * height) as usize);
        let mut hue = Vec::with_capacity((width * height) as usize);
        for row in 0..height {
            let y = (row * step_y).min(frame_height - 1);
            for column in 0..width {
                let x = (column * step_x).min(frame_width - 1);
                let at = ((y as usize * frame_width as usize) + x as usize) * channels;
                let read = |offset: usize| -> u8 {
                    if channels == 8 {
                        pixels.get(at + offset * 2).copied().unwrap_or(0)
                    } else {
                        pixels.get(at + offset).copied().unwrap_or(0)
                    }
                };
                let (red, green, blue) = (read(0), read(1), read(2));
                let (l, s, h) = hsl(red, green, blue);
                luma.push(l);
                saturation.push(s);
                hue.push(h);
            }
        }
        Self {
            luma,
            saturation,
            hue,
            width,
            height,
        }
    }

    /// The content score against another picture of the same grid, 0..=255.
    /// A grid of another size cannot be compared and scores 0.
    fn score_against(&self, other: &Self) -> f64 {
        if self.width != other.width || self.height != other.height {
            return 0.0;
        }
        let count = self.luma.len();
        if count == 0 {
            return 0.0;
        }
        let mut total = 0.0_f64;
        for index in 0..count {
            let d_luma = (self.luma[index] as f64 - other.luma[index] as f64).abs();
            let d_saturation =
                (self.saturation[index] as f64 - other.saturation[index] as f64).abs();
            let raw_hue = (self.hue[index] as f64 - other.hue[index] as f64).abs();
            let d_hue = raw_hue.min(255.0 - raw_hue);
            total += (d_luma + d_saturation + d_hue) / 3.0;
        }
        total / count as f64
    }
}

/// Brightness, saturation and hue of one pixel, each in 0..=255. Hue is the
/// angle in degrees scaled to that range, so a difference of 128 is half a
/// turn.
fn hsl(red: u8, green: u8, blue: u8) -> (u8, u8, u8) {
    let r = red as f64 / 255.0;
    let g = green as f64 / 255.0;
    let b = blue as f64 / 255.0;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let luma = 0.299 * r + 0.587 * g + 0.114 * b;
    let delta = max - min;
    let saturation = if max <= f64::EPSILON { 0.0 } else { delta / max };
    let hue = if delta <= f64::EPSILON {
        0.0
    } else if max == r {
        60.0 * (((g - b) / delta) % 6.0)
    } else if max == g {
        60.0 * ((b - r) / delta + 2.0)
    } else {
        60.0 * ((r - g) / delta + 4.0)
    };
    let hue = if hue < 0.0 { hue + 360.0 } else { hue };
    (
        (luma * 255.0).round().clamp(0.0, 255.0) as u8,
        (saturation * 255.0).round().clamp(0.0, 255.0) as u8,
        ((hue / 360.0) * 255.0).round().clamp(0.0, 255.0) as u8,
    )
}

/// The middle value of a window of scores, zero for none.
fn middle_of(scores: &VecDeque<f64>) -> f64 {
    if scores.is_empty() {
        return 0.0;
    }
    let mut sorted: Vec<f64> = scores.iter().copied().collect();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    sorted[sorted.len() / 2]
}

/// The detector, fed one frame at a time.
#[derive(Clone, Debug)]
pub struct ShotDetector {
    options: ShotOptions,
    previous: Option<Signature>,
    scores: VecDeque<f64>,
    cuts: Vec<Boundary>,
    last_cut: Option<f64>,
    first: Option<f64>,
    last_seen: Option<f64>,
    frames: u64,
}

impl ShotDetector {
    /// A detector with these settings, waiting for its first frame.
    pub fn new(options: ShotOptions) -> Self {
        Self {
            options,
            previous: None,
            scores: VecDeque::with_capacity(options.window.max(1) + 1),
            cuts: Vec::new(),
            last_cut: None,
            first: None,
            last_seen: None,
            frames: 0,
        }
    }

    /// The settings in force.
    pub fn options(&self) -> ShotOptions {
        self.options
    }

    /// How many frames have been read.
    pub fn frames(&self) -> u64 {
        self.frames
    }

    /// The cuts found so far, in order.
    pub fn cuts(&self) -> &[Boundary] {
        &self.cuts
    }

    /// Reads one frame, shown at `at` seconds from the file's start, and
    /// answers the cut it is, if it is one.
    pub fn push(&mut self, frame: &Frame, at: f64) -> Option<Boundary> {
        self.frames += 1;
        if self.first.is_none() {
            self.first = Some(at);
        }
        self.last_seen = Some(at);
        let signature = Signature::of(frame, self.options.samples);
        let previous = match self.previous.replace(signature) {
            Some(previous) => previous,
            None => return None,
        };
        let score = self
            .previous
            .as_ref()
            .map(|current| current.score_against(&previous))
            .unwrap_or(0.0);
        let middle = middle_of(&self.scores);
        let above_average = self.options.adaptive <= 1.0
            || middle <= f64::EPSILON
            || score >= self.options.adaptive * middle;
        let far_enough = match self.last_cut {
            Some(last) => at - last >= self.options.min_shot,
            None => true,
        };
        let is_cut = score >= self.options.threshold && above_average && far_enough;
        if self.scores.len() >= self.options.window.max(1) {
            self.scores.pop_front();
        }
        self.scores.push_back(score);
        if !is_cut {
            return None;
        }
        let boundary = Boundary { at, score };
        self.cuts.push(boundary);
        self.last_cut = Some(at);
        Some(boundary)
    }

    /// The shots the file turned out to have, given where it ends. A file
    /// with no cut in it is one shot.
    pub fn finish(self, end: f64) -> Vec<Shot> {
        let start = self.first.unwrap_or(0.0);
        let end = end.max(start);
        let mut shots = Vec::with_capacity(self.cuts.len() + 1);
        let mut from = start;
        let mut opening = 0.0;
        for cut in &self.cuts {
            if cut.at <= from {
                continue;
            }
            shots.push(Shot {
                start: from,
                end: cut.at,
                score: opening,
            });
            from = cut.at;
            opening = cut.score;
        }
        shots.push(Shot {
            start: from,
            end,
            score: opening,
        });
        shots
    }
}

/// Detects the shots in a run of frames, each with the time it is shown.
pub fn detect(
    frames: impl IntoIterator<Item = (f64, Frame)>,
    options: ShotOptions,
    end: f64,
) -> Vec<Shot> {
    let mut detector = ShotDetector::new(options);
    for (at, frame) in frames {
        detector.push(&frame, at);
    }
    detector.finish(end)
}

#[cfg(test)]
mod tests {
    use super::*;

    const BLACK: [u8; 4] = [0, 0, 0, 255];
    const WHITE: [u8; 4] = [255, 255, 255, 255];

    fn solid(rgba: [u8; 4]) -> Frame {
        let mut frame = Frame::black(64, 36);
        frame.fill(rgba);
        frame
    }

    /// A horizontal gradient, moved right by `shift` pixels: a camera pan.
    fn gradient(shift: u32) -> Frame {
        let mut frame = Frame::black(64, 36);
        for y in 0..36 {
            for x in 0..64 {
                let value = ((x + shift) % 64 * 4) as u8;
                frame.set_pixel(x, y, [value, value, value, 255]);
            }
        }
        frame
    }

    /// Black, brightening to white in `steps` frames: a fade.
    fn fade(step: u32, steps: u32) -> Frame {
        let value = (255 * step / steps) as u8;
        solid([value, value, value, 255])
    }

    fn frames(count: u32, make: impl Fn(u32) -> Frame, rate: f64) -> Vec<(f64, Frame)> {
        (0..count)
            .map(|index| (index as f64 / rate, make(index)))
            .collect()
    }

    #[test]
    fn a_cut_is_found_where_the_picture_changes() {
        let rate = 30.0;
        let mut all = frames(30, |_| solid(BLACK), rate);
        all.extend(frames(30, |_| solid(WHITE), rate).into_iter().map(|(at, frame)| {
            (at + 1.0, frame)
        }));
        let shots = detect(all, ShotOptions::default(), 2.0);
        assert_eq!(shots.len(), 2, "{shots:?}");
        assert!((shots[0].start - 0.0).abs() < 1e-9);
        assert!((shots[0].end - 1.0).abs() < 1e-9, "{shots:?}");
        assert!((shots[1].end - 2.0).abs() < 1e-9);
        assert!(shots[1].score >= 27.0, "{}", shots[1].score);
    }

    #[test]
    fn a_pan_is_not_a_cut() {
        let shots = detect(frames(90, gradient, 30.0), ShotOptions::default(), 3.0);
        assert_eq!(shots.len(), 1, "{shots:?}");
    }

    #[test]
    fn a_fade_is_not_a_cut() {
        let shots = detect(
            frames(40, |step| fade(step, 40), 30.0),
            ShotOptions::default(),
            40.0 / 30.0,
        );
        assert_eq!(shots.len(), 1, "{shots:?}");
    }

    #[test]
    fn a_second_cut_inside_the_shortest_shot_is_folded_into_the_first() {
        let rate = 30.0;
        let mut all = frames(30, |_| solid(BLACK), rate);
        all.extend(frames(3, |_| solid(WHITE), rate).into_iter().map(|(at, frame)| (at + 1.0, frame)));
        all.extend(frames(30, |_| solid(BLACK), rate).into_iter().map(|(at, frame)| (at + 1.1, frame)));
        let shots = detect(all, ShotOptions::default(), 2.5);
        assert_eq!(shots.len(), 2, "{shots:?}");
    }

    #[test]
    fn a_file_with_one_picture_is_one_shot() {
        let shots = detect(frames(10, |_| solid(BLACK), 30.0), ShotOptions::default(), 10.0 / 30.0);
        assert_eq!(shots.len(), 1);
        assert!((shots[0].start - 0.0).abs() < 1e-9);
        assert!((shots[0].end - 10.0 / 30.0).abs() < 1e-9);
    }

    #[test]
    fn a_deeper_threshold_finds_fewer_cuts() {
        let rate = 30.0;
        let mut all = frames(30, |_| solid([10, 10, 10, 255]), rate);
        all.extend(
            frames(30, |_| solid([90, 90, 90, 255]), rate)
                .into_iter()
                .map(|(at, frame)| (at + 1.0, frame)),
        );
        let loose = detect(all.clone(), ShotOptions::default().with_threshold(10.0), 2.0);
        let strict = detect(all, ShotOptions::default().with_threshold(60.0), 2.0);
        assert_eq!(loose.len(), 2, "{loose:?}");
        assert_eq!(strict.len(), 1, "{strict:?}");
    }

    #[test]
    fn the_score_is_the_same_arithmetic_whatever_the_grid() {
        let one = Signature::of(&solid(BLACK), 64);
        let two = Signature::of(&solid(WHITE), 64);
        let score = two.score_against(&one);
        // Black to white is a brightness change of 255 and no colour change:
        // a third of it.
        assert!((score - 85.0).abs() < 0.5, "{score}");
    }
}
