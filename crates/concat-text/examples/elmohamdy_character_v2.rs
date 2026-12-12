//! Native shape-layer mannequin diagnostic, no editor wiring.
use concat_text::elmohamdy_character_v2;
pub use concat_text::{Figure, Gradient, ShapeStyle, render_shape_frame};
use elmohamdy_character_v2::{Pose, parts};
fn main() {
    let dir = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "/tmp/elmohamdy-character-output".into());
    std::fs::create_dir_all(&dir).unwrap();
    for (name, pose) in [("neutral", Pose::neutral()), ("explain", Pose::explain())] {
        let n = 960;
        let mut canvas = tiny_skia::Pixmap::new(n, n).unwrap();
        canvas.fill(tiny_skia::Color::from_rgba8(234, 243, 241, 255));
        for part in parts(pose).unwrap() {
            assert!(!part.name.is_empty());
            let rendered = concat_text::render_shape(&part.style, n, n).unwrap();
            let src = tiny_skia::Pixmap::decode_png(&rendered.png).unwrap();
            let h = n as f32;
            let transform = tiny_skia::Transform::from_translate(-h / 2., -h / 2.)
                .post_rotate(part.rotation_degrees as f32)
                .post_translate(part.center.x as f32 * h, part.center.y as f32 * h);
            canvas.draw_pixmap(
                0,
                0,
                src.as_ref(),
                &tiny_skia::PixmapPaint {
                    quality: tiny_skia::FilterQuality::Bicubic,
                    ..tiny_skia::PixmapPaint::default()
                },
                transform,
                None,
            );
        }
        let path = format!("{dir}/{name}.png");
        canvas.save_png(&path).unwrap();
        println!("{path}");
    }
}
