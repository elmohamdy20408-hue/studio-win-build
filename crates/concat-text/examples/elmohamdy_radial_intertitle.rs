//! Original radial intertitle PNG probe. No external assets or footage.
use concat_text::elmohamdy_radial_intertitle::{Background, PreparedIntertitle};
use concat_text::elmohamdy_staged_callouts::Schedule;
use concat_text::{Align, Fonts, TitleStyle};
fn style(text: &str, color: &str) -> TitleStyle {
    TitleStyle {
        content: text.into(),
        font_family: "Noto Sans Arabic UI".into(),
        font_size: 0.17,
        font_weight: 700.0,
        italic: false,
        underline: false,
        strikethrough: false,
        color: color.into(),
        align: Align::Center,
        stroke_width: 0.0,
        stroke_color: "#000000".into(),
        shadow: false,
        background: String::new(),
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
    let b = Background {
        width: 360,
        height: 640,
        rays: 12,
        edge: [12, 26, 43, 255],
        center: [26, 70, 81, 255],
        ray: [0, 0, 0, 50],
    };
    let p = PreparedIntertitle::new(
        &Fonts::bundled(),
        &style("فكرة واحدة بوضوح", "#ffffff"),
        &[],
        Schedule::new(10, 0, 1, 6, 20, 6)?,
        b,
    )?;
    for t in [10, 13, 16, 25, 36, 39, 41] {
        p.render(t)
            .ok_or("visible frame expected")?
            .save_png(format!("{out}/frame-{t:03}.png"))?;
    }
    println!("7 native original intertitle PNG probes, not full-motion/export/GUI qualification");
    Ok(())
}
