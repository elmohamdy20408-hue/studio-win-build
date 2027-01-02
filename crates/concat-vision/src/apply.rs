// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Jareer Abdullah and Concat contributors

//! The frame with its background taken away.

use concat_core::frame::{BYTES_PER_PIXEL, Frame};

use crate::Mask;

/// How a decoded pixel finds its place in the source picture.
///
/// A decoded frame is the source after its crop and its flips, fitted to
/// some size. The mask covers the source as it was shot, so a pixel of the
/// frame has to be walked back through both before it can be looked up.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mapping {
    /// Fractions cut off the source's left, top, right and bottom before
    /// the fit, as the document stores them.
    pub crop: [f32; 4],
    /// The frame is the source mirrored left to right.
    pub flip_h: bool,
    /// The frame is the source mirrored top to bottom.
    pub flip_v: bool,
}

impl Mapping {
    /// The frame is the source as it was shot.
    pub const IDENTITY: Mapping = Mapping {
        crop: [0.0; 4],
        flip_h: false,
        flip_v: false,
    };

    /// The source fraction under a frame fraction.
    pub fn source_of(&self, x: f32, y: f32) -> (f32, f32) {
        let x = if self.flip_h { 1.0 - x } else { x };
        let y = if self.flip_v { 1.0 - y } else { y };
        let [left, top, right, bottom] = self.crop;
        (
            left + x * (1.0 - left - right).max(0.0),
            top + y * (1.0 - top - bottom).max(0.0),
        )
    }

    /// The frame fraction a source fraction lands on, or `None` when the
    /// crop cut it away. The inverse of [`Mapping::source_of`], for a brush
    /// that paints in the source's terms and shows on the frame.
    pub fn frame_of(&self, u: f32, v: f32) -> Option<(f32, f32)> {
        let [left, top, right, bottom] = self.crop;
        let width = (1.0 - left - right).max(1e-6);
        let height = (1.0 - top - bottom).max(1e-6);
        let x = (u - left) / width;
        let y = (v - top) / height;
        if !(0.0..=1.0).contains(&x) || !(0.0..=1.0).contains(&y) {
            return None;
        }
        Some((
            if self.flip_h { 1.0 - x } else { x },
            if self.flip_v { 1.0 - y } else { y },
        ))
    }
}

impl Default for Mapping {
    fn default() -> Self {
        Self::IDENTITY
    }
}

/// Multiplies the frame's alpha by the mask, sampled through `mapping`.
/// The frame keeps its straight alpha; a pixel the mask calls background
/// becomes transparent and its colour is left for the compositor to weigh
/// by that alpha.
pub fn cut(frame: &mut Frame, mask: &Mask, mapping: &Mapping) {
    let width = frame.width() as usize;
    let height = frame.height() as usize;
    if width == 0 || height == 0 {
        return;
    }
    let pixels = frame.pixels_mut();
    let row_bytes = width * BYTES_PER_PIXEL;
    // Rows split across the machine's cores for a frame worth the threads;
    // a small preview frame is faster done on the one it arrived on.
    let workers = if width * height >= 400_000 {
        std::thread::available_parallelism()
            .map(|count| count.get())
            .unwrap_or(1)
            .clamp(1, 8)
    } else {
        1
    };
    let rows_per = height.div_ceil(workers);
    std::thread::scope(|scope| {
        for (chunk, band) in pixels.chunks_mut(rows_per * row_bytes).enumerate() {
            let first_row = chunk * rows_per;
            scope.spawn(move || {
                for (row_index, row) in band.chunks_exact_mut(row_bytes).enumerate() {
                    let y = (first_row + row_index) as f32 + 0.5;
                    let fy = y / height as f32;
                    for (x, pixel) in row.chunks_exact_mut(BYTES_PER_PIXEL).enumerate() {
                        let fx = (x as f32 + 0.5) / width as f32;
                        let (u, v) = mapping.source_of(fx, fy);
                        let keep = mask.sample(u, v);
                        pixel[3] = (f32::from(pixel[3]) * keep + 0.5) as u8;
                    }
                }
            });
        }
    });
}

