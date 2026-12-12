//! Render the delivered Latin and Arabic title presets with one mixed Arabic/English/number
//! line, so each preset's font can be checked for Arabic coverage.
use std::path::{Path, PathBuf};

fn field(text: &str, key: &str) -> Option<String> {
    for line in text.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix(key) {
            if let Some(v) = rest.trim_start().strip_prefix('=') {
                return Some(v.trim().trim_matches('"').to_string());
            }
        }
    }
    None
}

fn style_from(dir: &Path, content: &str) -> Option<concat_text::TitleStyle> {
    let toml = std::fs::read_to_string(dir.join("preset.toml")).ok()?;
    let num = |k: &str, d: f64| field(&toml, k).and_then(|v| v.parse::<f64>().ok()).unwrap_or(d);
    Some(concat_text::TitleStyle {
        content: content.to_string(),
        font_family: field(&toml, "fontFamily").unwrap_or_else(|| "Inter".into()),
        font_size: num("fontSize", 0.09),
        font_weight: num("fontWeight", 700.0),
        italic: false,
        underline: false,
        strikethrough: false,
        color: field(&toml, "color").unwrap_or_else(|| "#ffffff".into()),
        align: concat_text::Align::Center,
        stroke_width: num("strokeWidth", 0.0),
        stroke_color: field(&toml, "strokeColor").unwrap_or_else(|| "#000000".into()),
        shadow: false,
        background: String::new(),
        background_radius: 0.0,
        background_padding_x: 0.0,
        background_padding_y: 0.0,
        line_height: num("lineHeight", 1.2),
        tracking: num("tracking", 0.0),
        max_width: 0.0,
        max_height: 0.0,
        runs: vec![],
    })
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let presets = PathBuf::from(args.get(1).map(String::as_str).unwrap_or("."));
    let out = PathBuf::from(args.get(2).map(String::as_str).unwrap_or("out"));
    std::fs::create_dir_all(&out).expect("out folder");
    let fonts = concat_text::Fonts::bundled();
    let content = "دبا كلاسيك ٢٠٢٦ DIBBA\n٠١٢٣٤٥٦٧٨٩ | 0123456789";
    let mut entries: Vec<PathBuf> = std::fs::read_dir(&presets)
        .expect("presets folder")
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.join("preset.toml").is_file())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("elmohamdy.title-") || n.starts_with("elmohamdy.arabic-title-"))
        })
        .collect();
    entries.sort();
    let mut done = 0;
    let mut coverage_errors = 0;
    for dir in entries {
        let id = dir.file_name().unwrap().to_string_lossy().to_string();
        let Some(style) = style_from(&dir, content) else {
            println!("SKIP {id}: no preset.toml");
            continue;
        };
        let missing = fonts.missing(&style.font_family, style.font_weight.round() as u16, content);
        let arabic_fallback = fonts.needs_arabic_fallback(&style.font_family, style.font_weight.round() as u16, content);
        let native_arabic = id.starts_with("elmohamdy.arabic-title-");
        if (native_arabic && !missing.is_empty()) || arabic_fallback == native_arabic {
            coverage_errors += 1;
            println!("FAIL {id}: unexpected font coverage (arabic_fallback={arabic_fallback})");
        }
        let frame = match concat_text::render(&fonts, &style, 1920, 1080) {
            Ok(f) => f,
            Err(e) => {
                println!("FAIL {id}: {e}");
                continue;
            }
        };
        let path = out.join(format!("{id}.png"));
        // Make the white type visible even in viewers that put transparency on white.
        let ink = tiny_skia::Pixmap::decode_png(&frame.png).expect("decode title PNG");
        let mut proof = tiny_skia::Pixmap::new(ink.width(), ink.height()).expect("proof canvas");
        proof.fill(tiny_skia::Color::from_rgba8(128, 128, 128, 255));
        proof.draw_pixmap(0, 0, ink.as_ref(), &tiny_skia::PixmapPaint::default(), tiny_skia::Transform::identity(), None);
        let visible = proof.data().chunks_exact(4).filter(|p| p[..3] != [128, 128, 128]).count();
        if visible == 0 {
            println!("FAIL {id}: no visible pixels");
            continue;
        }
        match proof.save_png(&path) {
            Ok(()) => {
                println!(
                    "OK {id} font={} size={} weight={} missing_chars={} arabic_fallback={arabic_fallback} visible_pixels={visible} -> {}",
                    style.font_family, style.font_size, style.font_weight, missing.len(), path.display()
                );
                if !missing.is_empty() {
                    println!("   missing: {}", missing.iter().collect::<String>());
                }
                done += 1;
            }
            Err(e) => println!("FAIL {id}: could not write the png: {e}"),
        }
    }
    println!("PRESETS rendered={done} of 15 coverage_errors={coverage_errors}");
    if done != 15 || coverage_errors != 0 {
        std::process::exit(1);
    }
}
