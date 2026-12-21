//! Native selective-color qualification. No external editor/model or generated user deliverable.
//! Usage: cargo run -p concat-host --example elmohamdy_selective_check -- OUT [SOURCE_A SOURCE_B]
//! SOURCE arguments are optional local real-footage fixtures. Never commits or uploads them.
use concat_core::frame::Frame;
use concat_effects::{Catalogue, Package};
use concat_media::{DecodeOptions, Decoder, FrameSource, SeekableSource};
use concat_project::{
    Command, DocumentSettings, Editor,
    commands::{ClipPatch, NewMedia},
    model::{AppliedFilter, ColorSpace, MediaKind},
};
use concat_render::{Compositor, FramePlan, PlannedLayer, WgpuCompositor, detached_clip};
use std::{collections::BTreeMap, fs, path::Path, sync::Arc};
const ID: &str = "elmohamdy.selective-color";
const RANGES: [&str; 9] = [
    "reds", "yellows", "greens", "cyans", "blues", "magentas", "whites", "neutrals", "blacks",
];
fn values(v: &[(&str, f64)]) -> BTreeMap<String, f64> {
    v.iter().map(|(k, v)| (k.to_string(), *v)).collect()
}
fn draw(gpu: &mut WgpuCompositor, source: &Frame, p: &Package, v: &BTreeMap<String, f64>) -> Frame {
    let mut layer = PlannedLayer::picture(detached_clip(), Arc::new(source.clone()));
    layer.effects.push(p.pass(v, None).unwrap());
    let mut plan = FramePlan::empty(source.width(), source.height());
    plan.canvas = [0, 0, 0, 0];
    plan.layers.push(layer);
    let got = gpu.render(&plan);
    assert!(!gpu.lost());
    got
}
fn png(path: impl AsRef<Path>, f: &Frame) {
    let file = fs::File::create(path).unwrap();
    let mut e = png::Encoder::new(file, f.width(), f.height());
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    e.write_header()
        .unwrap()
        .write_image_data(f.pixels())
        .unwrap();
}
// Independent double-precision scalar oracle, in display RGB. No shader includes or uniform decode.
fn oracle(c: [u8; 4], v: &BTreeMap<String, f64>) -> [u8; 4] {
    let read = |key: &str| {
        v.get(key)
            .copied()
            .filter(|x| x.is_finite())
            .unwrap_or(0.)
            .clamp(-100., 100.)
            / 100.
    };
    let rgb = [c[0] as f64 / 255., c[1] as f64 / 255., c[2] as f64 / 255.];
    let max = rgb.into_iter().fold(f64::NEG_INFINITY, f64::max);
    let min = rgb.into_iter().fold(f64::INFINITY, f64::min);
    let d = max - min;
    let l = (max + min) / 2.;
    let (h, s) = if d < 1e-6 {
        (0., 0.)
    } else {
        let z = if max == rgb[0] {
            (rgb[1] - rgb[2]) / d
        } else if max == rgb[1] {
            2. + (rgb[2] - rgb[0]) / d
        } else {
            4. + (rgb[0] - rgb[1]) / d
        };
        (
            (z * 60.).rem_euclid(360.),
            d / (1. - (2. * l - 1.).abs()).max(1e-6),
        )
    };
    let mut out = rgb;
    let mix = read("original").max(0.);
    for (i, r) in RANGES.into_iter().enumerate() {
        let w = if i < 6 {
            let z = (h - i as f64 * 60.).abs();
            (1. - z.min(360. - z) / 60.).max(0.) * s
        } else if i == 6 {
            (2. * l - 1.).max(0.)
        } else if i == 7 {
            (1. - (2. * l - 1.).abs() * 2.).max(0.)
        } else {
            (1. - 2. * l).max(0.)
        };
        let black = read(&format!("{r}_black"));
        for (channel, key) in ["cyan", "magenta", "yellow"].into_iter().enumerate() {
            out[channel] += w * (-read(&format!("{r}_{key}")) * 0.25 - black * 0.1);
        }
    }
    let mut result = c;
    for k in 0..3 {
        result[k] = ((out[k].clamp(0., 1.) * (1. - mix) + rgb[k] * mix) * 255.).round() as u8;
    }
    result
}
fn project_check(
    path: &str,
    v: &BTreeMap<String, f64>,
    out: &Path,
    cat: &Catalogue,
) -> Vec<concat_core::ShaderPass> {
    let mut editor = Editor::new();
    let media = editor
        .apply(Command::AddMedia {
            item: NewMedia {
                path: path.into(),
                name: "Selective color fixture".into(),
                duration: Some(9.),
                kind: MediaKind::Video,
                width: Some(464),
                height: Some(832),
                frame_rate: Some(60.),
                frame_rate_fraction: Some("60/1".into()),
                video_codec: Some("h264".into()),
                audio_codec: None,
                has_audio: false,
                audio_tracks: vec![],
                origin: None,
                color_space: ColorSpace::Sdr,
            },
        })
        .unwrap()
        .created_id
        .unwrap();
    let clip = editor
        .apply(Command::AddClipAtFirstFree {
            media_id: media,
            start: 0.,
        })
        .unwrap()
        .created_id
        .unwrap();
    let settings = DocumentSettings {
        name: "Selective color native qualification".into(),
        width: 464,
        height: 832,
        rate_num: 30,
        rate_den: 1,
        canvas: [0, 0, 0, 255],
            ..Default::default()
    };
    let before = editor.to_document(&settings);
    let mut filter = AppliedFilter::new(ID);
    filter.params = v.clone();
    let update = |filter: AppliedFilter| Command::UpdateClip {
        clip_id: clip.clone(),
        patch: ClipPatch {
            video_effects: Some(vec![filter]),
            ..Default::default()
        },
    };
    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let mut f = filter.clone();
        f.params.insert("reds_cyan".into(), bad);
        assert!(editor.apply(update(f)).is_err());
        assert_eq!(editor.to_document(&settings), before);
    }
    // Finite oversized/unknown knobs are document data, not rejected by generic commands.
    // Verify that acceptance is one reversible edit and the package resolves only its keys.
    for (key, value) in [
        ("reds_cyan", 1000.),
        ("reds_cyan", -1000.),
        ("reds_cyan", 1e300),
        ("unknown_test_key", 17.),
    ] {
        let mut f = filter.clone();
        f.params.insert(key.into(), value);
        assert!(editor.apply(update(f.clone())).unwrap().applied);
        assert_eq!(
            editor.project().active().clip(&clip).unwrap().video_effects,
            vec![f.clone()]
        );
        let resolved = cat.get(ID).unwrap().resolve(&f.params);
        assert!(!resolved.contains_key("unknown_test_key"));
        let accepted = editor.to_document(&settings);
        let json: serde_json::Value = serde_json::to_value(&accepted).unwrap();
        let reopened = Editor::from_document(&json).unwrap();
        assert_eq!(reopened.to_document(&settings), accepted);
        assert!(editor.undo());
        assert_eq!(editor.to_document(&settings), before);
        assert!(editor.redo());
        assert_eq!(editor.to_document(&settings), accepted);
        // Restore the same preimage before the next distinct edge case.
        assert!(editor.undo());
        assert_eq!(editor.to_document(&settings), before);
    }
    assert!(editor.apply(update(filter.clone())).unwrap().applied);
    let after = editor.to_document(&settings);
    assert!(editor.undo());
    assert_eq!(editor.to_document(&settings), before);
    assert!(editor.redo());
    assert_eq!(editor.to_document(&settings), after);
    let bytes = serde_json::to_vec_pretty(&after).unwrap();
    let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    let reopened = Editor::from_document(&json).unwrap();
    let flat = concat_export::flatten::flatten_timeline(reopened.project(), None);
    assert_eq!(flat.len(), 1);
    assert_eq!(flat[0].effects, vec![filter]);
    let passes = cat.shader_passes(&flat[0].effects, None);
    assert_eq!(passes.len(), 1);
    fs::write(out.join("project-local-fixture.json"), bytes).unwrap();
    passes
}
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    assert!(
        args.len() == 1 || args.len() == 3,
        "OUT [SOURCE_A SOURCE_B]"
    );
    let out = Path::new(&args[0]);
    fs::create_dir_all(out).unwrap();
    let mut gpu = WgpuCompositor::new().unwrap();
    println!("software_vulkan={}", gpu.on_software_adapter());
    let cat = Catalogue::builtin();
    let package = cat.get(ID).expect("builtin native package");
    assert_eq!(package.manifest.params.len(), 37);
    for q in &package.probes {
        q.check(
            gpu.probe(&[package.probe_pass(q).unwrap()], q.input, 8, 0.)
                .unwrap(),
        )
        .unwrap();
    }
    println!("PASS {} half-float native GPU probes", package.probes.len());
    let mut source = Frame::black(64, 64);
    // Nonperiodic seeded RGB plus exact channel/gray/hue boundary colors.
    let mut state = 0x7349e12fb6a8c5d1u64;
    let mut next = || {
        state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (state >> 40) as u8
    };
    for p in source.pixels_mut().chunks_exact_mut(4) {
        p.copy_from_slice(&[next(), next(), next(), 255]);
    }
    let mut boundary = Vec::new();
    for n in [0u8, 1, 2, 63, 64, 127, 128, 129, 191, 192, 253, 254, 255] {
        boundary.push([n, n, n, 255]);
        for d in [0u8, 1, 127, 128, 254, 255] {
            boundary.extend([
                [n, d, 0, 255],
                [n, 0, d, 255],
                [0, n, d, 255],
                [d, n, 255, 255],
                [255, d, n, 255],
                [d, 255, n, 255],
            ]);
        }
    }
    for (p, b) in source.pixels_mut().chunks_exact_mut(4).zip(boundary.iter()) {
        p.copy_from_slice(b);
    }
    let unique: std::collections::HashSet<[u8; 3]> = source
        .pixels()
        .chunks_exact(4)
        .map(|p| [p[0], p[1], p[2]])
        .collect();
    assert!(unique.len() > 3800);
    println!(
        "unique_RGB={}, boundary_samples={}",
        unique.len(),
        boundary.len()
    );
    let plain = draw(&mut gpu, &source, package, &BTreeMap::new());
    let mut checks = 0;
    let mut configs = vec![
        BTreeMap::new(),
        values(&[("original", 100.), ("reds_cyan", 100.)]),
    ];
    for r in RANGES {
        for c in ["cyan", "magenta", "yellow", "black"] {
            for a in [-100., -35., 35., 100.] {
                configs.push(BTreeMap::from([(format!("{r}_{c}"), a)]));
            }
        }
    }
    // Simultaneous controls, separately seeded from the color source.
    let mut seed = 0x6a09e667f3bcc909u64;
    for _ in 0..64 {
        let mut v = BTreeMap::new();
        for r in RANGES {
            for c in ["cyan", "magenta", "yellow", "black"] {
                seed = seed
                    .wrapping_mul(2862933555777941757)
                    .wrapping_add(3037000493);
                v.insert(format!("{r}_{c}"), ((seed >> 32) % 201) as f64 - 100.);
            }
        }
        v.insert("original".into(), ((seed >> 48) % 101) as f64);
        configs.push(v);
    }
    for x in [-100., 100.] {
        let mut v = BTreeMap::new();
        for r in RANGES {
            for c in ["cyan", "magenta", "yellow", "black"] {
                v.insert(format!("{r}_{c}"), x);
            }
        }
        configs.push(v);
    }
    let mut largest = 0;
    for v in &configs {
        let got = draw(&mut gpu, &source, package, v);
        for (a, b) in source
            .pixels()
            .chunks_exact(4)
            .zip(got.pixels().chunks_exact(4))
        {
            let want = oracle(a.try_into().unwrap(), v);
            for k in 0..4 {
                let d = (b[k] as i32 - want[k] as i32).abs();
                largest = largest.max(d);
                assert!(d <= 2, "{v:?} source {a:?} got {b:?} expected {want:?}");
            }
            checks += 1;
        }
        let repeat = draw(&mut gpu, &source, package, v);
        assert_eq!(got.pixels(), repeat.pixels());
    }
    assert_eq!(
        draw(
            &mut gpu,
            &source,
            package,
            &values(&[("original", 100.), ("reds_cyan", 100.)])
        )
        .pixels(),
        plain.pixels()
    );
    // Defend low-level callers as well, where commands are bypassed.
    for v in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 1e300] {
        let got = draw(&mut gpu, &source, package, &values(&[("reds_cyan", v)]));
        assert_eq!(
            got.pixels(),
            plain.pixels(),
            "non-finite f32 controls must be neutral"
        );
        let q = package.pass(&values(&[("reds_cyan", v)]), None).unwrap();
        let floating = gpu.probe(&[q], [0.3, 0.2, 0.1, 0.5], 8, 0.).unwrap();
        assert!(floating.into_iter().all(f32::is_finite));
    }
    for x in [-1e30, -1000., 1000., 1e30] {
        let got = draw(&mut gpu, &source, package, &values(&[("reds_cyan", x)]));
        let expected = draw(
            &mut gpu,
            &source,
            package,
            &values(&[("reds_cyan", x.clamp(-100., 100.))]),
        );
        assert_eq!(got.pixels(), expected.pixels());
    }
    assert_eq!(
        draw(
            &mut gpu,
            &source,
            package,
            &values(&[("unknown_test_key", 100.)])
        )
        .pixels(),
        plain.pixels()
    );
    let mut finite_edge_cases=0;
    for p in &package.manifest.params {
        for x in [f32::MAX, -f32::MAX, f32::from_bits(0x7f7ffffe), -f32::from_bits(0x7f7ffffe)] {
            let actual=values(&[(&p.key,x as f64)]);
            let expected=values(&[(&p.key,(x as f64).clamp(p.min,p.max))]);
            assert_eq!(draw(&mut gpu,&source,package,&actual).pixels(),draw(&mut gpu,&source,package,&expected).pixels(),"finite-top {}={x}",p.key);
            finite_edge_cases+=1;
        }
    }
    println!("PASS {finite_edge_cases} signed-top-two-finite-f32 control endpoint comparisons");
    let mut alpha = source.clone();
    for (i, p) in alpha.pixels_mut().chunks_exact_mut(4).enumerate() {
        p[3] = [0, 64, 128, 255][i % 4];
    }
    let active = values(&[
        ("reds_cyan", 65.),
        ("yellows_black", 25.),
        ("blues_yellow", -45.),
        ("neutrals_black", 10.),
    ]);
    let a = draw(&mut gpu, &alpha, package, &active);
    for (a, b) in alpha
        .pixels()
        .chunks_exact(4)
        .zip(a.pixels().chunks_exact(4))
    {
        assert_eq!(a[3], b[3]);
    }
    png(out.join("synthetic-input.png"), &source);
    png(
        out.join("synthetic-native-output.png"),
        &draw(&mut gpu, &source, package, &active),
    );
    println!(
        "PASS {checks} independent scalar pixel comparisons, max byte error {largest}; {} settings repeated, <=2-byte limit, identity, alpha, oversized/unknown/non-finite expected outputs",
        configs.len()
    );
    let project_dir = out.join("synthetic-project");
    fs::create_dir_all(&project_dir).unwrap();
    project_check("synthetic-test-fixture.mp4", &active, &project_dir, &cat);
    println!(
        "PASS tool-only project acceptance/refusal atomicity, undo/redo, JSON roundtrip, exporter flatten and shader resolution without footage arguments"
    );
    if args.len() == 3 {
        let mut total = 0;
        for (index, path) in args[1..].iter().enumerate() {
            let dir = out.join(format!("source-{}", index + 1));
            fs::create_dir_all(&dir).unwrap();
            let passes = project_check(path, &active, &dir, &cat);
            let mut decoder = Decoder::open(path, &DecodeOptions::default()).unwrap();
            for i in 0..24 {
                decoder
                    .seek(concat_core::Rational::new(310 + i * 20, 100))
                    .unwrap();
                let frame = decoder.next_frame().unwrap().unwrap();
                let before = draw(&mut gpu, &frame, package, &BTreeMap::new());
                let mut layer = PlannedLayer::picture(detached_clip(), Arc::new(frame.clone()));
                layer.effects = passes.clone();
                let mut plan = FramePlan::empty(frame.width(), frame.height());
                plan.canvas = [0, 0, 0, 255];
                plan.layers.push(layer);
                let got = gpu.render(&plan);
                assert!(!gpu.lost());
                assert_ne!(before.pixels(), got.pixels());
                assert!(got.pixels().chunks_exact(4).all(|x| x[3] == 255));
                if i == 0 {
                    png(dir.join("original.png"), &before);
                    png(dir.join("native-effect.png"), &got);
                }
                total += 1;
            }
        }
        println!(
            "PASS native command non-finite refusal/atomicity, undo/redo, JSON save/reopen, exporter flatten, native shader resolution and {total} real-footage frames. Project fixtures contain local paths, not portable deliverables."
        );
    }
    println!("HOLD: not GUI/Adobe parity/production qualification; catalogue counts unchanged.");
}
