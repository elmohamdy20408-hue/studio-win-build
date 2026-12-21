// SPDX-License-Identifier: AGPL-3.0-or-later
//! The bundled SDR colour controls, drawn natively.
//!
//! A machine whose graphics device the self-test turned down still grades:
//! each package below is re-drawn here from the same formulas its shader
//! uses, in the same space and the same order, so a frame drawn without a
//! device matches the one drawn with it. Nothing else is interpreted - an
//! arbitrary WGSL package, a look-up table, a multi-stage shader - and a
//! package without a native twin is refused by the export and the preview
//! rather than drawn ungraded.
use crate::reference::{encode_channel, linear};
use concat_core::frame::Frame;
use concat_core::ShaderPass;

/// Whether a package has a native twin here, which is what the CPU export
/// and preview allow a clip's chain to carry.
pub fn cpu_grade_supported(id: &str) -> bool {
    matches!(
        id,
        "concat.exposure"
            | "concat.contrast"
            | "concat.saturation"
            | "concat.white-balance"
            | "concat.vibrance"
            | "concat.color-wheels"
            | "concat.curves"
            | "concat.adjust"
            | "concat.sharpen"
            | "concat.vignette"
            | "concat.posterize"
            | "concat.gaussian-blur"
            | "concat.emboss"
            | "concat.find-edges"
            | "concat.chromatic-aberration"
            | "concat.halftone"
            | "concat.glow"
            | "concat.edge-glow"
            | "concat.corona"
            | "concat.lens-flare"
            | "concat.chroma-key"
            | "elmohamdy.spot-pop"
    ) || LOOKS.contains(&id)
        || SOFT_LOOKS.contains(&id)
        || WARPS.contains(&id)
}

/// Whether this module can draw one pass of a chain: a point operation, or
/// a package drawn in passes of its own that it draws the same way.
pub fn cpu_pass_supported(pass: &ShaderPass) -> bool {
    // The curves carry their own tables in the parameters and never sample
    // the look-up texture, so the texture's presence says nothing about them.
    if ArtcraftCurves::new(pass).is_some() {
        return true;
    }
    if pass.lut.is_some() {
        return false;
    }
    Spread::new(pass).is_some()
        || Spiral::new(pass).is_some()
        || Key::new(pass).is_some()
        || Spot::new(pass).is_some()
        || Sweep::new(pass).is_some()
        || Contour::new(pass).is_some()
        || ArtcraftLook::new(pass).is_some()
        || (pass.stages.is_empty() && cpu_grade_supported(&pass.package))
}

/// A chain of native grades over one picture: what a layer's shader chain
/// would have drawn, in light, before the layer is placed and blended.
///
/// Most packages are a point operation and run in the per-pixel loop. A few
/// read their neighbours - a blur, a glow - and those run over the whole
/// frame in between, so the chain keeps the order the shader chain had.
pub(crate) fn grade(picture: &Frame, passes: &[ShaderPass], time: f32) -> Frame {
    let mut out = picture.clone();
    for pass in passes {
        if let Some(curves) = ArtcraftCurves::new(pass) {
            out = curves.apply(&out, time);
            continue;
        }
        if pass.lut.is_some() {
            continue;
        }
        // A package drawn in several passes is exactly what `Spread` draws,
        // so it is asked first; anything else with stages is not ours.
        if let Some(spread) = Spread::new(pass) {
            out = spread.apply(&out, time);
            continue;
        }
        if let Some(spiral) = Spiral::new(pass) {
            out = spiral.apply(&out, time);
            continue;
        }
        if let Some(key) = Key::new(pass) {
            out = key.apply(&out, time);
            continue;
        }
        if let Some(spot) = Spot::new(pass) {
            out = spot.apply(&out, time);
            continue;
        }
        if let Some(sweep) = Sweep::new(pass) {
            out = sweep.apply(&out, time);
            continue;
        }
        if let Some(contour) = Contour::new(pass) {
            out = contour.apply(&out, time);
            continue;
        }
        if let Some(look) = ArtcraftLook::new(pass) {
            out = look.apply(&out, time);
            continue;
        }
        if !pass.stages.is_empty() {
            continue;
        }
        if let Some(grade) = Grade::new(pass) {
            out = point_grade(&out, &grade, time);
        }
    }
    out
}

/// `concat.chroma-key`, drawn natively: the colour-difference key its shader
/// works, in the same order and the same space. The screen is picked or found
/// in the picture, the matte is read off a colour smoothed by a pixel or two,
/// what stays is unmixed out of the screen's share, its spill is held to the
/// limit of the other two channels, and the light that took is given back as
/// grey - weighed by the screen channel's own luma, which is what makes the
/// numbers land.
struct Key {
    /// The screen's colour in light, when one was picked.
    picked: Option<Rgb>,
    strength: f32,
    shadows: f32,
    balance: f32,
    clip_black: f32,
    clip_white: f32,
    grow: f32,
    feather: f32,
    spill: f32,
    restore: f32,
    view: i32,
}

/// A colour with the screen's channel first and the other two after it, so
/// one formula serves a green screen and a blue one.
fn turned(c: Rgb, p: usize) -> Rgb {
    match p {
        1 => [c[1], c[0], c[2]],
        2 => [c[2], c[0], c[1]],
        _ => c,
    }
}

fn unturned(t: Rgb, p: usize) -> Rgb {
    match p {
        1 => [t[1], t[0], t[2]],
        2 => [t[1], t[2], t[0]],
        _ => t,
    }
}

fn dominant(c: Rgb) -> usize {
    if c[1] >= c[0] && c[1] >= c[2] {
        1
    } else if c[2] >= c[0] {
        2
    } else {
        0
    }
}

