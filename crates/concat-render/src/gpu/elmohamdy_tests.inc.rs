/// Elmohamdy synthetic image check. Optional raw outputs are local only.
/// Grey field isolates the spotlight: corners hold, centre lifts, equal
/// pixel radii along x and y stay equal on a non-square frame.
#[test]
fn elmohamdy_spot_pop_draws_a_circular_field() {
    let Some(mut gpu) = heavy_gpu() else { return };
    let (width, height) = (640u32, 360u32);
    let frame = solid(width, height, [140, 140, 140, 255]);
    let catalogue = concat_effects::Catalogue::builtin();
    let package = catalogue
        .get("elmohamdy.spot-pop")
        .expect("Spot Pop installed");
    let mut treated = layer(frame.clone());
    treated.effects = vec![package.trial_pass().expect("Spot Pop compiles")];
    let before = gpu.render(&plan(width, height, vec![layer(frame)]));
    let after = gpu.render(&plan(width, height, vec![treated]));
    let at = |f: &Frame, x: u32, y: u32| f.pixels()[((y * width + x) * 4) as usize];
    assert_eq!(at(&before, 0, 0), at(&after, 0, 0));
    assert!(at(&after, 320, 180) > at(&before, 320, 180) + 10);
    assert!(at(&after, 449, 179).abs_diff(at(&after, 319, 309)) <= 1);
    assert!(at(&after, 449, 179) > at(&after, 0, 0));
    if let Some(dir) = std::env::var_os("ELMO_SPOT_POP_DUMP") {
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir).expect("dump directory");
        for (name, picture) in [("before", before), ("after", after)] {
            let mut ppm = format!("P6\n{width} {height}\n255\n").into_bytes();
            for pixel in picture.pixels().chunks_exact(4) {
                ppm.extend_from_slice(&pixel[..3]);
            }
            std::fs::write(dir.join(format!("{name}.ppm")), ppm).expect("write PPM");
        }
    }
}

/// The bounded-pull shader against an independent linear-light CPU sample
/// reference on an original synthetic grid. Its output is not the older
/// encoded-channel Python renderer's pixel contract.
#[test]
fn elmohamdy_bounded_pull_matches_a_spatial_reference() {
    let Some(mut gpu) = heavy_gpu() else { return };
    let (width, height) = (640u32, 360u32);
    let mut frame = Frame::transparent(width, height);
    for y in 0..height {
        for x in 0..width {
            let grid = x % 40 < 2 || y % 40 < 2;
            frame.set_pixel(
                x,
                y,
                if grid {
                    [35, 40, 50, 255]
                } else {
                    [
                        60 + (x * 160 / width) as u8,
                        70 + (y * 150 / height) as u8,
                        160,
                        255,
                    ]
                },
            );
        }
    }
    let catalogue = concat_effects::Catalogue::builtin();
    let package = catalogue
        .get("elmohamdy.bounded-pull")
        .expect("pull package");
    let params: BTreeMap<String, f64> = [
        ("dx".into(), 60.0),
        ("dy".into(), 20.0),
        ("radius".into(), 40.0),
        ("strength".into(), 100.0),
    ]
    .into();
    let mut treated = layer(frame.clone());
    treated.effects = vec![package.pass(&params, None).expect("pull shader")];
    let before = gpu.render(&plan(width, height, vec![layer(frame.clone())]));
    let after = gpu.render(&plan(width, height, vec![treated]));
    let radius = 144.0_f64;
    let offset = [216.0_f64, 72.0_f64];
    let raw_bound = 8.0 / (3.0 * 3.0_f64.sqrt()) * offset[0].hypot(offset[1]) / radius;
    let scale = (0.79999 / raw_bound).min(1.0);
    let mut changed = 0usize;
    let mut max_error = 0u8;
    for y in 0..height {
        for x in 0..width {
            let q = ((f64::from(x) + 0.5 - 320.0).powi(2) + (f64::from(y) + 0.5 - 180.0).powi(2))
                / radius.powi(2);
            let weight = (1.0 - q).max(0.0).powi(2);
            let px = f64::from(x) - offset[0] * scale * weight;
            let py = f64::from(y) - offset[1] * scale * weight;
            let first = [px.floor() as i32, py.floor() as i32];
            let f = [px.fract(), py.fract()];
            let at = ((y * width + x) * 4) as usize;
            let mut expected = [0.0f64; 3];
            for oy in 0..2 {
                for ox in 0..2 {
                    let sx = first[0] + ox;
                    let sy = first[1] + oy;
                    let w = if ox == 0 { 1.0 - f[0] } else { f[0] }
                        * if oy == 0 { 1.0 - f[1] } else { f[1] };
                    if w == 0.0 {
                        continue;
                    }
                    assert!(sx >= 0 && sx < width as i32 && sy >= 0 && sy < height as i32);
                    let source = ((sy as u32 * width + sx as u32) * 4) as usize;
                    for (c, value) in expected.iter_mut().enumerate() {
                        *value += (f64::from(frame.pixels()[source + c]) / 255.0).powf(2.4) * w;
                    }
                }
            }
            for (c, linear) in expected.iter().enumerate() {
                let expected = (linear.powf(1.0 / 2.4) * 255.0).round() as u8;
                let got = after.pixels()[at + c];
                max_error = max_error.max(got.abs_diff(expected));
            }
            if after.pixels()[at..at + 3] != before.pixels()[at..at + 3] {
                changed += 1;
            }
        }
    }
    eprintln!(
        "bounded pull: max spatial-reference channel error {max_error}/255, changed {changed} pixels"
    );
    assert!(max_error <= 2, "reference error {max_error}");
    assert!(changed > 10000);
    if let Some(dir) = std::env::var_os("ELMO_PULL_DUMP") {
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir).expect("dump directory");
        for (name, picture) in [("before", before), ("after", after)] {
            let mut ppm = format!("P6\n{width} {height}\n255\n").into_bytes();
            for pixel in picture.pixels().chunks_exact(4) {
                ppm.extend_from_slice(&pixel[..3]);
            }
            std::fs::write(dir.join(format!("{name}.ppm")), ppm).expect("write PPM");
        }
    }
}

