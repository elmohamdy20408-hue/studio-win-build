//! Runs one catalogue effect over raw RGBA frames on the GPU.
//! Usage: reel_grade_render <effect id> <w> <h> <in.rgba> <out.rgba> [key=value ...]
//! FFmpeg only converts the frames in and out; the grade is the package.
use concat_core::frame::Frame;
use concat_effects::Catalogue;
use concat_render::{Compositor, FramePlan, PlannedLayer, WgpuCompositor, detached_clip};
use std::{collections::BTreeMap, fs, sync::Arc};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (id, w, h) = (&a[1], a[2].parse::<u32>().unwrap(), a[3].parse::<u32>().unwrap());
    let input = fs::read(&a[4]).unwrap();
    let mut values: BTreeMap<String, f64> = BTreeMap::new();
    for kv in &a[6..] {
        let (k, v) = kv.split_once('=').unwrap();
        values.insert(k.into(), v.parse().unwrap());
    }
    let cat = Catalogue::builtin();
    let p = cat.get(id).expect("package");
    let mut gpu = WgpuCompositor::new().expect("GPU required");
    println!("software adapter {}", gpu.on_software_adapter());
    let size = (w * h * 4) as usize;
    let mut out = Vec::new();
    for chunk in input.chunks(size) {
        let src = Frame::from_rgba(w, h, chunk.to_vec()).unwrap();
        let mut layer = PlannedLayer::picture(detached_clip(), Arc::new(src));
        layer.effects.push(p.pass(&values, None).unwrap());
        let mut plan = FramePlan::empty(w, h);
        plan.canvas = [0, 0, 0, 255];
        plan.layers.push(layer);
        let f = gpu.render(&plan);
        assert!(!gpu.lost());
        out.extend_from_slice(f.pixels());
    }
    fs::write(&a[5], out).unwrap();
}
