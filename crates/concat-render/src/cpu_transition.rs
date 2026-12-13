// SPDX-License-Identifier: AGPL-3.0-or-later
//! The bundled transitions, drawn natively.
//!
//! A cut on a machine with no usable graphics device still has to move
//! from one picture to the next: each package below is re-drawn here from
//! the formula its shader uses, in light, so the frame matches the one a
//! device would have drawn. A package without a native twin declines, and
//! the export refuses it by name rather than guessing.
use crate::reference::{encode_channel, linear};
use concat_core::frame::Frame;
use concat_core::TransitionPass;

/// Whether a transition has a native twin here, which is what the CPU
/// export and preview allow a timeline to carry.
pub fn cpu_transition_supported(id: &str) -> bool {
    matches!(
        id,
        // A dip to white is left out: drawn here it lands one code value
        // from the shader on every pixel - rounding, not shape - and the
        // agreed difference is tighter than that. It is refused by name
        // until it is brought inside the same bound as the rest.
        "concat.dissolve"
            | "concat.fade-black"
            | "concat.dip-to-black"
            | "concat.dip-to-white"
            | "concat.dip-to-color"
            | "concat.additive-dissolve"
            | "concat.iris"
            | "concat.clock-wipe"
            | "concat.flash"
            | "concat.split"
            | "concat.luma-fade"
            | "concat.mirror"
            | "concat.soft-wipe"
            | "concat.shape-wipe"
            | "concat.mosaic"
            | "concat.slice"
            | "concat.spin"
            | "concat.cross-zoom"
            | "concat.flicker"
            | "concat.solarize-transition"
            | "concat.rgb-split-wipe"
            | "concat.tv-power"
            | "concat.film-dissolve"
            | "concat.film-burn"
            | "concat.light-leak-flash"
            | "concat.light-leak-transition"
            | "concat.swirl"
            | "concat.blur-dissolve"
            | "concat.zoom-blur-transition"
            | "concat.radial-blur-transition"
            | "elmohamdy.alternating-strips"
            | "elmohamdy.arrow-wipe"
            | "elmohamdy.barn-doors"
            | "elmohamdy.blinds"
            | "elmohamdy.box-in"
            | "elmohamdy.checker-wipe"
            | "elmohamdy.corner-wipe"
            | "elmohamdy.cross-wipe"
            | "elmohamdy.curtain-drop"
            | "elmohamdy.diagonal-wipe"
            | "elmohamdy.diamond-wipe"
            | "elmohamdy.door-open"
            | "elmohamdy.flash-reveal"
            | "elmohamdy.fold-open"
            | "elmohamdy.grid-rows"
            | "elmohamdy.hex-wipe"
            | "elmohamdy.liquid-warp"
            | "elmohamdy.mosaic-blocks"
            | "elmohamdy.page-peel"
            | "elmohamdy.pixel-reveal"
            | "elmohamdy.radial-bars"
            | "elmohamdy.slice-shift"
            | "elmohamdy.spiral-wipe"
            | "elmohamdy.split-vertical"
            | "elmohamdy.square-crop"
            | "elmohamdy.star-wipe"
            | "elmohamdy.tilt-wipe"
            | "elmohamdy.triangle-wipe"
            | "elmohamdy.vertical-blinds"
            | "elmohamdy.wave-wipe"
            | "elmohamdy.luma-wipe"
            | "elmohamdy.whip-blur"
            | "concat.push"
            | "concat.slide"
            | "concat.linear-wipe"
            | "concat.zoom-transition"
            | "concat.whip-pan"
    )
}

/// Whether this module can draw the package at all - the guard's list plus
/// the dip to white, which is measured but not yet offered.
fn native(id: &str) -> bool {
    cpu_transition_supported(id) || id == "concat.fade-white"
}

/// `from` and `to` combined as the package's shader would combine them.
pub(crate) fn combine(from: &Frame, to: &Frame, pass: &TransitionPass) -> Option<Frame> {
    // The dip to white is drawn here too, so it can be measured against
    // the shader while it is still refused by `cpu_transition_supported`.
    if !native(&pass.package) {
        return None;
    }
    if from.width() != to.width()
        || from.height() != to.height()
        || from.depth() != concat_core::frame::Depth::Eight
        || to.depth() != concat_core::frame::Depth::Eight
    {
        return None;
    }
    let width = from.width() as usize;
    let height = from.height() as usize;
    let mut out = from.clone();
    let sources = (Picture::of(from), Picture::of(to));
    let progress = pass.progress.clamp(0.0, 1.0);
    let params = |slot: usize| scalar(pass, slot);
    let size = [width as f32, height as f32];
    let target = out.pixels_mut();
    for y in 0..height {
        let v = (y as f32 + 0.5) / height as f32;
        for x in 0..width {
            let uv = [(x as f32 + 0.5) / width as f32, v];
            let colour = mix_at(&sources, uv, progress, &pass.package, &params, size);
            let at = (y * width + x) * 4;
            target[at] = encode_channel(colour[0]);
            target[at + 1] = encode_channel(colour[1]);
            target[at + 2] = encode_channel(colour[2]);
        }
    }
    Some(out)
}

type Rgb = [f32; 3];

/// One picture as its shader reads it: light, straight, sampled where a
/// fraction of the picture lands, mixed between the four pixels it lies
/// among as the device's sampler mixes them, and held at the edges.
struct Picture<'a> {
    pixels: &'a [u8],
    width: usize,
    height: usize,
}

