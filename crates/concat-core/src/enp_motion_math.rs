//! Elmohamdy Studio isolated integration candidate, no IO, host, policy or runtime.
//! Reimplemented from reviewed ENP2.9.1 counter/safezone design. ENP source supplied
//! by its owner Mahmoud, November24,2026. Originals and third-party notices retained.
//! These are approximate design guides, NOT current platform rules or guarantees.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ease {
    Linear,
    OutQuart,
    InOutCubic,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Digits {
    Western,
    Arabic,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Guide {
    TikTokReference,
    ReelsReference,
    ShortsReference,
    FacebookReference,
    CommonReference,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}
pub fn guide(which: Guide, width: f64, height: f64) -> Result<Rect, &'static str> {
    if !width.is_finite() || !height.is_finite() || width < 1. || height < 1. {
        return Err("invalid frame");
    }
    if (width / height - 9. / 16.).abs() > 0.002 {
        return Err("portrait reference needs9:16 frame");
    }
    let (l, t, r, b) = match which {
        Guide::TikTokReference => (60., 160., 150., 480.),
        Guide::ReelsReference => (60., 220., 150., 420.),
        Guide::ShortsReference => (50., 200., 190., 440.),
        Guide::FacebookReference => (60., 250., 150., 400.),
        Guide::CommonReference => (60., 250., 190., 480.),
    };
    Ok(Rect {
        x: l / 1080. * width,
        y: t / 1920. * height,
        w: (1080. - l - r) / 1080. * width,
        h: (1920. - t - b) / 1920. * height,
    })
}
pub fn contains(outer: Rect, inner: Rect) -> bool {
    [
        outer.x, outer.y, outer.w, outer.h, inner.x, inner.y, inner.w, inner.h,
    ]
    .iter()
    .all(|x| x.is_finite())
        && outer.w >= 0.
        && outer.h >= 0.
        && inner.w >= 0.
        && inner.h >= 0.
        && inner.x >= outer.x
        && inner.y >= outer.y
        && inner.x + inner.w <= outer.x + outer.w
        && inner.y + inner.h <= outer.y + outer.h
}
pub fn eased(p: f64, e: Ease) -> Result<f64, &'static str> {
    if !p.is_finite() {
        return Err("nonfinite progress");
    };
    let p = p.clamp(0., 1.);
    Ok(match e {
        Ease::Linear => p,
        Ease::OutQuart => 1. - (1. - p).powi(4),
        Ease::InOutCubic => {
            if p < 0.5 {
                4. * p * p * p
            } else {
                1. - (-2. * p + 2.).powi(3) / 2.
            }
        }
    })
}
#[derive(Clone, Debug)]
pub struct Counter {
    pub from: f64,
    pub to: f64,
    pub start_frame: u32,
    pub count_frames: u32,
    pub decimals: u8,
    pub digits: Digits,
    pub grouping: bool,
    pub ease: Ease,
    pub prefix: String,
    pub suffix: String,
}
impl Counter {
    pub fn validate(&self) -> Result<(), &'static str> {
        if !self.from.is_finite()
            || !self.to.is_finite()
            || self.from.abs() > 1e12
            || self.to.abs() > 1e12
            || self.count_frames < 1
            || self.decimals > 3
            || self.start_frame.checked_add(self.count_frames).is_none()
            || self.prefix.chars().count() > 32
            || self.suffix.chars().count() > 32
            || self
                .prefix
                .chars()
                .chain(self.suffix.chars())
                .any(|c| c.is_control())
        {
            return Err("invalid counter");
        };
        Ok(())
    }
    pub fn value(&self, frame: u32) -> Result<f64, &'static str> {
        self.validate()?;
        let p = f64::from(frame.saturating_sub(self.start_frame)) / f64::from(self.count_frames);
        Ok(self.from + (self.to - self.from) * eased(p, self.ease)?)
    }
    pub fn text(&self, frame: u32) -> Result<String, &'static str> {
        let v = self.value(frame)?;
        let n = format!("{:.*}", usize::from(self.decimals), v.abs());
        let mut split = n.split('.');
        let whole = split.next().unwrap_or("0");
        let fraction = split.next();
        let mut out = String::new();
        // Suppress a negative sign when the displayed rounded value is zero.
        if v < 0. && n.chars().any(|c| matches!(c, '1'..='9')) {
            out.push('-')
        };
        out.push_str(&self.prefix);
        let chars: Vec<char> = whole.chars().collect();
        for (i, c) in chars.iter().enumerate() {
            if self.grouping && i > 0 && (chars.len() - i) % 3 == 0 {
                out.push(if self.digits == Digits::Arabic {
                    '٬'
                } else {
                    ','
                })
            };
            out.push(*c)
        }
        if let Some(f) = fraction {
            out.push(if self.digits == Digits::Arabic {
                '٫'
            } else {
                '.'
            });
            out.push_str(f)
        }
        // Convert numeric portion only. Prefix/suffix are user's exact strings.
        if self.digits == Digits::Arabic {
            let prefix = self.prefix.clone();
            let neg = out.starts_with('-');
            let begin = usize::from(neg) + prefix.len();
            let numeric = out[begin..]
                .chars()
                .map(|c| {
                    if c.is_ascii_digit() {
                        char::from_u32('٠' as u32 + c as u32 - '0' as u32).unwrap()
                    } else {
                        c
                    }
                })
                .collect::<String>();
            out.truncate(begin);
            out.push_str(&numeric)
        }
        out.push_str(&self.suffix);
        Ok(out)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn c() -> Counter {
        Counter {
            from: 0.,
            to: 1250.,
            start_frame: 30,
            count_frames: 60,
            decimals: 0,
            digits: Digits::Western,
            grouping: true,
            ease: Ease::Linear,
            prefix: String::new(),
            suffix: String::new(),
        }
    }
    #[test]
    fn endpoint_hold() {
        let c = c();
        assert_eq!(c.value(0), Ok(0.));
        assert_eq!(c.value(60), Ok(625.));
        assert_eq!(c.value(90), Ok(1250.));
        assert_eq!(c.value(1000), Ok(1250.))
    }
    #[test]
    fn decimal_group() {
        let mut c = c();
        c.decimals = 2;
        assert_eq!(c.text(90).unwrap(), "1,250.00");
        c.digits = Digits::Arabic;
        assert_eq!(c.text(90).unwrap(), "١٬٢٥٠٫٠٠")
    }
    #[test]
    fn affixes_preserved() {
        let mut c = c();
        c.digits = Digits::Arabic;
        c.prefix = "USD7 ".into();
        c.suffix = " %2026".into();
        assert_eq!(c.text(90).unwrap(), "USD7 ١٬٢٥٠ %2026")
    }
    #[test]
    fn negative() {
        let mut c = c();
        c.from = -0.001;
        c.to = -1250.;
        assert_eq!(c.text(0).unwrap(), "0");
        assert_eq!(c.text(90).unwrap(), "-1,250")
    }
    #[test]
    fn descending() {
        let mut c = c();
        c.from = 100.;
        c.to = 0.;
        assert_eq!(c.value(60), Ok(50.))
    }
    #[test]
    fn invalid() {
        let mut c = c();
        c.to = f64::NAN;
        assert!(c.text(60).is_err());
        c.to = 0.;
        c.count_frames = 0;
        assert!(c.text(60).is_err());
        c.count_frames = 1;
        c.start_frame = u32::MAX;
        assert!(c.validate().is_err())
    }
    #[test]
    fn common_inside() {
        let common = guide(Guide::CommonReference, 1080., 1920.).unwrap();
        for g in [
            Guide::TikTokReference,
            Guide::ReelsReference,
            Guide::ShortsReference,
            Guide::FacebookReference,
        ] {
            assert!(contains(guide(g, 1080., 1920.).unwrap(), common))
        }
    }
    #[test]
    fn guide_scaled() {
        let a = guide(Guide::CommonReference, 1080., 1920.).unwrap();
        let b = guide(Guide::CommonReference, 540., 960.).unwrap();
        assert_eq!(a.w, b.w * 2.);
        assert!(guide(Guide::CommonReference, 1920., 1080.).is_err())
    }
    #[test]
    fn bounds() {
        assert!(!contains(
            Rect {
                x: 0.,
                y: 0.,
                w: 10.,
                h: 10.
            },
            Rect {
                x: 9.,
                y: 9.,
                w: 2.,
                h: 2.
            }
        ));
        assert!(!contains(
            Rect {
                x: 0.,
                y: 0.,
                w: f64::NAN,
                h: 10.
            },
            Rect {
                x: 0.,
                y: 0.,
                w: 1.,
                h: 1.
            }
        ))
    }
    #[test]
    fn easing_bounded() {
        for e in [Ease::Linear, Ease::OutQuart, Ease::InOutCubic] {
            let mut prev = 0.;
            for i in 0..101 {
                let v = eased(i as f64 / 100., e).unwrap();
                assert!(v >= prev && v <= 1.);
                prev = v;
            }
            assert_eq!(eased(-1., e), Ok(0.));
            assert_eq!(eased(2., e), Ok(1.));
        }
        assert!(eased(f64::NAN, Ease::Linear).is_err())
    }
}
