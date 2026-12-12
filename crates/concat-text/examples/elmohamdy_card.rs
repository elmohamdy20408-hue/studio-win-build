//! Native coaching card diagnostic, additive only.
use concat_text::elmohamdy_card;
pub use concat_text::{
    Align, Error, Fonts, RenderedFrame, ShapeStyle, TitleStyle, render_frame, render_shape_frame,
};
use elmohamdy_card::{CardRect, PreparedCard};
fn style(content: &str, size: f64) -> TitleStyle {
    TitleStyle {
        content: content.into(),
        font_family: "Noto Sans Arabic UI".into(),
        font_size: size,
        font_weight: 700.,
        italic: false,
        underline: false,
        strikethrough: false,
        color: "#ffffff".into(),
        align: Align::Center,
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
    }
}
fn over(dst: &mut [u8], w: u32, src: &RenderedFrame, x: u32, y: u32) {
    for sy in 0..src.height {
        for sx in 0..src.width {
            let a = ((sy * src.width + sx) * 4) as usize;
            let b = (((y + sy) * w + x + sx) * 4) as usize;
            let alpha = src.rgba[a + 3] as f64 / 255.;
            let ba = dst[b + 3] as f64 / 255.;
            let oa = alpha + ba * (1. - alpha);
            for k in 0..3 {
                dst[b + k] = if oa == 0. {
                    0
                } else {
                    ((src.rgba[a + k] as f64 * alpha + dst[b + k] as f64 * ba * (1. - alpha)) / oa)
                        .round() as u8
                };
            }
            dst[b + 3] = (oa * 255.).round() as u8;
        }
    }
}
fn main() {
    let out = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "/tmp/elmohamdy-card-output".into());
    std::fs::create_dir_all(&out).unwrap();
    let fonts = Fonts::bundled();
    for (w, h, p) in [(360, 560, 20), (480, 640, 24)] {
        let card = PreparedCard::new(
            &fonts,
            &style("تحكم أفضل", 0.32),
            &style("خفف السرعة\nوحافظ على الثبات", 0.18),
            w,
            h,
            p,
        )
        .unwrap();
        let mut rgba = card.plate.rgba.clone();
        over(
            &mut rgba,
            w,
            &card.header,
            card.header_rect.x,
            card.header_rect.y,
        );
        over(&mut rgba, w, &card.body, card.body_rect.x, card.body_rect.y);
        let r = card.figure_rect;
        assert!(
            CardRect {
                x: 0,
                y: 0,
                width: w,
                height: h
            }
            .contains(r)
        );
        let side = (r.width / 4).min(r.height - 8);
        let cy = r.y + (r.height - side) / 2;
        for i in 0..3 {
            let circle = render_shape_frame(
                &ShapeStyle {
                    figure: concat_text::Figure::Circle,
                    width: 0.85,
                    height: 0.85,
                    fill: ["#50d7b0", "#67bdec", "#f0c55e"][i].into(),
                    ..ShapeStyle::default()
                },
                side,
                side,
            )
            .unwrap();
            let x = r.x + i as u32 * (r.width - side) / 2;
            over(&mut rgba, w, &circle, x, cy);
            let n = render_frame(&fonts, &style(&(i + 1).to_string(), 0.4), side, side).unwrap();
            over(&mut rgba, w, &n, x, cy);
        }
        for p in rgba.chunks_exact_mut(4) {
            for c in 0..3 {
                p[c] = ((u16::from(p[c]) * u16::from(p[3]) + 127) / 255) as u8;
            }
        }
        let pixmap =
            tiny_skia::Pixmap::from_vec(rgba, tiny_skia::IntSize::from_wh(w, h).unwrap()).unwrap();
        pixmap.save_png(format!("{out}/card-{w}x{h}.png")).unwrap();
        println!("native card {w}x{h} fits; diagram slot {r:?}");
    }
      }
