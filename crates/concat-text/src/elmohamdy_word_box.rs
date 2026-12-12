#![allow(dead_code, unused_imports)]
//! Whole-phrase subtitle with one highlight rectangle. No text is reshaped,
//! split, reversed or laid out here. Boxes come from the native renderer.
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

#[derive(Clone, Copy, Debug)]
pub struct BoxRect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}
/// Index is the caller-supplied native rectangle order, NOT assumed speech order.
/// The host must explicitly map timestamp cues to an inspected box index.
pub fn highlight(
    src: &Pixmap,
    boxes: &[BoxRect],
    active: Option<usize>,
    padding: u32,
) -> Result<Pixmap, &'static str> {
    if padding > 24 {
        return Err("padding");
    }
    if active.is_some_and(|i| i >= boxes.len()) {
        return Err("active index");
    }
    for b in boxes {
        if b.width == 0
            || b.height == 0
            || b.x < 0
            || b.y < 0
            || b.x as u64 + b.width as u64 > src.width() as u64
            || b.y as u64 + b.height as u64 > src.height() as u64
        {
            return Err("box bounds");
        }
    }
    let mut out = Pixmap::new(src.width(), src.height()).ok_or("canvas")?;
    if let Some(i) = active {
        let b = boxes[i];
        let p = padding as i32;
        if b.x < p
            || b.y < p
            || b.x as u64 + b.width as u64 + padding as u64 > src.width() as u64
            || b.y as u64 + b.height as u64 + padding as u64 > src.height() as u64
        {
            return Err("insufficient padding margin");
        }
        round(
            &mut out,
            (b.x - p) as f32,
            (b.y - p) as f32,
            (b.width + padding * 2) as f32,
            (b.height + padding * 2) as f32,
            10.,
            [130, 240, 195, 255],
        );
    }
    let mut ink = src.clone();
    if let Some(i) = active {
        let b = boxes[i];
        for y in b.y as u32..b.y as u32 + b.height {
            for x in b.x as u32..b.x as u32 + b.width {
                let p = &mut ink.pixels_mut()[(y * src.width() + x) as usize];
                let a = p.alpha();
                *p = tiny_skia::PremultipliedColorU8::from_rgba(
                    (15u16 * a as u16 / 255) as u8,
                    (30u16 * a as u16 / 255) as u8,
                    (34u16 * a as u16 / 255) as u8,
                    a,
                )
                .unwrap();
            }
        }
    }
    over(&mut out, &ink, 0, 0);
    Ok(out)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn no_active_identity() {
        let p = Pixmap::new(80, 40).unwrap();
        assert_eq!(highlight(&p, &[], None, 6).unwrap().data(), p.data())
    }
    #[test]
    fn invalid() {
        let p = Pixmap::new(80, 40).unwrap();
        assert!(highlight(&p, &[], Some(0), 6).is_err());
        assert!(
            highlight(
                &p,
                &[BoxRect {
                    x: -1,
                    y: 0,
                    width: 5,
                    height: 5
                }],
                None,
                0
            )
            .is_err()
        )
    }
    #[test]
    fn plate() {
        let p = Pixmap::new(80, 40).unwrap();
        let q = highlight(
            &p,
            &[BoxRect {
                x: 20,
                y: 10,
                width: 30,
                height: 15,
            }],
            Some(0),
            4,
        )
        .unwrap();
        assert_eq!(q.pixel(25, 15).unwrap().alpha(), 255);
        assert_eq!(q.pixel(0, 0).unwrap().alpha(), 0);
    }
}