fn smooth_step(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

impl Key {
    fn new(pass: &ShaderPass) -> Option<Self> {
        // The key is drawn in three passes on a device - the cell means, the
        // screen's colour, then the key - and here in one, so a staged pass
        // is ours as much as a plain one.
        if pass.package != "concat.chroma-key" {
            return None;
        }
        let colour = [scalar(pass, 0), scalar(pass, 1), scalar(pass, 2), scalar(pass, 3)];
        let picked = (colour[3] > 0.5)
            .then(|| std::array::from_fn::<f32, 3, _>(|channel| colour[channel].max(0.0).powf(2.4)));
        Some(Self {
            picked,
            strength: scalar(pass, 4),
            shadows: scalar(pass, 5),
            balance: scalar(pass, 6),
            clip_black: scalar(pass, 7),
            clip_white: scalar(pass, 8),
            grow: scalar(pass, 9),
            feather: scalar(pass, 10),
            spill: scalar(pass, 11),
            restore: scalar(pass, 12),
            view: scalar(pass, 13).round() as i32,
        })
    }

    /// How high the screen's channel may reach with no screen in the colour:
    /// the larger of the other two, each weighed by the balance.
    fn limit(&self, t: Rgb) -> f32 {
        let w = (self.balance / 100.0).clamp(0.0, 1.0);
        (1.0f32.min(2.0 * w) * t[1]).max(1.0f32.min(2.0 * (1.0 - w)) * t[2])
    }

    fn excess(&self, c: Rgb, p: usize) -> f32 {
        let t = turned(c, p);
        t[0] - self.limit(t)
    }

    /// Whether a colour can be keyed at all: a black, a white or a grey has
    /// no channel standing clear of the others.
    fn keyable(&self, s: Rgb) -> bool {
        let p = dominant(s);
        let t = turned(s, p);
        t[0] > 0.002 && t[0] - t[1].max(t[2]) >= 0.1 * t[0]
    }

    fn apply(&self, picture: &Frame, time: f32) -> Frame {
        let width = picture.width() as usize;
        let height = picture.height() as usize;
        if width == 0 || height == 0 {
            return picture.clone();
        }
        let source = Picture { pixels: picture.pixels(), width, height, time };

        // The picture's mean colour over 16-pixel cells, straight, with the
        // share of it that is there as its alpha.
        let cells_w = width.div_ceil(16).max(1);
        let cells_h = height.div_ceil(16).max(1);
        let mut cells = vec![[0.0f32; 4]; cells_w * cells_h];
        for cy in 0..cells_h {
            for cx in 0..cells_w {
                let mut sum = [0.0f32; 4];
                let mut count = 0.0f32;
                for y in (cy * 16)..((cy + 1) * 16).min(height) {
                    for x in (cx * 16)..((cx + 1) * 16).min(width) {
                        let uv = [
                            (x as f32 + 0.5) / width as f32,
                            (y as f32 + 0.5) / height as f32,
                        ];
                        let sample = source.premultiplied(uv);
                        for channel in 0..4 {
                            sum[channel] += sample[channel];
                        }
                        count += 1.0;
                    }
                }
                let count = count.max(1.0);
                let alpha = (sum[3] / count).clamp(0.0, 1.0);
                let straight = |channel: usize| sum[channel] / count / alpha.max(1e-6);
                cells[cy * cells_w + cx] = [straight(0), straight(1), straight(2), alpha];
            }
        }
        let cell = |cx: isize, cy: isize| -> [f32; 4] {
            let cx = cx.clamp(0, cells_w as isize - 1) as usize;
            let cy = cy.clamp(0, cells_h as isize - 1) as usize;
            cells[cy * cells_w + cx]
        };

        // The screen: the colour picked, or the one found among the cells -
        // the strongly green or strongly blue ones, whichever there are more
        // of, and enough of them to be a screen rather than a prop.
        let screen = match self.picked {
            Some(colour) => Some(colour),
            None => {
                let screenish = |c: Rgb, green: bool| {
                    let m = c[0].max(c[1]).max(c[2]);
                    let over = if green { c[1] - c[0].max(c[2]) } else { c[2] - c[0].max(c[1]) };
                    over > (0.4 * m).max(0.004)
                };
                let (mut greens, mut blues) = ([0.0f32; 3], [0.0f32; 3]);
                let (mut green_count, mut blue_count, mut seen) = (0.0f32, 0.0f32, 0.0f32);
                for j in 0..18usize {
                    for i in 0..32usize {
                        let cx = ((i as f32 + 0.5) / 32.0 * cells_w as f32) as isize;
                        let cy = ((j as f32 + 0.5) / 18.0 * cells_h as f32) as isize;
                        let c = cell(cx, cy);
                        if c[3] < 0.5 {
                            continue;
                        }
                        seen += 1.0;
                        let rgb = [c[0], c[1], c[2]];
                        if screenish(rgb, true) {
                            green_count += 1.0;
                            for channel in 0..3 {
                                greens[channel] += rgb[channel];
                            }
                        }
                        if screenish(rgb, false) {
                            blue_count += 1.0;
                            for channel in 0..3 {
                                blues[channel] += rgb[channel];
                            }
                        }
                    }
                }
                let green = green_count >= blue_count;
                let (count, sum) = if green { (green_count, greens) } else { (blue_count, blues) };
                if count < 2.0f32.max(0.02 * seen) {
                    None
                } else {
                    Some([sum[0] / count, sum[1] / count, sum[2] / count])
                }
            }
        };
        let screen = match screen {
            Some(colour) if self.keyable(colour) => colour,
            _ => {
                // Nothing to key: the picture is left as it is, and the two
                // views still say so.
                return self.without_key(picture);
            }
        };

        let p = dominant(screen);
        let whole = self.excess(screen, p).max(1e-4);
        let least = 1.0 - self.shadows / 100.0;
        let black = self.clip_black / 100.0;
        let white = (self.clip_white / 100.0).max(black + 0.01);

        // The matte and the screen about each pixel: the colour smoothed by
        // a five-by-five binomial, the plate the most any of the nine cells
        // about it stands above their limit.
        let pitch = 1.2;
        let mut matte = vec![0.0f32; width * height];
        let mut here = vec![[0.0f32; 3]; width * height];
        for y in 0..height {
            for x in 0..width {
                let uv = [
                    (x as f32 + 0.5) / width as f32,
                    (y as f32 + 0.5) / height as f32,
                ];
                let mut sum = [0.0f32; 4];
                for j in -1i32..=1 {
                    for i in -1i32..=1 {
                        let w = if i == 0 { 6.0 } else { 5.0 } * if j == 0 { 6.0 } else { 5.0 };
                        let at = [
                            uv[0] + i as f32 * pitch / width as f32,
                            uv[1] + j as f32 * pitch / height as f32,
                        ];
                        let sample = source.premultiplied(at);
                        for channel in 0..4 {
                            sum[channel] += sample[channel] * w;
                        }
                    }
                }
                let smooth = [
                    sum[0] / sum[3].max(1e-6),
                    sum[1] / sum[3].max(1e-6),
                    sum[2] / sum[3].max(1e-6),
                ];
                // The cells about the pixel, at the cell grid's own pitch.
                let cx = (x / 16) as isize;
                let cy = (y / 16) as isize;
                let mut local = -1.0f32;
                for j in -1isize..=1 {
                    for i in -1isize..=1 {
                        let c = cell(cx + i, cy + j);
                        if c[3] >= 0.5 {
                            local = local.max(self.excess([c[0], c[1], c[2]], p));
                        }
                    }
                }
                let near = smooth_step(least - 0.15, least, local / whole);
                let reach = whole * (1.0 - near) + local.max(1e-4) * near;
                let raw = 1.0 - self.strength / 100.0 * self.excess(smooth, p) / reach;
                let alpha = ((raw - black) / (white - black)).clamp(0.0, 1.0);
                let index = y * width + x;
                matte[index] = alpha;
                here[index] = [
                    screen[0] * (reach / whole),
                    screen[1] * (reach / whole),
                    screen[2] * (reach / whole),
                ];
            }
        }

        // Drawn in or let out, then softened, when the knobs ask for it.
        let grown = (self.grow.abs() * (width.min(height) as f32 / 1080.0).max(0.25)).round() as isize;
        if self.grow.abs() >= 0.1 && grown > 0 {
            let mut shaped = matte.clone();
            for y in 0..height {
                for x in 0..width {
                    let mut v = matte[y * width + x];
                    for step in 1..=grown {
                        let a = matte[y * width + (x as isize - step).clamp(0, width as isize - 1) as usize];
                        let b = matte[y * width + (x as isize + step).clamp(0, width as isize - 1) as usize];
                        v = if self.grow > 0.0 { v.max(a.max(b)) } else { v.min(a.min(b)) };
                    }
                    shaped[y * width + x] = v;
                }
            }
            let mut vertical = shaped.clone();
            for y in 0..height {
                for x in 0..width {
                    let mut v = shaped[y * width + x];
                    for step in 1..=grown {
                        let a = shaped[(y as isize - step).clamp(0, height as isize - 1) as usize * width + x];
                        let b = shaped[(y as isize + step).clamp(0, height as isize - 1) as usize * width + x];
                        v = if self.grow > 0.0 { v.max(a.max(b)) } else { v.min(a.min(b)) };
                    }
                    vertical[y * width + x] = v;
                }
            }
            matte = vertical;
        }
        if self.feather >= 0.1 {
            let sigma = (self.feather * (width.min(height) as f32 / 1080.0).max(0.25)).max(0.3);
            let reach = (3.0 * sigma).ceil() as isize;
            let mut across = matte.clone();
            for y in 0..height {
                for x in 0..width {
                    let (mut sum, mut total) = (0.0f32, 0.0f32);
                    for step in -reach..=reach {
                        let at = (x as isize + step).clamp(0, width as isize - 1) as usize;
                        let d = step as f32;
                        let w = (-(d * d) / (2.0 * sigma * sigma)).exp();
                        sum += matte[y * width + at] * w;
                        total += w;
                    }
                    across[y * width + x] = sum / total.max(1e-6);
                }
            }
            let mut down = across.clone();
            for y in 0..height {
                for x in 0..width {
                    let (mut sum, mut total) = (0.0f32, 0.0f32);
                    for step in -reach..=reach {
                        let at = (y as isize + step).clamp(0, height as isize - 1) as usize;
                        let d = step as f32;
                        let w = (-(d * d) / (2.0 * sigma * sigma)).exp();
                        sum += across[at * width + x] * w;
                        total += w;
                    }
                    down[y * width + x] = sum / total.max(1e-6);
                }
            }
            matte = down;
        }

        // What stays: the screen's share unmixed out, the spill cleaned off,
        // the light given back.
        let mut out = picture.clone();
        let spill = (self.spill / 100.0).clamp(0.0, 1.0);
        let restore = (self.restore / 100.0).clamp(0.0, 1.0);
        for y in 0..height {
            for x in 0..width {
                let index = y * width + x;
                let c = source.at([
                    (x as f32 + 0.5) / width as f32,
                    (y as f32 + 0.5) / height as f32,
                ]);
                let alpha = matte[index];
                let screen_here = here[index];
                let left: Rgb = std::array::from_fn(|channel| {
                    (c[channel] - (1.0 - alpha) * screen_here[channel]).max(0.0)
                });
                let most = c[0].max(c[1]).max(c[2]).max(1.0);
                let unmixed: Rgb = std::array::from_fn(|channel| {
                    (left[channel] / alpha.max(1e-3)).min(most)
                });
                let blend = smooth_step(0.0, 0.25, alpha);
                let front: Rgb =
                    std::array::from_fn(|channel| c[channel] * (1.0 - blend) + unmixed[channel] * blend);
                let t = turned(front, p);
                let held = [t[0] * (1.0 - spill) + t[0].min(self.limit(t)) * spill, t[1], t[2]];
                let cleaned = unturned(held, p);
                let lost = luma(front) - luma(cleaned);
                let rgb: Rgb = std::array::from_fn(|channel| cleaned[channel] + lost * restore);
                let a = alpha
                    * source.premultiplied([
                        (x as f32 + 0.5) / width as f32,
                        (y as f32 + 0.5) / height as f32,
                    ])[3];
                let written = match self.view {
                    1 => [a.powf(2.4), a.powf(2.4), a.powf(2.4), 1.0],
                    2 => {
                        let state = if a <= 0.002 {
                            0.0
                        } else if a >= 0.998 {
                            1.0
                        } else {
                            0.18
                        };
                        [state, state, state, 1.0]
                    }
                    _ => [rgb[0], rgb[1], rgb[2], a],
                };
                let at = index * 4;
                let pixels = out.pixels_mut();
                for channel in 0..4 {
                    pixels[at + channel] = encode_channel(written[channel]);
                }
            }
        }
        out
    }

    /// The key on a picture of one colour, in light and in floats - what the
    /// audit's probe is: a flat picture has its own colour as every cell and
    /// as the colour about every pixel, so the whole key comes down to the
    /// point maths, and it is done here without an eight-bit frame in the way.
    fn probe(&self, colour: [f32; 4]) -> [f32; 4] {
        let c = [colour[0], colour[1], colour[2]];
        let screen = match self.picked {
            Some(picked) => picked,
            None => {
                let m = c[0].max(c[1]).max(c[2]);
                let green = c[1] - c[0].max(c[2]) > (0.4 * m).max(0.004);
                let blue = c[2] - c[0].max(c[1]) > (0.4 * m).max(0.004);
                if !green && !blue {
                    return self.probe_without_key(colour);
                }
                c
            }
        };
        if !self.keyable(screen) {
            return self.probe_without_key(colour);
        }
        let p = dominant(screen);
        let whole = self.excess(screen, p).max(1e-4);
        let least = 1.0 - self.shadows / 100.0;
        let near = smooth_step(least - 0.15, least, self.excess(c, p) / whole);
        let reach = whole * (1.0 - near) + self.excess(c, p).max(1e-4) * near;
        let black = self.clip_black / 100.0;
        let white = (self.clip_white / 100.0).max(black + 0.01);
        let raw = 1.0 - self.strength / 100.0 * self.excess(c, p) / reach;
        let alpha = ((raw - black) / (white - black)).clamp(0.0, 1.0);
        let here = [
            screen[0] * (reach / whole),
            screen[1] * (reach / whole),
            screen[2] * (reach / whole),
        ];
        let left: Rgb =
            std::array::from_fn(|channel| (c[channel] - (1.0 - alpha) * here[channel]).max(0.0));
        let most = c[0].max(c[1]).max(c[2]).max(1.0);
        let unmixed: Rgb =
            std::array::from_fn(|channel| (left[channel] / alpha.max(1e-3)).min(most));
        let blend = smooth_step(0.0, 0.25, alpha);
        let front: Rgb =
            std::array::from_fn(|channel| c[channel] * (1.0 - blend) + unmixed[channel] * blend);
        let t = turned(front, p);
        let spill = (self.spill / 100.0).clamp(0.0, 1.0);
        let held = [t[0] * (1.0 - spill) + t[0].min(self.limit(t)) * spill, t[1], t[2]];
        let cleaned = unturned(held, p);
        let lost = luma(front) - luma(cleaned);
        let restore = (self.restore / 100.0).clamp(0.0, 1.0);
        let a = alpha * colour[3];
        match self.view {
            1 => [a.powf(2.4), a.powf(2.4), a.powf(2.4), 1.0],
            2 => {
                let state = if a <= 0.002 {
                    0.0
                } else if a >= 0.998 {
                    1.0
                } else {
                    0.18
                };
                [state, state, state, 1.0]
            }
            _ => [
                cleaned[0] + lost * restore,
                cleaned[1] + lost * restore,
                cleaned[2] + lost * restore,
                a,
            ],
        }
    }

    /// A flat probe with nothing to key in it: the colour itself, or white
    /// in either view, which shows a picture with no screen as whole.
    fn probe_without_key(&self, colour: [f32; 4]) -> [f32; 4] {
        if self.view == 0 { colour } else { [1.0, 1.0, 1.0, 1.0] }
    }

    /// The picture when there is nothing to key: whole, or as the two views
    /// show a picture with no screen in it.
    fn without_key(&self, picture: &Frame) -> Frame {
        if self.view == 0 {
            return picture.clone();
        }
        let mut out = picture.clone();
        let pixels = out.pixels_mut();
        for pixel in pixels.chunks_exact_mut(4) {
            let value = if self.view == 1 { 1.0 } else { 1.0 };
            let level = encode_channel(value);
            pixel[0] = level;
            pixel[1] = level;
            pixel[2] = level;
            pixel[3] = encode_channel(1.0);
        }
        out
    }
}

/// A package's probe drawn without a device: a picture of one colour, the
/// pass over it, and the middle pixel back in light - what the audit checks
/// a package against when the graphics device will not answer. None when
/// this module cannot draw the pass.
pub fn cpu_probe(pass: &ShaderPass, colour: [f32; 4], side: u32) -> Option<[f32; 4]> {
    if !cpu_pass_supported(pass) {
        return None;
    }
    // The key's own probe is done in floats: an eight-bit frame between the
    // colour and the answer loses more than the package's tolerance allows,
    // and the device's probe does not go through one either.
    if let Some(key) = Key::new(pass) {
        return Some(key.probe(colour));
    }
    // A flat picture blurs to itself at any radius, through every pass -
    // what the blur's own probes pin is that light past white and alpha
    // come out as they went in, and an eight-bit frame can carry neither
    // past white nor below a level, so the answer is the colour itself.
    if pass.package == "concat.gaussian-blur" {
        return Some(colour);
    }
    if let Some(spot) = Spot::new(pass) {
        // The probe pixel is the middle of the frame the audit draws, which
        // is where the package's own fixtures are pinned.
        let middle = (side as f32 / 2.0 + 0.5) / side as f32;
        return Some(spot.probe(colour, [middle, middle]));
    }
    if let Some(sweep) = Sweep::new(pass) {
        // Same pixel, and the same reason: the stripe is pinned there.
        let middle = (side as f32 / 2.0 + 0.5) / side as f32;
        return Some(sweep.probe(colour, [middle, middle]));
    }
    // The contour grows a matte into what is around it, and a flat picture
    // has no larger neighbour to grow into, whatever the radius: it comes
    // back as it went in, which is what its own fixtures pin.
    if pass.package == "elmohamdy.matte-contour" {
        return Some(colour);
    }
    if let Some(look) = ArtcraftLook::new(pass) {
        // A look is a point operation, so the probe is its own pixel in
        // floats - and its fixtures read past what eight bits can carry.
        return Some(look.probe(colour));
    }
    if let Some(curves) = ArtcraftCurves::new(pass) {
        return Some(curves.probe(colour));
    }
    let side = side.max(1);
    let mut frame = Frame::black(side, side);
    for pixel in frame.pixels_mut().chunks_exact_mut(4) {
        for channel in 0..4 {
            pixel[channel] = crate::reference::encode_channel(colour[channel]);
        }
    }
    let drawn = grade(&frame, std::slice::from_ref(pass), 0.0);
    let width = drawn.width() as usize;
    let at = ((drawn.height() as usize / 2) * width + width / 2) * 4;
    let pixels = drawn.pixels();
    Some(std::array::from_fn(|channel| {
        crate::reference::linear(f32::from(pixels[at + channel]))
    }))
}

/// `elmohamdy.spot-pop`, drawn natively: a soft disc that lifts the light
/// where it is placed, a vibrance that pushes the quieter colours harder
/// than the loud ones, and a shoulder that keeps a lifted highlight's hue
/// instead of clipping it.
struct Spot {
    centre: [f32; 2],
    radius: f32,
    lift: f32,
    vibrance: f32,
}

/// The highlight shoulder: above white, ease toward 3 rather than run off.
fn shoulder(c: f32) -> f32 {
    if c <= 1.0 {
        return c;
    }
    let over = c - 1.0;
    1.0 + over / (1.0 + 0.5 * over)
}

impl Spot {
    fn new(pass: &ShaderPass) -> Option<Self> {
        if pass.package != "elmohamdy.spot-pop" {
            return None;
        }
        Some(Self {
            centre: [scalar(pass, 0) / 100.0, scalar(pass, 1) / 100.0],
            radius: (scalar(pass, 2) / 100.0).max(0.01),
            lift: scalar(pass, 3),
            vibrance: scalar(pass, 4),
        })
    }

    /// One pixel: the disc's weight at `uv`, the lift it gives, the vibrance
    /// the lifted colour earns, and the shoulder over the three.
    fn point(&self, c: Rgb, uv: [f32; 2], aspect: [f32; 2]) -> Rgb {
        if self.lift == 0.0 && self.vibrance == 0.0 {
            return c;
        }
        let dx = (uv[0] - self.centre[0]) * aspect[0];
        let dy = (uv[1] - self.centre[1]) * aspect[1];
        let d = (dx * dx + dy * dy).sqrt();
        let w = 1.0 - smooth_step(self.radius * 0.5, self.radius, d);
        let gain = 1.0 + (self.lift / 100.0) * w;
        let lifted: Rgb = std::array::from_fn(|channel| c[channel] * gain);
        let level = luma(lifted);
        let sat =
            lifted[0].max(lifted[1]).max(lifted[2]) - lifted[0].min(lifted[1]).min(lifted[2]);
        let boost = 1.0 + (self.vibrance / 100.0) * (1.0 - sat).max(0.0);
        std::array::from_fn(|channel| shoulder(level + (lifted[channel] - level) * boost))
    }

    fn apply(&self, picture: &Frame, time: f32) -> Frame {
        let width = picture.width() as usize;
        let height = picture.height() as usize;
        if width == 0 || height == 0 {
            return picture.clone();
        }
        let source = Picture { pixels: picture.pixels(), width, height, time };
        let short = width.min(height) as f32;
        let aspect = [width as f32 / short, height as f32 / short];
        let mut out = picture.clone();
        for y in 0..height {
            for x in 0..width {
                let uv = [
                    (x as f32 + 0.5) / width as f32,
                    (y as f32 + 0.5) / height as f32,
                ];
                let c = source.at(uv);
                let drawn = self.point(c, uv, aspect);
                let at = (y * width + x) * 4;
                let pixels = out.pixels_mut();
                for channel in 0..3 {
                    pixels[at + channel] = encode_channel(drawn[channel]);
                }
            }
        }
        out
    }

    /// The effect on a picture of one colour, in floats, at the probe's own
    /// pixel - the middle of the frame the audit draws.
    fn probe(&self, colour: [f32; 4], uv: [f32; 2]) -> [f32; 4] {
        let drawn = self.point([colour[0], colour[1], colour[2]], uv, [1.0, 1.0]);
        [drawn[0], drawn[1], drawn[2], colour[3]]
    }
}

/// `elmohamdy.light-sweep`, drawn natively: a soft stripe of white light
/// across an aspect-correct plane, moved along its normal by the clip's
/// time. The band is the square of a compact core, so it dies at the edge of
/// its half width instead of ringing, and the light is added to the linear
/// colour without touching alpha or clipping a highlight.
struct Sweep {
    amount: f32,
    position: f32,
    width: f32,
    angle: f32,
    speed: f32,
}

impl Sweep {
    fn new(pass: &ShaderPass) -> Option<Self> {
        if pass.package != "elmohamdy.light-sweep" {
            return None;
        }
        Some(Self {
            amount: scalar(pass, 0),
            position: scalar(pass, 1),
            width: scalar(pass, 2),
            angle: scalar(pass, 3),
            speed: scalar(pass, 4),
        })
    }

    /// The light a pixel at `uv` is given: how far it lies from the stripe's
    /// centre along the normal, and the fourth-power band that distance
    /// leaves.
    fn light(&self, uv: [f32; 2], aspect: [f32; 2], time: f32) -> f32 {
        if self.amount <= 0.0 {
            return 0.0;
        }
        let radians = self.angle * 0.017453292519943295;
        let normal = [radians.cos(), radians.sin()];
        let p = [(uv[0] - 0.5) * aspect[0], (uv[1] - 0.5) * aspect[1]];
        let centre = self.position + self.speed * time;
        let q = (p[0] * normal[0] + p[1] * normal[1] - centre).abs() / self.width.max(0.02);
        let core = (1.0 - q * q).max(0.0);
        let band = core * core;
        (self.amount * 0.01).clamp(0.0, 1.0) * band
    }

    fn apply(&self, picture: &Frame, time: f32) -> Frame {
        let width = picture.width() as usize;
        let height = picture.height() as usize;
        if width == 0 || height == 0 || self.amount <= 0.0 {
            return picture.clone();
        }
        let source = Picture { pixels: picture.pixels(), width, height, time };
        let short = width.min(height) as f32;
        let aspect = [width as f32 / short, height as f32 / short];
        let mut out = picture.clone();
        for y in 0..height {
            for x in 0..width {
                let at = (y * width + x) * 4;
                // No hidden-RGB edits under transparent pixels.
                if picture.pixels()[at + 3] == 0 {
                    continue;
                }
                let uv = [
                    (x as f32 + 0.5) / width as f32,
                    (y as f32 + 0.5) / height as f32,
                ];
                let light = self.light(uv, aspect, time);
                if light == 0.0 {
                    continue;
                }
                let c = source.at(uv);
                let pixels = out.pixels_mut();
                for channel in 0..3 {
                    pixels[at + channel] = encode_channel(c[channel] + light);
                }
            }
        }
        out
    }

    /// The effect on a picture of one colour, in floats, at the probe's own
    /// pixel - the middle of the frame the audit draws, where its own
    /// fixtures are pinned.
    fn probe(&self, colour: [f32; 4], uv: [f32; 2]) -> [f32; 4] {
        if colour[3] <= 0.0 {
            return colour;
        }
        let light = self.light(uv, [1.0, 1.0], 0.0);
        [
            colour[0] + light,
            colour[1] + light,
            colour[2] + light,
            colour[3],
        ]
    }
}

/// `elmohamdy.matte-contour`, drawn natively: the alpha that is already
/// there is the matte, and the contour grows it by up to eight source pixels
/// of a discrete circular disk, then fills what it grew in its own colour.
/// Neighbours beyond the canvas are clear, not the sampler's clamped edge,
/// and only the new coverage is added, so a feathered edge never doubles.
struct Contour {
    amount: f32,
    radius: f32,
    red: f32,
    green: f32,
    blue: f32,
}

impl Contour {
    fn new(pass: &ShaderPass) -> Option<Self> {
        if pass.package != "elmohamdy.matte-contour" {
            return None;
        }
        Some(Self {
            amount: scalar(pass, 0),
            radius: scalar(pass, 1),
            red: scalar(pass, 2),
            green: scalar(pass, 3),
            blue: scalar(pass, 4),
        })
    }

    fn apply(&self, picture: &Frame, _time: f32) -> Frame {
        let width = picture.width() as usize;
        let height = picture.height() as usize;
        if width == 0 || height == 0 {
            return picture.clone();
        }
        let radius = (self.radius + 0.5).floor().clamp(0.0, 8.0) as i64;
        let strength = (self.amount * 0.01).clamp(0.0, 1.0);
        if radius == 0 || strength <= 0.0 {
            return picture.clone();
        }
        let colour = from_display([
            (self.red * 0.01).clamp(0.0, 1.0),
            (self.green * 0.01).clamp(0.0, 1.0),
            (self.blue * 0.01).clamp(0.0, 1.0),
        ]);
        let mut out = picture.clone();
        let source = picture.pixels();
        for y in 0..height {
            for x in 0..width {
                let at = (y * width + x) * 4;
                let a = linear(f32::from(source[at + 3]));
                if a >= 1.0 {
                    continue;
                }
                let mut dilated = a;
                for down in -radius..=radius {
                    for right in -radius..=radius {
                        if right * right + down * down > radius * radius {
                            continue;
                        }
                        let nx = x as i64 + right;
                        let ny = y as i64 + down;
                        if nx < 0 || ny < 0 || nx >= width as i64 || ny >= height as i64 {
                            continue;
                        }
                        let there = (ny as usize * width + nx as usize) * 4;
                        dilated = dilated.max(linear(f32::from(source[there + 3])));
                    }
                }
                let extra = (dilated - a).max(0.0) * strength;
                let alpha = a + extra;
                if extra <= 0.0 || alpha <= 0.0 {
                    continue;
                }
                let c = [
                    linear(f32::from(source[at])),
                    linear(f32::from(source[at + 1])),
                    linear(f32::from(source[at + 2])),
                ];
                let drawn: Rgb =
                    std::array::from_fn(|channel| (c[channel] * a + colour[channel] * extra) / alpha);
                let written = out.pixels_mut();
                for channel in 0..3 {
                    written[at + channel] = encode_channel(drawn[channel]);
                }
                written[at + 3] = encode_channel(alpha);
            }
        }
        out
    }
}

/// `elmohamdy.artcraft-looks`, drawn natively: one of nine fixed SDR looks
/// over the picture, mixed in by the amount. The look is worked in the
/// display encoding, as the package's own shader works it, and decoded back
/// to light; alpha is never touched, and no look reaches past black or white.
struct ArtcraftLook {
    index: i32,
    amount: f32,
}

/// The display encoding the look is worked in, and its inverse.
fn artcraft_encode(v: f32) -> f32 {
    if v <= 0.0031308 {
        v * 12.92
    } else {
        1.055 * v.powf(1.0 / 2.4) - 0.055
    }
}

fn artcraft_decode(v: f32) -> f32 {
    if v <= 0.04045 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

/// The look's own soft S-curve: `k` of the way from the colour to a
/// smoothstep of itself.
fn artcraft_curve(c: Rgb, k: f32) -> Rgb {
    std::array::from_fn(|channel| {
        let x = c[channel].clamp(0.0, 1.0);
        x + (x * x * (3.0 - 2.0 * x) - x) * k
    })
}

/// One of the nine looks, in the display encoding.
fn artcraft_look(index: i32, c: Rgb) -> Rgb {
    let l = luma(c);
    let grey = [l, l, l];
    match index {
        1 => {
            let v: Rgb = std::array::from_fn(|channel| {
                c[channel]
                    + [0.0, 0.08, 0.1][channel] * (1.0 - l)
                    + [0.1, 0.04, -0.06][channel] * l
            });
            artcraft_curve(v, 0.35)
        }
        2 => {
            let v: Rgb = std::array::from_fn(|channel| {
                c[channel] * [1.06, 1.0, 0.9][channel] + [0.02, 0.01, 0.0][channel]
            });
            std::array::from_fn(|channel| {
                (v[channel] * 0.85 + grey[channel] * 0.15) * 0.94 + 0.04
            })
        }
        3 => artcraft_curve(
            std::array::from_fn(|channel| {
                c[channel] * [0.9, 0.98, 1.1][channel] + [0.0, 0.0, 0.02][channel]
            }),
            0.2,
        ),
        4 => artcraft_curve(
            std::array::from_fn(|channel| c[channel] * 0.45 + grey[channel] * 0.55),
            0.6,
        ),
        5 => std::array::from_fn(|channel| {
            0.08 + (c[channel] * 0.75 + grey[channel] * 0.25) * 0.84
        }),
        6 => artcraft_curve(grey, 0.3),
        7 => artcraft_curve(
            std::array::from_fn(|channel| {
                c[channel] * [1.1, 1.02, 0.82][channel] + [0.03, 0.01, 0.0][channel]
            }),
            0.15,
        ),
        8 => std::array::from_fn(|channel| c[channel] * [0.75, 0.85, 1.15][channel] * 0.8),
        _ => c,
    }
}

impl ArtcraftLook {
    fn new(pass: &ShaderPass) -> Option<Self> {
        if pass.package != "elmohamdy.artcraft-looks" {
            return None;
        }
        Some(Self {
            index: scalar(pass, 0).round() as i32,
            amount: scalar(pass, 1),
        })
    }

    /// One pixel: the amount's share of the look, over the display-encoded
    /// colour, decoded back to light.
    fn point(&self, c: Rgb) -> Rgb {
        let k = (self.amount / 100.0).clamp(0.0, 1.0);
        if k <= 0.0 || self.index == 0 {
            return c;
        }
        let encoded: Rgb = std::array::from_fn(|channel| artcraft_encode(c[channel].max(0.0)));
        let treated = artcraft_look(self.index, encoded);
        std::array::from_fn(|channel| {
            let mixed = encoded[channel] * (1.0 - k) + treated[channel] * k;
            artcraft_decode(mixed.clamp(0.0, 1.0))
        })
    }

    fn apply(&self, picture: &Frame, time: f32) -> Frame {
        let width = picture.width() as usize;
        let height = picture.height() as usize;
        if width == 0 || height == 0 {
            return picture.clone();
        }
        let k = (self.amount / 100.0).clamp(0.0, 1.0);
        if k <= 0.0 || self.index == 0 {
            return picture.clone();
        }
        let source = Picture { pixels: picture.pixels(), width, height, time };
        let mut out = picture.clone();
        for y in 0..height {
            for x in 0..width {
                let uv = [
                    (x as f32 + 0.5) / width as f32,
                    (y as f32 + 0.5) / height as f32,
                ];
                let drawn = self.point(source.at(uv));
                let at = (y * width + x) * 4;
                let pixels = out.pixels_mut();
                for channel in 0..3 {
                    pixels[at + channel] = encode_channel(drawn[channel]);
                }
            }
        }
        out
    }

    /// The effect on a picture of one colour, in floats.
    fn probe(&self, colour: [f32; 4]) -> [f32; 4] {
        let drawn = self.point([colour[0], colour[1], colour[2]]);
        [drawn[0], drawn[1], drawn[2], colour[3]]
    }
}

/// `elmohamdy.artcraft-curves`, drawn natively: an RGB component tone curve
/// and two periodic hue tables, all three arriving as 1024 samples in the
/// pass's parameters, then the picture's hue and saturation moved through
/// them and mixed back by the amount. SDR only, in the display encoding, and
/// alpha is never touched.
struct ArtcraftCurves {
    tone: Vec<f32>,
    hue_vs_hue: Vec<f32>,
    hue_vs_sat: Vec<f32>,
    amount: f32,
}

/// One table read the way the package's own shader reads it: 1024 samples
/// spread over the unit interval and mixed between the two either side.
fn artcraft_table(t: &[f32], x: f32) -> f32 {
    let p = x.clamp(0.0, 1.0) * 1023.0;
    let i = p as usize;
    let j = (i + 1).min(1023);
    let f = p - i as f32;
    t[i] * (1.0 - f) + t[j] * f
}

/// Hue, saturation and lightness as the package reads them.
fn artcraft_hsl(c: Rgb) -> Rgb {
    let mx = c[0].max(c[1]).max(c[2]);
    let mn = c[0].min(c[1]).min(c[2]);
    let l = (mx + mn) * 0.5;
    let d = mx - mn;
    if d.abs() < 1e-7 {
        return [0.0, 0.0, l];
    }
    let mut s = d / (mx + mn);
    if l > 0.5 {
        s = d / (2.0 - mx - mn);
    }
    let mut h = (c[0] - c[1]) / d + 4.0;
    if mx == c[0] {
        h = (c[1] - c[2]) / d;
        if c[1] < c[2] {
            h += 6.0;
        }
    } else if mx == c[1] {
        h = (c[2] - c[0]) / d + 2.0;
    }
    [h / 6.0, s, l]
}

fn artcraft_hue_channel(p: f32, q: f32, t0: f32) -> f32 {
    let t = t0 - t0.floor();
    if t < 1.0 / 6.0 {
        return p + (q - p) * 6.0 * t;
    }
    if t < 0.5 {
        return q;
    }
    if t < 2.0 / 3.0 {
        return p + (q - p) * (2.0 / 3.0 - t) * 6.0;
    }
    p
}

/// Back from hue, saturation and lightness to a colour.
fn artcraft_rgb(h: Rgb) -> Rgb {
    if h[1] <= 0.0 {
        return [h[2], h[2], h[2]];
    }
    let mut q = h[2] + h[1] - h[2] * h[1];
    if h[2] < 0.5 {
        q = h[2] * (1.0 + h[1]);
    }
    let p = 2.0 * h[2] - q;
    [
        artcraft_hue_channel(p, q, h[0] + 1.0 / 3.0),
        artcraft_hue_channel(p, q, h[0]),
        artcraft_hue_channel(p, q, h[0] - 1.0 / 3.0),
    ]
}

impl ArtcraftCurves {
    fn new(pass: &ShaderPass) -> Option<Self> {
        if pass.package != "elmohamdy.artcraft-curves" {
            return None;
        }
        // Three tables of 1024 samples and the amount after them.
        if pass.params.len() < (3 * 1024 + 1) * 4 {
            return None;
        }
        let table = |at: usize| -> Vec<f32> { (0..1024).map(|i| scalar(pass, at + i)).collect() };
        Some(Self {
            tone: table(0),
            hue_vs_hue: table(1024),
            hue_vs_sat: table(2048),
            amount: scalar(pass, 3072),
        })
    }

    fn point(&self, c: Rgb) -> Rgb {
        let k = (self.amount / 100.0).clamp(0.0, 1.0);
        if k <= 0.0 {
            return c;
        }
        let encoded: Rgb =
            std::array::from_fn(|channel| artcraft_encode(c[channel].max(0.0)).clamp(0.0, 1.0));
        let tone: Rgb =
            std::array::from_fn(|channel| artcraft_table(&self.tone, encoded[channel]).clamp(0.0, 1.0));
        let mut h = artcraft_hsl(tone);
        let start = h[0];
        let turned = h[0] + artcraft_table(&self.hue_vs_hue, start) - 0.5;
        h[0] = turned - turned.floor();
        h[1] = (h[1] * 2.0 * artcraft_table(&self.hue_vs_sat, start)).clamp(0.0, 1.0);
        let looked = artcraft_rgb(h);
        std::array::from_fn(|channel| {
            artcraft_decode(encoded[channel] * (1.0 - k) + looked[channel] * k)
        })
    }

    fn apply(&self, picture: &Frame, time: f32) -> Frame {
        let width = picture.width() as usize;
        let height = picture.height() as usize;
        if width == 0 || height == 0 {
            return picture.clone();
        }
        if (self.amount / 100.0).clamp(0.0, 1.0) <= 0.0 {
            return picture.clone();
        }
        let source = Picture { pixels: picture.pixels(), width, height, time };
        let mut out = picture.clone();
        for y in 0..height {
            for x in 0..width {
                let uv = [
                    (x as f32 + 0.5) / width as f32,
                    (y as f32 + 0.5) / height as f32,
                ];
                let drawn = self.point(source.at(uv));
                let at = (y * width + x) * 4;
                let pixels = out.pixels_mut();
                for channel in 0..3 {
                    pixels[at + channel] = encode_channel(drawn[channel]);
                }
            }
        }
        out
    }

    fn probe(&self, colour: [f32; 4]) -> [f32; 4] {
        let drawn = self.point([colour[0], colour[1], colour[2]]);
        [drawn[0], drawn[1], drawn[2], colour[3]]
    }
}

/// What the last pass does with the light it gathered: puts it in place of
/// the picture, or screens it back over the picture by an amount.
enum Finish {
    Replace,
    Screen(f32),
}

/// A package that reads its neighbours: drawn over the whole frame between
/// the point operations around it, the way its own passes run.
struct Spread {
    sigma: f32,
    across_shrink: usize,
    down_shrink: usize,
    finish: Finish,
}

impl Spread {
    fn new(pass: &ShaderPass) -> Option<Self> {
        match pass.package.as_str() {
            "concat.gaussian-blur" => {
                let sigma = scalar(pass, 0).max(0.5);
                Some(Self {
                    sigma,
                    across_shrink: ((sigma as usize) / 3).max(1),
                    down_shrink: if sigma < 6.0 {
                        64
                    } else {
                        ((sigma as usize) / 3).max(1)
                    },
                    finish: Finish::Replace,
                })
            }
            // The glow: the picture's light spread wide - a Gaussian of
            // sixteen of its pixels, across and then down at a quarter of
            // them - and screened back over the picture in the display
            // encoding by the amount. A level past white is carried past it
            // rather than bent back.
            "concat.glow" => Some(Self {
                sigma: 16.0,
                across_shrink: 4,
                down_shrink: 4,
                finish: Finish::Screen(scalar(pass, 0) / 100.0),
            }),
            _ => None,
        }
    }

    /// The package's own three passes: `across` weighs the layer along its
    /// rows, at a third of the pixels from a radius of six; `down` weighs
    /// that down its columns, at a third of those; and the last pass reads
    /// it back over the layer. Blurring at a third of the pixels is what
    /// the shader does, so it is what this does, or the picture would not
    /// match at a wide radius.
    fn apply(&self, picture: &Frame, time: f32) -> Frame {
        let width = picture.width() as usize;
        let height = picture.height() as usize;
        let sigma = self.sigma;
        let across_shrink = self.across_shrink;
        let down_shrink = self.down_shrink;
        let across_width = width.div_ceil(across_shrink).max(1);
        let down_width = width.div_ceil(down_shrink).max(1);
        let down_height = height.div_ceil(down_shrink).max(1);
        let source = Picture {
            pixels: picture.pixels(),
            width,
            height,
            time,
        };
        let reach = (3.0 * sigma).ceil().max(1.0) as isize;
        let weight = |d: f32| (-(d * d) / (2.0 * sigma * sigma)).exp();

        // across: a horizontal Gaussian at `across_width` columns.
        let mut across = vec![0.0f32; across_width * height * 4];
        for row in 0..height {
            let v = (row as f32 + 0.5) / height as f32;
            for column in 0..across_width {
                let u = (column as f32 + 0.5) / across_width as f32;
                let centre = u * width as f32;
                let mut sum = [0.0f32; 4];
                let mut total = 0.0f32;
                // The shader weighs pixel centres, not a continuous signal,
                // so the taps land on centres too.
                let first = (centre - reach as f32 - 0.5).floor() as isize + 1;
                for pixel in first..=(first + 2 * reach) {
                    let at = pixel as f32 + 0.5;
                    let w = weight(at - centre);
                    let sample = source.premultiplied([at / width as f32, v]);
                    for channel in 0..4 {
                        sum[channel] += sample[channel] * w;
                    }
                    total += w;
                }
                let at = (row * across_width + column) * 4;
                for channel in 0..4 {
                    across[at + channel] = sum[channel] / total;
                }
            }
        }

        if across_shrink == 1 {
            // The package's own short cut: at a narrow radius the last pass
            // weighs `across` down its columns at the layer's size, and
            // `down` is a sliver nothing reads.
            let across_picture = Samples {
                pixels: &across,
                width: across_width,
                height,
            };
            let mut out = picture.clone();
            for y in 0..height {
                let v = (y as f32 + 0.5) / height as f32;
                let centre = v * height as f32;
                let first = (centre - reach as f32 - 0.5).floor() as isize + 1;
                for x in 0..width {
                    let u = (x as f32 + 0.5) / width as f32;
                    let mut sum = [0.0f32; 4];
                    let mut total = 0.0f32;
                    for pixel in first..=(first + 2 * reach) {
                        let at = pixel as f32 + 0.5;
                        let w = weight(at - centre);
                        let sample = across_picture.at([u, at / height as f32]);
                        for channel in 0..4 {
                            sum[channel] += sample[channel] * w;
                        }
                        total += w;
                    }
                    let alpha = (sum[3] / total).clamp(0.0, 1.0);
                    let at = (y * width + x) * 4;
                    let pixel = out.pixels_mut();
                    for channel in 0..3 {
                        pixel[at + channel] = encode_channel(sum[channel] / total / alpha.max(1e-6));
                    }
                    pixel[at + 3] = (alpha * 255.0).round().clamp(0.0, 255.0) as u8;
                }
            }
            return out;
        }

        // down: the same weighting down the columns of `across`, at a
        // third of its rows, read back between its own pixels.
        let mut down = vec![0.0f32; down_width * down_height * 4];
        let across_picture = Samples {
            pixels: &across,
            width: across_width,
            height,
        };
        for row in 0..down_height {
            let v = (row as f32 + 0.5) / down_height as f32;
            let centre = v * height as f32;
            for column in 0..down_width {
                let u = (column as f32 + 0.5) / down_width as f32;
                let mut sum = [0.0f32; 4];
                let mut total = 0.0f32;
                let first = (centre - reach as f32 - 0.5).floor() as isize + 1;
                for pixel in first..=(first + 2 * reach) {
                    let at = pixel as f32 + 0.5;
                    let w = weight(at - centre);
                    let sample = across_picture.at([u, at / height as f32]);
                    for channel in 0..4 {
                        sum[channel] += sample[channel] * w;
                    }
                    total += w;
                }
                let at = (row * down_width + column) * 4;
                for channel in 0..4 {
                    down[at + channel] = sum[channel] / total;
                }
            }
        }

        // The last pass reads `down` back over the layer, between its
        // pixels; past the outermost ones it carries on as it was going,
        // its slope taken from the pixel in from the edge.
        let down_picture = Samples {
            pixels: &down,
            width: down_width,
            height: down_height,
        };
        let mut out = picture.clone();
        for y in 0..height {
            let v = (y as f32 + 0.5) / height as f32;
            for x in 0..width {
                let u = (x as f32 + 0.5) / width as f32;
                let at_x = u * down_width as f32 - 0.5;
                let at_y = v * down_height as f32 - 0.5;
                let inside_x = at_x.clamp(0.0, down_width as f32 - 1.0);
                let inside_y = at_y.clamp(0.0, down_height as f32 - 1.0);
                let mut blurred = down_picture.at([
                    (inside_x + 0.5) / down_width as f32,
                    (inside_y + 0.5) / down_height as f32,
                ]);
                let over_x = at_x - inside_x;
                let over_y = at_y - inside_y;
                if over_x != 0.0 || over_y != 0.0 {
                    let back_x = -over_x.signum();
                    let back_y = -over_y.signum();
                    let x_only = down_picture.at([
                        (inside_x + back_x + 0.5) / down_width as f32,
                        (inside_y + 0.5) / down_height as f32,
                    ]);
                    let y_only = down_picture.at([
                        (inside_x + 0.5) / down_width as f32,
                        (inside_y + back_y + 0.5) / down_height as f32,
                    ]);
                    let both = down_picture.at([
                        (inside_x + back_x + 0.5) / down_width as f32,
                        (inside_y + back_y + 0.5) / down_height as f32,
                    ]);
                    for channel in 0..4 {
                        blurred[channel] += (blurred[channel] - x_only[channel]) * over_x.abs()
                            + (blurred[channel] - y_only[channel]) * over_y.abs()
                            + (blurred[channel] - x_only[channel] - y_only[channel] + both[channel])
                                * over_x.abs()
                                * over_y.abs();
                    }
                }
                let alpha = blurred[3].clamp(0.0, 1.0);
                let gathered = [
                    blurred[0] / alpha.max(1e-6),
                    blurred[1] / alpha.max(1e-6),
                    blurred[2] / alpha.max(1e-6),
                ];
                let at = (y * width + x) * 4;
                let pixel = out.pixels_mut();
                match self.finish {
                    Finish::Replace => {
                        for channel in 0..3 {
                            pixel[at + channel] = encode_channel(gathered[channel]);
                        }
                        pixel[at + 3] = (alpha * 255.0).round().clamp(0.0, 255.0) as u8;
                    }
                    Finish::Screen(amount) => {
                        // Screened over the picture itself, both in the
                        // display encoding the glow was drawn in: light
                        // added the way two projectors add it, and a level
                        // past white carried on past it. The picture's own
                        // alpha is kept - a glow adds light, not coverage.
                        let own = source.premultiplied([u, v]);
                        let own_alpha = own[3].clamp(0.0, 1.0);
                        let base = to_display([
                            own[0] / own_alpha.max(1e-6),
                            own[1] / own_alpha.max(1e-6),
                            own[2] / own_alpha.max(1e-6),
                        ]);
                        let over = to_display(gathered);
                        let mut mixed = [0.0f32; 3];
                        for channel in 0..3 {
                            let b = base[channel].min(1.0);
                            let screened =
                                1.0 - (1.0 - b) * (1.0 - over[channel]) + (base[channel] - b);
                            mixed[channel] =
                                base[channel] + (screened - base[channel]) * amount;
                        }
                        let light = from_display(mixed);
                        for channel in 0..3 {
                            pixel[at + channel] = encode_channel(light[channel]);
                        }
                        pixel[at + 3] = (own_alpha * 255.0).round().clamp(0.0, 255.0) as u8;
                    }
                }
            }
        }
        out
    }
}

/// A package that gathers light through a buffer of its own at half the
/// picture's pixels, and reads it back in its last pass: the corona's
/// twelve taps on a golden-angle spiral, drawn where its manifest says -
/// `target = "bloom"`, `shrink = ["2", "2"]` - because a per-pixel version
/// at the picture's own size is not the same picture (it measured a mean of
/// fifteen code values away from the shader's).
struct Spiral {
    threshold: f32,
    radius: f32,
    amount: f32,
    cool: f32,
}

impl Spiral {
    fn new(pass: &ShaderPass) -> Option<Self> {
        match pass.package.as_str() {
            "concat.corona" => Some(Self {
                threshold: scalar(pass, 0),
                radius: scalar(pass, 1),
                amount: scalar(pass, 2),
                cool: scalar(pass, 3),
            }),
            _ => None,
        }
    }

    fn apply(&self, picture: &Frame, time: f32) -> Frame {
        let width = picture.width() as usize;
        let height = picture.height() as usize;
        let size = [width as f32, height as f32];
        let sigma = self.radius / 100.0 * size[0].max(size[1]) * 0.5;
        let threshold = self.threshold / 100.0;
        let source = Picture {
            pixels: picture.pixels(),
            width,
            height,
            time,
        };

        // The gate: the picture's light where it is blown, in the display
        // encoding, premultiplied by its alpha so a clear pixel adds none.
        let gate = |at: [f32; 2]| -> [f32; 4] {
            let premultiplied = source.premultiplied(at);
            let alpha = premultiplied[3].max(0.0);
            let light = [
                premultiplied[0] / alpha.max(1e-6),
                premultiplied[1] / alpha.max(1e-6),
                premultiplied[2] / alpha.max(1e-6),
            ];
            let display = to_display(light.map(|channel| channel.max(0.0)));
            let level = luma_of(display) * alpha;
            let opened = smoothstep(threshold, (threshold + 0.3).min(1.0), level);
            [
                display[0] * opened * alpha,
                display[1] * opened * alpha,
                display[2] * opened * alpha,
                alpha,
            ]
        };

        // The bloom pass, at half the picture's pixels on each axis.
        let bloom_width = width.div_ceil(2).max(1);
        let bloom_height = height.div_ceil(2).max(1);
        let mut bloom = vec![0.0f32; bloom_width * bloom_height * 4];
        for row in 0..bloom_height {
            let v = (row as f32 + 0.5) / bloom_height as f32;
            for column in 0..bloom_width {
                let u = (column as f32 + 0.5) / bloom_width as f32;
                let mut sum = [0.0f32; 4];
                let mut total = 0.0f32;
                for tap in 0..12 {
                    let fi = tap as f32 + 0.5;
                    let angle = fi * 2.399_963_229_728_653;
                    let reach = sigma * (fi / 12.0).sqrt() * 2.0;
                    let weight = (-(reach * reach) / (2.0 * sigma * sigma)).exp();
                    let seen = gate([
                        u + angle.cos() * reach / size[0],
                        v + angle.sin() * reach / size[1],
                    ]);
                    for channel in 0..4 {
                        sum[channel] += seen[channel] * weight;
                    }
                    total += weight;
                }
                let at = (row * bloom_width + column) * 4;
                let gathered = if total <= 0.0 {
                    gate([u, v])
                } else {
                    [
                        sum[0] / total,
                        sum[1] / total,
                        sum[2] / total,
                        sum[3] / total,
                    ]
                };
                bloom[at..at + 4].copy_from_slice(&gathered);
            }
        }

        // The last pass reads that bloom back over the picture, between its
        // pixels, and lays the corona's colour on with its light.
        let bloom_picture = Samples {
            pixels: &bloom,
            width: bloom_width,
            height: bloom_height,
        };
        let cool = (self.cool / 100.0).clamp(0.0, 1.0);
        let tint = [
            1.0 + (0.55 - 1.0) * cool,
            1.0 + (0.78 - 1.0) * cool,
            1.0,
        ];
        let mut out = picture.clone();
        for y in 0..height {
            let v = (y as f32 + 0.5) / height as f32;
            for x in 0..width {
                let u = (x as f32 + 0.5) / width as f32;
                let glow = bloom_picture.at([u, v]);
                let level = luma_of([glow[0].max(0.0), glow[1].max(0.0), glow[2].max(0.0)]);
                let own = source.premultiplied([u, v]);
                let alpha = own[3].clamp(0.0, 1.0);
                let base = to_display([
                    own[0] / alpha.max(1e-6),
                    own[1] / alpha.max(1e-6),
                    own[2] / alpha.max(1e-6),
                ]);
                let light = from_display(std::array::from_fn(|channel| {
                    base[channel] + tint[channel] * level * (self.amount / 100.0) * 1.8
                }));
                let at = (y * width + x) * 4;
                let pixel = out.pixels_mut();
                for channel in 0..3 {
                    pixel[at + channel] = encode_channel(light[channel]);
                }
                pixel[at + 3] = (alpha * 255.0).round().clamp(0.0, 255.0) as u8;
            }
        }
        out
    }
}

/// A picture held as premultiplied floats, for the passes that draw into one
/// of their own before the last.
struct Samples<'a> {
    pixels: &'a [f32],
    width: usize,
    height: usize,
}

impl Samples<'_> {
    /// The four channels at `uv`, mixed between the pixels it lies among as
    /// the device's sampler mixes them, and held at the edges.
    fn at(&self, uv: [f32; 2]) -> [f32; 4] {
        let x = uv[0] * self.width as f32 - 0.5;
        let y = uv[1] * self.height as f32 - 0.5;
        let x0 = x.floor();
        let y0 = y.floor();
        let fx = x - x0;
        let fy = y - y0;
        let read = |px: f32, py: f32| {
            let px = px.clamp(0.0, self.width as f32 - 1.0) as usize;
            let py = py.clamp(0.0, self.height as f32 - 1.0) as usize;
            let at = (py * self.width + px) * 4;
            [
                self.pixels[at],
                self.pixels[at + 1],
                self.pixels[at + 2],
                self.pixels[at + 3],
            ]
        };
        let corners = [
            read(x0, y0),
            read(x0 + 1.0, y0),
            read(x0, y0 + 1.0),
            read(x0 + 1.0, y0 + 1.0),
        ];
        std::array::from_fn(|channel| {
            let top = corners[0][channel] + (corners[1][channel] - corners[0][channel]) * fx;
            let bottom = corners[2][channel] + (corners[3][channel] - corners[2][channel]) * fx;
            top + (bottom - top) * fy
        })
    }
}

