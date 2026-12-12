// SPDX-License-Identifier: AGPL-3.0-or-later
//! Original cyclic vertical photo-roll primitive, not a source-asset recreation.
//! Exact integer frame indexing, nearest-row sampling, no blur or audio.
//! Deliberate wrap seam repeats the source. This is not an invisible loop seam
//! within arbitrary source content, nor an editor command or export binding.
use concat_core::frame::{Depth, Frame, Signal};

/// Travel direction of the visible picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    /// Source rows travel toward the top and wrap below.
    Up,
    /// Source rows travel toward the bottom and wrap above.
    Down,
}
/// Why no output was made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// Nonzero axes must each be <=2048 and area <=4,000,000 pixels.
    Dimensions,
    /// Only packed RGBA8 SDR input is supported.
    Format,
    /// Cycle length must be >=2 and frame in 0..=cycle_frames.
    Timing,
}
/// A source-independent deterministic row offset for one complete cycle.
/// Frame zero and the inclusive endpoint return zero. Uses u128 arithmetic,
/// including for u64::MAX cycle/frame indices. No float-clock state exists.
pub fn offset_rows(height: u32, frame: u64, cycle_frames: u64) -> Result<u32, Error> {
    if height == 0 || height > 2048 {
        return Err(Error::Dimensions);
    }
    if cycle_frames < 2 || frame > cycle_frames {
        return Err(Error::Timing);
    }
    Ok(
        ((u128::from(height) * u128::from(frame) / u128::from(cycle_frames)) % u128::from(height))
            as u32,
    )
}
/// Shift rows cyclically. Copies all four bytes without alpha/color conversion.
/// Exactly one bounded output frame is allocated after validation. The caller's
/// existing source/input allocation is not capped by this function.
pub fn render(
    source: &Frame,
    frame: u64,
    cycle_frames: u64,
    direction: Direction,
) -> Result<Frame, Error> {
    let (w, h) = (source.width(), source.height());
    if w == 0 || h == 0 || w > 2048 || h > 2048 || u64::from(w) * u64::from(h) > 4_000_000 {
        return Err(Error::Dimensions);
    }
    if source.depth() != Depth::Eight || source.signal() != Signal::Sdr {
        return Err(Error::Format);
    }
    let offset = offset_rows(h, frame, cycle_frames)?;
    let offset = match direction {
        Direction::Up => offset,
        Direction::Down => (h - offset) % h,
    };
    let mut out = Frame::black(w, h);
    let stride = w as usize * 4;
    for y in 0..h {
        let sy = (y + offset) % h;
        let dst = y as usize * stride;
        let src = sy as usize * stride;
        out.pixels_mut()[dst..dst + stride].copy_from_slice(&source.pixels()[src..src + stride]);
    }
    Ok(out)
}
#[cfg(test)]
mod tests {
    use super::*;
    fn fixture(w: u32, h: u32) -> Frame {
        let mut f = Frame::black(w, h);
        for y in 0..h {
            for x in 0..w {
                f.set_pixel(
                    x,
                    y,
                    [
                        (x * 17) as u8,
                        (y * 31) as u8,
                        (x + y) as u8,
                        ((x * 7 + y * 13) % 256) as u8,
                    ],
                );
            }
        }
        f
    }
    #[test]
    fn all_bytes_row_oracle_and_direction_inverse() {
        for h in 1..=31 {
            for w in 1..=11 {
                let f = fixture(w, h);
                for cycle in 2..=13 {
                    for at in 0..=cycle {
                        let shift = offset_rows(h, at, cycle).unwrap();
                        for dir in [Direction::Up, Direction::Down] {
                            let got = render(&f, at, cycle, dir).unwrap();
                            for y in 0..h {
                                for x in 0..w {
                                    let sy = match dir {
                                        Direction::Up => (y + shift) % h,
                                        Direction::Down => (y + h - shift) % h,
                                    };
                                    assert_eq!(got.pixel(x, y), f.pixel(x, sy));
                                }
                            }
                            let reverse = render(
                                &got,
                                at,
                                cycle,
                                if dir == Direction::Up {
                                    Direction::Down
                                } else {
                                    Direction::Up
                                },
                            )
                            .unwrap();
                            assert_eq!(reverse, f);
                        }
                    }
                }
            }
        }
    }
    #[test]
    fn endpoint_and_out_of_order_repeatability_not_frame_identity() {
        let f = fixture(31, 47);
        let a = render(&f, 17, 60, Direction::Up).unwrap();
        for at in [59, 0, 33, 60, 1, 17] {
            let _ = render(&f, at, 60, Direction::Down).unwrap();
        }
        let b = render(&f, 17, 60, Direction::Up).unwrap();
        assert_eq!(a.pixels(), b.pixels());
        assert_eq!(render(&f, 0, 60, Direction::Up).unwrap(), f);
        assert_eq!(render(&f, 60, 60, Direction::Up).unwrap(), f);
        assert_ne!(a.pixels(), f.pixels());
    }
    #[test]
    fn wide_integer_timing_and_invalid_inputs() {
        assert_eq!(offset_rows(2048, u64::MAX, u64::MAX), Ok(0));
        assert_eq!(offset_rows(2048, u64::MAX - 1, u64::MAX), Ok(2047));
        assert_eq!(offset_rows(0, 0, 60), Err(Error::Dimensions));
        assert_eq!(offset_rows(2049, 0, 60), Err(Error::Dimensions));
        assert_eq!(offset_rows(1, 0, 1), Err(Error::Timing));
        assert_eq!(offset_rows(2, 61, 60), Err(Error::Timing));
        assert_eq!(
            render(&Frame::black(2049, 1), 0, 60, Direction::Up),
            Err(Error::Dimensions)
        );
        assert_eq!(
            render(&Frame::black(2001, 2000), 0, 60, Direction::Up),
            Err(Error::Dimensions)
        );
        let deep = Frame::from_rgba64(1, 1, vec![0; 8], Signal::Hlg).unwrap();
        assert_eq!(render(&deep, 0, 60, Direction::Up), Err(Error::Format));
        let f = fixture(1, 1);
        assert_eq!(render(&f, 0, 2, Direction::Down).unwrap(), f);
    }
}