/// The frame with what the mask keeps tinted `colour`, and the rest as
/// shot: the view a person paints against, where the picture stays whole
/// and the cutout is drawn over it rather than taken out of it. The same
/// mapping as [`cut`], so the tint lies exactly where the cut would.
pub fn highlight(frame: &mut Frame, mask: &Mask, mapping: &Mapping, colour: [u8; 3]) {
    let width = frame.width() as usize;
    let height = frame.height() as usize;
    if width == 0 || height == 0 {
        return;
    }
    let pixels = frame.pixels_mut();
    let row_bytes = width * BYTES_PER_PIXEL;
    for (y, row) in pixels.chunks_exact_mut(row_bytes).enumerate() {
        let fy = (y as f32 + 0.5) / height as f32;
        for (x, pixel) in row.chunks_exact_mut(BYTES_PER_PIXEL).enumerate() {
            let fx = (x as f32 + 0.5) / width as f32;
            let (u, v) = mapping.source_of(fx, fy);
            // Half way to the colour where the mask is sure, less where
            // it is not: the tint reads as the mask's own edge.
            let mix = mask.sample(u, v) * 0.55;
            for c in 0..3 {
                pixel[c] =
                    (f32::from(pixel[c]) * (1.0 - mix) + f32::from(colour[c]) * mix + 0.5) as u8;
            }
        }
    }
}

/// Covers what the mask keeps, so that what is inside it cannot be read: the
/// picture under the shape is replaced by a blurred copy of itself, blended
/// in by the mask's own coverage so the cover's edge is as soft as the mask's
/// feather says. `radius` is how far the blur reaches, as a fraction of the
/// picture's shorter side, which keeps a cover the same strength on a 720p
/// export and a 4K one.
///
/// Alpha is left alone. A cover hides what is in the picture; it does not cut
/// the picture out, which is what [`cut`] does.
pub fn hide(frame: &mut Frame, mask: &concat_core::mask::ShapeMask, radius: f32) {
    let width = frame.width() as usize;
    let height = frame.height() as usize;
    if width == 0 || height == 0 || !radius.is_finite() {
        return;
    }
    let short = width.min(height) as f32;
    let reach = (radius * short).round().max(0.0) as usize;
    if reach == 0 {
        return;
    }
    let pixel = 1.0 / short;
    let source: Vec<u8> = frame.pixels().to_vec();
    // Three box blurs, as the masks' own blur is: a gaussian to the eye at a
    // fraction of the cost.
    let mut blurred = source.clone();
    for _ in 0..3 {
        blurred = box_blur(&blurred, width, height, reach);
    }
    let pixels = frame.pixels_mut();
    for y in 0..height {
        let v = (y as f32 + 0.5) / height as f32;
        for x in 0..width {
            let u = (x as f32 + 0.5) / width as f32;
            let cover = mask.coverage(u, v, width as f32, height as f32, pixel);
            if cover <= 0.0 {
                continue;
            }
            let at = (y * width + x) * BYTES_PER_PIXEL;
            for channel in 0..3 {
                let from = f32::from(source[at + channel]);
                let to = f32::from(blurred[at + channel]);
                pixels[at + channel] = (from * (1.0 - cover) + to * cover + 0.5) as u8;
            }
        }
    }
}

