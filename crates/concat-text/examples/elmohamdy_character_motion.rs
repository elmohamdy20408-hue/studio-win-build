//! Tick-addressable native character frames. Output is own diagnostic art.
use concat_text::elmohamdy_character_motion::MotionClock;
fn main() {
    let out = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "/tmp/character-motion-output".into());
    std::fs::create_dir_all(&out).unwrap();
    let clock = MotionClock::new(30).unwrap();
    for tick in [0, 15, 30, 45, 60, 90, 120, 150, 180, 210, 239, 240] {
        let sample = clock.sample(tick).unwrap();
        let n = 480u32;
        let mut canvas = tiny_skia::Pixmap::new(n, n).unwrap();
        canvas.fill(tiny_skia::Color::from_rgba8(234, 243, 241, 255));
        for part in &sample.parts {
            let rendered = concat_text::render_shape(&part.style, n, n).unwrap();
            let image = tiny_skia::Pixmap::decode_png(&rendered.png).unwrap();
            let half = n as f32 / 2.0;
            let transform = tiny_skia::Transform::from_translate(-half, -half)
                .post_rotate(part.rotation_degrees as f32)
                .post_translate(
                    part.center.x as f32 * n as f32,
                    part.center.y as f32 * n as f32,
                );
            canvas.draw_pixmap(
                0,
                0,
                image.as_ref(),
                &tiny_skia::PixmapPaint {
                    quality: tiny_skia::FilterQuality::Bicubic,
                    ..Default::default()
                },
                transform,
                None,
            );
        }
        canvas.save_png(format!("{out}/{tick:04}.png")).unwrap();
        println!(
            "tick {tick}, parts {}, explain {:.4}, eyes {:.4}, breath {:.5}, sway {:.5}",
            sample.parts.len(),
            sample.explain_weight,
            sample.eye_open,
            sample.breath_scale,
            sample.sway
        );
    }
}
