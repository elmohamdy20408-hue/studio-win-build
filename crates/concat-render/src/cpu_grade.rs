// SPDX-License-Identifier: AGPL-3.0-or-later
//! The bundled SDR colour controls, drawn natively.
//!
//! A machine whose graphics device the self-test turned down still grades:
//! each package below is re-drawn here, pixel for pixel, from the same
//! formulas its shader uses and in the same space, so a frame drawn without
//! a device matches the one drawn with it. Nothing else is interpreted - an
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
        "concat.exposure" | "concat.contrast" | "concat.saturation" | "concat.white-balance"
    )
}

/// A chain of native grades over one picture: what a layer's shader chain
/// would have drawn, in light, before the layer is placed and blended.
pub(crate) fn grade(picture: &Frame, passes: &[ShaderPass]) -> Frame {
    let grades = Grades::new(passes);
    let mut out = picture.clone();
    let width = picture.width() as usize;
    let height = picture.height() as usize;
    let source = picture.pixels();
    let target = out.pixels_mut();
    for y in 0..height {
        for x in 0..width {
            let at = (y * width + x) * 4;
            let mut rgb = [
                linear(f32::from(source[at])),
                linear(f32::from(source[at + 1])),
                linear(f32::from(source[at + 2])),
            ];
            for grade in &grades.0 {
                rgb = grade.apply(rgb);
            }
            target[at] = encode_channel(rgb[0]);
            target[at + 1] = encode_channel(rgb[1]);
            target[at + 2] = encode_channel(rgb[2]);
        }
    }
    out
}

type Rgb = [f32; 3];
/// A matrix in the order the shaders write it: one array a column.
type Mat = [Rgb; 3];

#[derive(Clone, Copy)]
struct Grade {
    op: Operation,
    /// How much of the result to keep over the picture as it came, `0..=1`:
    /// a filter's strength, one for an effect.
    strength: f32,
}

#[derive(Clone, Copy)]
enum Operation {
    Exposure(f32),
    Contrast(f32),
    Saturation(f32),
    Balance(Mat),
}

struct Grades(Vec<Grade>);

impl Grades {
    fn new(passes: &[ShaderPass]) -> Self {
        let grades = passes
            .iter()
            .filter_map(|pass| {
                // A table or a stage of its own is not a point operation:
                // the guards refuse such a chain, and nothing here guesses.
                if pass.lut.is_some() || !pass.stages.is_empty() {
                    return None;
                }
                let read = |index: usize| scalar(pass, index);
                let op = match pass.package.as_str() {
                    "concat.exposure" => Operation::Exposure(read(0).exp2()),
                    "concat.contrast" => Operation::Contrast(1.0 + read(0) / 100.0),
                    "concat.saturation" => {
                        let amount = read(0) / 100.0;
                        Operation::Saturation(if amount > 0.0 {
                            1.0 + 2.0 * amount
                        } else {
                            (1.0 + amount) * (1.0 + amount)
                        })
                    }
                    "concat.white-balance" => Operation::Balance(balance(read(0), read(1))),
                    _ => return None,
                };
                Some(Grade {
                    op,
                    strength: pass.intensity,
                })
            })
            .collect();
        Self(grades)
    }
}

impl Grade {
    /// The package's colour for `rgb`, mixed over the picture as it came by
    /// the strength, in light - the shader's `held(mix(base, treated, ...))`.
    fn apply(&self, rgb: Rgb) -> Rgb {
        let treated = match self.op {
            Operation::Exposure(scale) => rgb.map(|channel| channel * scale),
            Operation::Contrast(amount) => rgb.map(|channel| {
                if channel > 0.0 {
                    0.18 * (channel.max(1e-10) / 0.18).powf(amount)
                } else {
                    channel
                }
            }),
            Operation::Saturation(amount) => {
                // The shader grades the display encoding, then comes back.
                let display = rgb.map(to_display);
                let grey = luma(display);
                let graded = display.map(|channel| grey * (1.0 - amount) + channel * amount);
                graded.map(from_display)
            }
            Operation::Balance(adapt) => mul(adapt, rgb),
        };
        std::array::from_fn(|channel| {
            let mixed = rgb[channel] + (treated[channel] - rgb[channel]) * self.strength;
            mixed.clamp(-65504.0, 65504.0)
        })
    }
}

/// One parameter of a pass, by the slot the shader's `Params` declares it
/// in: every package here holds its knobs as plain floats, one after the
/// other from the struct's first byte.
fn scalar(pass: &ShaderPass, index: usize) -> f32 {
    let at = index * 4;
    pass.params
        .get(at..at + 4)
        .map_or(0.0, |bytes| f32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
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

fn to_display(rgb: Rgb) -> Rgb {
    rgb.map(|channel| channel.signum() * channel.abs().powf(1.0 / 2.4))
}

fn from_display(rgb: Rgb) -> Rgb {
    rgb.map(|channel| channel.signum() * channel.abs().powf(2.4))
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
    // Each column of the cone matrix scaled by its gain, then out of cones.
    let adapted = CONES.map(|column| mul(FROM_CONES, std::array::from_fn(|row| column[row] * gains[row])));
    let normal = luma(mul(adapted, [1.0; 3]));
    adapted.map(|column| column.map(|value| value / normal))
}
