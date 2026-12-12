//! Original radial intertitle scene, with a native whole-phrase cue over it.
//! Inspired by semantic cutaways, not a recreation of reference assets, timing,
//! colors or easing. No logos, flash train, footage decoder or editor command.
use crate::elmohamdy_phrase::Keyword;
use crate::elmohamdy_staged_callouts::{Layout, PreparedStack, Schedule};
use crate::{Fonts, TitleStyle};
use tiny_skia::{FillRule, Paint, PathBuilder, Pixmap, PixmapPaint, Transform};

/// Opaque original burst background. Colors are literal RGBA8 values.
#[derive(Clone, Copy, Debug)]
pub struct Background {
    /// Frame side in pixels, 96..=2048.
    pub width: u32,
    /// Frame side in pixels, 96..=2048.
    pub height: u32,
    /// Number of triangular rays,6..=24.
    pub rays: u32,
    /// Opaque edge color. Alpha must255.
    pub edge: [u8; 4],
    /// Opaque center color. Alpha must255.
    pub center: [u8; 4],
    /// Translucent/opaque ray color, alpha0..=128 to limit ray contrast.
    pub ray: [u8; 4],
}
/// Invalid dimensions/colors/count, or native callout validation failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    Background,
    Schedule,
    Callout,
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "radial intertitle: {self:?}")
    }
}
impl std::error::Error for Error {}
/// Native prepared background and phrase. Pixels use premultiplied RGBA.
/// Selected-field/output caps only: font/color strings and caller allocations
/// are not generally bounded. Preparation inherits native overscan allocation.
pub struct PreparedIntertitle {
    background: Pixmap,
    phrase: PreparedStack,
    start: u64,
    end: u64,
}
impl PreparedIntertitle {
    /// One scheduled whole phrase, centered in an explicit middle-third slot.
    /// The caller authors text/style and chooses timings. This does not measure
    /// readability, speech timing, attention, safe areas or aesthetic quality.
    pub fn new(
        fonts: &Fonts,
        style: &TitleStyle,
        keywords: &[Keyword],
        schedule: Schedule,
        bg: Background,
    ) -> Result<Self, Error> {
        if !(96..=2048).contains(&bg.width)
            || !(96..=2048).contains(&bg.height)
            || u64::from(bg.width) * u64::from(bg.height) > 4_000_000
            || !(6..=24).contains(&bg.rays)
            || bg.edge[3] != 255
            || bg.center[3] != 255
            || bg.ray[3] > 128
        {
            return Err(Error::Background);
        }
        if schedule.bounds().len() != 1 {
            return Err(Error::Schedule);
        }
        if keywords.len() > 256 {
            return Err(Error::Callout);
        }
        let b = schedule.bounds()[0];
        let phrase = PreparedStack::new(
            fonts,
            &[(style.clone(), keywords.to_vec())],
            schedule,
            Layout {
                width: bg.width,
                height: bg.height,
                left: bg.width / 12,
                top: bg.height / 3,
                row_width: bg.width - bg.width / 6,
                row_height: bg.height / 3,
                gap: 0,
                slide: bg.height / 50,
            },
        )
        .map_err(|_| Error::Callout)?;
        let mut background = Pixmap::new(bg.width, bg.height).ok_or(Error::Background)?;
        // Integer radial squared-distance blend. This is an original graphic
        // gradient, not a physical illumination or color-management model.
        let w = i64::from(bg.width);
        let h = i64::from(bg.height);
        let max = w * w + h * h;
        for y in 0..bg.height {
            for x in 0..bg.width {
                let dx = 2 * i64::from(x) + 1 - w;
                let dy = 2 * i64::from(y) + 1 - h;
                let distance = (dx * dx + dy * dy).min(max);
                let mut rgb = [0u8; 3];
                for (c, v) in rgb.iter_mut().enumerate() {
                    *v = ((i64::from(bg.center[c]) * (max - distance)
                        + i64::from(bg.edge[c]) * distance)
                        / max) as u8;
                }
                background.pixels_mut()
                    [(u64::from(y) * u64::from(bg.width) + u64::from(x)) as usize] =
                    tiny_skia::PremultipliedColorU8::from_rgba(rgb[0], rgb[1], rgb[2], 255)
                        .ok_or(Error::Background)?;
            }
        }
        let cx = bg.width as f32 / 2.0;
        let cy = bg.height as f32 / 2.0;
        // Oversized triangle tips deliberately reach beyond every frame corner;
        // the native rasterizer clips the background, never the phrase's ink.
        let radius = (bg.width.max(bg.height) * 2) as f32;
        let mut paint = Paint::default();
        paint.set_color_rgba8(bg.ray[0], bg.ray[1], bg.ray[2], bg.ray[3]);
        paint.anti_alias = true;
        for i in 0..bg.rays {
            let angle = std::f32::consts::TAU * i as f32 / bg.rays as f32;
            let half = std::f32::consts::PI / (bg.rays as f32 * 4.0);
            let mut p = PathBuilder::new();
            p.move_to(cx, cy);
            p.line_to(
                cx + radius * (angle - half).cos(),
                cy + radius * (angle - half).sin(),
            );
            p.line_to(
                cx + radius * (angle + half).cos(),
                cy + radius * (angle + half).sin(),
            );
            p.close();
            background.fill_path(
                &p.finish().ok_or(Error::Background)?,
                &paint,
                FillRule::Winding,
                Transform::identity(),
                None,
            );
        }
        Ok(Self {
            background,
            phrase,
            start: b.start,
            end: b.end,
        })
    }
    /// None outside the half-open scene interval. Background stays unchanged;
    /// only the prepared phrase's declared entry/exit controls may move/fade.
    pub fn render(&self, tick: u64) -> Option<Pixmap> {
        if tick < self.start || tick >= self.end {
            return None;
        }
        let mut frame = self.background.clone();
        let words = self.phrase.render(tick);
        frame.draw_pixmap(
            0,
            0,
            words.as_ref(),
            &PixmapPaint::default(),
            Transform::identity(),
            None,
        );
        Some(frame)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn style() -> TitleStyle {
        TitleStyle {
            content: "فكرة واحدة بوضوح".into(),
            font_family: "Noto Sans Arabic UI".into(),
            font_size: 0.17,
            font_weight: 700.0,
            italic: false,
            underline: false,
            strikethrough: false,
            color: "#ffffff".into(),
            align: crate::Align::Center,
            stroke_width: 0.0,
            stroke_color: "#000000".into(),
            shadow: false,
            background: String::new(),
            background_radius: 0.0,
            background_padding_x: 0.0,
            background_padding_y: 0.0,
            line_height: 1.2,
            tracking: 0.0,
            max_width: 0.85,
            max_height: 0.0,
            runs: vec![],
        }
    }
    fn bg() -> Background {
        Background {
            width: 360,
            height: 640,
            rays: 12,
            edge: [12, 26, 43, 255],
            center: [26, 70, 81, 255],
            ray: [0, 0, 0, 50],
        }
    }
    fn schedule() -> Schedule {
        Schedule::new(10, 0, 1, 6, 20, 6).unwrap()
    }
    #[test]
    fn original_native_scene_boundaries_hold_and_alpha() {
        let p =
            PreparedIntertitle::new(&Fonts::with_system(false), &style(), &[], schedule(), bg())
                .unwrap();
        assert!(p.render(9).is_none());
        assert!(p.render(42).is_none());
        assert!(p.render(u64::MAX).is_none());
        let held = p.render(16).unwrap();
        for t in 16..36 {
            assert_eq!(p.render(t).unwrap().data(), held.data());
        }
        assert_ne!(p.render(10).unwrap().data(), held.data());
        assert_ne!(p.render(40).unwrap().data(), held.data());
        for t in 10..42 {
            let f = p.render(t).unwrap();
            assert!(f.pixels().iter().all(|p| p.alpha() == 255));
        }
    }
    #[test]
    fn all_invalid_preflight_and_multicue() {
        let f = Fonts::with_system(false);
        for b in [
            Background {
                width: u32::MAX,
                ..bg()
            },
            Background { height: 0, ..bg() },
            Background {
                width: 2048,
                height: 2048,
                ..bg()
            },
            Background { rays: 5, ..bg() },
            Background { rays: 25, ..bg() },
            Background {
                edge: [0, 0, 0, 254],
                ..bg()
            },
            Background {
                center: [0, 0, 0, 0],
                ..bg()
            },
            Background {
                ray: [0, 0, 0, 129],
                ..bg()
            },
        ] {
            assert!(matches!(
                PreparedIntertitle::new(&f, &style(), &[], schedule(), b),
                Err(Error::Background)
            ));
        }
        assert!(matches!(
            PreparedIntertitle::new(
                &f,
                &style(),
                &[],
                Schedule::new(0, 1, 2, 1, 1, 1).unwrap(),
                bg()
            ),
            Err(Error::Schedule)
        ));
    }
    #[test]
    fn every_gradient_pixel_matches_integer_oracle_and_wide_frame() {
        let f = Fonts::with_system(false);
        let mut st = style();
        st.content = "فكرة".into();
        st.font_size = 0.4;
        for (width, height) in [(96, 96), (192, 96), (96, 192)] {
            let b = Background {
                width,
                height,
                ray: [0, 0, 0, 0],
                edge: [0, 20, 40, 255],
                center: [100, 120, 140, 255],
                ..bg()
            };
            let p = PreparedIntertitle::new(&f, &st, &[], schedule(), b).unwrap();
            let frame = p.render(10).unwrap();
            for y in 0..height {
                for x in 0..width {
                    let dx = (2 * x + 1) as i64 - width as i64;
                    let dy = (2 * y + 1) as i64 - height as i64;
                    let total = width as i64 * width as i64 + height as i64 * height as i64;
                    let distance = dx * dx + dy * dy;
                    let value = ((100 * (total - distance)) / total) as u8;
                    let px = frame.pixel(x, y).unwrap();
                    assert_eq!(
                        [px.red(), px.green(), px.blue(), px.alpha()],
                        [value, value + 20, value + 40, 255]
                    );
                }
            }
        }
    }
    #[test]
    fn exact_gradient_center_corner_when_rays_transparent() {
        let b = Background {
            width: 96,
            height: 96,
            ray: [0, 0, 0, 0],
            edge: [0, 0, 0, 255],
            center: [100, 100, 100, 255],
            ..bg()
        };
        let mut s = style();
        s.font_size = 0.4;
        s.content = "فكرة".into();
        let p =
            PreparedIntertitle::new(&Fonts::with_system(false), &s, &[], schedule(), b).unwrap();
        let f = p.render(10).unwrap();
        let c = f.pixel(48, 48).unwrap();
        let edge = f.pixel(0, 0).unwrap();
        assert_eq!(c.red(), 99);
        assert_eq!(edge.red(), 2);
        assert_eq!(c.alpha(), 255);
    }
}