/// Hidden RGB in transparent texels must not bleed through interpolation.
#[test]
fn elmohamdy_bounded_pull_ignores_hidden_transparent_colour() {
    let Some(mut gpu) = heavy_gpu() else { return };
    let catalogue = concat_effects::Catalogue::builtin();
    let package = catalogue
        .get("elmohamdy.bounded-pull")
        .expect("pull package");
    let mut outputs = Vec::new();
    for hidden in [[255, 0, 0, 0], [0, 255, 0, 0]] {
        let mut frame = Frame::transparent(128, 96);
        for y in 0..96 {
            for x in 0..128 {
                frame.set_pixel(
                    x,
                    y,
                    if (x / 8 + y / 8) % 2 == 0 {
                        hidden
                    } else {
                        [80, 120, 180, 128]
                    },
                );
            }
        }
        let mut treated = layer(frame);
        treated.effects = vec![package.trial_pass().expect("pull shader")];
        outputs.push(gpu.render(&plan(128, 96, vec![treated])));
    }
    assert!(
        outputs[0]
            .pixels()
            .iter()
            .zip(outputs[1].pixels())
            .all(|(a, b)| a.abs_diff(*b) <= 1)
    );
}

/// Explicit frame-index harness composition, not a Studio playback adapter.
/// The reading gain controls pull strength, never image brightness.
#[test]
fn elmohamdy_reading_island_holds_all_forty_two_declared_frames() {
    use concat_effects::elmohamdy_reading_island::{HoldWindow, reading_gain};
    let Some(mut gpu) = heavy_gpu() else { return };
    let (width, height) = (320u32, 180u32);
    let mut frame = solid(width, height, [230, 233, 238, 255]);
    for y in 30..150 {
        for x in 20..300 {
            frame.set_pixel(x, y, [28, 33, 42, 255]);
        }
    }
    // Original 5x7 block-letter masks, a synthetic REST card.
    let glyphs = [
        [30u8, 17, 17, 30, 20, 18, 17],
        [31, 16, 16, 30, 16, 16, 31],
        [31, 16, 16, 31, 1, 1, 31],
        [31, 4, 4, 4, 4, 4, 4],
    ];
    for (letter, rows) in glyphs.iter().enumerate() {
        for (row, bits) in rows.iter().enumerate() {
            for col in 0..5 {
                if bits & (1 << (4 - col)) != 0 {
                    for py in 0..8 {
                        for px in 0..8 {
                            frame.set_pixel(
                                55 + letter as u32 * 54 + col * 8 + px,
                                62 + row as u32 * 8 + py,
                                [245, 245, 245, 255],
                            );
                        }
                    }
                }
            }
        }
    }
    let baseline = gpu.render(&plan(width, height, vec![layer(frame.clone())]));
    let catalogue = concat_effects::Catalogue::builtin();
    let package = catalogue
        .get("elmohamdy.bounded-pull")
        .expect("pull package");
    let holds = [HoldWindow { start: 30, end: 71 }];
    let mut held = 0usize;
    let mut active = 0usize;
    for index in 0..120 {
        let gain = reading_gain(index, &holds, 14).expect("valid declared schedule");
        let values: BTreeMap<String, f64> = [
            ("dx".into(), 20.0),
            ("dy".into(), 8.0),
            ("radius".into(), 50.0),
            ("strength".into(), 70.0 * gain),
        ]
        .into();
        let mut treated = layer(frame.clone());
        treated.effects = vec![package.pass(&values, None).expect("pull shader")];
        let output = gpu.render(&plan(width, height, vec![treated]));
        if (30..=71).contains(&index) {
            assert_eq!(
                output.pixels(),
                baseline.pixels(),
                "hold frame {index} differs"
            );
            held += 1;
        } else if output.pixels() != baseline.pixels() {
            active += 1;
        }
        if let Some(dir) = std::env::var_os("ELMO_READING_DUMP") {
            let dir = std::path::PathBuf::from(dir);
            std::fs::create_dir_all(&dir).expect("dump directory");
            let mut ppm = format!("P6\n{width} {height}\n255\n").into_bytes();
            for pixel in output.pixels().chunks_exact(4) {
                ppm.extend_from_slice(&pixel[..3]);
            }
            std::fs::write(dir.join(format!("frame_{index:03}.ppm")), ppm).expect("write PPM");
        }
    }
    assert_eq!(held, 42);
    assert_eq!(active, 78);
    eprintln!(
        "reading island: 42/42 inclusive hold frames byte-identical to no-effect GPU baseline; 78/78 active frames differ, all 120 frames rendered"
    );
}