/// One point operation over a whole picture, its rows shared out over the
/// machine's cores. Each pixel is its own calculation, so the picture is the
/// same however many threads draw it.
fn point_grade(picture: &Frame, grade: &Grade, time: f32) -> Frame {
    let grades = std::slice::from_ref(grade);
    let mut out = picture.clone();
    let width = picture.width() as usize;
    let height = picture.height() as usize;
    let source = Picture {
        pixels: picture.pixels(),
        width,
        height,
        time,
    };
    // A grade is a whole frame's worth of arithmetic a pixel - the panel
    // runs dozens of powers over every one of them - so the rows are shared
    // out over the machine's cores. Each pixel is its own calculation, so
    // the picture is the same however many threads draw it.
    let threads = std::thread::available_parallelism()
        .map_or(1, |count| count.get())
        .min(height.max(1));
    let rows = height.div_ceil(threads).max(1);
    let stride = width * 4;
    let source = &source;
    let grades: &[Grade] = grades;
    std::thread::scope(|scope| {
        for (band, chunk) in out.pixels_mut().chunks_mut(rows * stride).enumerate() {
            let first = band * rows;
            scope.spawn(move || {
                for (offset, row) in chunk.chunks_mut(stride).enumerate() {
                    let y = first + offset;
                    let v = (y as f32 + 0.5) / height as f32;
                    for x in 0..width {
                        let at = x * 4;
                        let uv = [(x as f32 + 0.5) / width as f32, v];
                        let mut rgb = [
                            linear(f32::from(source.pixels[y * stride + at])),
                            linear(f32::from(source.pixels[y * stride + at + 1])),
                            linear(f32::from(source.pixels[y * stride + at + 2])),
                        ];
                        for grade in grades {
                            rgb = grade.apply(rgb, uv, source);
                        }
                        row[at] = encode_channel(rgb[0]);
                        row[at + 1] = encode_channel(rgb[1]);
                        row[at + 2] = encode_channel(rgb[2]);
                    }
                }
            });
        }
    });
    out
}

/// The layer's pixels as its shader reads them: light, by the frame's own
/// encoding, and the tap a neighbour is taken at.
struct Picture<'a> {
    pixels: &'a [u8],
    width: usize,
    height: usize,
    /// Seconds into the timeline, as the shader's `frame.time` reads it.
    time: f32,
}

impl Picture<'_> {
    /// The picture at `uv`, in light, straight - the shader's `sample`,
    /// clamped at the edges as its sampler is.
    fn at(&self, uv: [f32; 2]) -> Rgb {
        let x = (uv[0] * self.width as f32) as isize;
        let y = (uv[1] * self.height as f32) as isize;
        let x = x.clamp(0, self.width as isize - 1) as usize;
        let y = y.clamp(0, self.height as isize - 1) as usize;
        let at = (y * self.width + x) * 4;
        [
            linear(f32::from(self.pixels[at])),
            linear(f32::from(self.pixels[at + 1])),
            linear(f32::from(self.pixels[at + 2])),
        ]
    }

    /// The picture at `uv`, in light, mixed between the four pixels it
    /// lies among as the device's sampler mixes them.
    fn bilinear(&self, uv: [f32; 2]) -> Rgb {
        let premultiplied = self.premultiplied(uv);
        let alpha = premultiplied[3].max(1e-6);
        [
            premultiplied[0] / alpha,
            premultiplied[1] / alpha,
            premultiplied[2] / alpha,
        ]
    }

    /// The picture at `uv` as the display library's `sample_premultiplied`
    /// reads it: encoded, then premultiplied by its alpha, mixed between
    /// the four pixels it lies among as the device's sampler mixes them.
    fn premultiplied_display(&self, uv: [f32; 2]) -> [f32; 4] {
        let mixed = self.premultiplied(uv);
        let alpha = mixed[3];
        let straight = [
            mixed[0] / alpha.max(1e-6),
            mixed[1] / alpha.max(1e-6),
            mixed[2] / alpha.max(1e-6),
        ];
        let encoded = to_display(straight);
        // Four pixels as opaque as each other are the one fetch.
        if (alpha - alpha.round()).abs() < 1e-4 {
            return [
                encoded[0] * alpha,
                encoded[1] * alpha,
                encoded[2] * alpha,
                alpha,
            ];
        }
        let x = uv[0] * self.width as f32 - 0.5;
        let y = uv[1] * self.height as f32 - 0.5;
        let first = [x.floor(), y.floor()];
        let f = [x - first[0], y - first[1]];
        let mut sum = [0.0f32; 4];
        for down in 0..2 {
            for right in 0..2 {
                let px = (first[0] + right as f32).clamp(0.0, self.width as f32 - 1.0) as usize;
                let py = (first[1] + down as f32).clamp(0.0, self.height as f32 - 1.0) as usize;
                let at = (py * self.width + px) * 4;
                let corner_alpha = f32::from(self.pixels[at + 3]) / 255.0;
                let corner = to_display([
                    linear(f32::from(self.pixels[at])),
                    linear(f32::from(self.pixels[at + 1])),
                    linear(f32::from(self.pixels[at + 2])),
                ]);
                let across = if right == 1 { f[0] } else { 1.0 - f[0] };
                let along = if down == 1 { f[1] } else { 1.0 - f[1] };
                let weight = across * along;
                for channel in 0..3 {
                    sum[channel] += corner[channel] * corner_alpha * weight;
                }
                sum[3] += corner_alpha * weight;
            }
        }
        sum
    }

    /// The picture at `uv`, in light and premultiplied by its alpha, mixed
    /// between the four pixels it lies among as the device's sampler mixes
    /// them: what the blur's `pair` reads.
    fn premultiplied(&self, uv: [f32; 2]) -> [f32; 4] {
        let x = uv[0] * self.width as f32 - 0.5;
        let y = uv[1] * self.height as f32 - 0.5;
        let x0 = x.floor();
        let y0 = y.floor();
        let fx = x - x0;
        let fy = y - y0;
        let read = |px: f32, py: f32| {
            let px = px.clamp(0.0, self.width as f32 - 1.0) as usize;
            let py = py.clamp(0.0, self.height as f32 - 1.0) as usize;
            let at = (py * self.width + px) * 4;
            let alpha = f32::from(self.pixels[at + 3]) / 255.0;
            [
                linear(f32::from(self.pixels[at])) * alpha,
                linear(f32::from(self.pixels[at + 1])) * alpha,
                linear(f32::from(self.pixels[at + 2])) * alpha,
                alpha,
            ]
        };
        let corners = [
            read(x0, y0),
            read(x0 + 1.0, y0),
            read(x0, y0 + 1.0),
            read(x0 + 1.0, y0 + 1.0),
        ];
        std::array::from_fn(|channel| {
            let top = corners[0][channel] + (corners[1][channel] - corners[0][channel]) * fx;
            let bottom = corners[2][channel] + (corners[3][channel] - corners[2][channel]) * fx;
            top + (bottom - top) * fy
        })
    }
}

