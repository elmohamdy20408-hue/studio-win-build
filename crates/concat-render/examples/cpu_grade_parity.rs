//! Compare software grade channels against the actual bundled Vulkan shaders.
use concat_core::{frame::{Frame, Signal}, time::Rational};
use concat_effects::Catalogue;
use concat_render::{Compositor, CpuCompositor, FramePlan, PlannedLayer, WgpuCompositor};
use std::sync::Arc;

fn main() {
    let mut gpu = WgpuCompositor::software().expect("Vulkan parity reference");
    assert_eq!(gpu.adapter_info().backend, concat_render::wgpu::Backend::Vulkan);
    let mut cpu = CpuCompositor;
    let catalogue = Catalogue::builtin();
    let n = 128;
    let mut frame = Frame::black(n, n);
    for (i, px) in frame.pixels_mut().chunks_exact_mut(4).enumerate() {
        let x = (i % n as usize) as u8;
        let y = (i / n as usize) as u8;
        px.copy_from_slice(&[x * 2, y * 2, x.wrapping_add(y), 255]);
    }
    let source = Arc::new(frame);
    let cases = [
        ("concat.exposure", vec![("stops",1.25)]),
        ("concat.contrast", vec![("amount",62.)]),
        ("concat.saturation", vec![("amount",55.)]),
        ("concat.white-balance", vec![("temperature",3200.),("tint",14.)]),
    ];
    let mut ok = true;
    for (id, changed) in cases {
        let effect = catalogue.get(id).expect("bundled grade");
        let mut passes = effect.trial_passes();
        passes.push(effect.pass(&changed.into_iter().map(|(k,v)| (k.to_owned(),v)).collect(), None).expect("changed shader"));
        for (index, pass) in passes.into_iter().enumerate() {
            let mut layer = PlannedLayer::picture(concat_render::detached_clip(), Arc::clone(&source));
            layer.effects.push(pass);
            let plan = FramePlan { time: Rational::ZERO, width: n, height: n, canvas: [0,0,0,255], layers: vec![layer], treatments: vec![], output: Signal::Sdr };
            let a = cpu.render(&plan);
            let b = gpu.render(&plan);
            assert!(!gpu.lost(), "reference device lost");
            let mut errors: Vec<_> = a.pixels().iter().zip(b.pixels()).enumerate().filter_map(|(i,(a,b))| (i%4!=3).then_some(a.abs_diff(*b))).collect();
            errors.sort_unstable();
            let mae = errors.iter().map(|n| u64::from(*n)).sum::<u64>() as f64/errors.len() as f64;
            let p99 = errors[errors.len()*99/100];
            let max = *errors.last().unwrap();
            let pass = p99 <= 2 && max <= 5 && mae <= 0.6;
            ok &= pass;
            println!("PARITY {id} case={index} mae={mae:.4} p99={p99} max={max} pass={pass}");
        }
    }
    assert!(ok,"at least one native grade differs from its Vulkan reference");
}
