//! Original cubic-path editorial character diagnostic. Not editor integration.
#[path = "../src/elmohamdy_character_muscular.rs"]
mod character;
fn main() {
    let out = std::env::args().nth(1).expect("output directory");
    std::fs::create_dir_all(&out).unwrap();
    for (name, pose) in [
        ("relaxed", character::Pose::Relaxed),
        ("explain", character::Pose::Explain),
    ] {
        let p = character::render(pose, 960).unwrap();
        let mut bg = tiny_skia::Pixmap::new(960, 960).unwrap();
        bg.fill(tiny_skia::Color::from_rgba8(235, 243, 240, 255));
        bg.draw_pixmap(
            0,
            0,
            p.as_ref(),
            &tiny_skia::PixmapPaint::default(),
            tiny_skia::Transform::identity(),
            None,
        );
        bg.save_png(format!("{out}/{name}.png")).unwrap();
    }
}