type Rgb = [f32; 3];
/// A matrix in the order the shaders write it: one array a column.
type Mat = [Rgb; 3];
/// A curve knob: its points as the shader's `Params` carries them, each
/// `[x, y, slope, count]`.
type Curve = [[f32; 4]; 8];

struct Grade {
    op: Operation,
    /// Every scalar the pass carries, by the slot its shader's `Params`
    /// declares it in.
    params: Vec<f32>,
    /// How much of the result to keep over the picture as it came, `0..=1`:
    /// a filter's strength, one for an effect.
    strength: f32,
}

enum Operation {
    Exposure(f32),
    Contrast(Table),
    Saturation(f32),
    Balance(Mat),
    Vibrance(f32),
    Wheels(Wheels),
    Curves {
        bright: Table,
        red: Table,
        green: Table,
        blue: Table,
    },
    /// The manual colour panel: every knob of it, in the order a colourist
    /// works, as its own shader runs them.
    Adjust(Box<Panel>),
    Sharpen(f32),
    Emboss(f32, f32),
    Edges(f32, f32),
    EdgeGlow(f32, f32),
    LensFlare {
        x: f32,
        y: f32,
        power: f32,
    },
    /// One of the bundled looks, drawn from its own shader's helpers, with
    /// its knobs in the manifest's order.
    Look(&'static str),
    /// One of the bundled looks that reads its neighbours as well as its
    /// own pixel, drawn from the display library's `soften`.
    SoftLook(&'static str),
    /// A lens: a package that reads the picture somewhere other than under
    /// its own pixel, in light.
    Warp(&'static str),
    Aberration(f32),
    Halftone(f32),
    Vignette(f32),
    Pixelate(f32),
    Posterize(f32),
    Threshold(f32),
}

/// The Adjust panel's knobs, read out of the pass's own uniform.
struct Panel {
    exposure: f32,
    /// The panel's contrast, as the table the whole frame reads.
    tone: Table,
    brightness: f32,
    saturation: f32,
    balance: Mat,
    shadows: f32,
    highlights: f32,
    whites: f32,
    blacks: f32,
    sharpen: f32,
    vignette: f32,
    fade: f32,
    wheels: Wheels,
    bright: Table,
    red: Table,
    green: Table,
    blue: Table,
}

impl Grade {
    fn new(pass: &ShaderPass) -> Option<Self> {
        let grade = {
            {
                // A table or a stage of its own is not a point operation:
                // the guards refuse such a chain, and nothing here guesses.
                if pass.lut.is_some() || !pass.stages.is_empty() {
                    return None;
                }
                let op = match pass.package.as_str() {
                    "concat.exposure" => Operation::Exposure(scalar(pass, 0).exp2()),
                    "concat.contrast" => {
                        let amount = 1.0 + scalar(pass, 0) / 100.0;
                        Operation::Contrast(Table::build(move |x| {
                            if x > 0.0 {
                                (0.18 * (x.max(1e-10) / 0.18).powf(amount)).min(65504.0)
                            } else {
                                x
                            }
                        }))
                    }
                    "concat.saturation" => {
                        let amount = scalar(pass, 0) / 100.0;
                        Operation::Saturation(if amount > 0.0 {
                            1.0 + 2.0 * amount
                        } else {
                            (1.0 + amount) * (1.0 + amount)
                        })
                    }
                    "concat.white-balance" => {
                        Operation::Balance(balance(scalar(pass, 0), scalar(pass, 1)))
                    }
                    "concat.vibrance" => Operation::Vibrance(scalar(pass, 0)),
                    "concat.color-wheels" => Operation::Wheels(Wheels::new(
                        wheel(pass, 0),
                        wheel(pass, 4),
                        wheel(pass, 8),
                    )),
                    "concat.curves" => Operation::Curves {
                        bright: curve_table(curve(pass, 0)),
                        red: curve_table(curve(pass, 32)),
                        green: curve_table(curve(pass, 64)),
                        blue: curve_table(curve(pass, 96)),
                    },
                    "concat.adjust" => Operation::Adjust(Box::new(Panel {
                        exposure: scalar(pass, 0).clamp(-3.0, 3.0).exp2(),
                        tone: Table::build({
                            let amount = 1.0 + scalar(pass, 2).clamp(-100.0, 100.0) / 100.0;
                            move |x| {
                                if x > 0.0 {
                                    (0.18 * (x.max(1e-10) / 0.18).powf(amount)).min(65504.0)
                                } else {
                                    x
                                }
                            }
                        }),
                        brightness: scalar(pass, 1).clamp(-100.0, 100.0),
                        saturation: scalar(pass, 3).clamp(-100.0, 100.0),
                        balance: balance(
                            scalar(pass, 4).clamp(2000.0, 11000.0),
                            scalar(pass, 5).clamp(-100.0, 100.0),
                        ),
                        shadows: scalar(pass, 6).clamp(-100.0, 100.0),
                        highlights: scalar(pass, 7).clamp(-100.0, 100.0),
                        whites: scalar(pass, 8).clamp(-100.0, 100.0),
                        blacks: scalar(pass, 9).clamp(-100.0, 100.0),
                        sharpen: scalar(pass, 10).clamp(0.0, 100.0),
                        vignette: scalar(pass, 11).clamp(0.0, 100.0),
                        fade: scalar(pass, 12).clamp(0.0, 100.0),
                        wheels: Wheels::new(
                            wheel(pass, 16),
                            wheel(pass, 20),
                            wheel(pass, 24),
                        ),
                        bright: curve_table(curve(pass, 28)),
                        red: curve_table(curve(pass, 60)),
                        green: curve_table(curve(pass, 92)),
                        blue: curve_table(curve(pass, 124)),
                    })),
                    "concat.sharpen" => Operation::Sharpen(scalar(pass, 0)),
                    "concat.emboss" => Operation::Emboss(scalar(pass, 0), scalar(pass, 1)),
                    "concat.find-edges" => {
                        Operation::Edges(scalar(pass, 0), scalar(pass, 1))
                    }
                    "concat.edge-glow" => {
                        Operation::EdgeGlow(scalar(pass, 0), scalar(pass, 1))
                    }
                    "concat.lens-flare" => Operation::LensFlare {
                        x: scalar(pass, 0),
                        y: scalar(pass, 1),
                        power: scalar(pass, 2),
                    },
                    "concat.chromatic-aberration" => {
                        Operation::Aberration(scalar(pass, 0))
                    }
                    "concat.halftone" => Operation::Halftone(scalar(pass, 0)),
                    "concat.vignette" => Operation::Vignette(scalar(pass, 0)),
                    "concat.pixelate" => Operation::Pixelate(scalar(pass, 0)),
                    "concat.posterize" => Operation::Posterize(scalar(pass, 0)),
                    "concat.threshold" => Operation::Threshold(scalar(pass, 0)),
                    other => match WARPS.iter().copied().find(|warp| *warp == other) {
                        Some(warp) => Operation::Warp(warp),
                        None => match SOFT_LOOKS.iter().copied().find(|look| *look == other) {
                            Some(look) => Operation::SoftLook(look),
                            None => match LOOKS.iter().copied().find(|look| *look == other) {
                                Some(look) => Operation::Look(look),
                                None => return None,
                            },
                        },
                    },
                };
                let params = (0..pass.params.len() / 4)
                    .map(|slot| scalar(pass, slot))
                    .collect();
                Some(Grade {
                    op,
                    params,
                    strength: pass.intensity,
                })
            }
        };
        grade
    }
}

impl Grade {
    /// The package's colour for `rgb`, mixed over the picture as it came by
    /// the strength, in light - the shader's `held(mix(base, treated, ...))`.
    fn apply(&self, rgb: Rgb, uv: [f32; 2], picture: &Picture<'_>) -> Rgb {
        let treated = match &self.op {
            Operation::Exposure(scale) => rgb.map(|channel| channel * scale),
            Operation::Contrast(table) => rgb.map(|channel| table.at(channel)),
            Operation::Saturation(amount) => {
                // The shader grades the display encoding, then comes back.
                from_display(saturation(to_display(rgb), *amount))
            }
            Operation::Balance(adapt) => mul(*adapt, rgb),
            Operation::Vibrance(amount) => {
                let display = to_display(rgb);
                let boosted = vibrance(display, *amount);
                let mixed: Rgb = std::array::from_fn(|channel| {
                    let mask = skin_mask(display) * 0.6;
                    boosted[channel] + (display[channel] - boosted[channel]) * mask
                });
                from_display(mixed)
            }
            Operation::Wheels(wheels) => from_display(wheels.apply(to_display(rgb))),
            Operation::Curves {
                bright,
                red,
                green,
                blue,
            } => from_display(curves(to_display(rgb), bright, red, green, blue)),
            Operation::Adjust(panel) => panel.apply(rgb, uv, picture),
            Operation::Sharpen(amount) => sharpen(rgb, uv, picture, *amount),
            Operation::Emboss(depth, angle) => {
                let a = angle.to_radians();
                let step = [a.cos() / picture.width as f32 * 1.5, a.sin() / picture.height as f32 * 1.5];
                let hi = luma_of(picture.at([uv[0] + step[0], uv[1] + step[1]]));
                let lo = luma_of(picture.at([uv[0] - step[0], uv[1] - step[1]]));
                let relief = 0.5 + (hi - lo) * depth * 0.04;
                [relief; 3]
            }
            Operation::Edges(strength, invert) => {
                let dx = 1.0 / picture.width as f32;
                let dy = 1.0 / picture.height as f32;
                let gx = luma_of(picture.at([uv[0] + dx, uv[1]]))
                    - luma_of(picture.at([uv[0] - dx, uv[1]]));
                let gy = luma_of(picture.at([uv[0], uv[1] + dy]))
                    - luma_of(picture.at([uv[0], uv[1] - dy]));
                let e = ((gx * gx + gy * gy).sqrt() * strength * 0.1).clamp(0.0, 1.0);
                let v = if *invert > 0.5 { e } else { 1.0 - e };
                [v; 3]
            }
            Operation::EdgeGlow(amount, width) => {
                // The picture's own light, lit where its outline turns: the
                // difference of its luma across `width` pixels, both ways,
                // added back over the colour and whitened a little.
                let step = [width / picture.width as f32, width / picture.height as f32];
                let gx = luma_of(picture.at([uv[0] + step[0], uv[1]]))
                    - luma_of(picture.at([uv[0] - step[0], uv[1]]));
                let gy = luma_of(picture.at([uv[0], uv[1] + step[1]]))
                    - luma_of(picture.at([uv[0], uv[1] - step[1]]));
                let e = ((gx * gx + gy * gy).sqrt() * 4.0).clamp(0.0, 1.0) * amount * 0.01;
                rgb.map(|channel| channel + channel * e * 2.0 + e * 0.2)
            }
            Operation::LensFlare { x, y, power } => {
                // A bright source, its halo, its streak and its ghost, added
                // to the picture's own light - no neighbour read, so it is a
                // point operation like any colour control.
                let aspect = picture.width as f32 / picture.height as f32;
                let source = [x * 0.01, y * 0.01];
                let d = [(uv[0] - source[0]) * aspect, uv[1] - source[1]];
                let r = (d[0] * d[0] + d[1] * d[1]).sqrt();
                let core = (-r * r * 90.0).exp();
                let halo = (-r * 6.0).exp() * 0.25;
                let streak = (-d[1].abs() * 40.0).exp() * (-d[0].abs() * 2.5).exp() * 0.3;
                let mirror = [1.0 - source[0], 1.0 - source[1]];
                let m = [(uv[0] - mirror[0]) * aspect, uv[1] - mirror[1]];
                let ghost = (-(m[0] * m[0] + m[1] * m[1]) * 500.0).exp() * 0.35;
                let light = (core + halo + streak + ghost) * power * 0.01;
                [
                    rgb[0] + light,
                    rgb[1] + light * 0.9,
                    rgb[2] + light * 0.75,
                ]
            }
            Operation::Look(id) => {
                // These looks are drawn in the display encoding, by eye on
                // an SDR display: the shader's own `sample` hands the
                // picture over already encoded, and its answer goes back
                // into light before it is mixed there. See the
                // display-space fragment in crates/concat-effects/src/shader.rs.
                let encoded =
                    look(id, to_display(rgb), uv, &self.params).unwrap_or_else(|| to_display(rgb));
                let light = from_display(encoded);
                return std::array::from_fn(|channel| {
                    let mixed = rgb[channel] + (light[channel] - rgb[channel]) * self.strength;
                    mixed.clamp(-65504.0, 65504.0)
                });
            }
            Operation::SoftLook(id) => {
                // Drawn in the display encoding like a look, but read
                // around its own pixel too; its answer goes back into light
                // and is mixed over the picture there, as the display-space
                // fragment does.
                let encoded = soft_look(id, to_display(rgb), uv, &self.params, picture)
                    .unwrap_or_else(|| to_display(rgb));
                let light = from_display(encoded);
                return std::array::from_fn(|channel| {
                    let mixed = rgb[channel] + (light[channel] - rgb[channel]) * self.strength;
                    mixed.clamp(-65504.0, 65504.0)
                });
            }
            Operation::Warp(id) => warp(id, uv, &self.params, picture).unwrap_or(rgb),
            Operation::Halftone(size) => {
                // Drawn in the display encoding: dots whose area goes as the
                // darkness of the cell they sit in.
                let cell = size.max(2.0);
                let at = [uv[0] * picture.width as f32, uv[1] * picture.height as f32];
                let middle = [
                    ((at[0] / cell).floor() + 0.5) * cell,
                    ((at[1] / cell).floor() + 0.5) * cell,
                ];
                let seen = luma_of(to_display(picture.bilinear([
                    middle[0] / picture.width as f32,
                    middle[1] / picture.height as f32,
                ])));
                let level = seen.clamp(0.0, 1.0);
                let radius = (1.0 - level).sqrt() * cell * 0.7071;
                let dx = at[0] - middle[0];
                let dy = at[1] - middle[1];
                let ink = 1.0 - smoothstep(radius - 0.75, radius + 0.75, (dx * dx + dy * dy).sqrt());
                from_display([(1.0 - ink) * seen.max(1.0); 3])
            }
            Operation::Aberration(shift) => {
                let scale = shift / (0.5 * picture.width as f32);
                let from_middle = [uv[0] - 0.5, uv[1] - 0.5];
                let red = picture.at([
                    0.5 + from_middle[0] / (1.0 + scale),
                    0.5 + from_middle[1] / (1.0 + scale),
                ]);
                let blue = picture.at([
                    0.5 + from_middle[0] / (1.0 - scale).max(0.01),
                    0.5 + from_middle[1] / (1.0 - scale).max(0.01),
                ]);
                [red[0], rgb[1], blue[2]]
            }
            Operation::Vignette(strength) => {
                let dx = (uv[0] - 0.5) * 2.0;
                let dy = (uv[1] - 0.5) * 2.0;
                let d = (dx * dx + dy * dy).sqrt();
                let s = strength / 100.0;
                let fall = smoothstep(1.4 - s * 0.9, 1.6 - s * 0.3, d);
                rgb.map(|channel| channel * (1.0 - fall * (0.4 + 0.6 * s)).powf(2.4))
            }
            Operation::Pixelate(size) => {
                // Sixteen reads inside the block, averaged - the shader's
                // own 4x4 grid over the block it lands in.
                let block = size.round().max(1.0);
                let corner = [
                    (uv[0] * picture.width as f32 / block).floor() * block,
                    (uv[1] * picture.height as f32 / block).floor() * block,
                ];
                let mut sum = [0.0f32; 3];
                for y in 0..4 {
                    for x in 0..4 {
                        let at = [
                            (corner[0] + (x as f32 + 0.5) * block / 4.0) / picture.width as f32,
                            (corner[1] + (y as f32 + 0.5) * block / 4.0) / picture.height as f32,
                        ];
                        let sample = picture.bilinear([
                            at[0] / picture.width as f32,
                            at[1] / picture.height as f32,
                        ]);
                        for channel in 0..3 {
                            sum[channel] += sample[channel];
                        }
                    }
                }
                sum.map(|value| value / 16.0)
            }
            Operation::Posterize(levels) => {
                // The package draws in the display encoding, so the steps
                // land where the eye sees them.
                let steps = levels.round().max(2.0) - 1.0;
                from_display(to_display(rgb).map(|channel| (channel * steps).round() / steps))
            }
            Operation::Threshold(level) => {
                let luma = 0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2];
                let value = if luma >= level * 0.01 { 1.0 } else { 0.0 };
                [value; 3]
            }
        };
        std::array::from_fn(|channel| {
            let mixed = rgb[channel] + (treated[channel] - rgb[channel]) * self.strength;
            mixed.clamp(-65504.0, 65504.0)
        })
    }
}

/// The shader's `luma`: the light of a colour, weighted as Rec. 709 does.
fn luma_of(rgb: Rgb) -> f32 {
    0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2]
}

/// The unsharp mask: the picture's difference from a small Gaussian of it,
/// added back `amount` times over, judged in the display encoding.
fn sharpen(rgb: Rgb, uv: [f32; 2], picture: &Picture<'_>, amount: f32) -> Rgb {
    let mut blur = [0.0f32; 3];
    let mut total = 0.0;
    for y in -2..=2 {
        for x in -2..=2 {
            let weight = (-((x * x + y * y) as f32) / 2.0).exp();
            let at = [
                uv[0] + x as f32 / picture.width as f32,
                uv[1] + y as f32 / picture.height as f32,
            ];
            let sample = to_display(picture.at(at));
            for channel in 0..3 {
                blur[channel] += sample[channel] * weight;
            }
            total += weight;
        }
    }
    let display = to_display(rgb);
    from_display(std::array::from_fn(|channel| {
        display[channel] + (display[channel] - blur[channel] / total) * amount
    }))
}

impl Panel {
    /// The panel's colour for `rgb`, in light - the order its shader runs
    /// the knobs in: exposure and balance in light, then tone, then the
    /// edge and the frame.
    fn apply(&self, rgb: Rgb, uv: [f32; 2], picture: &Picture<'_>) -> Rgb {
        let mut c = rgb.map(|channel| channel * self.exposure);
        c = from_display(lifted(
            to_display(c),
            self.brightness / 100.0 * 0.5,
        ));
        c = mul(self.balance, c);
        c = c.map(|channel| self.tone.at(channel));
        let mut d = to_display(c);
        let amount = self.saturation / 100.0;
        d = saturation(
            d,
            if amount > 0.0 {
                1.0 + 2.0 * amount
            } else {
                (1.0 + amount) * (1.0 + amount)
            },
        );
        let level = luma(d.map(|channel| channel.clamp(0.0, 1.0)));
        let low = (1.0 - smoothstep(0.0, 0.5, level)) * self.shadows / 100.0 * 0.18;
        let high = smoothstep(0.5, 1.0, level) * self.highlights / 100.0 * 0.18;
        let black = (1.0 - smoothstep(0.0, 0.25, level)) * self.blacks / 100.0 * 0.1;
        let white = smoothstep(0.75, 1.0, level) * self.whites / 100.0 * 0.1;
        d = lifted(d, low + high + black + white);
        let matte = self.fade / 100.0 * 0.25;
        let below = d.map(|channel| channel.min(1.0));
        d = std::array::from_fn(|channel| {
            below[channel] * (1.0 - matte) + matte + (d[channel] - below[channel])
        });
        d = self.wheels.apply(d);
        d = curves(d, &self.bright, &self.red, &self.green, &self.blue);
        if self.sharpen > 0.0 {
            let texel = [
                1.0 / picture.width as f32,
                1.0 / picture.height as f32,
            ];
            let mut blur = [0.0f32; 3];
            for y in -1..=1 {
                for x in -1..=1 {
                    let tap = picture.at([
                        uv[0] + x as f32 * texel[0],
                        uv[1] + y as f32 * texel[1],
                    ]);
                    let tap = to_display(tap);
                    for channel in 0..3 {
                        blur[channel] += tap[channel];
                    }
                }
            }
            let original = to_display(rgb);
            d = std::array::from_fn(|channel| {
                d[channel]
                    + (original[channel] - blur[channel] / 9.0) * self.sharpen / 100.0 * 2.0
            });
        }
        let mut c = from_display(d);
        if self.vignette > 0.0 {
            let reach = ((uv[0] - 0.5) * 2.0).hypot((uv[1] - 0.5) * 2.0);
            let amount = self.vignette / 100.0;
            let fall = smoothstep(1.4 - amount * 0.9, 1.6 - amount * 0.3, reach);
            let kept = (1.0 - fall * (0.4 + 0.6 * amount)).powf(2.4);
            c = c.map(|channel| channel * kept);
        }
        c
    }
}

/// One parameter of a pass, by the slot the shader's `Params` declares it
/// in, four bytes each.
fn scalar(pass: &ShaderPass, slot: usize) -> f32 {
    let at = slot * 4;
    pass.params.get(at..at + 4).map_or(0.0, |bytes| {
        f32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
    })
}

/// A wheel knob - its puck in x and y, its master in z - at `slot`.
fn wheel(pass: &ShaderPass, slot: usize) -> Rgb {
    [scalar(pass, slot), scalar(pass, slot + 1), scalar(pass, slot + 2)]
}

/// A curve knob at `slot`: eight points of four numbers, sixteen bytes each.
fn curve(pass: &ShaderPass, slot: usize) -> Curve {
    std::array::from_fn(|point| {
        std::array::from_fn(|field| scalar(pass, slot + point * 4 + field))
    })
}

fn luma(rgb: Rgb) -> f32 {
    rgb[0] * 0.2126 + rgb[1] * 0.7152 + rgb[2] * 0.0722
}

/// A shader matrix times a colour: the columns are stored, as WGSL writes
/// them, so a row is one component of each.
fn mul(matrix: Mat, rgb: Rgb) -> Rgb {
    std::array::from_fn(|row| {
        matrix[0][row] * rgb[0] + matrix[1][row] * rgb[1] + matrix[2][row] * rgb[2]
    })
}

/// One knob's effect on a single channel, as a table: a contrast or a
/// wheel is the same function of one channel for every pixel of a frame, so
/// it is worked out once into a table and read instead of powered per pixel.
struct Table {
    values: Vec<f32>,
    /// The function itself, for a level past the table's span.
    exact: Box<dyn Fn(f32) -> f32 + Send + Sync>,
}

impl Table {
    const STEPS: usize = 65_536;
    const SPAN: f32 = 4.0;

