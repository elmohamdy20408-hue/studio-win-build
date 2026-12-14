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
    // The drop-in packages are not compiled in: they travel in the drop
    // folder, so they are loaded here the way the app loads them, and their
    // masks are measured against the same shaders.
    let mut catalogue = Catalogue::builtin().clone();
    let drop_folder = ["crates/concat-effects/drop-parity", "drive/packages/drop2"]
        .iter()
        .map(std::path::Path::new)
        .find(|path| path.is_dir())
        .unwrap_or_else(|| std::path::Path::new("crates/concat-effects/drop-parity"));
    if drop_folder.is_dir() {
        let refused = catalogue.load_dir(drop_folder);
        println!("DROP loaded from {} ({} refused)", drop_folder.display(), refused.len());
    } else {
        println!("DROP missing at {}", drop_folder.display());
    }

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

    // The panel's uniform, read the way the native twin reads it: the
    // defaults have to be at the slots the shader's `Params` puts them in,
    // or every number below would be measuring the wrong knob.
    let adjust = catalogue.get("concat.adjust").expect("the panel");
    let default = adjust.pass(&BTreeMap::new(), None).expect("the panel's pass");
    let float = |slot: usize| {
        let at = slot * 4;
        f32::from_le_bytes([
            default.params[at],
            default.params[at + 1],
            default.params[at + 2],
            default.params[at + 3],
        ])
    };
    assert_eq!((float(4), float(5)), (6500.0, 0.0), "temperature and tint");
    assert_eq!((float(16), float(20), float(24)), (0.0, 0.0, 0.0), "the wheels");
    assert_eq!(float(28 + 3), 2.0, "a straight curve's point count");
    assert_eq!((float(28), float(29), float(32), float(33)), (0.0, 0.0, 1.0, 1.0), "its ends");
    println!("LAYOUT adjust: temperature, tint, wheels and curves at their slots");

    let cases: Vec<(&str, Vec<(&str, f64)>)> = vec![
        ("concat.exposure", vec![("stops", 1.25)]),
        ("concat.contrast", vec![("amount", 62.0)]),
        ("concat.saturation", vec![("amount", 55.0)]),
        ("concat.white-balance", vec![("temperature", 3200.0), ("tint", 14.0)]),
        ("concat.vibrance", vec![("amount", 1.6)]),
        (
            "concat.color-wheels",
            vec![
                ("lift.x", 0.4),
                ("lift.y", -0.3),
                ("lift.m", 0.2),
                ("gamma.m", 0.3),
                ("gain.x", -0.2),
                ("gain.m", -0.25),
            ],
        ),
        (
            "concat.curves",
            vec![
                ("luma.0.x", 0.0),
                ("luma.0.y", 0.0),
                ("luma.1.x", 0.5),
                ("luma.1.y", 0.62),
                ("luma.2.x", 1.0),
                ("luma.2.y", 1.0),
                ("red.0.x", 0.0),
                ("red.0.y", 0.02),
                ("red.1.x", 1.0),
                ("red.1.y", 0.96),
            ],
        ),
        ("concat.sharpen", vec![("amount", 1.4)]),
        ("concat.vignette", vec![("strength", 70.0)]),
        ("concat.gaussian-blur", vec![("radius", 6.0)]),
        ("concat.emboss", vec![("depth", 80.0), ("angle", 45.0)]),
        ("concat.find-edges", vec![("strength", 70.0)]),
        ("concat.chromatic-aberration", vec![("shift", 8.0)]),
        ("concat.halftone", vec![("size", 10.0)]),
        ("concat.autumn", vec![]),
        ("concat.bleach-bypass", vec![]),
        ("concat.bronze", vec![("tone", 50.0), ("contrast", 50.0)]),
        ("concat.clean", vec![("amount", 60.0)]),
        ("concat.cool", vec![("temperature", 7800.0)]),
        ("concat.warm", vec![("temperature", 5200.0)]),
        ("concat.cool-blue", vec![("chill", 60.0), ("contrast", 40.0)]),
        ("concat.contrast-pop", vec![("contrast", 1.3)]),
        ("concat.fair", vec![("brighten", 50.0), ("even", 40.0)]),
        ("concat.high-contrast-mono", vec![]),
        ("concat.ivory", vec![("matte", 50.0), ("warmth", 40.0)]),
        ("concat.lagoon", vec![("water", 60.0), ("brightness", 40.0)]),
        ("concat.landscape-pop", vec![]),
        ("concat.matcha", vec![("amount", 50.0)]),
        ("concat.milk", vec![("matte", 50.0), ("cool", 40.0)]),
        ("concat.moody", vec![("depth", 50.0), ("warmth", 40.0)]),
        ("concat.natural", vec![]),
        ("concat.noir", vec![]),
        ("concat.rosy", vec![]),
        ("concat.sage", vec![("amount", 50.0)]),
        ("concat.silver", vec![]),
        ("concat.teal-orange", vec![("amount", 60.0), ("contrast", 40.0), ("skin", 50.0)]),
        ("concat.umber", vec![("warmth", 50.0), ("soften", 40.0)]),
        ("concat.winter-cool", vec![]),
        ("concat.vintage", vec![("age", 50.0), ("tint", 40.0)]),
        ("concat.retro-70s", vec![]),
        ("concat.vaporwave", vec![]),
        ("concat.cyberpunk", vec![]),
        ("concat.delicious", vec![]),
        ("concat.sci-fi", vec![]),
        ("concat.tropical", vec![]),
        ("concat.golden-hour", vec![("glow", 50.0), ("warmth", 5200.0)]),
        ("concat.spooky", vec![("dread", 50.0)]),
        ("concat.glow", vec![("amount", 45.0)]),
        ("concat.edge-glow", vec![("amount", 50.0), ("width", 3.0)]),
        (
            "concat.lens-flare",
            vec![("x", 70.0), ("y", 25.0), ("power", 60.0)],
        ),
        (
            "concat.corona",
            vec![
                ("threshold", 60.0),
                ("radius", 18.0),
                ("amount", 55.0),
                ("cool", 50.0),
            ],
        ),
        ("concat.posterize", vec![("levels", 5.0)]),
        ("concat.polaroid", vec![]),
        ("concat.dreamy", vec![]),
        ("concat.night", vec![]),
        ("concat.peach", vec![]),
        ("concat.digicam", vec![]),
        ("concat.vhs", vec![]),
        ("concat.super-8", vec![]),
        ("concat.midnight", vec![]),
        ("concat.film", vec![]),
        ("concat.neon", vec![]),
        ("concat.pink-fuzz", vec![]),
        ("concat.soft-light", vec![]),
        ("concat.daydream", vec![]),
        ("concat.marquee", vec![]),
        ("concat.rain", vec![]),
        ("concat.falling-dust", vec![]),
        ("concat.fisheye", vec![]),
        ("concat.spherize", vec![]),
        ("concat.motion-tile", vec![]),
        ("concat.radial-blur", vec![]),
        ("elmohamdy.look-bleach-soft", vec![]),
        ("elmohamdy.look-brown-shadows", vec![]),
        ("elmohamdy.look-curve-gentle", vec![]),
        ("elmohamdy.look-cyan-shadows", vec![]),
        ("elmohamdy.look-deep-contrast", vec![]),
        ("elmohamdy.look-emerald-shadows", vec![]),
        ("elmohamdy.look-fade-soft", vec![]),
        ("elmohamdy.look-film-matte", vec![]),
        ("elmohamdy.look-milky-fade", vec![]),
        ("elmohamdy.look-mono-neutral", vec![]),
        ("elmohamdy.look-shadow-crush", vec![]),
        ("elmohamdy.look-teal-shadows", vec![]),
        ("elmohamdy.look-violet-shadows", vec![]),
        (
            "concat.adjust",
            vec![
                ("exposure", 0.8),
                ("contrast", 35.0),
                ("saturation", 30.0),
                ("temperature", 5200.0),
                ("tint", -10.0),
                ("shadows", 20.0),
                ("highlights", -25.0),
                ("whites", 10.0),
                ("blacks", -8.0),
                ("fade", 15.0),
                ("sharpen", 40.0),
                ("vignette", 30.0),
                ("gain.x", 0.2),
                ("gain.m", -0.15),
                ("luma.0.x", 0.0),
                ("luma.0.y", 0.0),
                ("luma.1.x", 0.5),
                ("luma.1.y", 0.56),
                ("luma.2.x", 1.0),
                ("luma.2.y", 1.0),
            ],
        ),
    ];
    // Packages this module refuses by name: measured and printed, but not
    // counted, because the app will not draw them on the CPU at all.
    let refused: Vec<(&str, Vec<(&str, f64)>)> = vec![
        ("concat.pixelate", vec![("size", 12.0)]),
        ("concat.threshold", vec![("level", 45.0)]),
        ("concat.retro-cartoon", vec![]),
        ("elmohamdy.fx-scanlines", vec![]),
        ("elmohamdy.fx-soft-focus", vec![]),
        ("elmohamdy.fx-blueprint", vec![]),
        ("elmohamdy.fx-anamorphic-streak", vec![]),
        ("elmohamdy.fx-comic-ink", vec![]),
        ("elmohamdy.fx-paper-grain", vec![]),
        ("elmohamdy.fx-prism-split", vec![]),
        ("elmohamdy.fx-rolling-shutter", vec![]),
        ("elmohamdy.genre-ads", vec![]),
        ("elmohamdy.genre-bodybuilding", vec![]),
        ("elmohamdy.genre-championship", vec![]),
        ("elmohamdy.genre-interviews", vec![]),
        ("elmohamdy.genre-social", vec![]),
        ("elmohamdy.genre-wedding", vec![]),
        ("elmohamdy.zone-saturation", vec![]),
        ("elmohamdy.tonal-neutralizer", vec![]),
        ("elmohamdy.selective-color", vec![]),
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
    for (id, changed) in &refused {
        let package = catalogue.get(id).expect("a bundled colour control");
        let set: BTreeMap<String, f64> = changed
            .iter()
            .map(|(key, value)| ((*key).to_owned(), *value))
            .collect();
        let mut passes = package.trial_passes();
        passes.push(package.pass(&set, None).expect("the changed control"));
        let mut layer = PlannedLayer::picture(concat_render::detached_clip(), Arc::clone(&source));
        for pass in passes {
            layer.effects.push(pass);
        }
        let plan = FramePlan {
            time: Rational::ZERO,
            width: side,
            height: side,
            canvas: [0, 0, 0, 255],
            layers: vec![layer],
            treatments: Vec::new(),
            output: Signal::Sdr,
        };
        let ours = cpu.render(&plan);
        let theirs = gpu.render(&plan);
        assert!(!gpu.is_dead(), "the reference device was lost");
        let mut errors: Vec<u8> = ours
            .pixels()
            .iter()
            .zip(theirs.pixels())
            .enumerate()
            .filter(|(at, _)| at % 4 != 3)
            .map(|(_, (ours, theirs))| ours.abs_diff(*theirs))
            .collect();
        errors.sort_unstable();
        let mean =
            errors.iter().map(|error| f64::from(*error)).sum::<f64>() / errors.len() as f64;
        println!(
            "REFUSED-PARITY {id} mean={mean:.4} p99={} max={}",
            errors[errors.len() * 99 / 100],
            errors.last().copied().unwrap_or(0)
        );
    }
    // The transitions: two pictures and a moment through the cut, drawn
    // both ways.
    let mut outgoing = Frame::black(side, side);
    for (index, pixel) in outgoing.pixels_mut().chunks_exact_mut(4).enumerate() {
        let x = (index % side as usize) as u8;
        pixel.copy_from_slice(&[255 - x, x / 2, 40, 255]);
    }
    let mut incoming = Frame::black(side, side);
    for (index, pixel) in incoming.pixels_mut().chunks_exact_mut(4).enumerate() {
        let y = (index / side as usize) as u8;
        pixel.copy_from_slice(&[20, 255 - y, y, 255]);
    }
    let cuts: Vec<(&str, Vec<(&str, f64)>)> = vec![
        ("concat.dissolve", vec![]),
        ("concat.fade-black", vec![]),
        ("concat.dip-to-black", vec![]),
        ("concat.dip-to-white", vec![]),
        ("concat.dip-to-color", vec![]),
        ("concat.additive-dissolve", vec![]),
        ("concat.iris", vec![]),
        ("concat.clock-wipe", vec![]),
        ("concat.flash", vec![]),
        ("concat.split", vec![]),
        ("concat.luma-fade", vec![]),
        ("concat.mirror", vec![]),
        ("concat.soft-wipe", vec![]),
        ("concat.shape-wipe", vec![]),
        ("concat.mosaic", vec![]),
        ("concat.slice", vec![]),
        ("concat.spin", vec![]),
        ("concat.cross-zoom", vec![]),
        ("concat.flicker", vec![]),
        ("concat.solarize-transition", vec![]),
        ("concat.rgb-split-wipe", vec![]),
        ("concat.tv-power", vec![]),
        ("concat.film-dissolve", vec![]),
        ("concat.film-burn", vec![]),
        ("concat.light-leak-flash", vec![]),
        ("concat.light-leak-transition", vec![]),
        ("concat.swirl", vec![]),
        ("concat.blur-dissolve", vec![]),
        ("concat.zoom-blur-transition", vec![]),
        ("concat.radial-blur-transition", vec![]),
        ("elmohamdy.alternating-strips", vec![]),
        ("elmohamdy.arrow-wipe", vec![]),
        ("elmohamdy.barn-doors", vec![]),
        ("elmohamdy.blinds", vec![]),
        ("elmohamdy.box-in", vec![]),
        ("elmohamdy.checker-wipe", vec![]),
        ("elmohamdy.corner-wipe", vec![]),
        ("elmohamdy.cross-wipe", vec![]),
        ("elmohamdy.curtain-drop", vec![]),
        ("elmohamdy.diagonal-wipe", vec![]),
        ("elmohamdy.diamond-wipe", vec![]),
        ("elmohamdy.door-open", vec![]),
        ("elmohamdy.flash-reveal", vec![]),
        ("elmohamdy.fold-open", vec![]),
        ("elmohamdy.grid-rows", vec![]),
        ("elmohamdy.hex-wipe", vec![]),
        ("elmohamdy.liquid-warp", vec![]),
        ("elmohamdy.luma-wipe", vec![]),
        ("elmohamdy.mosaic-blocks", vec![]),
        ("elmohamdy.page-peel", vec![]),
        ("elmohamdy.pixel-reveal", vec![]),
        ("elmohamdy.radial-bars", vec![]),
        ("elmohamdy.slice-shift", vec![]),
        ("elmohamdy.spiral-wipe", vec![]),
        ("elmohamdy.split-vertical", vec![]),
        ("elmohamdy.square-crop", vec![]),
        ("elmohamdy.star-wipe", vec![]),
        ("elmohamdy.tilt-wipe", vec![]),
        ("elmohamdy.triangle-wipe", vec![]),
        ("elmohamdy.vertical-blinds", vec![]),
        ("elmohamdy.wave-wipe", vec![]),
        ("elmohamdy.whip-blur", vec![]),
        ("concat.push", vec![("direction", 0.0)]),
        ("concat.slide", vec![("direction", 2.0)]),
        ("concat.linear-wipe", vec![("direction", 1.0), ("softness", 20.0)]),
        ("concat.zoom-transition", vec![("direction", 0.0)]),
        ("concat.whip-pan", vec![("speed", 600.0)]),
    ];
    for (id, knobs) in cuts {
        let set: BTreeMap<String, f64> = knobs
            .iter()
            .map(|(key, value)| ((*key).to_owned(), *value))
            .collect();
        for progress in [0.25f64, 0.5, 0.75] {
            let Some(pass) = catalogue.transition_pass(id, &set, progress) else {
                // A drop-in package that the folder did not provide is not
                // a parity failure; say so and move on.
                println!("SKIP {id} not in the catalogue");
                continue;
            };
            let Some(ours) = cpu.combine(side, side, 0.0, &outgoing, &incoming, &pass) else {
                // A package this module refuses by name is not a parity
                // failure; it is drawn only when the device is there.
                println!("REFUSED {id} (no native twin)");
                continue;
            };
            let theirs = gpu
                .combine(side, side, 0.0, &outgoing, &incoming, &pass)
                .expect("the shader's transition");
            assert!(!gpu.is_dead(), "the reference device was lost");
            let mut errors: Vec<u8> = ours
                .pixels()
                .iter()
                .zip(theirs.pixels())
                .enumerate()
                .filter(|(at, _)| at % 4 != 3)
                .map(|(_, (ours, theirs))| ours.abs_diff(*theirs))
                .collect();
            errors.sort_unstable();
            let mean =
                errors.iter().map(|error| f64::from(*error)).sum::<f64>() / errors.len() as f64;
            let tail = errors[errors.len() * 99 / 100];
            let worst = *errors.last().expect("a measured pixel");
            let passed = mean <= MEAN_LIMIT && tail <= TAIL_LIMIT && worst <= WORST_LIMIT;
            if !passed {
                failures += 1;
            }
            println!(
                "PARITY {id} progress={progress:.2} mean={mean:.4} p99={tail} max={worst} {}",
                if passed { "pass" } else { "FAIL" }
            );
        }
    }
    // The dip to white is refused until it lands inside the same bound, so
    // it is measured here without counting as a failure: the signed mean
    // says whether it is a fixed offset or scatter, which is what decides
    // between a wrong equation and a rounding difference.
    let pass = catalogue
        .transition_pass("concat.fade-white", &BTreeMap::new(), 0.25)
        .expect("the dip to white");
    if let (Some(ours), Some(theirs)) = (
        cpu.combine(side, side, 0.0, &outgoing, &incoming, &pass),
        gpu.combine(side, side, 0.0, &outgoing, &incoming, &pass),
    ) {
        let mut signed = 0i64;
        let mut counted = 0i64;
        let mut spread = 0i64;
        for (at, (ours, theirs)) in ours.pixels().iter().zip(theirs.pixels()).enumerate() {
            if at % 4 == 3 {
                continue;
            }
            let difference = i64::from(*ours) - i64::from(*theirs);
            signed += difference;
            counted += 1;
            spread += difference.abs();
        }
        println!(
            "DIAGNOSTIC concat.fade-white signed_mean={:.4} absolute_mean={:.4}",
            signed as f64 / counted as f64,
            spread as f64 / counted as f64
        );
        // A handful of pixels across the picture, both ways, so a fixed
        // offset can be seen for what it is rather than inferred.
        for x in [0usize, 1, 31, 63, 95, 126] {
            let at = (60 * side as usize + x) * 4;
            let ours_px = &ours.pixels()[at..at + 3];
            let theirs_px = &theirs.pixels()[at..at + 3];
            // The eight-bit level both landed on, and the level the encode
            // was taken from, so a rounding tie is told from a real
            // difference: a value at .5 is the only place they can part.
            println!(
                "DIAGNOSTIC fade-white x={x} cpu={ours_px:?} gpu={theirs_px:?} cpu_light={:.6} gpu_light={:.6}",
                (f32::from(ours_px[0]) / 255.0).powf(2.4),
                (f32::from(theirs_px[0]) / 255.0).powf(2.4)
            );
        }
    }
    println!("LIMITS mean<={MEAN_LIMIT} p99<={TAIL_LIMIT} max<={WORST_LIMIT}");
    assert_eq!(failures, 0, "{failures} control(s) outside the agreed difference");
}
