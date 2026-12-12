//! Local-only original Arabic emphasis PNG probe, no external/reference assets.
use concat_text::elmohamdy_phrase::Keyword;
use concat_text::elmohamdy_semantic_emphasis::{Change, PreparedEmphasis};
use concat_text::elmohamdy_staged_callouts::Schedule;
use concat_text::{Align, Fonts, TitleStyle};
use tiny_skia::{Color, Pixmap, PixmapPaint, PremultipliedColorU8, Transform};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let out = std::env::args().nth(1).ok_or("output directory required")?;
    std::fs::create_dir_all(&out)?;
    let style = TitleStyle {
        content: "ابدأ بخطوة واضحة".into(),
        font_family: "Noto Sans Arabic UI".into(),
        font_size: 0.075,
        font_weight: 700.0,
        italic: false,
        underline: false,
        strikethrough: false,
        color: "#ffffff".into(),
        align: Align::Center,
        stroke_width: 0.0,
        stroke_color: "#000000".into(),
        shadow: false,
        background: String::new(),
        background_radius: 0.0,
        background_padding_x: 0.0,
        background_padding_y: 0.0,
        line_height: 1.3,
        tracking: 0.0,
        max_width: 0.85,
        max_height: 0.0,
        runs: vec![],
    };
    let changes = vec![
        Change {
            start: 14,
            end: 20,
            keywords: vec![Keyword {
                characters: 0..4,
                color: "#ffd24a".into(),
            }],
        },
        Change {
            start: 22,
            end: 30,
            keywords: vec![Keyword {
                characters: 5..10,
                color: "#58d2d0".into(),
            }],
        },
        Change {
            start: 32,
            end: 40,
            keywords: vec![Keyword {
                characters: 11..16,
                color: "#ff8d72".into(),
            }],
        },
    ];
    let p = PreparedEmphasis::new(
        &Fonts::bundled(),
        &style,
        Schedule::new(10, 0, 1, 4, 30, 4)?,
        &changes,
        360,
        640,
    )?;
    for t in [14, 20, 22, 30, 32, 40] {
        let s = p.sample(t).ok_or("sample expected")?;
        let f = s.phrase.frame;
        let mut words = Pixmap::new(f.width, f.height).unwrap();
        for (src, dst) in f.rgba.chunks_exact(4).zip(words.pixels_mut()) {
            let a = u16::from(src[3]);
            *dst = PremultipliedColorU8::from_rgba(
                (u16::from(src[0]) * a / 255) as u8,
                (u16::from(src[1]) * a / 255) as u8,
                (u16::from(src[2]) * a / 255) as u8,
                src[3],
            )
            .unwrap();
        }
        let mut scene = Pixmap::new(360, 640).unwrap();
        scene.fill(Color::from_rgba8(15, 23, 36, 255));
        scene.draw_pixmap(
            0,
            0,
            words.as_ref(),
            &PixmapPaint::default(),
            Transform::identity(),
            None,
        );
        scene.save_png(format!("{out}/frame-{t:03}.png"))?;
    }
    println!(
        "6native whole-phrase fill-change PNG probes;no ASR,GUI,footage or exporter qualification"
    );
    Ok(())
}
