//! Time-sampled articulated element for the native straight-alpha frame pipeline.
//! This is a schematic 2D overlay, not tracking, anatomy inference or a GUI widget.
use crate::{RenderedFrame, elmohamdy_articulated_character as rig};

/// A reusable generated element. Placement remains a native clip transform.
#[derive(Clone, Copy, Debug)]
pub struct ArticulatedElement {
    /// Authored motion preset.
    pub motion: rig::Motion,
    /// Positive playback multiplier, separate from the timeline source clock.
    pub playback_rate: f64,
    /// Nonnegative source offset in seconds.
    pub source_offset: f64,
}
impl ArticulatedElement {
    /// Render at clip-local seconds into a transparent frame-sized canvas.
    pub fn frame(&self, seconds: f64, width: u32, height: u32) -> Result<RenderedFrame, rig::Error> {
        if !seconds.is_finite() || seconds < 0. || !self.playback_rate.is_finite()
            || self.playback_rate <= 0. || !self.source_offset.is_finite() || self.source_offset < 0. {
            return Err(rig::Error::InvalidTime);
        }
        let t = seconds * self.playback_rate + self.source_offset;
        let pose = rig::sample(t, self.motion)?;
        let pix = rig::render(&pose, (width, height))?;
        // tiny-skia stores premultiplied pixels; Frame's public contract is straight.
        // Never feed premultiplied antialiased edges into the native compositor.
        let mut rgba = Vec::with_capacity(pix.data().len());
        for c in pix.pixels() {
            let c = c.demultiply();
            rgba.extend_from_slice(&[c.red(), c.green(), c.blue(), c.alpha()]);
        }
        Ok(RenderedFrame { rgba, width, height, overscan: 1., block_width: width,
            block_height: height, block_dx: 0, block_dy: 0, words: Vec::new() })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn element() -> ArticulatedElement { ArticulatedElement { motion: rig::Motion::Curl, playback_rate: 1., source_offset: 0. } }
    #[test]
    fn straight_alpha_and_time_varying_frames() {
        let a = element().frame(0., 240, 320).unwrap();
        let b = element().frame(1.5, 240, 320).unwrap();
        assert_ne!(a.rgba,b.rgba);
        assert!(a.rgba.chunks_exact(4).any(|p|p[3]==0));
        assert!(a.rgba.chunks_exact(4).any(|p|p[3]>0 && p[3]<255 && p[0]>p[3]));
        assert!(a.rgba.chunks_exact(4).filter(|p|p[3]==0).all(|p|p[..3]==[0,0,0]));
    }
    #[test]
    fn explicit_clock_mapping() {
        let mut e=element();e.playback_rate=2.;e.source_offset=0.5;
        assert_eq!(e.frame(0.5,120,160).unwrap().rgba,element().frame(1.5,120,160).unwrap().rgba);
    }
    #[test]
    fn invalid_time_and_rate_rejected() {
        assert!(element().frame(f64::NAN,120,160).is_err());
        assert!(element().frame(-1.,120,160).is_err());
        for r in [0.,-1.,f64::INFINITY] {let mut e=element();e.playback_rate=r;assert!(e.frame(0.,120,160).is_err());}
        assert!(element().frame(0.,0,160).is_err());
    }
}
