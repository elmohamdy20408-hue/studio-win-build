#![allow(dead_code, unused_imports)]
//! Original neon mask treatment. Kashida is explicit text input, never inserted
//! automatically. Shape the full authored Arabic string before calling this.
use tiny_skia::{FillRule, Paint, PathBuilder, Pixmap, PixmapPaint, Stroke, Transform};
fn paint(c: [u8; 4]) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color_rgba8(c[0], c[1], c[2], c[3]);
    p.anti_alias = true;
    p
}
fn round(p: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, r: f32, c: [u8; 4]) {
    if w <= 0. || h <= 0. {
        return;
    }
    let r = r.min(w / 2.).min(h / 2.).max(0.);
    let mut b = PathBuilder::new();
    b.move_to(x + r, y);
    b.line_to(x + w - r, y);
    b.quad_to(x + w, y, x + w, y + r);
    b.line_to(x + w, y + h - r);
    b.quad_to(x + w, y + h, x + w - r, y + h);
    b.line_to(x + r, y + h);
    b.quad_to(x, y + h, x, y + h - r);
    b.line_to(x, y + r);
    b.quad_to(x, y, x + r, y);
    b.close();
    p.fill_path(
        &b.finish().unwrap(),
        &paint(c),
        FillRule::Winding,
        Transform::identity(),
        None,
    );
}
fn over(p: &mut Pixmap, s: &Pixmap, x: i32, y: i32) {
    p.draw_pixmap(
        x,
        y,
        s.as_ref(),
        &PixmapPaint::default(),
        Transform::identity(),
        None,
    );
}
fn tint(s: &Pixmap, c: [u8; 3]) -> Pixmap {
    let mut p = s.clone();
    for px in p.pixels_mut() {
        let a = px.alpha();
        *px = tiny_skia::PremultipliedColorU8::from_rgba(
            (c[0] as u16 * a as u16 / 255) as u8,
            (c[1] as u16 * a as u16 / 255) as u8,
            (c[2] as u16 * a as u16 / 255) as u8,
            a,
        )
        .unwrap();
    }
    p
}

/// Underline in canvas pixel coordinates, checked before drawing.
#[derive(Clone, Copy)]
pub struct Underline {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}
pub fn neon(
    src: &Pixmap,
    color: [u8; 3],
    radius: u32,
    bar: Option<Underline>,
) -> Result<Pixmap, &'static str> {
    if radius > 12 {
        return Err("glow radius");
    }
    if let Some(b) = bar {
        if b.width == 0
            || b.height == 0
            || b.x.checked_add(b.width).is_none_or(|n| n > src.width())
            || b.y.checked_add(b.height).is_none_or(|n| n > src.height())
        {
            return Err("underline bounds");
        }
    }
    let mut dst = Pixmap::new(src.width(), src.height()).ok_or("canvas")?;
    let mut mask = src.clone();
    if let Some(b) = bar {
        round(
            &mut mask,
            b.x as f32,
            b.y as f32,
            b.width as f32,
            b.height as f32,
            b.height as f32 / 2.,
            [255, 255, 255, 255],
        );
    }
    let w = src.width() as i32;
    let h = src.height() as i32;
    let r = radius as i32;
    // Compact separable triangular blur of alpha. Zero padding is explicit.
    let mut pass = vec![0f32; (w * h) as usize];
    let den = ((r + 1) * (r + 1)) as f32;
    for y in 0..h {
        for x in 0..w {
            let mut a = 0.;
            for k in -r..=r {
                if x + k >= 0 && x + k < w {
                    a += mask.pixel((x + k) as u32, y as u32).unwrap().alpha() as f32
                        * (r + 1 - k.abs()) as f32;
                }
            }
            pass[(y * w + x) as usize] = a / den;
        }
    }
    for y in 0..h {
        for x in 0..w {
            let mut a = 0.;
            for k in -r..=r {
                if y + k >= 0 && y + k < h {
                    a += pass[((y + k) * w + x) as usize] * (r + 1 - k.abs()) as f32;
                }
            }
            let a = (a / den * 0.85).min(255.) as u8;
            dst.pixels_mut()[(y * w + x) as usize] = tiny_skia::PremultipliedColorU8::from_rgba(
                (color[0] as u16 * a as u16 / 255) as u8,
                (color[1] as u16 * a as u16 / 255) as u8,
                (color[2] as u16 * a as u16 / 255) as u8,
                a,
            )
            .unwrap();
        }
    }
    let core = tint(&mask, color);
    over(&mut dst, &core, 0, 0);
    let mut white = mask;
    for p in white.pixels_mut() {
        let a = (p.alpha() as f32 * 0.65) as u8;
        *p = tiny_skia::PremultipliedColorU8::from_rgba(a, a, a, a).unwrap();
    }
    over(&mut dst, &white, 0, 0);
    Ok(dst)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reject_bar() {
        let p = Pixmap::new(40, 20).unwrap();
        assert!(
            neon(
                &p,
                [0, 255, 200],
                5,
                Some(Underline {
                    x: 39,
                    y: 1,
                    width: 5,
                    height: 2
                })
            )
            .is_err()
        )
    }
    #[test]
    fn reject_glow() {
        assert!(neon(&Pixmap::new(10, 10).unwrap(), [0, 255, 0], 13, None).is_err())
    }
    #[test]
    fn glow_expands() {
        let mut p = Pixmap::new(40, 30).unwrap();
        round(&mut p, 18., 13., 4., 4., 0., [255, 255, 255, 255]);
        let q = neon(&p, [0, 220, 200], 5, None).unwrap();
        assert!(q.pixel(16, 15).unwrap().alpha() > 0);
        assert_eq!(q.pixel(0, 0).unwrap().alpha(), 0);
    }
}
