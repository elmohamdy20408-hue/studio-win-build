//! Existing native Adjust diagnostic. No external editor/model or generated user deliverable.
//! Usage: cargo run -p concat-host --example elmohamdy_adjust_check -- OUT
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
const ID: &str = "concat.adjust";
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
                name: "Adjust fixture".into(),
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
        name: "Adjust native qualification".into(),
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
        f.params.insert("exposure".into(), bad);
        assert!(editor.apply(update(f)).is_err());
        assert_eq!(editor.to_document(&settings), before);
    }
    // Finite oversized/unknown knobs are document data, not rejected by generic commands.
    // Verify that acceptance is one reversible edit and the package resolves only its keys.
    for (key, value) in [
        ("exposure", 1000.),
        ("exposure", -1000.),
        ("exposure", 1e300),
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
    assert_eq!(args.len(),1,"OUT");
    let out=Path::new(&args[0]); fs::create_dir_all(out).unwrap();
    let mut gpu=WgpuCompositor::new().unwrap(); let cat=Catalogue::builtin();
    let package=cat.get(ID).unwrap();
    println!("software_vulkan={}",gpu.on_software_adapter());
    let mut checks=0; let mut worst=0f64;
    for x in [0f32,0.001,0.018,0.18,0.5,1.,2.] {
        for ev in [-3f64,-2.,-1.,0.,1.,2.,3.] {
            let pass=package.pass(&values(&[("exposure",ev)]),None).unwrap();
            let got=gpu.probe(&[pass.clone()],[x,x,x,0.5],8,0.).unwrap();
            let again=gpu.probe(&[pass],[x,x,x,0.5],8,0.).unwrap();
            assert_eq!(got,again);
            let expected=x as f64*2f64.powf(ev);
            for c in &got[..3] { let d=(*c as f64-expected).abs(); worst=worst.max(d); assert!(d<=0.002f64.max(expected.abs()*0.01),"x={x} ev={ev} got={got:?} expected={expected}"); }
            assert_eq!(got[3],0.5); checks+=1;
        }
    }
    println!("PASS {checks} linear-light exposure probes; max absolute error={worst}, tolerance max(.002,expected*.01), exact alpha/repeats");
    for p in &package.manifest.params {
        if p.kind.is_compound() { continue; }
        for v in [p.min,p.max] {
            let pass=package.pass(&values(&[(&p.key,v)]),None).unwrap();
            let got=gpu.probe(&[pass],[0.18,0.25,0.5,0.5],8,0.).unwrap();
            println!("ENDPOINT {}={} {:?} finite={}",p.key,v,got,got.iter().all(|c| c.is_finite()));
        }
    }
    for key in ["exposure","saturation","temperature","tint","contrast"] {
        for v in [f64::NAN,f64::INFINITY,f64::NEG_INFINITY,2000.,-2000.,1e300] {
            let pass=package.pass(&values(&[(key,v)]),None).unwrap();
            let got=gpu.probe(&[pass],[0.18,0.25,0.5,0.5],8,0.).unwrap();
            println!("DIAGNOSTIC {key}={v} output={got:?} finite={}",got.iter().all(|c| c.is_finite()));
        }
    }
    let mut guard_cases=0;
    for p in &package.manifest.params { if p.kind.is_compound() {continue;}
        for v in [f64::NAN,f64::INFINITY,f64::NEG_INFINITY,1e300,-1e300,p.max+10000.,p.min-10000.,f32::MAX as f64,-(f32::MAX as f64),f32::from_bits(0x7f7ffffe) as f64,-(f32::from_bits(0x7f7ffffe) as f64)] {
            let cast=v as f32;
            let expected=if !cast.is_finite() {p.default} else {(cast as f64).clamp(p.min,p.max)};
            let a=package.pass(&values(&[(&p.key,v)]),None).unwrap();
            let b=package.pass(&values(&[(&p.key,expected)]),None).unwrap();
            assert_eq!(gpu.probe(&[a],[0.18,0.25,0.5,0.5],8,0.).unwrap(),gpu.probe(&[b],[0.18,0.25,0.5,0.5],8,0.).unwrap(),"guard {}={v}",p.key);
            guard_cases+=1;
        }
    }
    println!("PASS {guard_cases} all-scalar nonfinite-default and finite-range-clamp expected-output probes");
    let mut source=Frame::black(256,32);
    for (i,p) in source.pixels_mut().chunks_exact_mut(4).enumerate() {let x=(i%256) as u8;p.copy_from_slice(&[x,255-x,((i/256)*8) as u8,255]);}
    png(out.join("synthetic-input.png"),&source);
    let mut capture=Vec::new(); let mut cases=vec![BTreeMap::new()];
    for p in &package.manifest.params { if !p.kind.is_compound() {
        for v in [p.min,(p.min+p.default)*0.5,p.default,(p.max+p.default)*0.5,p.max] { cases.push(values(&[(&p.key,v)])); }
    }}
    let mut seed=0x12345678u64;
    for _ in 0..50 { let mut c=BTreeMap::new();
        for p in &package.manifest.params { if !p.kind.is_compound() { seed=seed.wrapping_mul(6364136223846793005).wrapping_add(1); let t=(seed>>32) as f64/u32::MAX as f64;c.insert(p.key.clone(),p.min+(p.max-p.min)*t); }} cases.push(c);
    }
    for c in &cases { let frame=draw(&mut gpu,&source,package,c);capture.extend_from_slice(frame.pixels()); }
    fs::write(out.join("in-range-renders.rgba"),&capture).unwrap();
    println!("CAPTURE {} in-range renders {} bytes",cases.len(),capture.len());
    let got=draw(&mut gpu,&source,package,&values(&[("exposure",1.),("contrast",25.),("saturation",20.)]));
    png(out.join("synthetic-adjust.png"),&got);
    let project=out.join("synthetic-project"); fs::create_dir_all(&project).unwrap();
    project_check("unopened-synthetic-fixture.mp4", &values(&[("exposure",1.),("contrast",25.)]), &project,&cat);
    println!("PASS command nonfinite atomic refusals, finite oversized/unknown acceptance+JSONreopen+UNDO/REDO, normal editUNDO/REDO, JSON roundtrip/flatten/resolution; no media opened");
    println!("HOLD row0076; no vendor/GUI/hardware qualification. Diagnostics do not assert unsafe controls are acceptable.");
    }
