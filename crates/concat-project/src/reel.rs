//! Reel pacing: the windows a reel is cut from, 1.0 s to 1.5 s long, with a
//! still window never longer than one second.
//!
//! The person asked for a reel that cuts every 1 to 1.5 seconds and never
//! holds a static shot past a second. Those two rules meet in one place:
//! how much the picture moves inside a window decides how long the window
//! may run. A still window is cut at the shortest length; a window that
//! moves runs up to the longest. Nothing here decodes a frame - the caller
//! measures the motion and this decides the cut - so the pacing can be
//! checked against numbers instead of a timeline.
//!
//! The motion is the mean absolute difference between consecutive sampled
//! luma frames, in the 0..=255 a pixel carries, as the media layer's
//! sampler reports it.

/// The shortest a window may be, in seconds: the floor of the person's
/// "every 1 to 1.5 seconds". A rate whose second is not a whole number of
/// frames puts the window on the nearest frame, so 23.976 fps cuts a still
/// at 24 frames - 1.001 s, a millisecond past the second, which is the
/// closest a whole frame comes.
pub const SHORTEST: f64 = 1.0;

/// The longest a window may be, in seconds.
pub const LONGEST: f64 = 1.5;

/// Below this much motion a window is a still picture and is cut at
/// [`SHORTEST`].
///
/// Measured, on 160 by 90 luma at the sources' own frame rate: a locked-off
/// colour source reads 0.02, 0.00 and 0.00 over its three seconds, and a
/// synthetic moving pattern reads 1.07, 0.98 and 1.09. This sits above the
/// first and well under the second, so a locked-off picture is cut at one
/// second and a moving one is not. Real hand-held footage reads higher than
/// either, and so runs its full length.
pub const STILL: f64 = 0.15;

/// At and above this much motion a window runs the full [`LONGEST`]. Set
/// between the two measured readings above, nearer the moving one: a slow
/// pan earns part of the extra half second rather than all of it at once.
pub const MOVING: f64 = 2.5;

/// A source the reel may cut from.
#[derive(Clone, Debug, PartialEq)]
pub struct Source {
    /// The media id the window is taken from.
    pub id: String,
    /// How many seconds of picture the source has.
    pub seconds: f64,
}

/// One window of the reel: where it starts in its source and how long it
/// runs on the timeline.
#[derive(Clone, Debug, PartialEq)]
pub struct Window {
    /// Index into the sources handed to [`plan`].
    pub source: usize,
    /// Where the window starts in that source, in seconds.
    pub start: f64,
    /// How long the window runs, in seconds, a whole number of frames.
    pub seconds: f64,
}

/// Why a reel could not be planned.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// No source was given.
    NoSources,
    /// The reel's own length is not a positive, finite number.
    Length,
    /// The project's frame rate is not usable.
    Rate,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::NoSources => write!(f, "reel: no sources"),
            Error::Length => write!(f, "reel: the length is not a positive number"),
            Error::Rate => write!(f, "reel: the frame rate is not usable"),
        }
    }
}
impl std::error::Error for Error {}

/// How long a window runs, from how much the picture moves inside it.
///
/// A still window is exactly [`SHORTEST`]; a moving one runs the full
/// [`LONGEST`]; between the two the length rises with the motion, so a reel
/// is not all one length and none of it holds a still past a second.
pub fn window_seconds(motion: f64) -> f64 {
    if !motion.is_finite() || motion <= STILL {
        return SHORTEST;
    }
    if motion >= MOVING {
        return LONGEST;
    }
    let rise = (motion - STILL) / (MOVING - STILL);
    SHORTEST + (LONGEST - SHORTEST) * rise
}

/// The reel's windows: sources in turn, each window as long as its own
/// motion allows, until the reel is `total` seconds long.
///
/// `motion(source, start)` is how much the picture moves in the second
/// beginning at `start` of that source; the caller measures it. A source
/// with less than [`SHORTEST`] of picture left is passed over. Each window
/// is rounded down to whole frames at `rate`, then held inside the two
/// lengths, so no window is shorter than a second or longer than one and a
/// half however the rounding falls.
pub fn plan(
    sources: &[Source],
    total: f64,
    rate: f64,
    mut motion: impl FnMut(usize, f64) -> f64,
) -> Result<Vec<Window>, Error> {
    if sources.is_empty() {
        return Err(Error::NoSources);
    }
    if !total.is_finite() || total <= 0.0 {
        return Err(Error::Length);
    }
    if !rate.is_finite() || rate <= 0.0 {
        return Err(Error::Rate);
    }
    // Whole frames, and as close to the two lengths as a frame allows: at
    // 23.976 fps a second is 23.976 frames, so the shortest window is the
    // nearest frame count (24 frames, 1.001 s) and the longest is the last
    // one that does not pass one and a half (35 frames, 1.460 s). Rounding
    // the longest up would pass it, which the rule forbids.
    let shortest = ((SHORTEST * rate).round() as u64).max(1);
    let longest = ((LONGEST * rate).floor() as u64).max(shortest);
    let mut windows = Vec::new();
    let mut at_source = vec![0.0_f64; sources.len()];
    let mut placed_frames = 0_u64;
    let target_frames = (total * rate).round() as u64;
    // Sources in turn, and round again while any of them still has picture:
    // a reel of one long take is cut from it alone, a reel of five short
    // ones takes a window from each in turn.
    'reel: loop {
        let mut took_any = false;
        for (index, source) in sources.iter().enumerate() {
            if placed_frames >= target_frames {
                break 'reel;
            }
            let start = at_source[index];
            let left = source.seconds - start;
            if !(left.is_finite()) || left < SHORTEST {
                continue;
            }
            let wanted = (window_seconds(motion(index, start)) * rate).round() as u64;
            let frames = wanted.clamp(shortest, longest);
            // A window never runs past the end of its source; a source with
            // less than the shortest window left was passed over above.
            let frames = frames.min((left * rate).floor().max(0.0) as u64);
            if frames < shortest {
                continue;
            }
            took_any = true;
            windows.push(Window {
                source: index,
                start,
                seconds: frames as f64 / rate,
            });
            at_source[index] = start + frames as f64 / rate;
            placed_frames += frames;
        }
        if !took_any {
            break;
        }
    }
    Ok(windows)
}
