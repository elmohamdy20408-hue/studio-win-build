#![allow(dead_code, unused_imports)]
//! Original portrait media-card composition. Caller supplies a decoded frame
//! and a pre-rendered count/title mask. No capture, asset or video decoder.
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

/// Fixed 960x1200 diagnostic composition, with caller media fitted by cover.
/// Title should be a 600x220 transparent white mask. No auto-fitting.
pub fn compose(media: &Pixmap, title: &Pixmap) -> Result<Pixmap, &'static str> {
    if title.width() != 600 || title.height() != 220 {
        return Err("title must be 600x220");
    }
    if media.width() > 8192 || media.height() > 8192 {
        return Err("media size");
    }
    let mut out = Pixmap::new(960, 1200).ok_or("canvas")?;
    for y in 0..1200u32 {
        for x in 0..960u32 {
            let d = ((x as f32 - 480.) / 680.).powi(2) + ((y as f32 - 570.) / 830.).powi(2);
            let v = (76. - d * 35.).clamp(24., 76.) as u8;
            out.pixels_mut()[(y * 960 + x) as usize] =
                tiny_skia::PremultipliedColorU8::from_rgba(v, v + 3, v + 9, 255).unwrap();
        }
    }
    for side in [false, true] {
        let mut b = PathBuilder::new();
        let x = if side { 1010. } else { -50. };
        let z = if side { 760. } else { 200. };
        b.move_to(x, 50.);
        b.cubic_to(z, 150., z, 350., x, 490.);
        b.cubic_to(z, 640., z, 850., x, 1120.);
        let path = b.finish().unwrap();
        out.stroke_path(
            &path,
            &paint([135, 161, 163, 100]),
            &Stroke {
                width: 2.,
                ..Stroke::default()
            },
            Transform::identity(),
            None,
        );
        for y in [150., 820.] {
            let c = PathBuilder::from_circle(if side { 860. } else { 100. }, y, 8.).unwrap();
            out.fill_path(
                &c,
                &paint([159, 192, 189, 160]),
                FillRule::Winding,
                Transform::identity(),
                None,
            );
        }
    }
    // Layered analytic soft shadow, not a physical-light model.
    for k in (0..28).rev() {
        let f = k as f32;
        round(
            &mut out,
            180. - f,
            290. - f * 0.4,
            600. + f * 2.,
            750. + f * 1.7,
            34. + f,
            [0, 0, 0, 4],
        );
    }
    let mut slot = Pixmap::new(600, 750).unwrap();
    let scale = (600. / media.width() as f32).max(750. / media.height() as f32);
    let tx = (600. - media.width() as f32 * scale) / 2.;
    let ty = (750. - media.height() as f32 * scale) / 2.;
    slot.draw_pixmap(
        0,
        0,
        media.as_ref(),
        &PixmapPaint {
            quality: tiny_skia::FilterQuality::Bicubic,
            ..PixmapPaint::default()
        },
        Transform::from_scale(scale, scale).post_translate(tx, ty),
        None,
    );
    let mut m = Pixmap::new(600, 750).unwrap();
    round(&mut m, 0., 0., 600., 750., 32., [255, 255, 255, 255]);
    let mut fullmask = Pixmap::new(960, 1200).unwrap();
    over(&mut fullmask, &m, 180, 270);
    let mask = tiny_skia::Mask::from_pixmap(fullmask.as_ref(), tiny_skia::MaskType::Alpha);
    out.draw_pixmap(
        180,
        270,
        slot.as_ref(),
        &PixmapPaint::default(),
        Transform::identity(),
        Some(&mask),
    );
    let dark = tint(title, [18, 25, 33]);
    for n in (1..=14).rev() {
        over(&mut out, &dark, 180 + n, 70 + n);
    }
    over(&mut out, title, 180, 70);
    Ok(out)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn title_extent() {
        assert!(compose(&Pixmap::new(20, 20).unwrap(), &Pixmap::new(20, 20).unwrap()).is_err())
    }
    #[test]
    fn output() {
        let q = compose(
            &Pixmap::new(40, 40).unwrap(),
            &Pixmap::new(600, 220).unwrap(),
        )
        .unwrap();
        assert_eq!((q.width(), q.height()), (960, 1200));
        assert!(q.pixels().iter().all(|p| p.alpha() == 255))
    }
}
