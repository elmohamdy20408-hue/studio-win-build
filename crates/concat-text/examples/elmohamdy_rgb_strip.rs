//! Original native effect diagnostic, not editor integration.
#[path = "../src/elmohamdy_rgb_strip.rs"]
mod effect;
fn text(
    fonts: &concat_text::Fonts,
    s: &str,
    w: u32,
    h: u32,
    size: f64,
) -> concat_text::RenderedFrame {
    concat_text::render_frame(
        fonts,
        &concat_text::TitleStyle {
            content: s.into(),
            font_family: "Noto Sans Arabic UI".into(),
            font_size: size,
            font_weight: 800.,
            italic: false,
            underline: false,
            strikethrough: false,
            color: "#ffffff".into(),
            align: concat_text::Align::Center,
            stroke_width: 0.,
            stroke_color: "#000000".into(),
            shadow: false,
            background: String::new(),
            background_radius: 0.,
            background_padding_x: 0.,
            background_padding_y: 0.,
            line_height: 1.4,
            tracking: 0.,
            max_width: 0.,
            max_height: 0.,
            runs: vec![],
        },
        w,
        h,
    )
    .unwrap()
}
fn pix(f: &concat_text::RenderedFrame) -> tiny_skia::Pixmap {
    let mut p = tiny_skia::Pixmap::new(f.width, f.height).unwrap();
    for (a, b) in f.rgba.chunks_exact(4).zip(p.pixels_mut()) {
        let al = a[3];
        *b = tiny_skia::PremultipliedColorU8::from_rgba(
            (a[0] as u16 * al as u16 / 255) as u8,
            (a[1] as u16 * al as u16 / 255) as u8,
            (a[2] as u16 * al as u16 / 255) as u8,
            al,
        )
        .unwrap();
    }
    p
}
fn present(p: &tiny_skia::Pixmap, path: &str) {
    let mut bg = tiny_skia::Pixmap::new(p.width(), p.height()).unwrap();
    bg.fill(tiny_skia::Color::from_rgba8(12, 21, 29, 255));
    bg.draw_pixmap(
        0,
        0,
        p.as_ref(),
        &tiny_skia::PixmapPaint::default(),
        tiny_skia::Transform::identity(),
        None,
    );
    bg.save_png(path).unwrap();
}
fn main() {
    let out = std::env::args().nth(1).expect("output directory");
    std::fs::create_dir_all(&out).unwrap();
    let fonts = concat_text::Fonts::bundled();
    for (label, s) in [("latin", "CREATE BETTER"), ("arabic", "اصنع الفرق")] {
        let f = text(&fonts, s, 1200, 380, 0.24);
        let p = pix(&f);
        for (step, shift) in [("clean", 0), ("shifted", 22)] {
            let q = effect::displace(
                &p,
                &[
                    effect::Strip {
                        y: 161,
                        height: 13,
                        shift,
                    },
                    effect::Strip {
                        y: 199,
                        height: 10,
                        shift: -shift,
                    },
                ],
                if shift == 0 { 0 } else { 4 },
            )
            .unwrap();
            present(&q, &format!("{out}/{label}-{step}.png"));
        }
    }
}