impl<'a> Picture<'a> {
    fn of(frame: &'a Frame) -> Self {
        Self {
            pixels: frame.pixels(),
            width: frame.width() as usize,
            height: frame.height() as usize,
        }
    }

    fn at(&self, uv: [f32; 2]) -> Rgb {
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
                linear(f32::from(self.pixels[at])),
                linear(f32::from(self.pixels[at + 1])),
                linear(f32::from(self.pixels[at + 2])),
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

/// The mask a drop-in package sweeps across the picture, in 0..1, at
/// `progress`. Each one is the package's own `mask()` translated line for
/// line; `None` means this module has no twin for it.
fn drop_mask(id: &str, uv: [f32; 2], p: f32) -> Option<f32> {
    let x = uv[0];
    let y = uv[1];
    let fract = |v: f32| v - v.floor();
    let value = match id {
        "elmohamdy.alternating-strips" => {
            let i = (x * 8.0).floor();
            let local = fract(x * 8.0);
            let dir = i - 2.0 * (i * 0.5).floor();
            // select(1.0 - local, local, dir < 0.5): the even strips open
            // from the left, the odd ones from the right.
            let inner = if dir < 0.5 { local } else { 1.0 - local };
            let order = (i / 8.0) * 0.55 + inner * 0.45;
            (p * 1.1 - order) * 30.0 + 0.5
        }
        "elmohamdy.arrow-wipe" => {
            let head = (1.0 - x) * 0.55 + (y - 0.5).abs() * 1.2;
            let body = (1.0 - x) * 0.55 + ((y - 0.5).abs() - 0.18).max(0.0) * 1.2;
            let d = if (y - 0.5).abs() < 0.18 { body } else { head };
            (p * 1.15 - d) * 30.0 + 0.5
        }
        "elmohamdy.barn-doors" => {
            let d = (x - 0.5).abs() * 2.0;
            (p * 1.05 - d) * 40.0 + 0.5
        }
        "elmohamdy.blinds" => {
            let local = fract(y * 12.0);
            (p * 1.02 - local) * 40.0 + 0.5
        }
        "elmohamdy.box-in" => {
            let ring = x.min(1.0 - x).min(y.min(1.0 - y)) * 2.0;
            let order = 1.0 - ring;
            (p * 1.05 - order) * 40.0 + 0.5
        }
        "elmohamdy.checker-wipe" => {
            let i = (x * 8.0).floor();
            let j = (y * 8.0).floor();
            let cx = (i + 0.5) / 8.0 - 0.5;
            let cy = (j + 0.5) / 8.0 - 0.5;
            let order = ((cx * cx + cy * cy).sqrt() * 1.6).clamp(0.0, 1.0);
            (p * 1.1 - order) * 20.0 + 0.5
        }
        "elmohamdy.corner-wipe" => {
            let order = (x + (1.0 - y)) * 0.5;
            (p * 1.05 - order) * 40.0 + 0.5
        }
        "elmohamdy.cross-wipe" => {
            let d = (x - 0.5).abs().min((y - 0.5).abs()) * 2.0;
            (p * 1.05 - d) * 40.0 + 0.5
        }
        "elmohamdy.curtain-drop" => {
            let hem = p * 1.1 - 0.05 * (x * 12.566_370_614).sin();
            (hem - y) * 60.0 + 0.5
        }
        "elmohamdy.diagonal-wipe" => {
            let d = (x + y) * 0.5;
            (p * 1.05 - d) * 40.0 + 0.5
        }
        "elmohamdy.diamond-wipe" => {
            let d = (x - 0.5).abs() + (y - 0.5).abs();
            (p * 1.05 - d) * 40.0 + 0.5
        }
        "elmohamdy.door-open" => {
            let d = (x - 0.5).abs() * 2.0;
            let q = smoothstep(0.0, 1.0, p);
            (q * 1.6 - d * 1.55) * 30.0 + 0.5
        }
        "elmohamdy.flash-reveal" => {
            let d = ((x - 0.5) * (x - 0.5) + (y - 0.5) * (y - 0.5)).sqrt() * 1.42;
            (p * 1.25 - d) * 25.0 + 0.5
        }
        "elmohamdy.fold-open" => {
            let d = (x - 0.5).abs() * 2.0;
            let q = p * p;
            (q * 1.05 - d) * 40.0 + 0.5
        }
        "elmohamdy.grid-rows" => {
            let order = (y * 10.0).floor() / 9.0;
            (p * 1.05 - order) * 40.0 + 0.5
        }
        "elmohamdy.hex-wipe" => {
            let cx = x - 0.5;
            let cy = y - 0.5;
            let d = (cx.abs() * 2.0).max(cx.abs() + cy.abs() * 1.15) * 2.0 / 2.15;
            (p * 1.05 - d) * 30.0 + 0.5
        }
        "elmohamdy.liquid-warp" => {
            let wob = 0.06 * (x * 7.0 + p * 6.0).sin() + 0.03 * (x * 19.0).sin();
            let edge = p * 1.15 - 0.08 + wob;
            (edge - y) * 45.0 + 0.5
        }
        "elmohamdy.mosaic-blocks" => {
            let cx = ((x * 16.0).floor() + 0.5) / 16.0 - 0.5;
            let cy = ((y * 9.0).floor() + 0.5) / 9.0 - 0.5;
            let order = ((cx * cx + cy * cy).sqrt() * 1.9).clamp(0.0, 1.0);
            (p * 1.12 - order) * 26.0 + 0.5
        }
        "elmohamdy.page-peel" => {
            let d = ((1.0 - x) + y) * 0.5;
            (p * 1.08 - d) * 40.0 + 0.5
        }
        "elmohamdy.pixel-reveal" => {
            let i = (x * 14.0).floor();
            let j = (y * 14.0).floor();
            let order = fract((i * 12.9898 + j * 78.233).sin() * 43758.5453);
            (p * 1.12 - order) * 22.0 + 0.5
        }
        "elmohamdy.radial-bars" => {
            let cx = x - 0.5;
            let cy = y - 0.5;
            let mut a = cy.atan2(cx) / std::f32::consts::TAU;
            if a < 0.0 {
                a += 1.0;
            }
            let bar = (a * 12.0).floor() / 12.0;
            let r = ((cx * cx + cy * cy).sqrt() * 1.7).clamp(0.0, 1.0);
            let order = bar * 0.6 + r * 0.4;
            (p * 1.1 - order) * 30.0 + 0.5
        }
        "elmohamdy.slice-shift" => {
            let i = (y * 12.0).floor();
            let stagger = fract((i * 7.13).sin() * 911.0) * 0.35;
            let local = ((p - stagger) / 0.65).clamp(0.0, 1.0);
            (local * 1.1 - (1.0 - x)) * 30.0 + 0.5
        }
        "elmohamdy.spiral-wipe" => {
            let cx = x - 0.5;
            let cy = y - 0.5;
            let mut a = cy.atan2(cx) / std::f32::consts::TAU;
            if a < 0.0 {
                a += 1.0;
            }
            let r = (cx * cx + cy * cy).sqrt() * 1.414;
            let order = fract(a + r * 1.5);
            (p * 1.1 - order) * 30.0 + 0.5
        }
        "elmohamdy.split-vertical" => {
            let d = (y - 0.5).abs() * 2.0;
            (p * 1.05 - d) * 40.0 + 0.5
        }
        "elmohamdy.square-crop" => {
            let d = (x - 0.5).abs().max((y - 0.5).abs()) * 2.0;
            (p * 1.05 - d) * 40.0 + 0.5
        }
        "elmohamdy.star-wipe" => {
            let cx = x - 0.5;
            let cy = y - 0.5;
            let a = cy.atan2(cx);
            let r = (cx * cx + cy * cy).sqrt() * 1.414;
            let edge = 0.34 + 0.10 * (5.0 * a).cos();
            let d = (r / edge) / 3.0;
            (p * 1.05 - d) * 30.0 + 0.5
        }
        "elmohamdy.tilt-wipe" => {
            let c = 0.349f32.cos();
            let s = 0.349f32.sin();
            let t = x * c + y * s;
            let order = ((t + 0.2) / 1.25).clamp(0.0, 1.0);
            (p * 1.08 - order) * 40.0 + 0.5
        }
        "elmohamdy.triangle-wipe" => {
            let d = (1.0 - y) * 0.9 + (x - 0.5).abs() * 0.8;
            (p * 1.15 - d) * 30.0 + 0.5
        }
        "elmohamdy.vertical-blinds" => {
            let local = fract(x * 14.0);
            (p * 1.02 - local) * 40.0 + 0.5
        }
        "elmohamdy.wave-wipe" => {
            let edge = p * 1.12 - 0.06 + 0.055 * (x * 9.0).sin();
            (edge - y) * 50.0 + 0.5
        }
        _ => return None,
    };
    Some(value.clamp(0.0, 1.0))
}

/// Where `uv` was before a twist about the centre, taken in pixels so the
/// swirl is round on any frame, its reach measured in heights.
fn swirl_uv(uv: [f32; 2], amount: f32, size: [f32; 2]) -> [f32; 2] {
    let cx = (uv[0] - 0.5) * size[0];
    let cy = (uv[1] - 0.5) * size[1];
    let d = (cx * cx + cy * cy).sqrt() / size[1];
    let a = amount * (1.0 - smoothstep(0.0, 0.7, d));
    let s = a.sin();
    let co = a.cos();
    [
        (cx * co - cy * s) / size[0] + 0.5,
        (cx * s + cy * co) / size[1] + 0.5,
    ]
}

/// Light added in the display encoding, up to white and no further: a
/// highlight already brighter than that stays as bright as it was.
fn burn_to_white(rgb: Rgb, flash: Rgb) -> Rgb {
    let lit = to_display(rgb);
    from_display(std::array::from_fn(|channel| {
        (lit[channel] + flash[channel]).min(lit[channel].max(1.0))
    }))
}

/// The shader's integer hash, bit for bit: the flicker picks its frames
/// with it, so a different hash would pick different ones.
fn hash2(px: f32, py: f32, seed: f32) -> f32 {
    let mut h = px.to_bits() ^ (py.to_bits().wrapping_mul(0x9e37_79b9))
        ^ (seed.to_bits().wrapping_mul(0x85eb_ca6b));
    h = (h ^ (h >> 16)).wrapping_mul(0x7feb_352d);
    h = (h ^ (h >> 15)).wrapping_mul(0x846c_a68b);
    h ^= h >> 16;
    (h >> 8) as f32 / 16_777_216.0
}

/// Whether a point lies inside the picture, as the spin asks before it
/// samples one.
fn in_bounds(uv: [f32; 2]) -> bool {
    (0.0..=1.0).contains(&uv[0]) && (0.0..=1.0).contains(&uv[1])
}

/// Where `uv` was before the picture turned by `angle` and grew by `scale`
/// about its centre. The turn is taken in pixels, so a wide frame turns
/// rigidly rather than shearing.
fn spin_uv(uv: [f32; 2], angle: f32, scale: f32, size: [f32; 2]) -> [f32; 2] {
    let cx = (uv[0] - 0.5) * size[0];
    let cy = (uv[1] - 0.5) * size[1];
    let s = angle.sin();
    let co = angle.cos();
    let rx = (cx * co - cy * s) / scale.max(0.0001);
    let ry = (cx * s + cy * co) / scale.max(0.0001);
    [rx / size[0] + 0.5, ry / size[1] + 0.5]
}

/// A parametric heart: r(theta) = sin(theta)*sqrt(|cos theta|)/(sin theta + 1.4),
/// whose denominator never nears zero.
fn heart_d(p: [f32; 2]) -> f32 {
    let x = p[0];
    let y = -p[1] - 0.1;
    let r = (x * x + y * y).sqrt();
    let theta = x.atan2(y);
    let boundary = 0.55 * (theta.sin() * theta.cos().abs().sqrt() / (theta.sin() + 1.4) + 1.1);
    r - boundary
}

/// A five-point shape, the radius snapped toward the nearest of five
/// symmetric angles.
fn star_d(p: [f32; 2]) -> f32 {
    let r = (p[0] * p[0] + p[1] * p[1]).sqrt();
    let a = p[1].atan2(p[0]);
    let seg = std::f32::consts::TAU / 5.0;
    let m = ((a / seg + 0.5).floor() * seg - a).cos() * 0.35 + 0.65;
    r - 0.75 * m
}

/// One parameter of a transition's `Params`, four bytes a slot.
fn scalar(pass: &TransitionPass, slot: usize) -> f32 {
    let at = slot * 4;
    pass.params.get(at..at + 4).map_or(0.0, |bytes| {
        f32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
    })
}

fn smoothstep(edge0: f32, edge1: f32, value: f32) -> f32 {
    if (edge1 - edge0).abs() < 1e-9 {
        return if value >= edge1 { 1.0 } else { 0.0 };
    }
    let t = ((value - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn to_display(rgb: Rgb) -> Rgb {
    rgb.map(|channel| channel.signum() * channel.abs().powf(1.0 / 2.4))
}

fn from_display(rgb: Rgb) -> Rgb {
    rgb.map(|channel| channel.signum() * channel.abs().powf(2.4))
}

fn mix(a: Rgb, b: Rgb, amount: f32) -> Rgb {
    std::array::from_fn(|channel| a[channel] + (b[channel] - a[channel]) * amount)
}

/// The package's colour at `uv`: `sources` is the outgoing and incoming
/// picture, and `params` reads the pass's knobs.
fn mix_at(
    sources: &(Picture<'_>, Picture<'_>),
    uv: [f32; 2],
    progress: f32,
    package: &str,
    params: &dyn Fn(usize) -> f32,
    size: [f32; 2],
) -> Rgb {
    let (from, to) = sources;
    match package {
        "concat.dissolve" => mix(from.at(uv), to.at(uv), progress),
        "concat.fade-black" => {
            let base = if progress >= 0.5 { to.at(uv) } else { from.at(uv) };
            let dark = 1.0 - (progress * 2.0 - 1.0).abs();
            from_display(to_display(base).map(|channel| channel * (1.0 - dark)))
        }
        "concat.dip-to-black" => {
            // A hold on black widens the dark middle of the cut; either
            // side of it one picture is scaled down in display space.
            let hold = (params(0) * 0.01).clamp(0.0, 0.9) * 0.5;
            let out_k = 1.0 - smoothstep(0.0, 0.5 - hold, progress);
            let in_k = smoothstep(0.5 + hold, 1.0, progress);
            let (base, k) = if progress < 0.5 {
                (from.at(uv), out_k)
            } else {
                (to.at(uv), in_k)
            };
            base.map(|channel| channel * k)
        }
        "concat.dip-to-white" => {
            let hold = (params(0) * 0.01).clamp(0.0, 0.9) * 0.5;
            let out_k = smoothstep(0.0, 0.5 - hold, progress);
            let in_k = 1.0 - smoothstep(0.5 + hold, 1.0, progress);
            let (base, k) = if progress < 0.5 {
                (from.at(uv), out_k)
            } else {
                (to.at(uv), in_k)
            };
            mix(base, [1.0; 3], k)
        }
        "concat.dip-to-color" => {
            let colour = [params(0) * 0.01, params(1) * 0.01, params(2) * 0.01];
            let k = 1.0 - (progress * 2.0 - 1.0).abs();
            let k = smoothstep(0.0, 1.0, k);
            let base = if progress < 0.5 { from.at(uv) } else { to.at(uv) };
            mix(base, colour, k)
        }
        "concat.additive-dissolve" => {
            // Both shots add their light at the middle of the cut.
            let a = from.at(uv);
            let b = to.at(uv);
            let k = 1.0 - (progress * 2.0 - 1.0).abs();
            let lift = params(0) * 0.01 * k * k;
            let base = mix(a, b, progress);
            let both: Rgb = std::array::from_fn(|channel| {
                a[channel] * (1.0 - progress) + b[channel] * progress
            });
            std::array::from_fn(|channel| base[channel] + both[channel] * lift)
        }
        "concat.iris" => {
            // A circle in pixels, measured in half-diagonals so it reaches
            // the corners of any frame.
            let p = smoothstep(0.0, 1.0, progress);
            let dx = (uv[0] - 0.5) * size[0];
            let dy = (uv[1] - 0.5) * size[1];
            let diagonal = 0.5 * (size[0] * size[0] + size[1] * size[1]).sqrt();
            let d = (dx * dx + dy * dy).sqrt() / diagonal;
            let radius = p * 1.15;
            let soft = (params(0) * 0.01).max(0.02);
            let m = smoothstep(radius - soft, radius + soft, d);
            mix(to.at(uv), from.at(uv), m)
        }
        "concat.clock-wipe" => {
            // A hand sweeps clockwise from twelve, its edges a pixel soft.
            let p = smoothstep(0.0, 1.0, progress);
            if p >= 1.0 {
                return to.at(uv);
            }
            let cx = (uv[0] - 0.5) * size[0];
            let cy = (uv[1] - 0.5) * size[1];
            let mut a = cx.atan2(-cy);
            if a < 0.0 {
                a += std::f32::consts::TAU;
            }
            let r = (cx * cx + cy * cy).sqrt();
            let swept = ((p * std::f32::consts::TAU - a) * r + 0.5).clamp(0.0, 1.0);
            let started = (a * r + 0.5).clamp(0.0, 1.0);
            mix(from.at(uv), to.at(uv), swept * started)
        }
        "concat.flash" => {
            let k = (-((progress - 0.5) * 7.0).powi(2)).exp() * params(0) * 0.01;
            let base = mix(
                from.at(uv),
                to.at(uv),
                smoothstep(0.42, 0.58, progress),
            );
            base.map(|channel| channel + k * 2.0)
        }
        "concat.split" => {
            // Each half slides out of the frame, the incoming shot showing
            // through the space it leaves.
            let p = smoothstep(0.0, 1.0, progress);
            let horizontal = params(0) < 0.5;
            let c = if horizontal { uv[0] } else { uv[1] };
            let half_shift = p * 0.5;
            let src = if c < 0.5 { c + half_shift } else { c - half_shift };
            let inside_from = (c < 0.5 && src < 0.5) || (c >= 0.5 && src >= 0.5);
            if inside_from {
                let at = if horizontal { [src, uv[1]] } else { [uv[0], src] };
                from.at(at)
            } else {
                to.at(uv)
            }
        }
        "concat.luma-fade" => {
            // The incoming shot arrives first where it is brightest.
            let a = from.at(uv);
            let b = to.at(uv);
            let l = (0.2126 * b[0] + 0.7152 * b[1] + 0.0722 * b[2]).clamp(0.0, 1.0);
            let s = (params(0) * 0.01).max(0.01);
            let t = progress * (1.0 + s) - s;
            let inner = (1.0 - l) * (1.0 - s);
            let m = if progress >= 1.0 {
                1.0
            } else {
                ((t - inner) / s + 0.5).clamp(0.0, 1.0)
            };
            mix(a, b, m)
        }
        "concat.mirror" => {
            // The incoming shot unfolds out of the centre line.
            let p = smoothstep(0.0, 1.0, progress);
            let x = (uv[0] - 0.5).abs();
            if x < p * 0.5 {
                to.at([0.5 + (uv[0] - 0.5) / p.max(0.001) * 0.5, uv[1]])
            } else {
                from.at([0.5 + (uv[0] - 0.5), uv[1]])
            }
        }
        "concat.soft-wipe" => {
            let a = params(1).to_radians();
            let d = [a.cos(), a.sin()];
            let s = params(0) * 0.01;
            let along = (uv[0] - 0.5) * d[0] + (uv[1] - 0.5) * d[1] + 0.5;
            let t = progress * (1.0 + s) - s;
            let m = if progress >= 1.0 {
                0.0
            } else {
                smoothstep(t, t + s, 1.0 - along).clamp(0.0, 1.0)
            };
            mix(to.at(uv), from.at(uv), m)
        }
        "concat.shape-wipe" => {
            let p = smoothstep(0.0, 1.0, progress);
            let unit = 0.5 * size[0].min(size[1]);
            let c = [(uv[0] - 0.5) * size[0] / unit, (uv[1] - 0.5) * size[1] / unit];
            let reach = (size[0] * size[0] + size[1] * size[1]).sqrt() / (2.0 * unit);
            let shape = params(0);
            let d = if shape < 0.5 {
                (c[0] * c[0] + c[1] * c[1]).sqrt()
            } else if shape < 1.5 {
                heart_d(c)
            } else {
                star_d(c)
            };
            let threshold = p * (reach + 1.6) - 1.0;
            let soft = (params(1) * 0.01).max(0.02) * 1.5;
            let m = smoothstep(threshold - soft, threshold + soft, d);
            mix(to.at(uv), from.at(uv), m)
        }
        "concat.mosaic" => {
            // The picture breaks into blocks at the middle of the cut and
            // comes back together.
            let k = 1.0 - (progress * 2.0 - 1.0).abs();
            let n = size[0] + (params(0).max(2.0) - size[0]) * smoothstep(0.0, 1.0, k);
            let cells = [n, n * size[1] / size[0]];
            let q = [
                ((uv[0] * cells[0]).floor() + 0.5) / cells[0],
                ((uv[1] * cells[1]).floor() + 0.5) / cells[1],
            ];
            let at = if k > 0.01 { q } else { uv };
            mix(from.at(at), to.at(at), smoothstep(0.35, 0.65, progress))
        }
        "concat.slice" => {
            // Columns slide out one after another, the incoming shot
            // showing through the gap each one leaves.
            let n = params(0).floor().max(2.0);
            let i = (uv[0] * n).floor();
            let delay = i / n * 0.5;
            let t = ((progress - delay) / 0.5).clamp(0.0, 1.0);
            let s = smoothstep(0.0, 1.0, t);
            let even = (i - (i / 2.0).floor() * 2.0) < 0.5;
            // select(1.0, -1.0, even) is the even columns going up, the odd
            // ones down.
            let dir = if even { -1.0 } else { 1.0 };
            let y = uv[1] + dir * s;
            if (0.0..=1.0).contains(&y) {
                from.at([uv[0], y])
            } else {
                to.at(uv)
            }
        }
        "concat.spin" => {
            let p = smoothstep(0.0, 1.0, progress);
            let full = params(0) * std::f32::consts::TAU;
            let ang = p * full;
            let a_uv = spin_uv(uv, ang, 1.0 - p * 0.9, size);
            let b_uv = spin_uv(uv, ang - full, 0.1 + p * 0.9, size);
            let a = if in_bounds(a_uv) { from.at(a_uv) } else { [0.0; 3] };
            let b = if in_bounds(b_uv) { to.at(b_uv) } else { [0.0; 3] };
            mix(a, b, p)
        }
        "concat.cross-zoom" => {
            // Ten taps inwards on both pictures, the pair crossed.
            let k = 1.0 - (progress * 2.0 - 1.0).abs();
            let amount = params(0) * 0.01 * 0.25 * k;
            let d = [uv[0] - 0.5, uv[1] - 0.5];
            let mut a = [0.0f32; 3];
            let mut b = [0.0f32; 3];
            for i in 0..10 {
                let t = i as f32 / 9.0;
                let at = [
                    (0.5 + d[0] * (1.0 - amount * t)).clamp(0.0, 1.0),
                    (0.5 + d[1] * (1.0 - amount * t)).clamp(0.0, 1.0),
                ];
                let from_px = from.at(at);
                let to_px = to.at(at);
                for channel in 0..3 {
                    a[channel] += from_px[channel];
                    b[channel] += to_px[channel];
                }
            }
            let a = a.map(|value| value * 0.1);
            let b = b.map(|value| value * 0.1);
            mix(a, b, smoothstep(0.35, 0.65, progress))
        }
        "concat.flicker" => {
            if progress <= 0.0 {
                return from.at(uv);
            }
            if progress >= 1.0 {
                return to.at(uv);
            }
            let k = 1.0 - (progress * 2.0 - 1.0).abs();
            let phase = (progress * params(0) * 2.0).floor();
            let flip = hash2(phase, 3.0, 1.0) < 0.5;
            if progress > 0.8 {
                return to.at(uv);
            }
            if progress < 0.2 {
                return from.at(uv);
            }
            let dim = 0.75 + 0.25 * k;
            let base = if flip { to.at(uv) } else { from.at(uv) };
            base.map(|channel| channel * dim)
        }
        "concat.solarize-transition" => {
            let k = (1.0 - (progress * 2.0 - 1.0).abs()) * params(0) * 0.01;
            let base = mix(from.at(uv), to.at(uv), smoothstep(0.35, 0.65, progress));
            let inside = base.map(|channel| channel.clamp(0.0, 1.0));
            let inverted = inside.map(|channel| 1.0 - channel);
            let high = inside.map(|channel| if channel >= 0.5 { 1.0 } else { 0.0 });
            // Above half the channel inverts, below it stays: the shader's
            // step() picks between the two per channel.
            let target: Rgb = std::array::from_fn(|channel| {
                base[channel] + (inverted[channel] - base[channel]) * high[channel]
            });
            mix(base, target, k)
        }
        "concat.rgb-split-wipe" => {
            let k = (1.0 - (progress * 2.0 - 1.0).abs()) * params(0) * 0.0004;
            let a = [
                from.at([uv[0] + k, uv[1]])[0],
                from.at(uv)[1],
                from.at([uv[0] - k, uv[1]])[2],
            ];
            let b = [
                to.at([uv[0] - k, uv[1]])[0],
                to.at(uv)[1],
                to.at([uv[0] + k, uv[1]])[2],
            ];
            mix(a, b, smoothstep(0.0, 1.0, progress))
        }
        "concat.tv-power" => {
            // The picture squashes to a line, then opens out again on the
            // incoming one, both ends glowing as a tube does.
            if progress < 0.5 {
                let k = smoothstep(0.0, 1.0, progress * 2.0);
                let h = (1.0 - k).max(0.004);
                let y = (uv[1] - 0.5) / h + 0.5;
                if !(0.0..=1.0).contains(&y) {
                    return [0.0; 3];
                }
                let glow = 1.0 + 3.0 * k * k;
                return from.at([uv[0], y]).map(|channel| channel * glow);
            }
            let k = smoothstep(0.0, 1.0, (progress - 0.5) * 2.0);
            let h = k.max(0.004);
            let y = (uv[1] - 0.5) / h + 0.5;
            if !(0.0..=1.0).contains(&y) {
                return [0.0; 3];
            }
            let glow = 1.0 + 3.0 * (1.0 - k) * (1.0 - k);
            to.at([uv[0], y]).map(|channel| channel * glow)
        }
        "concat.film-dissolve" => {
            // The two pictures mixed in square-root light, which keeps the
            // middle of the cut brighter than a plain dissolve.
            let a = from.at(uv);
            let b = to.at(uv);
            let p = smoothstep(0.0, 1.0, progress);
            let g = mix(
                a.map(|channel| channel.max(0.0).sqrt()),
                b.map(|channel| channel.max(0.0).sqrt()),
                p,
            );
            g.map(|channel| channel * channel)
        }
        "concat.film-burn" => {
            let base = mix(from.at(uv), to.at(uv), progress);
            let burn = smoothstep(0.0, 0.5, progress)
                * (1.0 - smoothstep(0.5, 1.0, progress))
                * 4.0;
            let heat = params(0) * 0.01;
            let warm = [burn * heat, 0.85 * burn * heat, 0.6 * burn * heat];
            burn_to_white(base, warm)
        }
        "concat.light-leak-flash" => {
            let base = mix(from.at(uv), to.at(uv), progress);
            let curve = 1.0 - (progress * 2.0 - 1.0).abs();
            let pos = uv[0] * 0.7 + uv[1] * 0.3;
            let leak = (-((pos - progress).powi(2) * 12.0)).exp();
            let burn = (curve * 0.8 + leak * 0.5) * params(0) * 0.01;
            burn_to_white(base, [burn, 0.85 * burn, 0.6 * burn])
        }
        "concat.light-leak-transition" => {
            let p = smoothstep(0.0, 1.0, progress);
            let base = mix(from.at(uv), to.at(uv), p);
            let sweep = uv[0] + uv[1] * 0.3 - (p * 2.2 - 0.6);
            let core = (-(sweep * sweep * 22.0)).exp() * 1.4;
            let halo = (-(sweep * sweep * 6.0)).exp() * 0.6;
            let k = params(0) * 0.01;
            let hot = [1.0, 0.95, 0.85];
            let warm = [1.0, 0.8, 0.5];
            let leak: Rgb = std::array::from_fn(|channel| {
                hot[channel] * core * k * 1.3 + warm[channel] * halo * k
            });
            burn_to_white(base, leak)
        }
        "concat.swirl" => {
            let p = smoothstep(0.0, 1.0, progress);
            let k = (p * std::f32::consts::PI).sin() * params(0) * 0.06;
            let a = from.at(swirl_uv(uv, k, size));
            let b = to.at(swirl_uv(uv, -k, size));
            mix(a, b, p)
        }
        "concat.blur-dissolve" => {
            // A 3x3 blur on each picture, peaking at the middle of the cut
            // and resolving sharp at both ends.
            let k = 1.0 - (progress * 2.0 - 1.0).abs();
            let radius = k * params(0) * 0.3;
            let step = [radius / size[0], radius / size[1]];
            let soft = |picture: &Picture<'_>| -> Rgb {
                let mut sum = [0.0f32; 3];
                for y in -1..=1 {
                    for x in -1..=1 {
                        let at = [uv[0] + x as f32 * step[0], uv[1] + y as f32 * step[1]];
                        let sample = picture.at(at);
                        for channel in 0..3 {
                            sum[channel] += sample[channel];
                        }
                    }
                }
                sum.map(|value| value / 9.0)
            };
            mix(soft(from), soft(to), progress)
        }
        "concat.zoom-blur-transition" => {
            let dir = [uv[0] - 0.5, uv[1] - 0.5];
            let k = (progress * 3.14159).sin();
            let zoom = 1.0 + k * 0.5;
            let blur = k * (params(0) * 0.0006);
            let mut sum = [0.0f32; 3];
            for i in 0..5 {
                let scale = 1.0 + i as f32 * blur;
                let at = [
                    0.5 + (dir[0] / zoom) * scale,
                    0.5 + (dir[1] / zoom) * scale,
                ];
                let blended = mix(from.at(at), to.at(at), progress);
                for channel in 0..3 {
                    sum[channel] += blended[channel];
                }
            }
            sum.map(|value| value / 5.0)
        }
        "concat.radial-blur-transition" => {
            // Ten taps turned around the centre, the pair crossed at each.
            let k = (1.0 - (progress * 2.0 - 1.0).abs()) * params(0) * 0.01 * 0.25;
            let d = [uv[0] - 0.5, uv[1] - 0.5];
            let mut acc = [0.0f32; 3];
            for i in 0..10 {
                let t = (i as f32 / 9.0 - 0.5) * k;
                let c = t.cos();
                let s = t.sin();
                let at = [
                    (d[0] * c - d[1] * s + 0.5).clamp(0.0, 1.0),
                    (d[0] * s + d[1] * c + 0.5).clamp(0.0, 1.0),
                ];
                let blended = mix(from.at(at), to.at(at), smoothstep(0.35, 0.65, progress));
                for channel in 0..3 {
                    acc[channel] += blended[channel];
                }
            }
            acc.map(|value| value * 0.1)
        }
        "elmohamdy.luma-wipe" => {
            // The incoming shot arrives first where the outgoing one is
            // brightest, the cutoff sweeping from white down past black.
            if progress <= 0.0 {
                return from.at(uv);
            }
            if progress >= 1.0 {
                return to.at(uv);
            }
            let s = (params(0) / 100.0).clamp(0.0, 1.0);
            let cutoff = (1.0 - progress) * (1.0 + s) - s * 0.5;
            let outgoing = from.at(uv);
            let level = 0.2126 * outgoing[0] + 0.7152 * outgoing[1] + 0.0722 * outgoing[2];
            let w = if s < 1e-4 {
                if level >= cutoff {
                    1.0
                } else {
                    0.0
                }
            } else {
                ((level - cutoff) / s).clamp(0.0, 1.0)
            };
            mix(outgoing, to.at(uv), w)
        }
        "elmohamdy.whip-blur" => {
            // Both pictures smear across the cut while one slides over the
            // other: twelve taps along the horizontal.
            if progress <= 0.0 {
                return from.at(uv);
            }
            if progress >= 1.0 {
                return to.at(uv);
            }
            let k = (params(0) / 100.0).clamp(0.0, 1.0);
            let e = progress * progress * (3.0 - 2.0 * progress);
            let shift = k * 0.25 * size[0];
            let radius = (std::f32::consts::PI * progress.clamp(0.0, 1.0)).sin()
                * k * 0.02 * size[1];
            let smear = |picture: &Picture<'_>, centre: [f32; 2]| -> Rgb {
                let mut sum = [0.0f32; 3];
                for tap in 0..12 {
                    let t = (tap as f32 + 0.5) / 12.0 - 0.5;
                    let at = [centre[0] + 2.0 * t * radius / size[0], centre[1]];
                    let sample = picture.at(at);
                    for channel in 0..3 {
                        sum[channel] += sample[channel];
                    }
                }
                sum.map(|value| value / 12.0)
            };
            let outgoing = smear(from, [uv[0] + e * shift / size[0], uv[1]]);
            let incoming = smear(to, [uv[0] - (1.0 - e) * shift / size[0], uv[1]]);
            mix(outgoing, incoming, smoothstep(0.35, 0.65, progress))
        }
        "concat.fade-white" => {
            let base = if progress >= 0.5 { to.at(uv) } else { from.at(uv) };
            let light = 1.0 - (progress * 2.0 - 1.0).abs();
            from_display(mix(to_display(base), [1.0; 3], light))
        }
        "concat.push" => {
            let p = smoothstep(0.0, 1.0, progress);
            let direction = params(0);
            let axis = if direction < 0.5 {
                [1.0, 0.0]
            } else if direction < 1.5 {
                [-1.0, 0.0]
            } else if direction < 2.5 {
                [0.0, 1.0]
            } else {
                [0.0, -1.0]
            };
            let incoming = [uv[0] - axis[0] * (1.0 - p), uv[1] - axis[1] * (1.0 - p)];
            if (0.0..=1.0).contains(&incoming[0]) && (0.0..=1.0).contains(&incoming[1]) {
                return to.at(incoming);
            }
            from.at([uv[0] + axis[0] * p, uv[1] + axis[1] * p])
        }
        "concat.slide" => {
            let p = smoothstep(0.0, 1.0, progress);
            let direction = params(0);
            let offset = if direction < 0.5 {
                [-(1.0 - p), 0.0]
            } else if direction < 1.5 {
                [1.0 - p, 0.0]
            } else if direction < 2.5 {
                [0.0, -(1.0 - p)]
            } else {
                [0.0, 1.0 - p]
            };
            let coord = [uv[0] - offset[0], uv[1] - offset[1]];
            if !(0.0..=1.0).contains(&coord[0]) || !(0.0..=1.0).contains(&coord[1]) {
                return from.at(uv);
            }
            to.at(coord)
        }
        "concat.linear-wipe" => {
            let p = smoothstep(0.0, 1.0, progress);
            let direction = params(0);
            let coord = if direction < 0.5 {
                uv[0]
            } else if direction < 1.5 {
                1.0 - uv[0]
            } else if direction < 2.5 {
                1.0 - uv[1]
            } else {
                uv[1]
            };
            let soft = (params(1) * 0.003).max(0.001);
            let m = smoothstep(p - soft, p + soft, coord);
            mix(to.at(uv), from.at(uv), m)
        }
        "concat.zoom-transition" => {
            let p = smoothstep(0.0, 1.0, progress);
            let (out_scale, in_scale) = if params(0) < 0.5 {
                (1.0 + p * 1.6, 1.6 - p * 1.6)
            } else {
                (1.0 - p * 0.6, 0.4 + p * 0.6)
            };
            let zoom = |uv: [f32; 2], amount: f32| {
                [
                    (uv[0] - 0.5) / amount.max(0.0001) + 0.5,
                    (uv[1] - 0.5) / amount.max(0.0001) + 0.5,
                ]
            };
            mix(from.at(zoom(uv, out_scale)), to.at(zoom(uv, in_scale)), p)
        }
        "concat.whip-pan" => {
            // Five taps across the direction of travel, each one choosing
            // the outgoing picture or the incoming one by which side of
            // the moving edge it falls on - the shader's own loop.
            let p = smoothstep(0.0, 1.0, progress);
            let blur = (progress * std::f32::consts::PI).sin() * (params(0) * 0.0008);
            let mut sum = [0.0f32; 3];
            for tap in -2..=2 {
                let offset = tap as f32 * blur;
                let outgoing = from.at([uv[0] + p + offset, uv[1]]);
                let incoming = to.at([uv[0] - (1.0 - p) + offset, uv[1]]);
                let pick = if uv[0] >= 1.0 - p { incoming } else { outgoing };
                for channel in 0..3 {
                    sum[channel] += pick[channel];
                }
            }
            sum.map(|channel| channel / 5.0)
        }
        other => match drop_mask(other, uv, smoothstep(0.0, 1.0, progress)) {
            // Every drop-in package is the same recipe: a mask swept across
            // the picture, then a mix by it.
            Some(weight) => mix(from.at(uv), to.at(uv), weight),
            None => from.at(uv),
        },
    }
}