/// One box blur of `radius` pixels across and then down, the edge repeated,
/// so the border of the picture does not darken towards black. Alpha is
/// carried through as it is.
fn box_blur(source: &[u8], width: usize, height: usize, radius: usize) -> Vec<u8> {
    if radius == 0 || width == 0 || height == 0 {
        return source.to_vec();
    }
    let span = radius * 2 + 1;
    let last_x = width as isize - 1;
    let last_y = height as isize - 1;
    let mut across = vec![0u8; source.len()];
    for y in 0..height {
        let row = y * width * BYTES_PER_PIXEL;
        for channel in 0..3 {
            let mut sum: u32 = 0;
            for step in 0..span {
                let x = (step as isize - radius as isize).clamp(0, last_x) as usize;
                sum += u32::from(source[row + x * BYTES_PER_PIXEL + channel]);
            }
            for x in 0..width {
                let at = row + x * BYTES_PER_PIXEL + channel;
                across[at] = (sum / span as u32) as u8;
                let leaving = (x as isize - radius as isize).clamp(0, last_x) as usize;
                let arriving = (x as isize + radius as isize + 1).clamp(0, last_x) as usize;
                sum -= u32::from(source[row + leaving * BYTES_PER_PIXEL + channel]);
                sum += u32::from(source[row + arriving * BYTES_PER_PIXEL + channel]);
            }
        }
        for x in 0..width {
            let at = row + x * BYTES_PER_PIXEL + 3;
            across[at] = source[at];
        }
    }
    let mut out = vec![0u8; source.len()];
    for x in 0..width {
        for channel in 0..3 {
            let mut sum: u32 = 0;
            for step in 0..span {
                let y = (step as isize - radius as isize).clamp(0, last_y) as usize;
                sum += u32::from(across[(y * width + x) * BYTES_PER_PIXEL + channel]);
            }
            for y in 0..height {
                let at = (y * width + x) * BYTES_PER_PIXEL + channel;
                out[at] = (sum / span as u32) as u8;
                let leaving = (y as isize - radius as isize).clamp(0, last_y) as usize;
                let arriving = (y as isize + radius as isize + 1).clamp(0, last_y) as usize;
                sum -= u32::from(across[(leaving * width + x) * BYTES_PER_PIXEL + channel]);
                sum += u32::from(across[(arriving * width + x) * BYTES_PER_PIXEL + channel]);
            }
        }
        for y in 0..height {
            let at = (y * width + x) * BYTES_PER_PIXEL + 3;
            out[at] = across[at];
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn half_white_right() -> Frame {
        let mut frame = Frame::black(64, 32);
        {
            let pixels = frame.pixels_mut();
            for y in 0..32 {
                for x in 32..64 {
                    let at = (y * 64 + x) * BYTES_PER_PIXEL;
                    pixels[at] = 255;
                    pixels[at + 1] = 255;
                    pixels[at + 2] = 255;
                }
            }
        }
        frame
    }

    fn right_half_masked() -> concat_core::mask::ShapeMask {
        concat_core::mask::ShapeMask {
            shape: concat_core::mask::MaskShape::Rectangle,
            x: 0.25,
            y: 0.0,
            width: 1.0,
            height: 2.0,
            rotation: 0.0,
            roundness: 0.0,
            feather: 0.0,
            invert: false,
        }
    }

    fn colour(frame: &Frame, x: usize, y: usize) -> [u8; 4] {
        let at = (y * frame.width() as usize + x) * BYTES_PER_PIXEL;
        let p = &frame.pixels()[at..at + BYTES_PER_PIXEL];
        [p[0], p[1], p[2], p[3]]
    }

    #[test]
    fn a_hide_covers_the_shape_and_leaves_the_rest_of_the_picture() {
        let mut frame = half_white_right();
        hide(&mut frame, &right_half_masked(), 0.25);
        // Outside the shape, exactly as it was.
        assert_eq!(colour(&frame, 2, 16), [0, 0, 0, 255]);
        // Just inside the shape's edge the black has bled into the white:
        // the cover is real, not a tint.
        let edge = colour(&frame, 36, 16);
        assert!(edge[0] > 0 && edge[0] < 255, "{edge:?}");
        assert_eq!(edge[3], 255);
        // Far inside the shape the picture is still its own colour, which is
        // what a cover does: it blurs what is there, it does not paint it.
        assert_eq!(colour(&frame, 63, 16), [255, 255, 255, 255]);
    }

    #[test]
    fn a_hide_of_no_radius_changes_nothing() {
        let mut frame = half_white_right();
        hide(&mut frame, &right_half_masked(), 0.0);
        assert_eq!(colour(&frame, 36, 16), [255, 255, 255, 255]);
        assert_eq!(colour(&frame, 2, 16), [0, 0, 0, 255]);
    }

    #[test]
    fn a_mask_that_covers_nothing_hides_nothing() {
        let mut frame = half_white_right();
        let mut mask = right_half_masked();
        mask.invert = true;
        mask.x = 4.0;
        hide(&mut frame, &mask, 0.25);
        assert_eq!(colour(&frame, 36, 16), [255, 255, 255, 255]);
    }

    #[test]
    fn a_highlight_tints_the_kept_half_and_leaves_the_rest() {
        let mut frame = Frame::black(4, 2);
        frame.fill([200, 200, 200, 255]);
        let mut mask = Mask::filled(2, 1, 0);
        mask.bytes_mut()[1] = 255;
        highlight(&mut frame, &mask, &Mapping::default(), [0, 200, 200]);
        let left = frame.pixel(0, 0).unwrap();
        let right = frame.pixel(3, 0).unwrap();
        assert_eq!(left, [200, 200, 200, 255]);
        assert!(right[0] < 120 && right[1] == 200, "{right:?}");
        assert_eq!(right[3], 255);
    }

    fn left_half_kept() -> Mask {
        let mut mask = Mask::filled(8, 8, 0);
        for y in 0..8 {
            for x in 0..4 {
                mask.bytes_mut()[y * 8 + x] = 255;
            }
        }
        mask
    }

    fn alpha(frame: &Frame, x: usize, y: usize) -> u8 {
        frame.pixels()[(y * frame.width() as usize + x) * BYTES_PER_PIXEL + 3]
    }

    #[test]
    fn the_background_half_goes_transparent() {
        let mut frame = Frame::black(16, 8);
        cut(&mut frame, &left_half_kept(), &Mapping::IDENTITY);
        assert_eq!(alpha(&frame, 2, 4), 255);
        assert_eq!(alpha(&frame, 13, 4), 0);
        // The colour is untouched: only the alpha is the mask's business.
        assert_eq!(frame.pixels()[(4 * 16 + 13) * 4], 0);
    }

    #[test]
    fn a_flip_looks_the_mask_up_mirrored() {
        let mut frame = Frame::black(16, 8);
        let mapping = Mapping {
            flip_h: true,
            ..Mapping::IDENTITY
        };
        cut(&mut frame, &left_half_kept(), &mapping);
        assert_eq!(alpha(&frame, 2, 4), 0);
        assert_eq!(alpha(&frame, 13, 4), 255);
    }

    #[test]
    fn a_crop_looks_the_mask_up_inside_the_cropped_source() {
        // The frame is the right two fifths of the source, all of which the
        // mask calls background.
        let mut frame = Frame::black(16, 8);
        let mapping = Mapping {
            crop: [0.6, 0.0, 0.0, 0.0],
            ..Mapping::IDENTITY
        };
        cut(&mut frame, &left_half_kept(), &mapping);
        assert_eq!(alpha(&frame, 1, 4), 0);
        assert_eq!(alpha(&frame, 14, 4), 0);
    }

    #[test]
    fn frame_of_inverts_source_of() {
        let mapping = Mapping {
            crop: [0.1, 0.2, 0.3, 0.0],
            flip_h: true,
            flip_v: false,
        };
        let (u, v) = mapping.source_of(0.25, 0.75);
        let (x, y) = mapping.frame_of(u, v).expect("inside the crop");
        assert!((x - 0.25).abs() < 1e-5 && (y - 0.75).abs() < 1e-5);
        assert!(mapping.frame_of(0.05, 0.5).is_none());
    }

    #[test]
    fn a_large_frame_is_cut_the_same_on_many_threads() {
        let mut big = Frame::black(1000, 500);
        cut(&mut big, &left_half_kept(), &Mapping::IDENTITY);
        assert_eq!(alpha(&big, 10, 250), 255);
        assert_eq!(alpha(&big, 990, 250), 0);
        assert_eq!(alpha(&big, 990, 499), 0);
    }
}