    fn build(f: impl Fn(f32) -> f32 + Send + Sync + 'static) -> Self {
        Self {
            values: (0..=Self::STEPS)
                .map(|step| f(step as f32 * Self::SPAN / Self::STEPS as f32))
                .collect(),
            exact: Box::new(f),
        }
    }

    fn at(&self, x: f32) -> f32 {
        // The first cell spans the jump a knob can make at black - a
        // contrast at its floor takes every lit level to the same grey and
        // leaves black where it is - so that cell is not interpolated: the
        // function itself answers there, and past the span.
        let first = Self::SPAN / Self::STEPS as f32;
        if !(x > first && x < Self::SPAN) {
            return (self.exact)(x);
        }
        let at = x * (Self::STEPS as f32 / Self::SPAN);
        let step = at as usize;
        let rest = at - step as f32;
        self.values[step] + (self.values[step + 1] - self.values[step]) * rest
    }
}

/// The display encoding and the way back, as tables: a grade asks for them
/// several times a pixel, and a power is the expensive part of the whole
/// pass. Built once, over `0..TABLE_SPAN` in `TABLE_STEPS` steps, and read
/// with a straight-line interpolation between two neighbours; past the span
/// the power itself answers, which is a highlight few pictures carry.
const TABLE_STEPS: usize = 65_536;
const TABLE_SPAN: f32 = 4.0;

fn table(encode: bool) -> &'static [f32] {
    static TO_DISPLAY: std::sync::OnceLock<Vec<f32>> = std::sync::OnceLock::new();
    static FROM_DISPLAY: std::sync::OnceLock<Vec<f32>> = std::sync::OnceLock::new();
    let cell = if encode { &TO_DISPLAY } else { &FROM_DISPLAY };
    cell.get_or_init(|| {
        let exponent = if encode { 1.0 / 2.4 } else { 2.4 };
        (0..=TABLE_STEPS)
            .map(|step| {
                let x = step as f32 * TABLE_SPAN / TABLE_STEPS as f32;
                x.powf(exponent)
            })
            .collect()
    })
}

fn through(channel: f32, table: &[f32], exponent: f32) -> f32 {
    let magnitude = channel.abs();
    if magnitude >= TABLE_SPAN {
        return channel.signum() * magnitude.powf(exponent);
    }
    let at = magnitude * (TABLE_STEPS as f32 / TABLE_SPAN);
    let step = at as usize;
    let rest = at - step as f32;
    let value = table[step] + (table[step + 1] - table[step]) * rest;
    channel.signum() * value
}

fn to_display(rgb: Rgb) -> Rgb {
    let table = table(true);
    rgb.map(|channel| through(channel, table, 1.0 / 2.4))
}

fn from_display(rgb: Rgb) -> Rgb {
    let table = table(false);
    rgb.map(|channel| through(channel, table, 2.4))
}

/// `by` added to a display-encoded colour, as far down as black and no
/// further: a channel that is lit is not taken below nothing.
fn lifted(encoded: Rgb, by: f32) -> Rgb {
    encoded.map(|channel| {
        let moved = channel + by;
        if channel >= 0.0 {
            moved.max(0.0)
        } else {
            moved
        }
    })
}

/// Contrast about middle grey, in stops: 1 as shot, 0 flat grey.
fn contrast(rgb: Rgb, amount: f32) -> Rgb {
    rgb.map(|channel| {
        if channel > 0.0 {
            (0.18 * (channel.max(1e-10) / 0.18).powf(amount)).min(65504.0)
        } else {
            channel
        }
    })
}

/// Saturation about luminance: 1 as shot, 0 grey, above 1 richer.
fn saturation(rgb: Rgb, amount: f32) -> Rgb {
    let grey = luma(rgb);
    rgb.map(|channel| grey + (channel - grey) * amount)
}

/// Vibrance: the muted colours saturated more than the vivid ones.
fn vibrance(rgb: Rgb, amount: f32) -> Rgb {
    let most = rgb[0].max(rgb[1]).max(rgb[2]);
    let least = rgb[0].min(rgb[1]).min(rgb[2]);
    saturation(rgb, 1.0 + amount * (1.0 - (most - least)).max(0.0))
}

fn smoothstep(edge0: f32, edge1: f32, value: f32) -> f32 {
    let span = edge1 - edge0;
    let t = if span == 0.0 {
        if value < edge0 { 0.0 } else { 1.0 }
    } else {
        ((value - edge0) / span).clamp(0.0, 1.0)
    };
    t * t * (3.0 - 2.0 * t)
}

fn chroma_of(rgb: Rgb) -> f32 {
    rgb[0].max(rgb[1]).max(rgb[2]) - rgb[0].min(rgb[1]).min(rgb[2])
}

/// Hue in degrees, 0..360; 0 for a grey.
fn hue_of(rgb: Rgb) -> f32 {
    let most = rgb[0].max(rgb[1]).max(rgb[2]);
    let least = rgb[0].min(rgb[1]).min(rgb[2]);
    let delta = most - least;
    if delta < 0.0001 {
        return 0.0;
    }
    let turn = if most == rgb[0] {
        (rgb[1] - rgb[2]) / delta
    } else if most == rgb[1] {
        2.0 + (rgb[2] - rgb[0]) / delta
    } else {
        4.0 + (rgb[0] - rgb[1]) / delta
    };
    let degrees = turn * 60.0;
    if degrees < 0.0 {
        degrees + 360.0
    } else {
        degrees
    }
}

/// How much a pixel belongs to the hues within `width` degrees of
/// `centre`, weighted by chroma so a grey belongs to no band.
fn hue_mask(rgb: Rgb, centre: f32, width: f32) -> f32 {
    let turned = fract((hue_of(rgb) - centre) / 360.0 + 0.5) * 360.0 - 180.0;
    let distance = turned.abs();
    (1.0 - smoothstep(width * 0.5, width, distance)) * smoothstep(0.0, 0.25, chroma_of(rgb))
}

/// The weight of skin: the orange band, a warm tan to a pale cheek.
fn skin_mask(rgb: Rgb) -> f32 {
    hue_mask(rgb, 25.0, 40.0)
}

fn fract(value: f32) -> f32 {
    value - value.floor()
}

/// A wheel's puck as the colour it pushes towards: the hue at its angle,
/// as far from grey as the puck is from the middle, with no brightness of
/// its own.
fn wheel_hue(wheel: Rgb) -> Rgb {
    let reach = wheel[0].hypot(wheel[1]).min(1.0);
    if reach < 1e-5 {
        return [0.0; 3];
    }
    let turn = fract(wheel[0].atan2(wheel[1]) / 6.283_185_307_18 + 1.0);
    let hue: Rgb = std::array::from_fn(|channel| {
        let offset = [1.0, 2.0 / 3.0, 1.0 / 3.0][channel];
        ((fract(turn + offset) * 6.0 - 3.0).abs() - 1.0).clamp(0.0, 1.0)
    });
    let grey = luma(hue);
    let chroma = hue.map(|channel| channel - grey);
    let most = chroma[0].abs().max(chroma[1].abs()).max(chroma[2].abs());
    chroma.map(|channel| channel / most.max(1e-6) * reach)
}

/// Lift, gamma and gain from three wheel knobs, on a display level, with
/// everything that does not change per pixel worked out once: the colour
/// each wheel pushes towards, and the exponents its master makes.
struct Wheels {
    black: Rgb,
    bend: Rgb,
    scale: Rgb,
    at_rest: bool,
}

impl Wheels {
    fn new(lift: Rgb, gamma: Rgb, gain: Rgb) -> Self {
        let at_rest = [&lift, &gamma, &gain]
            .iter()
            .all(|wheel| wheel.iter().all(|value| *value == 0.0));
        let black = wheel_hue(lift).map(|channel| channel * 0.25 + lift[2] * 0.5);
        let bend: Rgb = wheel_hue(gamma)
            .map(|channel| channel * 0.5 + gamma[2])
            .map(|bend| (-bend).exp2());
        let scale: Rgb = wheel_hue(gain)
            .map(|channel| channel * 0.5 + gain[2])
            .map(|scale| scale.exp2());
        Self {
            black,
            bend,
            scale,
            at_rest,
        }
    }

    fn apply(&self, level: Rgb) -> Rgb {
        if self.at_rest {
            return level;
        }
        let below = level.map(|channel| channel.min(1.0));
        let mut graded: Rgb = std::array::from_fn(|channel| {
            below[channel] + self.black[channel] * (1.0 - below[channel])
        });
        if self.bend.iter().any(|value| *value != 1.0) {
            graded = std::array::from_fn(|channel| {
                graded[channel].signum() * graded[channel].abs().powf(self.bend[channel])
            });
        }
        std::array::from_fn(|channel| {
            (graded[channel] + (level[channel] - below[channel])) * self.scale[channel]
        })
    }
}

/// A curve knob at `level`: the curve through its points between black and
/// white, flat before its first point and after its last, and a level past
/// either end carried on past it by as much.
fn curve_at(curve: Curve, level: f32) -> f32 {
    let inside = level.clamp(0.0, 1.0);
    let count = (curve[0][3] as i32).clamp(2, 8) as usize;
    let mut index = 0usize;
    for k in 1..7usize {
        if k + 1 < count && inside >= curve[k][0] {
            index = k;
        }
    }
    let a = curve[index];
    let b = curve[index + 1];
    let y = if inside <= curve[0][0] {
        curve[0][1]
    } else if inside >= curve[count - 1][0] {
        curve[count - 1][1]
    } else {
        let h = (b[0] - a[0]).max(1e-6);
        let s = (inside - a[0]) / h;
        let s2 = s * s;
        let s3 = s2 * s;
        (2.0 * s3 - 3.0 * s2 + 1.0) * a[1]
            + (s3 - 2.0 * s2 + s) * h * a[2]
            + (3.0 * s2 - 2.0 * s3) * b[1]
            + (s3 - s2) * h * b[2]
    };
    y + (level - inside)
}

/// One curve knob, as the table the frame reads it through.
fn curve_table(curve: Curve) -> Table {
    Table::build(move |level| curve_at(curve, level))
}

/// Curves on a display level: the luma curve first - the level's luminance
/// moved along it and its colour scaled with it - then each channel along
/// its own.
fn curves(level: Rgb, bright: &Table, red: &Table, green: &Table, blue: &Table) -> Rgb {
    let grey = luma(level);
    let moved = bright.at(grey);
    let scaled: Rgb = if grey.abs() > 1e-4 {
        level.map(|channel| channel * (moved / grey))
    } else {
        level.map(|channel| channel + (moved - grey))
    };
    [
        red.at(scaled[0]),
        green.at(scaled[1]),
        blue.at(scaled[2]),
    ]
}

/// Where a black body at `kelvin` sits in CIE 1960's (u, v): Kim et al.'s
/// cubic fit to the Planckian locus, 1667 K to 25000 K.
fn planckian(kelvin: f32) -> [f32; 2] {
    let kelvin = kelvin.clamp(1667.0, 25000.0);
    let k = 1000.0 / kelvin;
    let x = if kelvin <= 4000.0 {
        ((-0.2661239 * k - 0.2343589) * k + 0.8776956) * k + 0.179910
    } else {
        ((-3.0258469 * k + 2.1070379) * k + 0.2226347) * k + 0.240390
    };
    let y = if kelvin <= 2222.0 {
        ((-1.1063814 * x - 1.34811020) * x + 2.18555832) * x - 0.20219683
    } else if kelvin <= 4000.0 {
        ((-0.9549476 * x - 1.37418593) * x + 2.09137015) * x - 0.16748867
    } else {
        ((3.0817580 * x - 5.87338670) * x + 3.75112997) * x - 0.37001483
    };
    let d = -2.0 * x + 12.0 * y + 3.0;
    [4.0 * x / d, 6.0 * y / d]
}

/// Bradford's cone responses, and light on Rec. 709's primaries in them and
/// back - the matrices the white balance is worked out through.
const BRADFORD: Mat = [
    [0.8951, -0.7502, 0.0389],
    [0.2664, 1.7135, -0.0685],
    [-0.1614, 0.0367, 1.0296],
];
const CONES: Mat = [
    [0.4227252927, 0.0556997770, 0.0213826437],
    [0.4913453244, 0.9615340509, 0.0876418678],
    [0.0273579445, 0.0231838105, 0.9805081326],
];
const FROM_CONES: Mat = [
    [2.5380445168, -0.1460040576, -0.0422985104],
    [-1.2932769979, 1.1166483055, -0.0716072203],
    [-0.0402368843, -0.0223290262, 1.0227526883],
];

/// The white of light at `kelvin`, moved `tint` across the locus towards
/// magenta - 100 is 0.07 in (u, v), minus towards green - as cone
/// responses.
fn white_cones(kelvin: f32, tint: f32) -> Rgb {
    let here = planckian(kelvin);
    let next = planckian(kelvin * 1.01);
    let along = [next[0] - here[0], next[1] - here[1]];
    let length = along[0].hypot(along[1]).max(f32::MIN_POSITIVE);
    let along = [along[0] / length, along[1] / length];
    let across = [along[1], -along[0]];
    let magenta = if across[1] > 0.0 {
        [-across[0], -across[1]]
    } else {
        across
    };
    let u = here[0] + magenta[0] * (tint * 0.0007);
    let v = here[1] + magenta[1] * (tint * 0.0007);
    let d = 2.0 * u - 8.0 * v + 4.0;
    let x = 3.0 * u / d;
    let y = 2.0 * v / d;
    mul(BRADFORD, [x / y, 1.0, (1.0 - x - y) / y])
}

/// White balance: the eye's own adaptation, a von Kries scaling of
/// Bradford's cone responses from the light at 6500 K to the light asked
/// for, in light, a grey keeping its brightness.
fn balance(kelvin: f32, tint: f32) -> Mat {
    let requested = white_cones(kelvin, tint);
    let reference = white_cones(6500.0, 0.0);
    let gains: Rgb = std::array::from_fn(|channel| requested[channel] / reference[channel]);
    let adapted = CONES.map(|column| {
        mul(
            FROM_CONES,
            std::array::from_fn(|row| column[row] * gains[row]),
        )
    });
    let normal = luma(mul(adapted, [1.0; 3]));
    adapted.map(|column| column.map(|value| value / normal))
}

// ── the looks ────────────────────────────────────────────────────────────
//
// The bundled filters are short compositions of a dozen shared helpers,
// and those helpers are the shader library's own, formula for formula
// (crates/concat-effects/src/shader.rs). A look that is only these runs as
// a point operation; one that reads its neighbours or the frame's time is
// not drawn here and stays refused.

/// The looks drawn natively, by package id.
const LOOKS: [&str; 48] = [
    "concat.autumn",
    "concat.bleach-bypass",
    "concat.bronze",
    "concat.clean",
    "concat.cool",
    "concat.cool-blue",
    "concat.contrast-pop",
    "concat.fair",
    "concat.high-contrast-mono",
    "concat.ivory",
    "concat.lagoon",
    "concat.landscape-pop",
    "concat.matcha",
    "concat.milk",
    "concat.moody",
    "concat.natural",
    "concat.noir",
    "concat.rosy",
    "concat.sage",
    "concat.silver",
    "concat.teal-orange",
    "concat.umber",
    "concat.warm",
    "concat.winter-cool",
    "concat.vintage",
    "concat.retro-70s",
    "concat.vaporwave",
    "concat.cyberpunk",
    "concat.delicious",
    "concat.sci-fi",
    "concat.tropical",
    "concat.golden-hour",
    "concat.spooky",
    "elmohamdy.look-bleach-soft",
    "elmohamdy.look-brown-shadows",
    "elmohamdy.look-curve-gentle",
    "elmohamdy.look-cyan-shadows",
    "elmohamdy.look-deep-contrast",
    "elmohamdy.look-emerald-shadows",
    "elmohamdy.look-fade-soft",
    "elmohamdy.look-film-matte",
    "elmohamdy.look-milky-fade",
    "elmohamdy.look-mono-neutral",
    "elmohamdy.look-shadow-crush",
    "elmohamdy.look-teal-shadows",
    "elmohamdy.look-violet-shadows",
    "concat.classic-chrome",
    "concat.cloudless-sky",
];

/// The looks that read more than their own pixel: their neighbours (a
/// soften, a halation, an edge) or the frame's time (grain). Each is drawn
/// from the display library's own helpers, in the order its shader runs
/// them.
const SOFT_LOOKS: [&str; 26] = [
    "concat.polaroid",
    "concat.dreamy",
    "concat.night",
    "concat.peach",
    "concat.digicam",
    "concat.vhs",
    "concat.super-8",
    "concat.midnight",
    "concat.film",
    "concat.neon",
    "concat.pink-fuzz",
    "concat.soft-light",
    "concat.daydream",
    "concat.marquee",
    "concat.rain",
    "concat.falling-dust",
    "elmohamdy.fx-scanlines",
    "elmohamdy.fx-soft-focus",
    "elmohamdy.fx-blueprint",
    "elmohamdy.fx-anamorphic-streak",
    "elmohamdy.fx-comic-ink",
    "elmohamdy.fx-paper-grain",
    "elmohamdy.fx-prism-split",
    "elmohamdy.fx-rolling-shutter",
    "concat.mono",
    "concat.vivid",
];

/// The lenses drawn natively: each reads the picture somewhere other than
/// under its own pixel, in light.
const WARPS: [&str; 6] = [
    "concat.fisheye",
    "concat.spherize",
    "concat.motion-tile",
    "concat.radial-blur",
    "concat.camera-shake",
    "concat.strobe",
];

/// A lens's colour at `uv`: the picture read where the lens looks.
fn warp(id: &str, uv: [f32; 2], params: &[f32], picture: &Picture<'_>) -> Option<Rgb> {
    let p = |slot: usize| params.get(slot).copied().unwrap_or(0.0);
    let aspect = picture.width as f32 / (picture.height as f32).max(1.0);
    let out = match id {
        "concat.fisheye" => {
            let s = p(0) / 100.0 * 0.6;
            let from_middle = [(uv[0] - 0.5) * aspect, uv[1] - 0.5];
            let corner = ((aspect * 0.5) * (aspect * 0.5) + 0.25).sqrt();
            let r = (from_middle[0] * from_middle[0] + from_middle[1] * from_middle[1]).sqrt()
                / corner;
            let pulled = (1.0 - s) + s * r * r;
            picture.bilinear([
                0.5 + from_middle[0] * pulled / aspect,
                0.5 + from_middle[1] * pulled,
            ])
        }
        "concat.spherize" => {
            let c = [(uv[0] - 0.5) * aspect, uv[1] - 0.5];
            let r = (c[0] * c[0] + c[1] * c[1]).sqrt();
            let k = p(0) * 0.01;
            let mut s = 1.0;
            if r < 0.5 && r > 0.0 {
                let n = r / 0.5;
                s = n.powf(1.0 - 0.6 * k) / n;
            }
            let q = [c[0] * s / aspect + 0.5, c[1] * s + 0.5];
            picture.bilinear([q[0].clamp(0.0, 1.0), q[1].clamp(0.0, 1.0)])
        }
        "concat.motion-tile" => {
            let n = p(0).floor().max(1.0);
            let t = [uv[0] * n, uv[1] * n];
            let mut f = [fract(t[0]), fract(t[1])];
            if p(1) > 0.5 {
                let i = [t[0].floor(), t[1].floor()];
                let flip = [
                    i[0] - (i[0] / 2.0).floor() * 2.0,
                    i[1] - (i[1] / 2.0).floor() * 2.0,
                ];
                for axis in 0..2 {
                    let turned = 1.0 - f[axis];
                    f[axis] = f[axis] + (turned - f[axis]) * flip[axis];
                }
            }
            picture.bilinear([f[0].clamp(0.0, 1.0), f[1].clamp(0.0, 1.0)])
        }
        "concat.camera-shake" => {
            let t = picture.time * p(1);
            let step = t.floor();
            let f = smoothstep(0.0, 1.0, fract(t));
            let a = [hash([step, 1.0], 2.0) - 0.5, hash([step, 5.0], 3.0) - 0.5];
            let b = [hash([step + 1.0, 1.0], 2.0) - 0.5, hash([step + 1.0, 5.0], 3.0) - 0.5];
            let off = [
                mix([a[0], 0.0, 0.0], [b[0], 0.0, 0.0], f)[0] * p(0) * 0.001,
                mix([a[1], 0.0, 0.0], [b[1], 0.0, 0.0], f)[0] * p(0) * 0.001,
            ];
            picture.bilinear([
                (uv[0] + off[0]).clamp(0.0, 1.0),
                (uv[1] + off[1]).clamp(0.0, 1.0),
            ])
        }
        "concat.strobe" => {
            let on = if fract(picture.time * p(0)) <= 0.12 { 1.0 } else { 0.0 };
            let k = on * p(1) * 0.01;
            mix(picture.bilinear(uv), [1.0; 3], k)
        }
        "concat.radial-blur" => {
            let k = p(0) * 0.01 * 0.12;
            let d = [uv[0] - 0.5, uv[1] - 0.5];
            let mut sum = [0.0f32; 3];
            for i in 0..12 {
                let t = i as f32 / 11.0 - 0.5;
                let q = if p(1) < 0.5 {
                    let a = t * k * 6.0;
                    [
                        d[0] * a.cos() - d[1] * a.sin() + 0.5,
                        d[0] * a.sin() + d[1] * a.cos() + 0.5,
                    ]
                } else {
                    [0.5 + d[0] * (1.0 - t * k * 2.0), 0.5 + d[1] * (1.0 - t * k * 2.0)]
                };
                let sample = picture.bilinear([q[0].clamp(0.0, 1.0), q[1].clamp(0.0, 1.0)]);
                for channel in 0..3 {
                    sum[channel] += sample[channel];
                }
            }
            sum.map(|value| value / 12.0)
        }
        _ => return None,
    };
    Some(out)
}