/// Dark outgoing pixels and a soft band must not leak at the completed cut.
#[test]
fn elmohamdy_luma_wipe_has_exact_spatial_endpoints() {
    let Some(mut gpu) = heavy_gpu() else { return };
    let (w,h)=(64,36);
    let mut from=Frame::transparent(w,h);
    let mut to=Frame::transparent(w,h);
    for y in 0..h { for x in 0..w {
        from.set_pixel(x,y,[if x<w/2 {0} else {240},20,35,255]);
        to.set_pixel(x,y,[25,160,(x*3) as u8,255]);
    }}
    let cat=concat_effects::Catalogue::builtin();
    for softness in [0.0,15.0,100.0] {
        let mut values=std::collections::BTreeMap::new();values.insert("softness".to_owned(),softness);
        for (progress,expected) in [(0.0,&from),(1.0,&to)] {
            let pass=cat.transition_pass("elmohamdy.luma-wipe",&values,progress).unwrap();
            let got=gpu.combine(w,h,0.0,&from,&to,&pass).unwrap();
            let max=got.pixels().iter().zip(expected.pixels()).map(|(a,b)|a.abs_diff(*b)).max().unwrap();
            assert!(max<=2,"endpoint error {max}, softness {softness}, progress {progress}");
        }
    }
}

/// Endpoints preserve low alpha; interior constant fields retain the documented
/// double-floor attenuation. This is not an interior colour-preservation claim.
#[test]
fn elmohamdy_whip_blur_low_alpha_endpoints_and_interior() {
    let Some(mut gpu) = heavy_gpu() else { panic!("GPU required for low-alpha qualification") };
    let size = (8, 4);
    let cat = concat_effects::Catalogue::builtin();
    let mut cases = 0;
    for alpha in [0.0_f32, 5e-7, 1e-6, 2e-6, 1.0] {
        for strength in [0.0_f64, 70.0, 100.0] {
            for progress in [0.0_f32, 0.00001, 0.1, 0.35, 0.5, 0.65, 0.9, 0.99999, 1.0] {
                gpu.used.values_mut().for_each(|n| *n = 0);
                let from = written(&mut gpu, size, &vec![[1.0, 1.0, 1.0, alpha]; 32]);
                let to = written(&mut gpu, size, &vec![[0.75, 0.5, 0.25, alpha]; 32]);
                let out = gpu.claim(size.0, size.1);
                let views: Vec<_> = [from, to, out].iter().map(|i| gpu.pool[&size][*i].texture.create_view(&wgpu::TextureViewDescriptor::default())).collect();
                let values = BTreeMap::from([("strength".to_owned(), strength)]);
                let pass = cat.transition_pass("elmohamdy.whip-blur", &values, f64::from(progress)).unwrap();
                let enc = gpu.encode_transition(size.0,size.1,0.0,&views[0],&views[1],&pass,&views[2]).expect("Whip Blur pipeline builds");
                gpu.queue.submit([enc.finish()]);
                let got = read_floats(&gpu, size, out);
                let a = read_floats(&gpu,size,from)[0];
                let b = read_floats(&gpu,size,to)[0];
                let endpoint = progress == 0.0 || progress == 1.0;
                let expected = if endpoint { if progress == 0.0 {a} else {b} } else {
                    let t = ((progress - 0.35) / 0.3).clamp(0.0,1.0);
                    let w = t*t*(3.0-2.0*t);
                    let attenuation = (a[3] / a[3].max(1e-6)).powi(2);
                    [((1.0-w)*a[0]+w*b[0])*attenuation,
                     ((1.0-w)*a[1]+w*b[1])*attenuation,
                     ((1.0-w)*a[2]+w*b[2])*attenuation,a[3]]
                };
                let max = got.iter().flat_map(|p| (0..4).map(move |c| (p[c]-expected[c]).abs())).fold(0.0_f32,f32::max);
                assert!(got.iter().flatten().all(|v| v.is_finite()));
                if endpoint { assert_eq!(got,vec![expected;32],"exact endpoint alpha {alpha}, p {progress}, strength {strength}"); }
                else { assert!(max < 0.002,"interior reference error {max}, alpha {alpha}, p {progress}"); }
                if strength == 70.0 { eprintln!("WHIP_FIXED alpha={alpha:e} p={progress} input_alpha={} output={:?} reference_error={max}",a[3],got[0]); }
                gpu.retire(); cases += 1;
            }
        }
    }
    assert_eq!(cases,135);
    eprintln!("WHIP_FIXED: 135 GPU cases; exact endpoints, interior double-floor reference tolerance 0.002");
}
