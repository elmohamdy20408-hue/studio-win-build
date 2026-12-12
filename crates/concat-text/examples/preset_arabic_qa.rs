//! Render the six delivered title presets with one mixed Arabic/English/number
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
    let content = "دبا كلاسيك ٢٠٢٦ — CHAMPION";
    let mut entries: Vec<PathBuf> = std::fs::read_dir(&presets)
        .expect("presets folder")
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.join("preset.toml").is_file())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("elmohamdy.title-"))
        })
        .collect();
    entries.sort();
    let mut done = 0;
    for dir in entries {
        let id = dir.file_name().unwrap().to_string_lossy().to_string();
        let Some(style) = style_from(&dir, content) else {
            println!("SKIP {id}: no preset.toml");
            continue;
        };
        let missing = fonts.missing(&style.font_family, style.font_weight.round() as u16, content);
        let frame = match concat_text::render_frame(&fonts, &style, 1080, 1920) {
            Ok(f) => f,
            Err(e) => {
                println!("FAIL {id}: {e}");
                continue;
            }
        };
        let path = out.join(format!("{id}.png"));
        let mut pm = tiny_skia::Pixmap::new(frame.width, frame.height).expect("pixmap");
        pm.data_mut().copy_from_slice(&frame.rgba);
        match pm.save_png(&path) {
            Ok(()) => {
                println!(
                    "OK {id} font={} size={} weight={} missing_chars={} -> {}",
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
    println!("PRESETS rendered={done} of 6");
    if done != 6 {
        std::process::exit(1);
    }
}