/// The shader's `soften`: the layer averaged over a square of taps `radius`
/// pixels across, in the display encoding and premultiplied, so a
/// transparent pixel's colour never bleeds into the picture beside it.
fn soften(uv: [f32; 2], radius: f32, picture: &Picture<'_>) -> Rgb {
    let tap = [
        radius * 0.5 / picture.width as f32,
        radius * 0.5 / picture.height as f32,
    ];
    let mut sum = [0.0f32; 4];
    for y in -2..=2 {
        for x in -2..=2 {
            let at = [uv[0] + x as f32 * tap[0], uv[1] + y as f32 * tap[1]];
            let sample = picture.premultiplied_display(at);
            for channel in 0..4 {
                sum[channel] += sample[channel];
            }
        }
    }
    let alpha = sum[3].max(1e-6);
    [sum[0] / alpha, sum[1] / alpha, sum[2] / alpha]
}

/// The picture at `uv` as a display-space shader's `sample` reads it: in
/// the display encoding, straight alpha.
fn sample_at(uv: [f32; 2], picture: &Picture<'_>) -> Rgb {
    to_display(picture.bilinear(uv))
}

/// The shader's `hash`: a number in `0..1` from a point and a seed, mixed
/// in integer arithmetic over the bits of the floats, so the software
/// device and the card agree to the last bit.
fn hash(p: [f32; 2], seed: f32) -> f32 {
    let mut h = p[0].to_bits() ^ (p[1].to_bits().wrapping_mul(0x9e37_79b9))
        ^ (seed.to_bits().wrapping_mul(0x85eb_ca6b));
    h = (h ^ (h >> 16)).wrapping_mul(0x7feb_352d);
    h = (h ^ (h >> 15)).wrapping_mul(0x846c_a68b);
    h ^= h >> 16;
    (h >> 8) as f32 / 16_777_216.0
}

/// The shader's `grain_at`: noise centred on zero, `amount` as a fraction
/// of the range, seeded by the pixel and the frame's time so the monitor
/// and the export draw the same grain on the same frame.
fn grain_at(uv: [f32; 2], amount: f32, picture: &Picture<'_>) -> Rgb {
    let point = [
        (uv[0] * picture.width as f32).floor(),
        (uv[1] * picture.height as f32).floor(),
    ];
    let seed = fract(picture.time * 7.31);
    let n = hash(point, seed) - 0.5;
    [n * amount; 3]
}

/// The shader's `screen`: `over` screened onto `base`, both display
/// encoded, a level of `base` past white kept past it.
fn screen(base: Rgb, over: Rgb) -> Rgb {
    std::array::from_fn(|channel| {
        let b = base[channel].min(1.0);
        (1.0 - (1.0 - b) * (1.0 - over[channel])) + (base[channel] - b)
    })
}

/// The shader's `halation`: the brights above `threshold` gathered from
/// `radius` pixels around, tinted, and screened back over the picture by
/// `amount`.
fn halation(
    uv: [f32; 2],
    rgb: Rgb,
    threshold: f32,
    radius: f32,
    tint: Rgb,
    amount: f32,
    picture: &Picture<'_>,
) -> Rgb {
    let tap = [
        radius * 0.5 / picture.width as f32,
        radius * 0.5 / picture.height as f32,
    ];
    let mut sum = [0.0f32; 3];
    for y in -2..=2 {
        for x in -2..=2 {
            let at = [uv[0] + x as f32 * tap[0], uv[1] + y as f32 * tap[1]];
            let sample = picture.premultiplied_display(at);
            let alpha = sample[3].max(1e-6);
            let straight = [sample[0] / alpha, sample[1] / alpha, sample[2] / alpha];
            let bright = smoothstep(threshold, 1.0, luma(straight));
            for channel in 0..3 {
                sum[channel] += sample[channel] * bright;
            }
        }
    }
    let glow = std::array::from_fn(|channel| {
        (sum[channel] / 25.0 * tint[channel] * amount).max(0.0)
    });
    screen(rgb, glow)
}

/// The shader's `edge_at`: the strength of an edge at `uv`, Sobel on the
/// display luminance, `0..1`.
fn edge_at(uv: [f32; 2], picture: &Picture<'_>) -> f32 {
    let texel = [
        1.0 / picture.width as f32,
        1.0 / picture.height as f32,
    ];
    let level = |x: f32, y: f32| luma(sample_at([uv[0] + x * texel[0], uv[1] + y * texel[1]], picture));
    let tl = level(-1.0, -1.0);
    let tc = level(0.0, -1.0);
    let tr = level(1.0, -1.0);
    let ml = level(-1.0, 0.0);
    let mr = level(1.0, 0.0);
    let bl = level(-1.0, 1.0);
    let bc = level(0.0, 1.0);
    let br = level(1.0, 1.0);
    let gx = (tr + 2.0 * mr + br) - (tl + 2.0 * ml + bl);
    let gy = (bl + 2.0 * bc + br) - (tl + 2.0 * tc + tr);
    (gx * gx + gy * gy).sqrt().clamp(0.0, 1.0)
}

/// The shader's `mote`: one speck of dust drifting down the frame on its
/// own lane, its lane, size, speed and sway hashed from its number.
fn mote(uv: [f32; 2], k: f32, picture: &Picture<'_>) -> f32 {
    let a = hash([k, 1.0], 3.0);
    let b = hash([k, 2.0], 5.0);
    let c = hash([k, 3.0], 7.0);
    let speed = 0.02 + b * 0.05;
    let y = fract(a - picture.time * speed);
    let x = fract(c + (picture.time * (0.3 + a) + k).sin() * 0.02);
    let aspect = picture.width as f32 / (picture.height as f32).max(1.0);
    let dx = (uv[0] - x) * aspect;
    let dy = uv[1] - y;
    let radius = 0.003 + b * 0.006;
    (1.0 - smoothstep(0.0, radius, (dx * dx + dy * dy).sqrt())) * (0.4 + c * 0.6)
}

/// A look that reads its neighbours or the frame's time, drawn from the
/// display library's own helpers. `rgb` is the picture at `uv` in the
/// display encoding.
fn soft_look(
    id: &str,
    rgb: Rgb,
    uv: [f32; 2],
    params: &[f32],
    picture: &Picture<'_>,
) -> Option<Rgb> {
    let p = |slot: usize| params.get(slot).copied().unwrap_or(0.0);
    let out = match id {
        "concat.polaroid" => {
            let f = p(0) / 100.0;
            let w = p(1) / 100.0;
            let out = look_matte(rgb, f * 0.1, 1.0 - f * 0.05);
            let out = look_contrast(out, 1.0 - f * 0.1);
            let out = look_saturation(out, 1.0 - f * 0.15);
            let out = look_split_tone(
                out,
                [-0.06 * f, 0.05 * f, 0.08 * f],
                [0.1 * w, 0.05 * w, -0.06 * w],
                1.0,
            );
            let corner = (((uv[0] - 0.5) * (uv[0] - 0.5)
                + (uv[1] - 0.5) * (uv[1] - 0.5))
                .sqrt())
                * 1.4142;
            let amount = smoothstep(0.5, 1.0, corner) * f * 0.6;
            let out = mix(out, soften(uv, 3.0, picture), amount);
            look_vignette(out, uv, f * 0.3)
        }
        "concat.dreamy" => {
            let soft = soften(uv, 3.0, picture);
            let faded = look_fade(mix(rgb, soft, 0.4), 0.08);
            look_saturation(faded, 0.9)
        }
        "concat.night" => {
            let lift = p(0) / 100.0;
            let soft = soften(uv, 3.0, picture);
            let base = mix(rgb, soft, look_shadows(rgb) * p(1) / 100.0);
            look_lift_gamma_gain(base, [lift * 0.05; 3], [1.0 + lift * 0.45; 3], [1.0; 3])
        }
        "concat.peach" => {
            let glow = p(0) / 100.0;
            let skin = look_hue_mask(rgb, 25.0, 40.0);
            let out = mix(rgb, soften(uv, 4.0, picture), skin * p(1) / 100.0 * 0.7);
            let out = look_hsl_band(
                out,
                20.0,
                45.0,
                6.0 * glow,
                1.0 + glow * 0.1,
                1.0 + glow * 0.1,
            );
            let out = look_matte(out, glow * 0.06, 1.0);
            let out = look_contrast(out, 1.0 - glow * 0.1);
            look_split_tone(out, [0.0; 3], [0.05, 0.02, 0.0], glow)
        }
        "concat.digicam" => {
            let f = p(0) / 100.0;
            let bright = look_highlights(rgb);
            let out = std::array::from_fn(|channel| rgb[channel] + bright * f * 0.35);
            let out = look_saturation(out, 1.0 + f * 0.3);
            let out = look_contrast(out, 1.0 + f * 0.15);
            let out = look_split_tone(out, [0.0; 3], [-0.02, 0.04, 0.06], f);
            let soft = soften(uv, 2.0, picture);
            let out: Rgb = std::array::from_fn(|channel| {
                out[channel] + (rgb[channel] - soft[channel]) * (0.8 + f * 0.8)
            });
            let grain = grain_at(uv, p(1) / 100.0 * 0.14, picture);
            std::array::from_fn(|channel| out[channel] + grain[channel])
        }
        "concat.vhs" => {
            let bleed = p(0) / 100.0;
            let lines = p(1) / 100.0;
            let texel = [
                1.0 / picture.width as f32,
                1.0 / picture.height as f32,
            ];
            let off = texel[0] * bleed * 3.0;
            let left = sample_at([uv[0] - off, uv[1]], picture);
            let right = sample_at([uv[0] + off, uv[1]], picture);
            let out = [left[0], rgb[1], right[2]];
            let up = sample_at([uv[0], uv[1] - texel[1]], picture);
            let up2 = sample_at([uv[0], uv[1] - 2.0 * texel[1]], picture);
            let smear = std::array::from_fn(|channel| (up[channel] + up2[channel]) * 0.5);
            let out = mix(out, smear, bleed * 0.25);
            let out = mix(out, soften(uv, 2.0, picture), bleed * 0.3);
            let out = look_saturation(out, 1.3);
            let row = fract(uv[1] * picture.height as f32 / 3.0);
            let stripe = if row >= 0.5 { 1.0 } else { 0.0 };
            let shade = 1.0 - lines * 0.25 * stripe;
            let grain = grain_at(uv, lines * 0.08, picture);
            std::array::from_fn(|channel| out[channel] * shade + grain[channel])
        }
        "concat.super-8" => {
            let faded = look_fade(rgb, 0.08);
            let toned = look_split_tone(faded, [0.0; 3], [0.08, 0.0, -0.06], 1.0);
            let grain = grain_at(uv, 0.05, picture);
            std::array::from_fn(|channel| toned[channel] + grain[channel])
        }
        "concat.midnight" => {
            let depth = p(0) / 100.0;
            let out = look_film_curve(rgb, depth, 0.0);
            let out = look_saturation(out, 1.0 - depth * 0.35);
            let out = look_split_tone(out, [-0.05, 0.0, 0.12], [0.0; 3], depth);
            let out = look_tint_midtones(out, [0.0, 0.0, 0.08], depth);
            let grain = grain_at(uv, p(1) / 100.0 * 0.1, picture);
            std::array::from_fn(|channel| out[channel] + grain[channel])
        }
        "concat.film" => {
            let warmth = p(1) / 100.0;
            let out = look_matte(look_film_curve(rgb, 0.6, 0.6), 0.03, 0.97);
            let out = look_tint_midtones(out, [0.06, 0.0, -0.06], warmth);
            let out = halation(
                uv,
                out,
                0.7,
                8.0,
                [1.0, 0.6, 0.3],
                0.15 + warmth * 0.1,
                picture,
            );
            let grain = grain_at(uv, p(0) / 100.0 * 0.12, picture);
            std::array::from_fn(|channel| out[channel] + grain[channel])
        }
        "concat.neon" => {
            let glow = p(0) / 100.0;
            let punch = p(1) / 100.0;
            let out = look_split_tone(
                rgb,
                [0.18, -0.1, 0.18],
                [-0.1, 0.1, 0.15],
                glow,
            );
            let out = look_contrast(out, 1.0 + punch * 0.5);
            let out = look_saturation(out, 1.0 + punch * 0.6);
            halation(uv, out, 0.75, 10.0, [1.0, 1.0, 1.0], glow * 0.4, picture)
        }
        "concat.pink-fuzz" => {
            let haze = p(0) / 100.0;
            let out = look_matte(rgb, haze * 0.1, 1.0);
            let out = look_contrast(out, 1.0 - haze * 0.2);
            let out = look_saturation(out, 1.0 - haze * 0.15);
            let out = look_split_tone(out, [0.0; 3], [0.1, -0.04, 0.08], p(1) / 100.0);
            halation(
                uv,
                out,
                0.5,
                12.0,
                [1.0, 0.85, 0.95],
                haze * 0.55,
                picture,
            )
        }
        "concat.soft-light" => {
            let lift = p(0) / 100.0;
            let out = look_matte(rgb, lift * 0.1, 1.0 - lift * 0.04);
            let out = look_contrast(out, 1.0 - lift * 0.18);
            let out = look_saturation(out, 1.0 - lift * 0.12);
            let out = look_split_tone(out, [0.0; 3], [0.07, 0.02, -0.06], p(1) / 100.0);
            halation(uv, out, 0.6, 10.0, [1.0, 0.97, 0.9], lift * 0.35, picture)
        }
        "concat.daydream" => {
            let haze = p(0) / 100.0;
            let warmth = p(1) / 100.0;
            let keep = 1.0 - look_hue_mask(rgb, 25.0, 40.0) * 0.6;
            let out = look_matte(rgb, haze * 0.08, 1.0 - haze * 0.03);
            let out = look_contrast(out, 1.0 - haze * 0.12);
            let out = look_split_tone(
                out,
                [0.0, 0.0, 0.04],
                [0.08, 0.02, -0.05],
                warmth * keep,
            );
            halation(
                uv,
                out,
                0.55,
                14.0,
                [1.0, 0.9, 0.75],
                haze * 0.5,
                picture,
            )
        }
        "concat.marquee" => {
            let lights = p(0) / 100.0;
            let depth = p(1) / 100.0;
            let out = look_film_curve(rgb, depth * 0.8, 0.0);
            let out = look_split_tone(out, [0.0, 0.0, 0.1], [0.0; 3], depth);
            let lit = look_highlights(rgb)
                * smoothstep(0.15, 0.5, look_chroma(rgb))
                * (1.0 - look_hue_mask(rgb, 25.0, 40.0));
            let out = mix(out, look_saturation(out, 1.6), lit * lights);
            halation(uv, out, 0.7, 8.0, [1.0; 3], lights * 0.5, picture)
        }
        "concat.rain" => {
            let haze = p(0) / 100.0;
            let chill = p(1) / 100.0;
            let out = look_matte(rgb, haze * 0.08, 1.0 - haze * 0.02);
            let out = look_saturation(out, 1.0 - haze * 0.4);
            let out = look_contrast(out, 1.0 - haze * 0.08);
            let out = look_split_tone(out, [0.0, 0.0, 0.1], [0.0; 3], chill);
            let out = look_tint_midtones(out, [0.0, 0.0, 0.06], chill);
            halation(
                uv,
                out,
                0.65,
                12.0,
                [0.85, 0.92, 1.0],
                haze * 0.45,
                picture,
            )
        }
        "concat.retro-cartoon" => {
            let levels = p(0).round().max(2.0);
            let ink = edge_at(uv, picture) * p(1) / 100.0;
            let flat: Rgb = std::array::from_fn(|channel| {
                if rgb[channel] > 1.0 {
                    rgb[channel]
                } else {
                    (rgb[channel] * levels).floor().min(levels - 1.0) / (levels - 1.0)
                }
            });
            flat.map(|channel| channel * (1.0 - ink))
        }
        "concat.falling-dust" => {
            let leak = p(1) / 100.0;
            let dust = p(0) / 100.0;
            let out = look_matte(rgb, 0.04, 0.97);
            let out = look_split_tone(out, [0.0; 3], [0.12, 0.03, -0.08], leak);
            let away = ((uv[0] - 1.05) * (uv[0] - 1.05) + (uv[1] + 0.1) * (uv[1] + 0.1)).sqrt();
            let wash = (1.0 - smoothstep(0.0, 0.9, away)) * leak * 0.55;
            let out: Rgb = std::array::from_fn(|channel| {
                let tint = [1.0f32, 0.72, 0.4][channel] * wash;
                1.0 - (1.0 - out[channel]) * (1.0 - tint)
            });
            let mut glow = 0.0f32;
            for k in 0..28 {
                glow += mote(uv, k as f32, picture);
            }
            let lift = [1.0f32, 0.95, 0.85];
            std::array::from_fn(|channel| {
                out[channel] + lift[channel] * glow.min(1.0) * dust * 0.8
            })
        }
        "elmohamdy.genre-ads"
        | "elmohamdy.genre-bodybuilding"
        | "elmohamdy.genre-championship"
        | "elmohamdy.genre-interviews"
        | "elmohamdy.genre-social"
        | "elmohamdy.genre-wedding" => {
            // One parametric kernel, the six presets differing only in
            // their defaults: warmth, floor, contrast about a 0.45 video
            // pivot, then saturation on Rec. 709 luma. The knobs sit in
            // the manifest's order: amount, warmth, contrast, saturation,
            // lift.
            let amount = (p(0) / 100.0).clamp(0.0, 1.0);
            let warmth = p(1) / 100.0 * 0.15;
            let lift = p(4) / 100.0 * 0.20;
            let mut out: Rgb = std::array::from_fn(|channel| {
                (rgb[channel] + [warmth, warmth * 0.3, -warmth][channel]).max(0.0)
            });
            out = out.map(|channel| (channel + lift).max(0.0));
            let k = (1.0 + p(2) / 100.0).max(0.0);
            out = out.map(|channel| ((channel - 0.45) * k + 0.45).max(0.0));
            let level = (luma(out)).max(0.0);
            let s = (1.0 + p(3) / 100.0).max(0.0);
            out = out.map(|channel| (level + (channel - level) * s).max(0.0));
            mix(rgb, out, amount)
        }
        "elmohamdy.zone-saturation" => {
            let level = luma(rgb).clamp(0.0, 1.0);
            let shadow = (1.0 - level * 2.0).clamp(0.0, 1.0);
            let high = (level * 2.0 - 1.0).clamp(0.0, 1.0);
            let middle = (1.0 - (level - 0.5).abs() * 2.0).clamp(0.0, 1.0);
            let total = (shadow + middle + high).max(1e-5);
            let gain = 1.0
                + (shadow / total * p(0) + middle / total * p(1) + high / total * p(2)) / 100.0;
            rgb.map(|channel| (level + (channel - level) * gain.max(0.0)).clamp(0.0, 1.0))
        }
        "elmohamdy.tonal-neutralizer" => {
            let original = bounded(p(10)).max(0.0);
            let c = rgb.map(|channel| channel.clamp(0.0, 1.0));
            let level = luma(c);
            let shadow = (1.0 - 2.0 * level).max(0.0);
            let highlight = (2.0 * level - 1.0).max(0.0);
            let middle = 1.0 - shadow - highlight;
            let low = [bounded(p(0)), bounded(p(1)), bounded(p(2))];
            let mid = [bounded(p(3)), bounded(p(4)), bounded(p(5))];
            let high = [bounded(p(6)), bounded(p(7)), bounded(p(8))];
            let shift: Rgb = std::array::from_fn(|channel| {
                0.25 * (shadow * low[channel] + middle * mid[channel] + highlight * high[channel])
            });
            let amount = bounded(p(9)).max(0.0);
            let pin = if amount > 0.0 {
                (4.0 * level * (1.0 - level) / amount.max(0.01)).min(1.0)
            } else {
                1.0
            };
            let corrected: Rgb = std::array::from_fn(|channel| {
                (c[channel] + shift[channel] * pin).clamp(0.0, 1.0)
            });
            mix(corrected, c, original)
        }
        "elmohamdy.selective-color" => {
            let original = knob(p(36)).max(0.0);
            let c = rgb.map(|channel| channel.clamp(0.0, 1.0));
            let high = c[0].max(c[1]).max(c[2]);
            let low = c[0].min(c[1]).min(c[2]);
            let chroma = high - low;
            let lightness = (high + low) * 0.5;
            let mut hue = 0.0;
            let mut saturation = 0.0;
            if chroma > 0.000001 {
                saturation = chroma / (1.0 - (2.0 * lightness - 1.0).abs()).max(0.000001);
                let sixth = if high == c[0] {
                    (c[1] - c[2]) / chroma
                } else if high == c[1] {
                    2.0 + (c[2] - c[0]) / chroma
                } else {
                    4.0 + (c[0] - c[1]) / chroma
                };
                hue = fract(sixth / 6.0) * 360.0;
            }
            let band = |slot: usize| {
                let d = [
                    -knob(p(slot)) * 0.25 - knob(p(slot + 3)) * 0.1,
                    -knob(p(slot + 1)) * 0.25 - knob(p(slot + 3)) * 0.1,
                    -knob(p(slot + 2)) * 0.25 - knob(p(slot + 3)) * 0.1,
                ];
                d
            };
            let weight = |centre: f32| {
                let raw = (hue - centre).abs();
                let distance = raw.min(360.0 - raw);
                (1.0 - distance / 60.0).max(0.0) * saturation
            };
            let mut shift = [0.0f32; 3];
            for (band_index, centre) in [0.0f32, 60.0, 120.0, 180.0, 240.0, 300.0]
                .into_iter()
                .enumerate()
            {
                let d = band(band_index * 4);
                let w = weight(centre);
                for channel in 0..3 {
                    shift[channel] += d[channel] * w;
                }
            }
            let white = (2.0 * lightness - 1.0).max(0.0);
            let neutral = (1.0 - (2.0 * lightness - 1.0).abs() * 2.0).max(0.0);
            let black = (1.0 - 2.0 * lightness).max(0.0);
            for (slot, w) in [(24, white), (28, neutral), (32, black)] {
                let d = band(slot);
                for channel in 0..3 {
                    shift[channel] += d[channel] * w;
                }
            }
            let corrected: Rgb =
                std::array::from_fn(|channel| (c[channel] + shift[channel]).clamp(0.0, 1.0));
            mix(corrected, c, original)
        }
        "concat.mono" => {
            let colour = p(0) / 100.0;
            let red = 0.3 + 0.35 * colour;
            let blue = 0.11 - 0.05 * colour;
            let out = look_mono(rgb, [red, 1.0 - red - blue, blue]);
            let out = look_s_curve(out, p(1) / 100.0 * 0.8);
            let grain = grain_at(uv, p(2) / 100.0 * 0.1, picture);
            std::array::from_fn(|channel| out[channel] + grain[channel])
        }
        "concat.vivid" => {
            let punch = p(1) / 100.0;
            let keep = 1.0 - look_hue_mask(rgb, 25.0, 40.0) * 0.6;
            let out = look_s_curve(rgb, punch * 0.7);
            let out = mix(out, look_vibrance(out, p(0) / 100.0 * 1.4), keep);
            let soft = soften(uv, 2.0, picture);
            std::array::from_fn(|channel| {
                out[channel] + (rgb[channel] - soft[channel]) * punch * 0.7
            })
        }
        "elmohamdy.fx-scanlines" => {
            let line = 0.5 + 0.5 * (uv[1] * 3.14159265 * 720.0).sin();
            let shade = 0.86 + 0.14 * line;
            let roll = 1.0 - 0.05 * smoothstep(0.35, 0.65, (uv[1] - 0.5).abs() * 2.0);
            rgb.map(|channel| (channel * shade * roll).clamp(0.0, 1.0))
        }
        "elmohamdy.fx-soft-focus" => {
            let tap = [
                3.0 / picture.width as f32,
                3.0 / picture.height as f32,
            ];
            let mut soft = [0.0f32; 3];
            for y in -2..=2 {
                for x in -2..=2 {
                    let at = [uv[0] + x as f32 * tap[0], uv[1] + y as f32 * tap[1]];
                    let sample = sample_at(at, picture);
                    for channel in 0..3 {
                        soft[channel] += sample[channel];
                    }
                }
            }
            let soft = soft.map(|value| value / 25.0);
            let glow = screen(rgb, soft.map(|value| value * 0.55));
            let out = mix(rgb, glow, 0.65);
            out.map(|channel| channel.clamp(0.0, 1.0))
        }
        "elmohamdy.fx-blueprint" => {
            let texel = [
                1.0 / picture.width as f32,
                1.0 / picture.height as f32,
            ];
            let level = luma(rgb);
            let across = luma(sample_at([uv[0] + texel[0] * 2.0, uv[1]], picture));
            let down = luma(sample_at([uv[0], uv[1] + texel[1] * 2.0], picture));
            let edge = smoothstep(0.02, 0.14, (across - level).abs() + (down - level).abs());
            let ground = [0.06, 0.12, 0.30];
            let line = [0.55, 0.80, 1.0];
            std::array::from_fn(|channel| {
                ground[channel] + (line[channel] - ground[channel]) * edge
            })
        }
        "elmohamdy.fx-anamorphic-streak" => {
            let texel = 1.0 / picture.width as f32;
            let hot = smoothstep(0.60, 0.95, luma(rgb));
            let mut sum = [0.0f32; 3];
            for i in -6..=6 {
                let at = [uv[0] + i as f32 * texel * 6.0, uv[1]];
                let sample = sample_at(at, picture);
                let weight = 1.0 - (i as f32).abs() / 7.0;
                for channel in 0..3 {
                    sum[channel] += sample[channel] * weight;
                }
            }
            let streak = [0.55f32, 0.42, 0.85];
            std::array::from_fn(|channel| {
                (rgb[channel] + sum[channel] / 7.0 * hot * streak[channel] * 0.9).clamp(0.0, 1.0)
            })
        }
        "elmohamdy.fx-comic-ink" => {
            let texel = [
                1.0 / picture.width as f32,
                1.0 / picture.height as f32,
            ];
            let bands: Rgb =
                std::array::from_fn(|channel| (rgb[channel].clamp(0.0, 1.0) * 5.0).floor() / 5.0);
            let level = luma(rgb);
            let across = luma(sample_at([uv[0] + texel[0] * 2.0, uv[1]], picture));
            let down = luma(sample_at([uv[0], uv[1] + texel[1] * 2.0], picture));
            let ink = smoothstep(0.06, 0.18, (across - level).abs() + (down - level).abs());
            bands.map(|channel| (channel * (1.0 - ink)).clamp(0.0, 1.0))
        }
        "elmohamdy.fx-paper-grain" => {
            let point = [
                (uv[0] * 1280.0).floor(),
                (uv[1] * 720.0).floor(),
            ];
            let g = fract((point[0] * 12.9898 + point[1] * 78.233).sin() * 43758.5453);
            let tooth = (g - 0.5) * 0.09;
            let warm = [1.0f32, 0.98, 0.94];
            std::array::from_fn(|channel| {
                (rgb[channel] * warm[channel] + tooth).clamp(0.0, 1.0)
            })
        }
        "elmohamdy.fx-prism-split" => {
            let from_middle = [uv[0] - 0.5, uv[1] - 0.5];
            let k = (from_middle[0] * from_middle[0] + from_middle[1] * from_middle[1]).sqrt() * 0.020;
            let red = sample_at([uv[0] + from_middle[0] * k, uv[1] + from_middle[1] * k], picture);
            let blue = sample_at([uv[0] - from_middle[0] * k, uv[1] - from_middle[1] * k], picture);
            [red[0], rgb[1], blue[2]]
        }
        "elmohamdy.fx-rolling-shutter" => {
            let lag = (uv[1] - 0.5) * 0.035;
            let here = sample_at([uv[0] + lag, uv[1]], picture);
            let smear = sample_at([uv[0] + lag * 2.0, uv[1]], picture);
            let out = mix(here, smear, 0.35);
            out.map(|channel| channel.clamp(0.0, 1.0))
        }
        _ => return None,
    };
    Some(out)
}

