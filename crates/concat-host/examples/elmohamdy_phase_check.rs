//! Native channel-phase qualification. No external editor/model or generated user deliverable.
//! Usage: cargo run -p concat-host --example elmohamdy_phase_check -- OUT
//! Tool-only synthetic and document checks. No video fixtures are accepted or opened.
use concat_core::frame::Frame;
use concat_effects::{Catalogue, Package};

use concat_project::{
    Command, DocumentSettings, Editor,
    commands::{ClipPatch, NewMedia},
    model::{AppliedFilter, ColorSpace, MediaKind},
};
use concat_render::{Compositor, FramePlan, PlannedLayer, WgpuCompositor, detached_clip};
use std::{collections::BTreeMap, fs, path::Path, sync::Arc};
const ID: &str = "elmohamdy.channel-phase";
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
    let mode = read("mode") * 100.;
    let mix = read("original").max(0.);
    let mut out = rgb;
    for (i, k) in ["red_phase", "green_phase", "blue_phase"]
        .into_iter()
        .enumerate()
    {
        let p = v
            .get(k)
            .copied()
            .filter(|x| x.is_finite() && x.abs() < f32::MAX as f64)
            .unwrap_or(0.)
            .clamp(-1440., 1440.) as f32 as f64;
        let t = p / 720.;
        out[i] = if t.fract() == 0. {
            rgb[i]
        } else if mode < 0.5 {
            // Exact endpoint limits prevent the double oracle itself losing tiny phases.
            if rgb[i] == 1. && t < 0. { 1. + (p % 720.) / 720. }
            else if rgb[i] == 1. && t > 0. { t.rem_euclid(1.) }
            else { (rgb[i] + t).rem_euclid(1.) }
        } else if mode < 1.5 {
            1. - ((rgb[i] + 2. * t).rem_euclid(2.) - 1.).abs()
        } else {
            0.5 - 0.5 * ((1. - 2. * rgb[i]).acos() + t * std::f64::consts::TAU).cos()
        };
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
                name: "Channel phase fixture".into(),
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
        name: "Channel phase native qualification".into(),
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
        f.params.insert("red_phase".into(), bad);
        assert!(editor.apply(update(f)).is_err());
        assert_eq!(editor.to_document(&settings), before);
    }
    // Finite oversized/unknown knobs are document data, not rejected by generic commands.
    // Verify that acceptance is one reversible edit and the package resolves only its keys.
    for (key, value) in [
        ("red_phase", 1000.),
        ("red_phase", -1000.),
        ("red_phase", 1e300),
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
// Diagnostic kernel-only probe: bypass outer display/linear conversion, not the
// production package. Keeps channel math and actual uploaded uniforms unchanged.
fn kernel_pass(mut p: concat_core::ShaderPass) -> concat_core::ShaderPass {
    let display_in = "return vec4<f32>(to_display(c.rgb), c.a);";
    let display_out = "let light = vec4<f32>(from_display(treated.rgb), treated.a);";
    assert_eq!(p.source.matches(display_in).count(),1,"kernel input wrapper drift");
    assert_eq!(p.source.matches(display_out).count(),1,"kernel output wrapper drift");
    let code=p.source.to_string().replace(display_in,"return c;")
        .replace(display_out,"let light = treated;");
    assert!(!code.contains(display_in));
    assert!(!code.contains(display_out));
    p.source=code.into();p.key.push_str("-kernel-only-diagnostic");p
}
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    assert!(args.len() == 1, "OUT");
    let out = Path::new(&args[0]);
    fs::create_dir_all(out).unwrap();
    let mut gpu = WgpuCompositor::new().unwrap();
    println!("software_vulkan={}", gpu.on_software_adapter());
    let cat = Catalogue::builtin();
    let package = cat.get(ID).expect("builtin native package");
    assert_eq!(package.manifest.params.len(), 5);
    for q in &package.probes {
        q.check(
            gpu.probe(&[package.probe_pass(q).unwrap()], q.input, 8, 0.)
                .unwrap(),
        )
        .unwrap();
    }
    println!("PASS {} half-float native GPU probes", package.probes.len());
    let seam_phase = f32::from_bits(360f32.to_bits()-1) as f64;
    let pass=package.pass(&values(&[("red_phase",seam_phase)]),None).unwrap();
    let got=gpu.probe(&[kernel_pass(pass)],[0.5,0.25,0.75,1.],8,0.).unwrap();
    assert!((got[0]-1.).abs()<=0.001,"INTERIOR seam p={seam_phase} x=.5 got={got:?} expected nearly1");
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
        values(&[("original", 100.), ("red_phase", 100.)]),
    ];
    for mode in [0., 1., 2.] {
        for phase in [
            -1440., -1080., -720., -719.9, -360., -1., 0., 1., 180., 360., 719.9, 720., 1080.,
            1440.,
        ] {
            for mix in [0., 25., 75., 100.] {
                configs.push(values(&[
                    ("red_phase", phase),
                    ("green_phase", phase * 0.5),
                    ("blue_phase", -phase),
                    ("mode", mode),
                    ("original", mix),
                ]));
            }
        }
    }
    for mode in [0., 1., 2.] {
        for phase in [-1e-30, 1e-30, -1e-12, 1e-12, -0.000001, 0.000001, -0.0001, 0.0001, -0.001, 0.001] {
            configs.push(values(&[("red_phase", phase), ("green_phase", phase),
                ("blue_phase", phase), ("mode", mode)]));
        }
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
            &values(&[("original", 100.), ("red_phase", 100.)])
        )
        .pixels(),
        plain.pixels()
    );
    // Defend low-level callers as well, where commands are bypassed.
    for v in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 1e300] {
        let got = draw(&mut gpu, &source, package, &values(&[("red_phase", v)]));
        assert_eq!(
            got.pixels(),
            plain.pixels(),
            "non-finite f32 controls must be neutral"
        );
        let q = package.pass(&values(&[("red_phase", v)]), None).unwrap();
        let floating = gpu.probe(&[q], [0.3, 0.2, 0.1, 0.5], 8, 0.).unwrap();
        assert!(floating.into_iter().all(f32::is_finite));
    }
    for x in [-1e30, -1000., 1000., 1e30] {
        let got = draw(&mut gpu, &source, package, &values(&[("red_phase", x)]));
        let expected = draw(
            &mut gpu,
            &source,
            package,
            &values(&[("red_phase", x.clamp(-1440., 1440.))]),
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
    // Expected wrap values generated using Python Fraction from exact f32 inputs.
    // All source values are exactly representable in the half-float probe texture.
    let exact_wrap_cases: &[(f32, f64, f64)] = &[
        (0.0f32, -1.0000000031710769e-30f64, 1.0f64),
        (0.0f32, -9.999999960041972e-13f64, 0.9999999999999986f64),
        (0.0f32, -9.99999993922529e-09f64, 0.9999999999861111f64),
        (0.0f32, -9.999999974752427e-07f64, 0.9999999986111111f64),
        (0.0f32, -9.999999747378752e-06f64, 0.9999999861111115f64),
        (0.0f32, 9.999999974752427e-07f64, 1.3888888853822816e-09f64),
        (0.0f32, 9.99999993922529e-09f64, 1.3888888804479569e-11f64),
        (0.0f32, 1.0000000031710769e-30f64, 1.3888888932931624e-33f64),
        (0.0f32, -719.9998779296875f64, 1.6954210069444445e-07f64),
        (0.0f32, 719.9998779296875f64, 0.9999998304578993f64),
        (0.0f32, -720.0f64, 0.0f64),
        (0.0f32, 720.0f64, 0.0f64),
        (6.103515625e-05f32, -1.0000000031710769e-30f64, 6.103515625e-05f64),
        (6.103515625e-05f32, -9.999999960041972e-13f64, 6.103515624861111e-05f64),
        (6.103515625e-05f32, -9.99999993922529e-09f64, 6.1035142361111195e-05f64),
        (6.103515625e-05f32, -9.999999974752427e-07f64, 6.1033767361114616e-05f64),
        (6.103515625e-05f32, -9.999999747378752e-06f64, 6.1021267361461974e-05f64),
        (6.103515625e-05f32, 9.999999974752427e-07f64, 6.103654513888538e-05f64),
        (6.103515625e-05f32, 9.99999993922529e-09f64, 6.10351701388888e-05f64),
        (6.103515625e-05f32, 1.0000000031710769e-30f64, 6.103515625e-05f64),
        (6.103515625e-05f32, -719.9998779296875f64, 6.120469835069444e-05f64),
        (6.103515625e-05f32, 719.9998779296875f64, 6.0865614149305556e-05f64),
        (6.103515625e-05f32, -720.0f64, 6.103515625e-05f64),
        (6.103515625e-05f32, 720.0f64, 6.103515625e-05f64),
        (0.5f32, -1.0000000031710769e-30f64, 0.5f64),
        (0.5f32, -9.999999960041972e-13f64, 0.4999999999999986f64),
        (0.5f32, -9.99999993922529e-09f64, 0.4999999999861111f64),
        (0.5f32, -9.999999974752427e-07f64, 0.4999999986111111f64),
        (0.5f32, -9.999999747378752e-06f64, 0.49999998611111146f64),
        (0.5f32, 9.999999974752427e-07f64, 0.5000000013888889f64),
        (0.5f32, 9.99999993922529e-09f64, 0.5000000000138889f64),
        (0.5f32, 1.0000000031710769e-30f64, 0.5f64),
        (0.5f32, -719.9998779296875f64, 0.5000001695421007f64),
        (0.5f32, 719.9998779296875f64, 0.4999998304578993f64),
        (0.5f32, -720.0f64, 0.5f64),
        (0.5f32, 720.0f64, 0.5f64),
        (0.99951171875f32, -1.0000000031710769e-30f64, 0.99951171875f64),
        (0.99951171875f32, -9.999999960041972e-13f64, 0.9995117187499986f64),
        (0.99951171875f32, -9.99999993922529e-09f64, 0.9995117187361111f64),
        (0.99951171875f32, -9.999999974752427e-07f64, 0.9995117173611111f64),
        (0.99951171875f32, -9.999999747378752e-06f64, 0.9995117048611115f64),
        (0.99951171875f32, 9.999999974752427e-07f64, 0.9995117201388889f64),
        (0.99951171875f32, 9.99999993922529e-09f64, 0.9995117187638889f64),
        (0.99951171875f32, 1.0000000031710769e-30f64, 0.99951171875f64),
        (0.99951171875f32, -719.9998779296875f64, 0.9995118882921007f64),
        (0.99951171875f32, 719.9998779296875f64, 0.9995115492078993f64),
        (0.99951171875f32, -720.0f64, 0.99951171875f64),
        (0.99951171875f32, 720.0f64, 0.99951171875f64),
        (1.0f32, -1.0000000031710769e-30f64, 1.0f64),
        (1.0f32, -9.999999960041972e-13f64, 0.9999999999999986f64),
        (1.0f32, -9.99999993922529e-09f64, 0.9999999999861111f64),
        (1.0f32, -9.999999974752427e-07f64, 0.9999999986111111f64),
        (1.0f32, -9.999999747378752e-06f64, 0.9999999861111115f64),
        (1.0f32, 9.999999974752427e-07f64, 1.3888888853822816e-09f64),
        (1.0f32, 9.99999993922529e-09f64, 1.3888888804479569e-11f64),
        (1.0f32, 1.0000000031710769e-30f64, 1.3888888932931624e-33f64),
        (1.0f32, -719.9998779296875f64, 1.6954210069444445e-07f64),
        (1.0f32, 719.9998779296875f64, 0.9999998304578993f64),
        (1.0f32, -720.0f64, 1.0f64),
        (1.0f32, 720.0f64, 1.0f64),
    ];
    for &(x, phase, want) in exact_wrap_cases {
        let pass = package.pass(&values(&[("red_phase", phase)]), None).unwrap();
        let got = gpu.probe(&[kernel_pass(pass)], [x, 0.25, 0.75, 1.], 8, 0.).unwrap();
        assert!((got[0] as f64-want).abs() <= 0.001, "exact wrap x={x} p={phase} got={got:?} want={want}");
        let baseline = gpu.probe(&[kernel_pass(package.pass(&BTreeMap::new(), None).unwrap())], [x,0.25,0.75,1.], 8, 0.).unwrap();
        assert_eq!([got[1],got[2],got[3]], [baseline[1],baseline[2],baseline[3]]);
    }
    for mode in [0., 1., 2.] {
        for phase in [-1440., -720., 720., 1440.] {
            let full = values(&[("red_phase", phase), ("green_phase", phase), ("blue_phase", phase), ("mode", mode)]);
            assert_eq!(draw(&mut gpu, &source, package, &full).pixels(), plain.pixels());
        }
        for (channel, key) in ["red_phase", "green_phase", "blue_phase"].into_iter().enumerate() {
            for phase in [-719.9999, -1e-8, 1e-8, 65., 719.9999] {
                let isolated = values(&[(key, phase), ("mode", mode)]);
                let got = draw(&mut gpu, &source, package, &isolated);
                for (a,b) in plain.pixels().chunks_exact(4).zip(got.pixels().chunks_exact(4)) {
                    for c in 0..4 { if c != channel { assert_eq!(a[c],b[c], "isolation {isolated:?}"); } }
                }
            }
        }
    }
    println!("PASS {} exact-Fraction wrap half-float probes, 45 per-channel isolation renders and 12 full-turn identity renders",exact_wrap_cases.len());
    for phase in [-1e-40f64, -1e-44, 1e-40, 1e-44] {
        for mode in [0.,1.,2.] {
            let pass=package.pass(&values(&[("red_phase",phase),("mode",mode)]),None).unwrap();
            for x in [0f32,1.] {
                let got=gpu.probe(&[kernel_pass(pass.clone())],[x,0.25,0.75,1.],8,0.).unwrap();
                let expected = if mode==0. && x==0. && phase<0. {1.} else if mode==0. && x==1. && phase>0. {0.} else {x};
                assert!((got[0]-expected).abs()<=0.001,"subnormal phase={phase} mode={mode} x={x} got={got:?}");
                println!("SUBNORMAL phase={phase:e} f32={:e} mode={mode} x={x} result={got:?}",phase as f32);
            }
        }
    }
    for p in &package.manifest.params {
        for x in [f32::MAX, -f32::MAX, f32::from_bits(0x7f7ffffe), -f32::from_bits(0x7f7ffffe)] {
            let mut actual=values(&[("red_phase",65.),("mode",2.),("original",25.)]);
            actual.insert(p.key.clone(),x as f64);
            let mut expected=actual.clone();expected.insert(p.key.clone(),(x as f64).clamp(p.min,p.max));
            assert_eq!(draw(&mut gpu,&source,package,&actual).pixels(),draw(&mut gpu,&source,package,&expected).pixels(),"finite-top {}={x}",p.key);
        }
    }
    println!("PASS 20 signed-top-two-finite-f32 control endpoint comparisons");
    // Independent fixed-point rational oracle on 1023 exact-half source levels.
    // Here all phase ULPs are >=2^-24, so the Q24 numerator is exact in i128.
    let mut interior_cases=0;
    for j in 1i128..1024 {
        let x=j as f32/1024.;
        for center in [(1.-x)*720., -x*720.] {
            for bits in [center.to_bits()-1,center.to_bits(),center.to_bits()+1] {
                let phase=f32::from_bits(bits);
                let q=(phase as f64*16777216.) as i128;
                assert_eq!(q as f64,phase as f64*16777216.);
                let denominator=720i128*1024*16777216;
                let numerator=j*720*16777216+q*1024;
                let want=numerator.rem_euclid(denominator) as f64/denominator as f64;
                let pass=kernel_pass(package.pass(&values(&[("red_phase",phase as f64)]),None).unwrap());
                let got=gpu.probe(&[pass],[x,0.25,0.75,1.],8,0.).unwrap();
                assert!((got[0] as f64-want).abs()<=0.001,"interior rational x={x} phase={phase} got={got:?} want={want}");
                interior_cases+=1;
            }
        }
    }
    println!("PASS {interior_cases} kernel-only exact-Q24-rational interior seam probes, 1023 half-representable levels, signed seam neighbors");
    let mut alpha = source.clone();
    for (i, p) in alpha.pixels_mut().chunks_exact_mut(4).enumerate() {
        p[3] = [0, 64, 128, 255][i % 4];
    }
    let active = values(&[
        ("red_phase", 65.),
        ("green_phase", 25.),
        ("blue_phase", -45.),
        ("mode", 10.),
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
    println!("HOLD: not GUI/CC parity/production qualification; catalogue counts unchanged.");
        }
