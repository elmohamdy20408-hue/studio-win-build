//! Own-footage decode -> core timeline planner -> GPU packages diagnostic.
//! External FFmpeg supplies decoded RGBA; this does not test concat-media.
use concat_core::{
    frame::Frame,
    time::{FrameRate, Rational},
    timeline::{Clip, MediaRef, Timeline, Track, TrackKind},
};
use concat_effects::Catalogue;
use concat_render::{Compositor, WgpuCompositor, plan_frame};
use std::{collections::BTreeMap, fs, io::Write, sync::Arc};
fn frame(bytes: &[u8], index: usize) -> Frame {
    let size = 160 * 96 * 4;
    Frame::from_rgba(160, 96, bytes[index * size..(index + 1) * size].to_vec()).unwrap()
}
fn timeline(path: &str) -> Timeline {
    let mut t = Timeline::new(160, 96, FrameRate::new(Rational::new(24, 1)));
    let tr = t.add_track(Track::new("own-source", TrackKind::Video));
    // Deliberately starts at timeline second 1 to exercise nonzero clip time.
    t.add_clip(
        tr,
        Clip::new(
            MediaRef::new(path),
            Rational::new(1, 1),
            Rational::new(2, 1),
        ),
    )
    .unwrap();
    t
}
fn main() {
    let dir = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "/tmp/studio-pipeline-own".into());
    let a = fs::read(format!("{dir}/a-decoded.rgba")).unwrap();
    let b = fs::read(format!("{dir}/b-decoded.rgba")).unwrap();
    let alpha = fs::read(format!("{dir}/alpha-decoded.rgba")).unwrap();
    assert_eq!(a.len(), 48 * 160 * 96 * 4);
    assert_eq!(a.len(), b.len());
    assert_eq!(a.len(), alpha.len());
    let rate = FrameRate::new(Rational::new(24, 1));
    let cat = Catalogue::builtin();
    let mut gpu = WgpuCompositor::new().expect("GPU required");
    println!("software adapter {}", gpu.on_software_adapter());
    let t = timeline("own-source");
    assert!(plan_frame(&t, Rational::ZERO).layers.is_empty());
    assert!(plan_frame(&t, Rational::new(3, 1)).layers.is_empty());
    for id in [
        "elmohamdy.spot-pop",
        "elmohamdy.bounded-pull",
        "elmohamdy.light-sweep",
        "elmohamdy.matte-contour",
    ] {
        let source = if id.ends_with("matte-contour") {
            &alpha
        } else {
            &a
        };
        let mut out = fs::File::create(format!("{dir}/{id}.rgba")).unwrap();
        let mut differing = 0;
        for i in 0..48 {
            let mut p = plan_frame(&t, rate.time_of_frame(24 + i));
            assert_eq!(p.layers.len(), 1);
            assert_eq!(p.layers[0].source_time, rate.time_of_frame(i));
            p.layers[0].source = Some(Arc::new(frame(source, i as usize)));
            let baseline = gpu.render(&p);
            p.layers[0].effects = vec![cat.get(id).unwrap().pass(&BTreeMap::new(), None).unwrap()];
            let result = gpu.render(&p);
            assert!(!gpu.lost());
            differing += usize::from(result.pixels() != baseline.pixels());
            out.write_all(result.pixels()).unwrap();
        }
        assert!(differing > 0, "{id} never changed own footage");
        println!(
            "{id}: 48 planned/processed frames; {differing} differ from native no-effect baseline"
        );
    }
    for id in ["elmohamdy.luma-wipe", "elmohamdy.whip-blur"] {
        let mut out = fs::File::create(format!("{dir}/{id}.rgba")).unwrap();
        let t2 = timeline("other-source");
        for i in 0..48 {
            let mut pa = plan_frame(&t, rate.time_of_frame(24 + i));
            pa.layers[0].source = Some(Arc::new(frame(&a, i as usize)));
            let mut pb = plan_frame(&t2, rate.time_of_frame(24 + i));
            pb.layers[0].source = Some(Arc::new(frame(&b, i as usize)));
            let from = gpu.render(&pa);
            let to = gpu.render(&pb);
            let progress = i as f64 / 47.0;
            let pass = cat.transition_pass(id, &BTreeMap::new(), progress).unwrap();
            let result = gpu
                .combine(160, 96, i as f32 / 24.0, &from, &to, &pass)
                .unwrap();
            assert!(!gpu.lost());
            if i == 0 || i == 47 {
                let expected = if i == 0 { from.pixels() } else { to.pixels() };
                let max = result
                    .pixels()
                    .iter()
                    .zip(expected)
                    .map(|(a, b)| a.abs_diff(*b))
                    .max()
                    .unwrap();
                println!("{id} endpoint {i} max byte difference {max}");
                assert!(
                    max <= 2,
                    "endpoint difference exceeds half-float transfer tolerance"
                );
            }
            out.write_all(result.pixels()).unwrap();
        }
        println!("{id}: 48 native two-input frames; endpoint max-byte tolerance <=2");
    }
    println!(
        "PASS 288 package frames, external lossless decode + native core planner/GPU, no linked decoder/exporter or GUI claim"
    );
}
