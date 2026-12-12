//! Original native coaching card preparation. Layout is explicit, never a
//! claim that the card avoids a presenter or protects anatomy automatically.
use crate::{Fonts, RenderedFrame, ShapeStyle, TitleStyle, render_frame, render_shape_frame};

/// Rectangle in local card pixels, with overflow-safe containment checks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CardRect {
    /// Left edge.
    pub x: u32,
    /// Top edge.
    pub y: u32,
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
}
impl CardRect {
    /// Whether the entire other rectangle lies inside this one.
    pub fn contains(self, other: Self) -> bool {
        other.x >= self.x
            && other.y >= self.y
            && other.x as u64 + other.width as u64 <= self.x as u64 + self.width as u64
            && other.y as u64 + other.height as u64 <= self.y as u64 + self.height as u64
    }
}
/// Invalid layout, styling, overflowing ink or native rendering failure.
#[derive(Debug)]
pub enum CardError {
    /// Dimensions or padding are outside supported bounds.
    Size,
    /// Style is nonfinite, unreadably small or unsupported.
    Style,
    /// A named text slot has empty or out-of-bounds ink.
    TextOverflow(&'static str),
    /// The existing native renderer refused the request.
    Native(crate::Error),
}
impl std::fmt::Display for CardError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Native(e) => write!(f, "native card: {e}"),
            Self::TextOverflow(slot) => write!(f, "text overflows {slot} slot"),
            other => write!(f, "card preparation: {other:?}"),
        }
    }
}
impl std::error::Error for CardError {}

/// Separate native layers, not a flattened slide. The host places each local
/// canvas at its corresponding rect's top-left in the card coordinate system.
pub struct PreparedCard {
    /// Full card plate, placed at the card origin.
    pub plate: RenderedFrame,
    /// Local header pixels.
    pub header: RenderedFrame,
    /// Local body pixels.
    pub body: RenderedFrame,
    /// Header placement in card coordinates.
    pub header_rect: CardRect,
    /// Body placement in card coordinates.
    pub body_rect: CardRect,
    /// Reserved, non-overlapping space for an original diagram or character.
    /// This module does not invent a medical/anatomical illustration.
    pub figure_rect: CardRect,
}

fn text(
    fonts: &Fonts,
    base: &TitleStyle,
    rect: CardRect,
    label: &'static str,
) -> Result<RenderedFrame, CardError> {
    if !base.font_size.is_finite()
        || base.font_size * (rect.height as f64) < 16.0
        || base.font_size > 0.6
        || !base.font_weight.is_finite()
        || !(100.0..=900.0).contains(&base.font_weight)
        || !base.stroke_width.is_finite()
        || !(0.0..=0.05).contains(&base.stroke_width)
        || !base.line_height.is_finite()
        || !(0.8..=3.0).contains(&base.line_height)
        || !base.tracking.is_finite()
        || base.tracking.abs() > 0.2
        || !base.runs.is_empty()
        || base.shadow
        || !base.background.is_empty()
    {
        return Err(CardError::Style);
    }
    let mut style = base.clone();
    style.max_width = 1.0;
    style.max_height = 0.0;
    let frame = render_frame(fonts, &style, rect.width, rect.height).map_err(CardError::Native)?;
    // Reject overscan or ink within two pixels of any boundary. Never crop or
    // silently shrink text below the caller's chosen readable size.
    if frame.width != rect.width || frame.height != rect.height {
        return Err(CardError::TextOverflow(label));
    }
    let mut has_ink = false;
    for (i, p) in frame.rgba.chunks_exact(4).enumerate() {
        if p[3] == 0 {
            continue;
        }
        has_ink = true;
        let x = i as u32 % frame.width;
        let y = i as u32 / frame.width;
        if x < 2 || y < 2 || x + 2 >= frame.width || y + 2 >= frame.height {
            return Err(CardError::TextOverflow(label));
        }
    }
    if !has_ink {
        return Err(CardError::TextOverflow(label));
    }
    Ok(frame)
}

impl PreparedCard {
    /// A vertical information card with three fixed slots. Sizes are source
    /// pixels. Hosts must also check final on-screen size and safe placement.
    /// Text style em sizes are fractions of each local slot's height, as in
    /// concat-text. Padding must be >=8px; no auto placement or auto fit.
    pub fn new(
        fonts: &Fonts,
        header: &TitleStyle,
        body: &TitleStyle,
        width: u32,
        height: u32,
        padding: u32,
    ) -> Result<Self, CardError> {
        if width < 160
            || height < 240
            || width > 4096
            || height > 4096
            || padding < 8
            || padding > width / 5
            || padding > height / 8
        {
            return Err(CardError::Size);
        }
        let inner_w = width - 2 * padding;
        let inner_h = height - 4 * padding;
        let header_h = inner_h / 5;
        let body_h = inner_h * 2 / 5;
        let figure_h = inner_h - header_h - body_h;
        let header_rect = CardRect {
            x: padding,
            y: padding,
            width: inner_w,
            height: header_h,
        };
        let body_rect = CardRect {
            x: padding,
            y: 2 * padding + header_h,
            width: inner_w,
            height: body_h,
        };
        let figure_rect = CardRect {
            x: padding,
            y: 3 * padding + header_h + body_h,
            width: inner_w,
            height: figure_h,
        };
        let plate = render_shape_frame(
            &ShapeStyle {
                width: width as f64 / height as f64,
                height: 1.0,
                corner_radius: 0.08,
                fill: "#142338".into(),
                ..ShapeStyle::default()
            },
            width,
            height,
        )
        .map_err(CardError::Native)?;
        Ok(Self {
            plate,
            header: text(fonts, header, header_rect, "header")?,
            body: text(fonts, body, body_rect, "body")?,
            header_rect,
            body_rect,
            figure_rect,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
            align: crate::Align::Center,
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
    fn native_arabic_card_slots_fit_and_never_overlap() {
        let f = Fonts::bundled();
        for (w, h, p) in [(360, 560, 20), (720, 1120, 40), (480, 640, 24)] {
            let card = PreparedCard::new(
                &f,
                &style("تحكم أفضل", 0.32),
                &style("خفف السرعة\nوحافظ على الثبات", 0.18),
                w,
                h,
                p,
            )
            .unwrap();
            let all = CardRect {
                x: 0,
                y: 0,
                width: w,
                height: h,
            };
            for r in [card.header_rect, card.body_rect, card.figure_rect] {
                assert!(all.contains(r));
            }
            assert!(card.header_rect.y + card.header_rect.height < card.body_rect.y);
            assert!(card.body_rect.y + card.body_rect.height < card.figure_rect.y);
            assert_eq!(card.plate.width, w);
            assert_eq!(card.header.width, card.header_rect.width);
            assert_eq!(card.body.height, card.body_rect.height);
        }
    }
    #[test]
    fn rejects_overflow_tiny_text_and_unsafe_sizes() {
        let f = Fonts::bundled();
        assert!(
            PreparedCard::new(&f, &style("عنوان", 0.32), &style("نص", 0.01), 360, 560, 20).is_err()
        );
        assert!(
            PreparedCard::new(
                &f,
                &style(&"لا ".repeat(100), 0.5),
                &style("نص", 0.2),
                360,
                560,
                20
            )
            .is_err()
        );
        assert!(
            PreparedCard::new(&f, &style("عنوان", 0.32), &style("نص", 0.2), 100, 100, 2).is_err()
        );
    }
              }
