//! Private real-project module output through native timeline/GPU. No GUI claim.
use concat_core::{
    frame::Frame,
    time::{FrameRate, Rational},
    timeline::{Clip, MediaRef, Timeline, Track, TrackKind},
};
use concat_render::{Compositor, WgpuCompositor, plan_frame};
use std::{
    fs,
    io::{Read, Write},
    sync::Arc,
};
fn main() {
    let dir = std::env::args().nth(1).expect("input directory");
    let mut gpu = WgpuCompositor::new().expect("GPU required");
    println!("software_adapter={}", gpu.on_software_adapter());
    let rate = FrameRate::new(Rational::new(24, 1));
    let mut t = Timeline::new(540, 960, rate);
    let tr = t.add_track(Track::new("private project diagnostic", TrackKind::Video));
    t.add_clip(
        tr,
        Clip::new(
            MediaRef::new("decoded project fixture"),
            Rational::new(1, 1),
            Rational::new(2, 1),
        ),
    )
    .unwrap();
    let mut total = 0;
    let mut worst = 0u8;
    for src in ["b"] {
        for name in ["baseline", "rgb", "neon", "word", "card", "v3", "muscular"] {
            let mut input = fs::File::open(format!("{dir}/{src}-{name}.rgba")).unwrap();
            let mut output = fs::File::create(format!("{dir}/{src}-{name}-gpu.rgba")).unwrap();
            for i in 0..48 {
                let mut bytes = vec![0u8; 540 * 960 * 4];
                input.read_exact(&mut bytes).unwrap();
                let mut p = plan_frame(&t, rate.time_of_frame(24 + i));
                assert_eq!(p.layers.len(), 1);
                assert_eq!(p.layers[0].source_time, rate.time_of_frame(i));
                let frame = Frame::from_rgba(540, 960, bytes.clone()).unwrap();
                p.layers[0].source = Some(Arc::new(frame));
                let out = gpu.render(&p);
                assert!(!gpu.lost());
                let max = out
                    .pixels()
                    .iter()
                    .zip(&bytes)
                    .map(|(a, b)| a.abs_diff(*b))
                    .max()
                    .unwrap();
                if max > 2 && i == 0 {
                    let (idx, _) = out
                        .pixels()
                        .iter()
                        .zip(&bytes)
                        .enumerate()
                        .max_by_key(|(_, (a, b))| a.abs_diff(**b))
                        .unwrap();
                    eprintln!(
                        "TRANSFER_EXCEEDS_2 {src}/{name} max={max} pixel={} input={:?} output={:?}",
                        idx / 4,
                        &bytes[idx / 4 * 4..idx / 4 * 4 + 4],
                        &out.pixels()[idx / 4 * 4..idx / 4 * 4 + 4]
                    );
                }
                worst = worst.max(max);
                output.write_all(out.pixels()).unwrap();
                total += 1;
            }
            println!("RENDERED {src}/{name}: 48 native timeline/GPU frames");
        }
    }
    assert_eq!(total, 336);
    println!(
        "RENDERED {total} native timeline/GPU frames, max transfer byte error {worst}; external decode and precomposed native CPU modules, not editor integration"
    );
}