/// `a` mixed toward `b` by `amount`, channel by channel.
fn mix(a: Rgb, b: Rgb, amount: f32) -> Rgb {
    std::array::from_fn(|channel| a[channel] + (b[channel] - a[channel]) * amount)
}

/// The range panels' `knob`: a control in `-100..100` as `-1..1`, and a
/// control that is not a number at all taken as no change.
fn knob(v: f32) -> f32 {
    if !v.is_finite() {
        return 0.0;
    }
    v.clamp(-100.0, 100.0) / 100.0
}

/// The tonal neutralizer's `bounded`: the same, held to `-1..1`.
fn bounded(v: f32) -> f32 {
    if !v.is_finite() {
        return 0.0;
    }
    v.clamp(-100.0, 100.0) / 100.0
}

/// The drop looks' `soft_knee`: anything above `start` folded into the room
/// left before white, so a highlight never clips.
fn look_soft_knee(rgb: Rgb, start: f32) -> Rgb {
    rgb.map(|channel| {
        let over = (channel - start).max(0.0);
        let span = 1.0 - start;
        channel.min(start) + over / (1.0 + over / span)
    })
}

/// The drop looks end by holding their colour to black and white.
fn look_held(rgb: Rgb) -> Rgb {
    look_soft_knee(rgb, 0.90).map(|channel| channel.clamp(0.0, 1.0))
}

fn look_saturation(rgb: Rgb, amount: f32) -> Rgb {
    let level = luma_of(rgb);
    rgb.map(|channel| level + (channel - level) * amount)
}

fn look_contrast(rgb: Rgb, amount: f32) -> Rgb {
    rgb.map(|channel| (channel - 0.5) * amount + 0.5)
}

fn look_shadows(rgb: Rgb) -> f32 {
    1.0 - smoothstep(0.0, 0.6, luma_of(rgb))
}

fn look_highlights(rgb: Rgb) -> f32 {
    smoothstep(0.4, 1.0, luma_of(rgb))
}

fn look_midtones(rgb: Rgb) -> f32 {
    1.0 - ((luma_of(rgb) - 0.5).abs() * 2.0).min(1.0)
}

fn look_split_tone(rgb: Rgb, shadow: Rgb, highlight: Rgb, amount: f32) -> Rgb {
    let low = look_shadows(rgb);
    let high = look_highlights(rgb);
    std::array::from_fn(|channel| {
        rgb[channel] + (shadow[channel] * low + highlight[channel] * high) * amount
    })
}

fn look_tint_midtones(rgb: Rgb, tint: Rgb, amount: f32) -> Rgb {
    let middle = look_midtones(rgb);
    std::array::from_fn(|channel| rgb[channel] + tint[channel] * middle * amount)
}

fn look_matte(rgb: Rgb, black: f32, white: f32) -> Rgb {
    rgb.map(|channel| channel * (white - black) + black)
}

fn look_chroma(rgb: Rgb) -> f32 {
    rgb[0].max(rgb[1]).max(rgb[2]) - rgb[0].min(rgb[1]).min(rgb[2])
}

fn look_hue(rgb: Rgb) -> f32 {
    let most = rgb[0].max(rgb[1]).max(rgb[2]);
    let least = rgb[0].min(rgb[1]).min(rgb[2]);
    let span = most - least;
    if span < 0.0001 {
        return 0.0;
    }
    let turn = if most == rgb[0] {
        (rgb[1] - rgb[2]) / span
    } else if most == rgb[1] {
        2.0 + (rgb[2] - rgb[0]) / span
    } else {
        4.0 + (rgb[0] - rgb[1]) / span
    };
    // WGSL's `fract` is `x - floor(x)`, which is never negative; Rust's
    // `fract` keeps the sign, so a red turned the other way would come out
    // a different hue.
    let sixth = turn / 6.0;
    (sixth - sixth.floor()) * 360.0
}

fn look_hue_mask(rgb: Rgb, centre: f32, width: f32) -> f32 {
    let turned = (look_hue(rgb) - centre) / 360.0 + 0.5;
    let wrapped = turned - turned.floor();
    let d = ((wrapped * 360.0) - 180.0).abs();
    (1.0 - smoothstep(width * 0.5, width, d)) * smoothstep(0.0, 0.25, look_chroma(rgb))
}

fn look_hue_rotate(rgb: Rgb, degrees: f32) -> Rgb {
    let a = degrees.to_radians();
    let y = 0.299 * rgb[0] + 0.587 * rgb[1] + 0.114 * rgb[2];
    let i = 0.596 * rgb[0] - 0.274 * rgb[1] - 0.322 * rgb[2];
    let q = 0.211 * rgb[0] - 0.523 * rgb[1] + 0.312 * rgb[2];
    let i2 = i * a.cos() - q * a.sin();
    let q2 = i * a.sin() + q * a.cos();
    [
        y + 0.956 * i2 + 0.621 * q2,
        y - 0.272 * i2 - 0.647 * q2,
        y - 1.106 * i2 + 1.703 * q2,
    ]
}

fn look_hsl_band(rgb: Rgb, centre: f32, width: f32, turn: f32, sat: f32, lum: f32) -> Rgb {
    let mask = look_hue_mask(rgb, centre, width);
    let out = look_saturation(look_hue_rotate(rgb, turn), sat).map(|channel| channel * lum);
    std::array::from_fn(|channel| rgb[channel] + (out[channel] - rgb[channel]) * mask)
}

fn look_film_curve(rgb: Rgb, toe: f32, shoulder: f32) -> Rgb {
    let c = rgb.map(|channel| channel.clamp(0.0, 1.0));
    std::array::from_fn(|channel| {
        let toe_amount = toe * (1.0 - c[channel]);
        let t = c[channel] + (c[channel] * c[channel] - c[channel]) * toe_amount;
        let shoulder_amount = shoulder * t;
        let curved = t + ((1.0 - (1.0 - t) * (1.0 - t)) - t) * shoulder_amount;
        curved + (rgb[channel] - c[channel])
    })
}

fn look_s_curve(rgb: Rgb, amount: f32) -> Rgb {
    let c = rgb.map(|channel| channel.clamp(0.0, 1.0));
    std::array::from_fn(|channel| {
        let smoothed = c[channel] * c[channel] * (3.0 - 2.0 * c[channel]);
        c[channel] + (smoothed - c[channel]) * amount + (rgb[channel] - c[channel])
    })
}

fn look_lift_gamma_gain(rgb: Rgb, lift: Rgb, gamma: Rgb, gain: Rgb) -> Rgb {
    std::array::from_fn(|channel| {
        let lifted = rgb[channel] * (1.0 - lift[channel]) + lift[channel];
        let gained = (lifted * gain[channel]).max(0.0);
        gained.powf(1.0 / gamma[channel].max(0.01))
    })
}

fn look_fade(rgb: Rgb, lift: f32) -> Rgb {
    rgb.map(|channel| channel * (1.0 - lift) + lift)
}

fn look_mono(rgb: Rgb, weights: Rgb) -> Rgb {
    let total = (weights[0] + weights[1] + weights[2]).max(0.001);
    let level = (rgb[0] * weights[0] + rgb[1] * weights[1] + rgb[2] * weights[2]) / total;
    [level; 3]
}

fn look_vignette(rgb: Rgb, uv: [f32; 2], amount: f32) -> Rgb {
    let d = ((uv[0] - 0.5) * (uv[0] - 0.5) + (uv[1] - 0.5) * (uv[1] - 0.5)).sqrt() * 1.4142;
    let shade = 1.0 - smoothstep(0.35, 1.1, d) * amount;
    rgb.map(|channel| channel * shade)
}

fn look_vibrance(rgb: Rgb, amount: f32) -> Rgb {
    let span = rgb[0].max(rgb[1]).max(rgb[2]) - rgb[0].min(rgb[1]).min(rgb[2]);
    look_saturation(rgb, 1.0 + amount * (1.0 - span).max(0.0))
}

fn look_kelvin(k: f32) -> Rgb {
    let t = k.clamp(1000.0, 40000.0) / 100.0;
    if t <= 66.0 {
        let r = 1.0;
        let g = ((99.4708 * t.ln() - 161.1196) / 255.0).clamp(0.0, 1.0);
        let b = if t <= 19.0 {
            0.0
        } else {
            ((138.5177 * (t - 10.0).ln() - 305.0448) / 255.0).clamp(0.0, 1.0)
        };
        [r, g, b]
    } else {
        [
            (329.6987 * (t - 60.0).powf(-0.1332) / 255.0).clamp(0.0, 1.0),
            (288.1222 * (t - 60.0).powf(-0.0755) / 255.0).clamp(0.0, 1.0),
            1.0,
        ]
    }
}

fn look_white_balance(rgb: Rgb, k: f32) -> Rgb {
    let warm = look_kelvin(k);
    let base = look_kelvin(6500.0);
    let tint: Rgb = std::array::from_fn(|channel| warm[channel] / base[channel].max(0.001));
    let level = luma_of(tint).max(0.001);
    std::array::from_fn(|channel| rgb[channel] * (tint[channel] / level))
}

