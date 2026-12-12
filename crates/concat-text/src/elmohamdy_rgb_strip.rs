#![allow(dead_code, unused_imports)]
//! Original bounded RGB-strip displacement. Does not reshape or reverse glyphs.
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
pub struct Strip {
    pub y: u32,
    pub height: u32,
    pub shift: i32,
}
/// Coordinates are canvas pixels. Output keeps the input extent, so the caller
/// must supply transparent margins. Opaque photographic input is unsupported.
pub fn displace(src: &Pixmap, strips: &[Strip], fringe: i32) -> Result<Pixmap, &'static str> {
    if fringe.unsigned_abs() > 16 || strips.len() > 32 {
        return Err("effect bounds");
    }
    for s in strips {
        if s.height == 0
            || s.y.checked_add(s.height).is_none_or(|v| v > src.height())
            || s.shift.unsigned_abs() > 64
        {
            return Err("strip bounds");
        }
    }
    for pair in strips.windows(2) {
        if pair[0].y + pair[0].height > pair[1].y {
            return Err("strips must be sorted and disjoint");
        }
    }
    let mut dst = Pixmap::new(src.width(), src.height()).ok_or("canvas")?;
    for y in 0..src.height() {
        let shift = strips
            .iter()
            .find(|s| y >= s.y && y < s.y + s.height)
            .map_or(0, |s| s.shift);
        for x in 0..src.width() {
            let sample = |offset: i32| {
                let sx = x as i64 - shift as i64 - offset as i64;
                if sx < 0 || sx >= src.width() as i64 {
                    [0; 4]
                } else {
                    let p = src.pixel(sx as u32, y).unwrap();
                    [p.red(), p.green(), p.blue(), p.alpha()]
                }
            };
            let r = sample(fringe);
            let g = sample(0);
            let b = sample(-fringe);
            let a = r[3].max(g[3]).max(b[3]);
            dst.pixels_mut()[(y * src.width() + x) as usize] =
                tiny_skia::PremultipliedColorU8::from_rgba(r[0], g[1], b[2], a).unwrap();
        }
    }
    Ok(dst)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn identity() {
        let mut p = Pixmap::new(40, 24).unwrap();
        round(&mut p, 10., 6., 20., 12., 2., [255, 255, 255, 200]);
        assert_eq!(displace(&p, &[], 0).unwrap().data(), p.data())
    }
    #[test]
    fn bounds() {
        let p = Pixmap::new(40, 24).unwrap();
        assert!(
            displace(
                &p,
                &[Strip {
                    y: 22,
                    height: 3,
                    shift: 1
                }],
                0
            )
            .is_err()
        );
        assert!(displace(&p, &[], 17).is_err())
    }
    #[test]
    fn extreme_offsets_rejected() {
        let p = Pixmap::new(40, 24).unwrap();
        assert!(displace(&p, &[], i32::MIN).is_err());
        assert!(
            displace(
                &p,
                &[Strip {
                    y: 0,
                    height: 2,
                    shift: i32::MIN
                }],
                0
            )
            .is_err()
        )
    }
    #[test]
    fn displacement() {
        let mut p = Pixmap::new(30, 20).unwrap();
        round(&mut p, 10., 5., 2., 2., 0., [255, 255, 255, 255]);
        let q = displace(
            &p,
            &[Strip {
                y: 0,
                height: 20,
                shift: 4,
            }],
            0,
        )
        .unwrap();
        assert_eq!(q.pixel(14, 5).unwrap().alpha(), 255);
        assert_eq!(q.pixel(10, 5).unwrap().alpha(), 0);
    }
}
