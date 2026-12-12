//! Original generated test scene and native staged-callout PNG diagnostics.
//! No reference media, likeness, asset or external footage is opened.
use concat_text::elmohamdy_staged_callouts::{Layout, PreparedStack, Schedule};
use concat_text::{Align, Fonts, TitleStyle};
use tiny_skia::{Color, Paint, Pixmap, PixmapPaint, Rect, Transform};
fn style(text: &str, color: &str) -> TitleStyle {
    TitleStyle {
        content: text.into(),
        font_family: "Noto Sans Arabic UI".into(),
        font_size: 0.22,
        font_weight: 700.0,
        italic: false,
        underline: false,
        strikethrough: false,
        color: color.into(),
        align: Align::Center,
        stroke_width: 0.0,
        stroke_color: "#000000".into(),
        shadow: false,
        background: "#123746dd".into(),
        background_radius: 0.06,
        background_padding_x: 0.08,
        background_padding_y: 0.04,
        line_height: 1.3,
        tracking: 0.0,
        max_width: 0.8,
        max_height: 0.0,
        runs: vec![],
    }
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let out = std::env::args().nth(1).ok_or("output directory required")?;
    std::fs::create_dir_all(&out)?;
    let schedule = Schedule::new(10, 12, 3, 6, 30, 8)?;
    let rows = vec![
        (style("ابدأ بخطوة", "#ffffff"), vec![]),
        (style("ثم راجع النتيجة", "#ffd24a"), vec![]),
        (style("اختر بوضوح", "#ffffff"), vec![]),
    ];
    let stack = PreparedStack::new(
        &Fonts::bundled(),
        &rows,
        schedule,
        Layout {
            width: 360,
            height: 640,
            left: 20,
            top: 250,
            row_width: 320,
            row_height: 90,
            gap: 10,
            slide: 12,
        },
    )?;
    for tick in [0, 10, 13, 16, 28, 40, 55, 70, 74, 78] {
        let mut scene = Pixmap::new(360, 640).unwrap();
        scene.fill(Color::from_rgba8(15, 23, 36, 255));
        let mut paint = Paint::default();
        paint.set_color_rgba8(24, 75, 94, 255);
        let x = 30.0 + (tick as f32 * 2.0) % 200.0;
        scene.fill_rect(
            Rect::from_xywh(x, 80.0, 70.0, 110.0).unwrap(),
            &paint,
            Transform::identity(),
            None,
        );
        let overlay = stack.render(tick);
        scene.draw_pixmap(
            0,
            0,
            overlay.as_ref(),
            &PixmapPaint::default(),
            Transform::identity(),
            None,
        );
        scene.save_png(format!("{out}/frame-{tick:03}.png"))?;
        overlay.save_png(format!("{out}/overlay-{tick:03}.png"))?;
    }
    println!(
        "10 original-scene frames + 10 transparent overlays; native text/control probe only; no footage decoding, GUI or export qualification"
    );
    Ok(())
}