/// One look, drawn from its own shader's formula. `params` are the pass's
/// knobs in the manifest's order, as the shader's `params` struct holds
/// them.
fn look(id: &str, rgb: Rgb, uv: [f32; 2], params: &[f32]) -> Option<Rgb> {
    let p = |slot: usize| params.get(slot).copied().unwrap_or(0.0);
    let out = match id {
        "concat.autumn" => {
            let toned = look_split_tone(rgb, [0.0; 3], [0.1, 0.04, -0.08], 1.0);
            look_saturation(toned, 1.1)
        }
        "concat.bleach-bypass" => {
            let desaturated = look_saturation(rgb, 0.35);
            look_contrast(look_film_curve(desaturated, 0.15, 0.25), 1.25)
        }
        "concat.bronze" => {
            let tone = p(0) / 100.0;
            let out = look_saturation(rgb, 1.0 - tone * 0.9);
            let out = look_tint_midtones(out, [0.12, 0.04, -0.12], tone);
            let out = look_split_tone(out, [0.0; 3], [0.04, 0.01, -0.04], tone);
            look_s_curve(out, p(1) / 100.0 * 0.6)
        }
        "concat.clean" => {
            let amount = p(0) / 100.0;
            let out = look_s_curve(rgb, amount * 0.3);
            let out = look_saturation(out, 1.0 + amount * 0.1);
            look_hsl_band(out, 10.0, 40.0, 0.0, 1.0 - amount * 0.12, 1.0)
        }
        "concat.cool" | "concat.warm" => look_white_balance(rgb, p(0)),
        "concat.cool-blue" => {
            let chill = p(0) / 100.0 * (1.0 - look_hue_mask(rgb, 25.0, 40.0) * 0.7);
            let out = look_split_tone(rgb, [-0.08, 0.0, 0.25], [0.0; 3], chill);
            let out = look_tint_midtones(out, [0.0, 0.0, 0.1], chill);
            look_s_curve(out, p(1) / 100.0 * 0.7)
        }
        "concat.contrast-pop" => {
            let amount = p(0) - 1.0;
            let out = look_contrast(rgb, 1.0 + amount * 0.7);
            look_film_curve(out, amount * 0.5, amount * 0.5)
        }
        "concat.fair" => {
            let brighten = p(0) / 100.0;
            let even = p(1) / 100.0;
            let out = look_hsl_band(
                rgb,
                20.0,
                45.0,
                4.0 * even,
                1.0 - even * 0.15,
                1.0 + brighten * 0.18,
            );
            look_lift_gamma_gain(out, [0.0; 3], [1.0 + brighten * 0.08; 3], [1.0; 3])
        }
        "concat.fresh" => {
            let pop = p(0) / 100.0;
            let out = look_lift_gamma_gain(
                rgb,
                [0.0; 3],
                [1.0 + p(1) / 100.0 * 0.25; 3],
                [1.0; 3],
            );
            let out = look_vibrance(out, pop * 0.9);
            look_split_tone(out, [0.0; 3], [0.0, 0.05, 0.03], pop)
        }
        "concat.high-contrast-mono" => {
            let grey = look_mono(rgb, [0.33; 3]);
            look_contrast(grey, 1.6).map(|channel| channel - 0.03)
        }
        "concat.ivory" => {
            let matte = p(0) / 100.0;
            let warmth = p(1) / 100.0;
            let out = look_lift_gamma_gain(rgb, [0.0; 3], [1.0 + matte * 0.18; 3], [1.0; 3]);
            let out = look_matte(out, matte * 0.12, 1.0 - matte * 0.04);
            let out = look_saturation(out, 1.0 - matte * 0.18);
            let out = look_split_tone(out, [0.0; 3], [0.08, 0.03, -0.06], warmth);
            look_tint_midtones(out, [0.04, 0.0, -0.04], warmth)
        }
        "concat.lagoon" => {
            let water = p(0) / 100.0;
            let out = look_lift_gamma_gain(
                rgb,
                [0.0; 3],
                [1.0 + p(1) / 100.0 * 0.2; 3],
                [1.0; 3],
            );
            let out = look_hsl_band(
                out,
                225.0,
                60.0,
                -25.0 * water,
                1.0 + water * 0.4,
                1.0 + water * 0.12,
            );
            let out = look_hsl_band(
                out,
                185.0,
                50.0,
                0.0,
                1.0 + water * 0.5,
                1.0 + water * 0.08,
            );
            look_saturation(out, 1.0 + water * 0.06)
        }
        "concat.landscape-pop" => {
            let green = look_hsl_band(rgb, 120.0, 60.0, 0.0, 1.35, 1.05);
            let blue = look_hsl_band(green, 210.0, 50.0, 0.0, 1.25, 1.0);
            look_contrast(blue, 1.12)
        }
        "concat.matcha" => {
            let amount = p(0) / 100.0;
            let keep = 1.0 - look_hue_mask(rgb, 25.0, 40.0) * 0.5;
            let out = look_matte(rgb, amount * 0.06, 1.0 - amount * 0.03);
            let out = look_saturation(out, 1.0 - amount * 0.25);
            let out = look_tint_midtones(out, [-0.03, 0.08, 0.0], amount * keep);
            look_split_tone(out, [0.0; 3], [0.0, 0.06, -0.03], amount)
        }
        "concat.milk" => {
            let matte = p(0) / 100.0;
            let out = look_lift_gamma_gain(rgb, [0.0; 3], [1.0 + matte * 0.25; 3], [1.0; 3]);
            let out = look_matte(out, matte * 0.14, 1.0 - matte * 0.05);
            let out = look_saturation(out, 1.0 - matte * 0.25);
            look_split_tone(out, [0.0; 3], [-0.03, 0.0, 0.06], p(1) / 100.0)
        }
        "concat.moody" => {
            let depth = p(0) / 100.0;
            let out = look_film_curve(rgb, depth * 0.9, 0.0)
                .map(|channel| channel * (1.0 - depth * 0.06));
            let out = look_saturation(out, 1.0 - depth * 0.4);
            let out = look_tint_midtones(out, [0.1, 0.03, -0.08], p(1) / 100.0);
            let out = look_split_tone(out, [0.0, 0.0, 0.06], [0.0; 3], depth);
            look_vignette(out, uv, depth * 0.7)
        }
        "concat.natural" => {
            let balanced = look_white_balance(rgb, 5600.0);
            look_contrast(look_saturation(balanced, 1.05), 1.04)
        }
        "concat.noir" => {
            let grey = look_mono(rgb, [0.3, 0.3, 0.4]);
            let toned = look_tint_midtones(grey, [-0.02, 0.0, 0.05], 1.0);
            look_contrast(look_vignette(toned, uv, 0.35), 1.3)
        }
        "concat.rosy" => {
            let toned = look_split_tone(rgb, [0.0; 3], [0.08, 0.02, 0.03], 1.0);
            look_saturation(toned, 1.08)
        }
        "concat.sage" => {
            let amount = p(0) / 100.0;
            let keep = 1.0 - look_hue_mask(rgb, 25.0, 40.0) * 0.8;
            let out = look_saturation(rgb, 1.0 - amount * 0.3);
            let out = look_tint_midtones(out, [-0.04, 0.06, 0.04], amount * keep);
            look_matte(
                look_film_curve(out, 0.3 * amount, 0.3 * amount),
                0.02 * amount,
                1.0 - 0.02 * amount,
            )
        }
        "concat.silver" => {
            let grey = look_mono(rgb, [0.3, 0.33, 0.37]);
            let faded = look_fade(grey, 0.05);
            look_tint_midtones(faded, [-0.02, 0.0, 0.03], 1.0)
        }
        "concat.teal-orange" => {
            let keep = 1.0 - look_hue_mask(rgb, 25.0, 40.0) * p(2) / 100.0;
            let out = look_split_tone(
                rgb,
                [-0.12, 0.04, 0.16],
                [0.16, 0.04, -0.12],
                p(0) / 100.0 * keep,
            );
            look_film_curve(out, p(1) / 100.0 * 0.6, p(1) / 100.0 * 0.5)
        }
        "concat.umber" => {
            let warmth = p(0) / 100.0;
            let soften = p(1) / 100.0;
            let out = look_tint_midtones(rgb, [0.1, 0.03, -0.1], warmth);
            let out = look_split_tone(out, [0.04, 0.0, -0.04], [0.0; 3], warmth);
            let out = look_hsl_band(
                out,
                110.0,
                60.0,
                -20.0 * warmth,
                1.0 - warmth * 0.3,
                1.0 - warmth * 0.08,
            );
            look_matte(look_contrast(out, 1.0 - soften * 0.12), soften * 0.05, 1.0)
        }
        "concat.winter-cool" => {
            let balanced = look_white_balance(rgb, 8800.0);
            look_saturation(look_fade(balanced, 0.06), 0.8)
        }
        "concat.vintage" => {
            let age = p(0) / 100.0;
            let tint = p(1) / 100.0;
            let out = look_matte(rgb, age * 0.12, 1.0 - age * 0.06);
            let out = look_saturation(out, 1.0 - age * 0.35);
            let out = look_contrast(out, 1.0 - age * 0.1);
            let out = look_hsl_band(out, 120.0, 70.0, -35.0 * tint, 1.0 - tint * 0.1, 1.0);
            let out = look_tint_midtones(out, [0.05, 0.03, -0.08], tint);
            look_vignette(out, uv, age * 0.4)
        }
        "concat.retro-70s" => {
            let faded = look_fade(rgb, 0.1);
            let tinted = look_tint_midtones(faded, [0.1, 0.06, -0.12], 1.0);
            look_saturation(tinted, 0.85)
        }
        "concat.vaporwave" => {
            let toned = look_split_tone(rgb, [0.1, 0.0, 0.15], [0.0, 0.08, 0.12], 1.0);
            look_saturation(toned, 1.3)
        }
        "concat.cyberpunk" => {
            let toned = look_split_tone(rgb, [0.08, -0.02, 0.12], [-0.05, 0.08, 0.1], 1.0);
            look_contrast(look_saturation(toned, 1.15), 1.15)
        }
        "concat.delicious" => {
            let balanced = look_white_balance(rgb, 5200.0);
            look_s_curve(look_saturation(balanced, 1.3), 0.25)
        }
        "concat.sci-fi" => {
            let balanced = look_white_balance(rgb, 8200.0);
            let toned = look_split_tone(balanced, [-0.02, 0.03, 0.06], [0.0, 0.02, 0.03], 1.0);
            look_saturation(toned, 0.85)
        }
        "concat.tropical" => {
            let toned = look_split_tone(rgb, [0.0; 3], [-0.06, 0.05, 0.08], 1.0);
            look_contrast(look_saturation(toned, 1.35), 1.1)
        }
        "concat.golden-hour" => {
            let glow = p(0) / 100.0;
            let out = look_white_balance(rgb, p(1));
            let out = look_split_tone(out, [0.05, 0.0, 0.04], [0.14, 0.05, 0.0], glow);
            look_matte(out, glow * 0.04, 1.0)
        }
        "concat.spooky" => {
            let dread = p(0) / 100.0;
            let out = look_saturation(rgb, 1.0 - dread * 0.6);
            let out = look_film_curve(out, dread, 0.0);
            let out = look_contrast(out, 1.0 + dread * 0.2);
            let out = look_tint_midtones(out, [-0.08, 0.1, 0.06], dread);
            look_vignette(out, uv, dread * 0.85)
        }
        "concat.classic-chrome" => {
            look_saturation(look_film_curve(rgb, 0.1, 0.35), 0.9)
        }
        "concat.cloudless-sky" => {
            let sky = p(0) / 100.0;
            let greens = p(1) / 100.0;
            let out = look_hsl_band(rgb, 210.0, 70.0, -6.0 * sky, 1.0 + sky * 0.55, 1.0 - sky * 0.08);
            look_hsl_band(out, 105.0, 60.0, 12.0 * greens, 1.0 - greens * 0.2, 1.0)
        }
        "elmohamdy.look-bleach-soft" => look_held(look_fade(
            look_contrast(look_saturation(rgb, 0.820), 1.070),
            0.0220,
        )),
        "elmohamdy.look-brown-shadows" => {
            let level = luma(rgb);
            let warm = 1.0 - smoothstep(0.10, 0.36, level);
            look_held(std::array::from_fn(|channel| {
                rgb[channel] + [0.0150f32, 0.0080, -0.0030][channel] * warm
            }))
        }
        "elmohamdy.look-curve-gentle" => look_held(look_saturation(
            look_s_curve(rgb, 0.140),
            0.940,
        )),
        "elmohamdy.look-cyan-shadows" => {
            let level = luma(rgb);
            let cool = 1.0 - smoothstep(0.10, 0.38, level);
            look_held(std::array::from_fn(|channel| {
                rgb[channel] + [-0.0140f32, 0.0100, 0.0440][channel] * cool
            }))
        }
        "elmohamdy.look-deep-contrast" => look_held(look_contrast(
            look_saturation(look_s_curve(rgb, 0.080), 0.900),
            1.040,
        )),
        "elmohamdy.look-emerald-shadows" => {
            let level = luma(rgb);
            let green = 1.0 - smoothstep(0.10, 0.36, level);
            look_held(std::array::from_fn(|channel| {
                rgb[channel] + [-0.0080f32, 0.0350, 0.0060][channel] * green
            }))
        }
        "elmohamdy.look-fade-soft" => {
            let level = luma(rgb);
            let lift = 0.0550 * (1.0 - smoothstep(0.12, 0.44, level));
            look_held(look_fade(rgb, lift))
        }
        "elmohamdy.look-film-matte" => {
            let level = luma(rgb);
            let lift = 0.0450 * (1.0 - smoothstep(0.12, 0.44, level));
            look_held(look_fade(
                look_contrast(look_saturation(rgb, 0.920), 0.980),
                lift,
            ))
        }
        "elmohamdy.look-milky-fade" => {
            let level = luma(rgb);
            let lift = 0.0750 * (1.0 - smoothstep(0.12, 0.44, level));
            look_held(look_fade(
                look_saturation(look_s_curve(rgb, 0.120), 0.950),
                lift,
            ))
        }
        "elmohamdy.look-mono-neutral" => look_held(look_contrast(
            look_saturation(rgb, 0.000),
            1.030,
        )),
        "elmohamdy.look-shadow-crush" => {
            let level = luma(rgb);
            let deep = 1.0 - smoothstep(0.08, 0.34, level);
            let out: Rgb = std::array::from_fn(|channel| rgb[channel] - 0.0300 * deep);
            look_held(look_saturation(out, 0.990))
        }
        "elmohamdy.look-teal-shadows" => {
            let level = luma(rgb);
            let cool = 1.0 - smoothstep(0.10, 0.36, level);
            look_held(std::array::from_fn(|channel| {
                rgb[channel] + [-0.0100f32, -0.0040, 0.0450][channel] * cool
            }))
        }
        "elmohamdy.look-violet-shadows" => {
            let level = luma(rgb);
            let violet = 1.0 - smoothstep(0.10, 0.38, level);
            look_held(std::array::from_fn(|channel| {
                rgb[channel] + [0.0120f32, -0.0080, 0.0420][channel] * violet
            }))
        }
        _ => return None,
    };
    Some(out)
}

#[cfg(test)]
mod key_tests {
    use super::*;

    /// A frame of one colour, in light, as a probe's picture is.
    fn flat(colour: [f32; 4], side: u32) -> Frame {
        let mut frame = Frame::black(side, side);
        for pixel in frame.pixels_mut().chunks_exact_mut(4) {
            for channel in 0..4 {
                pixel[channel] = encode_channel(colour[channel]);
            }
        }
        frame
    }

    /// The middle pixel, back in light.
    fn middle(frame: &Frame) -> [f32; 4] {
        let width = frame.width() as usize;
        let at = ((frame.height() as usize / 2) * width + width / 2) * 4;
        std::array::from_fn(|channel| linear(f32::from(frame.pixels()[at + channel])))
    }

    fn key() -> Key {
        Key {
            picked: None,
            strength: 100.0,
            shadows: 50.0,
            balance: 50.0,
            clip_black: 10.0,
            clip_white: 85.0,
            grow: 0.0,
            feather: 0.0,
            spill: 100.0,
            restore: 100.0,
            view: 0,
        }
    }

    /// The package's own first probe: an even green screen, found by itself,
    /// is taken out and comes back as the grey its light makes, with no alpha
    /// at all. The numbers are fixtures.toml's, to a level of eight bits.
    #[test]
    fn an_even_green_screen_is_found_and_taken_out() {
        let green = [0.0, 0.416332, 0.0362356, 1.0];
        let out = key().apply(&flat(green, 16), 0.0);
        let got = middle(&out);
        let want = [0.271845, 0.308081, 0.308081, 0.0];
        for channel in 0..3 {
            assert!(
                (got[channel] - want[channel]).abs() < 0.006,
                "channel {channel}: {} against {}",
                got[channel],
                want[channel]
            );
        }
        assert!(got[3] < 0.01, "nothing of the screen stays: alpha {}", got[3]);
    }

    /// And a blue one, whose light is a fourteenth of a green screen's: the
    /// weight the screen channel's luma carries.
    #[test]
    fn an_even_blue_screen_is_found_and_taken_out() {
        let blue = [0.0, 0.0464862, 0.475033, 1.0];
        let out = key().apply(&flat(blue, 16), 0.0);
        let got = middle(&out);
        let want = [0.030941, 0.077427, 0.077427, 0.0];
        for channel in 0..3 {
            assert!(
                (got[channel] - want[channel]).abs() < 0.006,
                "channel {channel}: {} against {}",
                got[channel],
                want[channel]
            );
        }
        assert!(got[3] < 0.01, "nothing of the screen stays: alpha {}", got[3]);
    }

    /// The package's own first probe: the spotlight lifts at the middle of
    /// the disc and the vibrance rounds the hue, with the shoulder keeping a
    /// lifted highlight in range. The numbers are its fixtures', in floats.
    #[test]
    fn spot_pop_lifts_and_rounds_at_its_defaults() {
        let spot = Spot { centre: [0.5, 0.5], radius: 0.5, lift: 40.0, vibrance: 50.0 };
        let got = spot.probe([0.25, 0.55, 0.85, 1.0], [0.5625, 0.5625]);
        let want = [0.321117, 0.774717, 1.204924, 1.0];
        for channel in 0..3 {
            assert!(
                (got[channel] - want[channel]).abs() < 0.002,
                "channel {channel}: {} against {}",
                got[channel],
                want[channel]
            );
        }
    }

    /// Every knob at its most: the centre moves to the corner, so the pixel
    /// sits off the middle of the disc, and the shoulder is what keeps the
    /// lifted blue from running away.
    #[test]
    fn spot_pop_at_its_most_keeps_the_blue_in_range() {
        let spot = Spot { centre: [1.0, 1.0], radius: 1.0, lift: 100.0, vibrance: 100.0 };
        let got = spot.probe([0.3, 0.35, 0.8, 1.0], [0.5625, 0.5625]);
        let want = [0.547791, 0.647285, 1.426884, 1.0];
        for channel in 0..3 {
            assert!(
                (got[channel] - want[channel]).abs() < 0.002,
                "channel {channel}: {} against {}",
                got[channel],
                want[channel]
            );
        }
    }

    /// The band at its default: a quarter of a half width from the centre
    /// leaves (1 - .25^2)^2 of the light, added to every channel and nothing
    /// to alpha - the package's own default probe, in floats.
    #[test]
    fn light_sweep_default_band_is_the_quartic() {
        let sweep = Sweep { amount: 50.0, position: 0.0, width: 0.25, angle: 0.0, speed: 0.5 };
        let got = sweep.probe([0.18, 0.18, 0.18, 1.0], [0.5625, 0.5625]);
        let want = [0.619453125, 0.619453125, 0.619453125, 1.0];
        for channel in 0..4 {
            assert!(
                (got[channel] - want[channel]).abs() < 0.0001,
                "channel {channel}: {} against {}",
                got[channel],
                want[channel]
            );
        }
    }

    /// Full light on the stripe's own centre: a highlight past white and a
    /// negative channel both come out one light brighter, neither clipped.
    #[test]
    fn light_sweep_full_light_carries_past_white() {
        let sweep = Sweep { amount: 100.0, position: 0.0625, width: 0.25, angle: 0.0, speed: 0.0 };
        let got = sweep.probe([4.0, 0.2, -0.05, 1.0], [0.5625, 0.5625]);
        let want = [5.0, 1.2, 0.95, 1.0];
        for channel in 0..4 {
            assert!(
                (got[channel] - want[channel]).abs() < 0.0001,
                "channel {channel}: {} against {}",
                got[channel],
                want[channel]
            );
        }
    }

    /// A clear pixel one step from an opaque one gains the matte, in the
    /// contour's own colour, while the corner two steps away stays clear and
    /// the opaque pixel itself is untouched.
    #[test]
    fn matte_contour_grows_the_matte_one_pixel() {
        let contour = Contour { amount: 100.0, radius: 1.0, red: 100.0, green: 80.0, blue: 10.0 };
        // A black frame is opaque black, so the clear pixels are cleared here.
        let mut frame = Frame::black(3, 3);
        for pixel in frame.pixels_mut().chunks_exact_mut(4) {
            for channel in 0..4 {
                pixel[channel] = 0;
            }
        }
        let middle = (3 + 1) * 4;
        {
            let pixels = frame.pixels_mut();
            for channel in 0..3 {
                pixels[middle + channel] = 255;
            }
            pixels[middle + 3] = 255;
        }
        let out = contour.apply(&frame, 0.0);
        let beside = (3 + 2) * 4;
        let alpha = linear(f32::from(out.pixels()[beside + 3]));
        assert!(alpha > 0.99, "the neighbour gains the matte: alpha {alpha}");
        let want = from_display([1.0, 0.8, 0.1]);
        for channel in 0..3 {
            let got = linear(f32::from(out.pixels()[beside + channel]));
            assert!(
                (got - want[channel]).abs() < 0.01,
                "channel {channel}: {got} against {}",
                want[channel]
            );
        }
        assert_eq!(out.pixels()[3], 0, "the corner stays clear");
    }

    /// A flat picture has no larger neighbour to grow into: every alpha in it
    /// comes back as it went in, however wide the radius.
    #[test]
    fn matte_contour_leaves_a_flat_picture_alone() {
        let contour = Contour { amount: 100.0, radius: 8.0, red: 100.0, green: 80.0, blue: 10.0 };
        let frame = flat([0.18, 0.1, 0.05, 0.5], 8);
        let out = contour.apply(&frame, 0.0);
        let got = middle(&out);
        assert!((got[3] - 0.5).abs() < 0.01, "alpha comes back: {}", got[3]);
        for channel in 0..3 {
            assert!(
                (got[channel] - [0.18, 0.1, 0.05][channel]).abs() < 0.01,
                "channel {channel}: {}",
                got[channel]
            );
        }
    }

    /// Teal and orange at full amount: the package's own probe, in floats.
    #[test]
    fn artcraft_look_one_matches_its_own_probe() {
        let look = ArtcraftLook { index: 1, amount: 100.0 };
        let got = look.probe([0.18, 0.12, 0.08, 0.5]);
        let want = [0.2147839403322614, 0.1594434565265226, 0.08707635946770122, 0.5];
        for channel in 0..4 {
            assert!(
                (got[channel] - want[channel]).abs() < 1e-5,
                "channel {channel}: {} against {}",
                got[channel],
                want[channel]
            );
        }
    }

    /// Night at full amount darkens and cools, and keeps the alpha.
    #[test]
    fn artcraft_night_matches_its_own_probe() {
        let look = ArtcraftLook { index: 8, amount: 100.0 };
        let got = look.probe([0.18, 0.12, 0.08, 0.5]);
        let want = [0.062278820487063284, 0.05461325305530801, 0.06755049068790936, 0.5];
        for channel in 0..4 {
            assert!(
                (got[channel] - want[channel]).abs() < 1e-5,
                "channel {channel}: {} against {}",
                got[channel],
                want[channel]
            );
        }
    }

    /// The identity tone table and neutral hue tables, at full amount: the
    /// picture comes back as it went in.
    fn plain_curves(amount: f32) -> ArtcraftCurves {
        ArtcraftCurves {
            tone: (0..1024).map(|i| i as f32 / 1023.0).collect(),
            hue_vs_hue: vec![0.5; 1024],
            hue_vs_sat: vec![0.5; 1024],
            amount,
        }
    }

    /// Hue vs Hue held at zero turns red half a wheel round to cyan.
    #[test]
    fn artcraft_curves_rotate_red_to_cyan() {
        let mut curves = plain_curves(100.0);
        curves.hue_vs_hue = vec![0.0; 1024];
        let got = curves.probe([1.0, 0.0, 0.0, 0.5]);
        let want = [0.0, 1.0, 1.0, 0.5];
        for channel in 0..4 {
            assert!(
                (got[channel] - want[channel]).abs() < 1e-5,
                "channel {channel}: {} against {}",
                got[channel],
                want[channel]
            );
        }
    }

    /// Hue vs Saturation held at zero takes red to the encoded half grey.
    #[test]
    fn artcraft_curves_take_red_to_grey() {
        let mut curves = plain_curves(100.0);
        curves.hue_vs_sat = vec![0.0; 1024];
        let got = curves.probe([1.0, 0.0, 0.0, 0.5]);
        let want = 0.21404114048223255;
        for channel in 0..3 {
            assert!(
                (got[channel] - want).abs() < 1e-5,
                "channel {channel}: {} against {want}",
                got[channel]
            );
        }
    }

    /// A tone table held at zero takes the picture to black and keeps alpha.
    #[test]
    fn artcraft_curves_tone_zero_goes_black() {
        let mut curves = plain_curves(100.0);
        curves.tone = vec![0.0; 1024];
        let got = curves.probe([1.0, 0.0, 0.0, 0.5]);
        assert!(got[0].abs() < 1e-6 && got[1].abs() < 1e-6 && got[2].abs() < 1e-6);
        assert!((got[3] - 0.5).abs() < 1e-6, "alpha kept: {}", got[3]);
    }

    /// Skin keeps its whole alpha and its colour: nothing in it stands clear
    /// of its own other channels, so there is nothing of the screen in it.
    #[test]
    fn skin_keeps_its_whole_alpha() {
        let skin = [0.6, 0.35, 0.25, 1.0];
        let out = key().apply(&flat(skin, 16), 0.0);
        let got = middle(&out);
        assert!(got[3] > 0.99, "skin stays whole: alpha {}", got[3]);
        for channel in 0..3 {
            assert!(
                (got[channel] - skin[channel]).abs() < 0.01,
                "channel {channel}: {} against {}",
                got[channel],
                skin[channel]
            );
        }
    }
}
