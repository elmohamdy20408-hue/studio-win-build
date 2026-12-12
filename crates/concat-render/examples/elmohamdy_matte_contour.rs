//! Native GPU/CPU matte-contour diagnostic using own synthetic input only.
use concat_core::frame::Frame;
use concat_effects::Catalogue;
use concat_render::{Compositor, FramePlan, PlannedLayer, WgpuCompositor, detached_clip};
use std::{collections::BTreeMap, fs, sync::Arc};
fn draw(gpu: &mut WgpuCompositor, source: &Frame, values: &[(&str, f64)]) -> Frame {
    let cat = Catalogue::builtin();
    let p = cat.get("elmohamdy.matte-contour").unwrap();
    let values: BTreeMap<String, f64> = values.iter().map(|(k, v)| (k.to_string(), *v)).collect();
    let mut layer = PlannedLayer::picture(detached_clip(), Arc::new(source.clone()));
    layer.effects.push(p.pass(&values, None).unwrap());
    let mut plan = FramePlan::empty(source.width(), source.height());
    plan.canvas = [0, 0, 0, 0];
    plan.layers.push(layer);
    let out = gpu.render(&plan);
    assert!(!gpu.lost());
    out
}
fn oracle(src: &Frame, x: u32, y: u32, r: i32, amount: f64) -> [u8; 4] {
    let c = src.pixel(x, y).unwrap();
    let a = c[3] as f64 / 255.;
    let mut d = a;
    for dy in -r..=r {
        for dx in -r..=r {
            if dx * dx + dy * dy > r * r {
                continue;
            }
            let px = x as i32 + dx;
            let py = y as i32 + dy;
            if px >= 0 && py >= 0 {
                if let Some(n) = src.pixel(px as u32, py as u32) {
                    d = d.max(n[3] as f64 / 255.);
                }
            }
        }
    }
    let extra = (d - a) * amount;
    let alpha = a + extra;
    if alpha == 0. {
        return [0, 0, 0, 0];
    }
    // Harness uses pure RED contour. Independently apply the Studio SDR BT.1886 gamma 2.4 transfer.
    let lin = |v: u8| (v as f64 / 255.).powf(2.4);
    let srgb = |f: f64| (f.powf(1. / 2.4) * 255.).round().clamp(0., 255.) as u8;
    [
        srgb((lin(c[0]) * a + extra) / alpha),
        srgb(lin(c[1]) * a / alpha),
        srgb(lin(c[2]) * a / alpha),
        (alpha * 255.).round() as u8,
    ]
}
fn main() {
    let out = "/tmp/elmohamdy-contour-output";
    fs::create_dir_all(out).unwrap();
    let mut gpu = WgpuCompositor::new().expect("GPU mandatory");
    println!("software adapter: {}", gpu.on_software_adapter());
    let cat = Catalogue::builtin();
    let p = cat.get("elmohamdy.matte-contour").unwrap();
    let mut probes = 0;
    for q in &p.probes {
        let got = gpu
            .probe(&[p.probe_pass(q).unwrap()], q.input, 8, 0.)
            .unwrap();
        q.check(got).unwrap();
        probes += 1;
    }
    println!("{probes} native half-float GPU probes pass");
    let mut compared = 0;
    for (w, h) in [(64, 32), (32, 64)] {
        let mut src = Frame::black(w, h);
        src.fill([0, 0, 0, 0]);
        // Two shapes and a single edge pixel, including fractional/feathered alpha.
        for y in 0..h {
            for x in 0..w {
                let at = ((y * w + x) * 4) as usize;
                let a = if x >= w / 3 && x < w / 2 && y >= h / 3 && y < h * 2 / 3 {
                    255
                } else if x == w / 2 && y >= h / 3 && y < h * 2 / 3 {
                    128
                } else if x == 0 && y == h / 2 {
                    255
                } else if (x as i32 - (w * 3 / 4) as i32).pow(2)
                    + (y as i32 - (h / 2) as i32).pow(2)
                    < 9
                {
                    64
                } else {
                    0
                };
                src.pixels_mut()[at..at + 4].copy_from_slice(&[40, 120, 210, a]);
            }
        }
        for radius in [0, 1, 4, 8] {
            for amount in [0., 0.5, 1.] {
                let got = draw(
                    &mut gpu,
                    &src,
                    &[
                        ("radius", radius as f64),
                        ("amount", amount * 100.),
                        ("red", 100.),
                        ("green", 0.),
                        ("blue", 0.),
                    ],
                );
                for y in 0..h {
                    for x in 0..w {
                        let want = oracle(&src, x, y, radius, amount);
                        let actual = got.pixel(x, y).unwrap();
                        for k in 0..4 {
                            if want[3] > 0 || k == 3 {
                                assert!(
                                    (actual[k] as i32 - want[k] as i32).abs() <= 3,
                                    "{w}x{h},r{radius},a{amount},({x},{y}), got {actual:?},want {want:?}"
                                );
                            }
                        }
                        compared += 1;
                    }
                }
                fs::write(
                    format!("{out}/{w}x{h}-r{radius}-a{amount}.rgba"),
                    got.pixels(),
                )
                .unwrap();
            }
        }
    }
    // Fully opaque footage cannot acquire a subject outline.
    let mut opaque = Frame::black(64, 32);
    opaque.fill([40, 120, 210, 255]);
    let base = draw(&mut gpu, &opaque, &[("amount", 0.)]);
    let got = draw(&mut gpu, &opaque, &[]);
    assert_eq!(base.pixels(), got.pixels());
    // An original geometric cutout for visual inspection, never competitor media.
    let (w, h) = (480, 320);
    let mut own = Frame::black(w, h);
    own.fill([0, 0, 0, 0]);
    for y in 0..h {
        for x in 0..w {
            let dx = x as f64 - 240.;
            let dy = y as f64 - 112.;
            let head = dx * dx + dy * dy < 43. * 43.;
            let body = y > 148 && y < 285 && dx.abs() < (60. - (y as f64 - 148.) * 0.18);
            let arms = y > 170 && y < 200 && dx.abs() < 110.;
            if head || body || arms {
                let at = ((y * w + x) * 4) as usize;
                own.pixels_mut()[at..at + 4].copy_from_slice(&[45, 140, 210, 255]);
            }
        }
    }
    for (label, amount) in [("before", 0.), ("after", 100.)] {
        let got = draw(&mut gpu, &own, &[("amount", amount), ("radius", 8.)]);
        fs::write(format!("{out}/own-{label}.rgba"), got.pixels()).unwrap();
    }
    println!(
        "PASS {compared} GPU pixel comparisons (24 spatial/opacity/aspect cases) plus opaque identity and own cutout visual output"
    );
}
