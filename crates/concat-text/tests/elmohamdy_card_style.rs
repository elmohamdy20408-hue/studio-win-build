//! Card v1.1 unsafe-style regression, using the public native card API.
use concat_text::elmohamdy_card::PreparedCard;
use concat_text::{Fonts, TitleStyle};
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
    }
}
#[test]
fn rejects_unsafe_style_and_blank_content() {
    let f = Fonts::bundled();
    let good = style("نص واضح", 0.2);
    for k in 0..7 {
        let mut bad = good.clone();
        match k {
            0 => bad.font_size = f64::NAN,
            1 => bad.font_weight = f64::INFINITY,
            2 => bad.line_height = 0.,
            3 => bad.tracking = f64::NAN,
            4 => bad.stroke_width = -0.1,
            5 => bad.shadow = true,
            _ => bad.background = "#ffffff".into(),
        };
        assert!(PreparedCard::new(&f, &style("عنوان", 0.32), &bad, 360, 560, 20).is_err());
    }
    assert!(PreparedCard::new(&f, &style("عنوان", 0.32), &style("", 0.2), 360, 560, 20).is_err());
}
