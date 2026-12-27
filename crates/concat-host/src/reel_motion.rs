//! How much a window of a film moves, as the reel's pacing needs it: the
//! mean absolute difference between consecutive luma frames, in the
//! 0..=255 a pixel carries.
//!
//! The window is decoded small - 160 by 90 - because the question is
//! whether the picture moves at all, not what it looks like. The same
//! measurement answers two questions: how long a reel window may run (see
//! `concat_project::reel`), and how often a reference clip cuts (see
//! [`cuts_between`]).

use concat_core::frame::Frame;
use concat_core::time::Rational;
use concat_media::{DecodeOptions, Decoder, FrameSource};

/// The width every window is measured at.
pub const SAMPLE_WIDTH: u32 = 160;

/// The height every window is measured at.
pub const SAMPLE_HEIGHT: u32 = 90;

/// A picture that changes by more than this between two sampled frames is
/// a cut rather than motion: a cut moves the whole frame at once.
pub const CUT: f64 = 24.0;

fn open(path: &str, start: f64) -> Result<Decoder, String> {
    let mut options = DecodeOptions::default().scaled_to(SAMPLE_WIDTH, SAMPLE_HEIGHT);
    if start > 0.0 {
        options = options.starting_at(Rational::approximate(start).unwrap_or(Rational::ZERO));
    }
    Decoder::open(path, &options).map_err(|error| error.to_string())
}

/// One frame's luma, a byte a pixel, from the RGBA the decoder hands over.
fn luma(frame: &Frame) -> Vec<u8> {
    frame
        .pixels()
        .chunks_exact(4)
        .map(|pixel| {
            // Rec. 601 weights in integers: the same ordering as a float
            // sum, without a float per pixel.
            ((u16::from(pixel[0]) * 54 + u16::from(pixel[1]) * 183 + u16::from(pixel[2]) * 19) >> 8)
                as u8
        })
        .collect()
}

/// The mean absolute luma difference between consecutive frames of
/// `seconds` from `start`: 0 for a locked-off picture, tens for a busy one.
pub fn window_motion(path: &str, start: f64, seconds: f64) -> Result<f64, String> {
    if !start.is_finite() || start < 0.0 || !seconds.is_finite() || seconds <= 0.0 {
        return Err("reel: the window is not a time".to_owned());
    }
    let until = start + seconds;
    let mut decoder = open(path, start)?;
    let mut previous: Option<Vec<u8>> = None;
    let (mut total, mut pairs) = (0.0_f64, 0_u32);
    loop {
        let Some(frame) = decoder.next_frame().map_err(|error| error.to_string())? else {
            break;
        };
        let at = decoder.position().map(|position| position.as_f64()).unwrap_or(start);
        if at > until {
            break;
        }
        let now = luma(&frame);
        if let Some(before) = &previous {
            let difference: f64 = before
                .iter()
                .zip(&now)
                .map(|(a, b)| f64::from(a.abs_diff(*b)))
                .sum();
            total += difference / now.len().max(1) as f64;
            pairs += 1;
        }
        previous = Some(now);
    }
    if pairs == 0 {
        return Ok(0.0);
    }
    Ok(total / f64::from(pairs))
}

/// Where a film cuts, and how often: the instants at which the picture
/// changes by more than [`CUT`], and that count over the film's length.
///
/// This is the same measurement as [`window_motion`], read the other way:
/// a window asks how much its picture moves, a reference asks how many
/// times it changes.
pub fn cuts_between(path: &str, start: f64, seconds: f64) -> Result<(Vec<f64>, f64), String> {
    if !start.is_finite() || start < 0.0 || !seconds.is_finite() || seconds <= 0.0 {
        return Err("reel: the stretch is not a time".to_owned());
    }
    let until = start + seconds;
    let mut decoder = open(path, start)?;
    let mut previous: Option<Vec<u8>> = None;
    let mut cuts = Vec::new();
    loop {
        let Some(frame) = decoder.next_frame().map_err(|error| error.to_string())? else {
            break;
        };
        let at = decoder.position().map(|position| position.as_f64()).unwrap_or(start);
        if at > until {
            break;
        }
        let now = luma(&frame);
        if let Some(before) = &previous {
            let difference: f64 = before
                .iter()
                .zip(&now)
                .map(|(a, b)| f64::from(a.abs_diff(*b)))
                .sum();
            let change = difference / now.len().max(1) as f64;
            if change > CUT {
                cuts.push(at);
            }
        }
        previous = Some(now);
    }
    let per_second = cuts.len() as f64 / seconds;
    Ok((cuts, per_second))
}
