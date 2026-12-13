//! Measures the native colour controls against the bundled shaders running
//! on a real Vulkan device: one frame drawn both ways, the difference in
//! eight-bit code values.
use concat_core::{
    frame::{Frame, Signal},
    time::Rational,
};
use concat_effects::Catalogue;
use concat_render::{Compositor, CpuCompositor, FramePlan, PlannedLayer, WgpuCompositor};
use std::{collections::BTreeMap, sync::Arc};

/// The difference allowed between a frame drawn on the device and the same
/// frame drawn here, in eight-bit code values: a mean no channel may pass,
/// and a ceiling for the worst channel of the worst pixel, so a rounding
/// difference is fine and a real one is not.
const MEAN_LIMIT: f64 = 0.6;
const TAIL_LIMIT: u8 = 2;
const WORST_LIMIT: u8 = 5;

fn main() {
    let mut gpu = WgpuCompositor::software().expect("a Vulkan device to compare against");
    let adapter = gpu.adapter_info();
    assert_eq!(
        adapter.backend,
        concat_render::wgpu::Backend::Vulkan,
        "the reference must be the Vulkan shader, not a fallback"
    );
    println!("REFERENCE {} ({:?})", adapter.name, adapter.device_type);
    let mut cpu = CpuCompositor;
    let catalogue = Catalogue::builtin();

    // A frame with every hue and level in it, so a grade is measured over
    // the whole range rather than one colour: a ramp across, another down,
    // and the blue channel their sum.
    let side = 128u32;
    let mut picture = Frame::black(side, side);
    for (index, pixel) in picture.pixels_mut().chunks_exact_mut(4).enumerate() {
        let x = (index % side as usize) as u8;
        let y = (index / side as usize) as u8;
        pixel.copy_from_slice(&[x.wrapping_mul(2), y.wrapping_mul(2), x.wrapping_add(y), 255]);
    }
    let source = Arc::new(picture);

    let cases: [(&str, Vec<(&str, f64)>); 4] = [
        ("concat.exposure", vec![("stops", 1.25)]),
        ("concat.contrast", vec![("amount", 62.0)]),
        ("concat.saturation", vec![("amount", 55.0)]),
        ("concat.white-balance", vec![("temperature", 3200.0), ("tint", 14.0)]),
    ];
    let mut failures = 0;
    for (id, changed) in cases {
        let package = catalogue.get(id).expect("a bundled colour control");
        let mut passes = package.trial_passes();
        let set: BTreeMap<String, f64> = changed
            .iter()
            .map(|(key, value)| ((*key).to_owned(), *value))
            .collect();
        passes.push(package.pass(&set, None).expect("the changed control"));
        for (index, pass) in passes.into_iter().enumerate() {
            let mut layer = PlannedLayer::picture(concat_render::detached_clip(), Arc::clone(&source));
            layer.effects.push(pass);
            let plan = FramePlan {
                time: Rational::ZERO,
                width: side,
                height: side,
                canvas: [0, 0, 0, 255],
                layers: vec![layer],
                treatments: Vec::new(),
                output: Signal::Sdr,
            };
            let drawn = cpu.render(&plan);
            let reference = gpu.render(&plan);
            assert!(!gpu.is_dead(), "the reference device was lost");
            let mut errors: Vec<u8> = drawn
                .pixels()
                .iter()
                .zip(reference.pixels())
                .enumerate()
                .filter(|(at, _)| at % 4 != 3)
                .map(|(_, (ours, theirs))| ours.abs_diff(*theirs))
                .collect();
            errors.sort_unstable();
            let mean = errors.iter().map(|error| f64::from(*error)).sum::<f64>()
                / errors.len() as f64;
            let tail = errors[errors.len() * 99 / 100];
            let worst = *errors.last().expect("a measured pixel");
            let passed = mean <= MEAN_LIMIT && tail <= TAIL_LIMIT && worst <= WORST_LIMIT;
            if !passed {
                failures += 1;
            }
            println!(
                "PARITY {id} case={index} mean={mean:.4} p99={tail} max={worst} {}",
                if passed { "pass" } else { "FAIL" }
            );
        }
    }
    println!("LIMITS mean<={MEAN_LIMIT} p99<={TAIL_LIMIT} max<={WORST_LIMIT}");
    assert_eq!(failures, 0, "{failures} control(s) outside the agreed difference");
}
