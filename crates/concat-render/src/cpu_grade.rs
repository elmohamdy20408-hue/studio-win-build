// SPDX-License-Identifier: AGPL-3.0-or-later
//! Point operations matching the bundled SDR colour shaders. Arbitrary WGSL
//! and textures are deliberately not interpreted on the CPU.
use concat_core::ShaderPass;

type Rgb = [f32; 3];
type Mat = [Rgb; 3];

/// The built-in grading IDs with a native per-pixel implementation.
pub fn cpu_grade_supported(id: &str) -> bool {
    matches!(id, "concat.exposure" | "concat.contrast" | "concat.saturation" | "concat.white-balance")
}

#[derive(Clone, Copy)]
struct Grade {
    op: Operation,
    strength: f32,
}

#[derive(Clone, Copy)]
enum Operation {
    Exposure(f32),
    Contrast(f32),
    Saturation(f32),
    Balance(Mat),
}

pub(crate) struct Grades(Vec<Grade>);

impl Grades {
    pub(crate) fn new(passes: &[ShaderPass]) -> Self {
        let grades = passes.iter().filter_map(|pass| {
            if pass.lut.is_some() || !pass.stages.is_empty() { return None; }
            let read = |key, default| pass.values.get(key).copied().unwrap_or(default) as f32;
            let op = match pass.package.as_str() {
                "concat.exposure" => Operation::Exposure(read("stops", 0.0).exp2()),
                "concat.contrast" => Operation::Contrast(1.0 + read("amount", 0.0) / 100.0),
                "concat.saturation" => {
                    let s = read("amount", 0.0) / 100.0;
                    Operation::Saturation(if s > 0.0 { 1.0 + 2.0 * s } else { (1.0 + s) * (1.0 + s) })
                }
                "concat.white-balance" => Operation::Balance(balance(read("temperature", 6500.0), read("tint", 0.0))),
                _ => return None,
            };
            Some(Grade { op, strength: pass.intensity })
        }).collect();
        Self(grades)
    }

    pub(crate) fn is_empty(&self) -> bool { self.0.is_empty() }

    pub(crate) fn apply(&self, mut rgb: Rgb) -> Rgb {
        for grade in &self.0 {
            let changed = match grade.op {
                Operation::Exposure(scale) => rgb.map(|c| c * scale),
                Operation::Contrast(amount) => rgb.map(|c| if c > 0.0 { 0.18 * (c.max(1e-10) / 0.18).powf(amount) } else { c }),
                Operation::Saturation(amount) => {
                    let display = rgb.map(|c| c.signum() * c.abs().powf(1.0 / 2.4));
                    let gray = luma(display);
                    display.map(|c| {
                        let x = gray * (1.0 - amount) + c * amount;
                        x.signum() * x.abs().powf(2.4)
                    })
                }
                Operation::Balance(adapt) => mul(adapt, rgb),
            };
            rgb = std::array::from_fn(|i| (rgb[i] * (1.0 - grade.strength) + changed[i] * grade.strength).clamp(-65504.0, 65504.0));
        }
        rgb
    }
}

fn luma(x: Rgb) -> f32 { x[0] * 0.2126 + x[1] * 0.7152 + x[2] * 0.0722 }

// WGSL matrices in concat-effects are stored by column.
fn mul(a: Mat, x: Rgb) -> Rgb {
    std::array::from_fn(|i| a[0][i] * x[0] + a[1][i] * x[1] + a[2][i] * x[2])
}

fn planckian(t: f32) -> [f32; 2] {
    let t = t.clamp(1667.0, 25000.0);
    let k = 1000.0 / t;
    let x = if t <= 4000.0 { ((-0.2661239 * k - 0.2343589) * k + 0.8776956) * k + 0.179910 }
        else { ((-3.0258469 * k + 2.1070379) * k + 0.2226347) * k + 0.240390 };
    let y = if t <= 2222.0 { ((-1.1063814 * x - 1.34811020) * x + 2.18555832) * x - 0.20219683 }
        else if t <= 4000.0 { ((-0.9549476 * x - 1.37418593) * x + 2.09137015) * x - 0.16748867 }
        else { ((3.0817580 * x - 5.87338670) * x + 3.75112997) * x - 0.37001483 };
    let d = -2.0 * x + 12.0 * y + 3.0;
    [4.0 * x / d, 6.0 * y / d]
}

fn cones(t: f32, tint: f32) -> Rgb {
    let [u,v] = planckian(t);
    let [next_u,next_v] = planckian(t * 1.01);
    let [du,dv] = [next_u - u, next_v - v];
    let norm = du.hypot(dv).max(f32::EPSILON);
    let tint = tint * 0.0007 * if -du > 0.0 { -1.0 } else { 1.0 } / norm;
    let [u,v] = [u + dv * tint, v - du * tint];
    let d = 2.0 * u - 8.0 * v + 4.0;
    let [x,y] = [3.0 * u / d, 2.0 * v / d];
    mul([[0.8951,-0.7502,0.0389],[0.2664,1.7135,-0.0685],[-0.1614,0.0367,1.0296]], [x/y, 1.0, (1.0-x-y)/y])
}

fn balance(t: f32, tint: f32) -> Mat {
    let requested = cones(t, tint);
    let reference = cones(6500.0, 0.0);
    let gain: Rgb = std::array::from_fn(|i| requested[i] / reference[i]);
    let input: Mat = [[0.4227252927,0.0556997770,0.0213826437],[0.4913453244,0.9615340509,0.0876418678],[0.0273579445,0.0231838105,0.9805081326]];
    let output: Mat = [[2.5380445168,-0.1460040576,-0.0422985104],[-1.2932769979,1.1166483055,-0.0716072203],[-0.0402368843,-0.0223290262,1.0227526883]];
    let adapt = input.map(|col| mul(output, std::array::from_fn(|i| col[i] * gain[i])));
    let normal = luma(mul(adapt, [1.0; 3]));
    adapt.map(|col| col.map(|value| value / normal))
}
