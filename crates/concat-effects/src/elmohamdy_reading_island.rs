// SPDX-License-Identifier: AGPL-3.0-or-later
//! Declared frame-indexed effect suppression, not image fading or OCR.
//! Callers must apply its gain only to an independently tested identity-at-zero
//! effect. No implicit seconds/fps conversion or timeline mutation occurs.

/// Inclusive integer-frame hold interval. Endpoints may be equal.
#[derive(Clone, Copy, Debug)]
pub struct HoldWindow {
    /// First held frame, in the caller's explicit frame-index domain.
    pub start: u32,
    /// Last held frame, inclusive.
    pub end: u32,
}

/// Effect gain: zero inside any declared hold; cubic ramp to one outside.
/// Up to 1024 windows, unordered/overlapping/duplicated permitted. All frame
/// indices must be <= 10,000,000; ramp must be in 1..=1,000,000 frames.
/// Combining windows with min may cause derivative kinks between influences;
/// do not describe a multi-window schedule as globally C1.
pub fn reading_gain(frame: u32, windows: &[HoldWindow], ramp: u32) -> Result<f64, &'static str> {
    if frame > 10_000_000 || !(1..=1_000_000).contains(&ramp) || windows.len() > 1024 {
        return Err("invalid frame/ramp/count bounds");
    }
    let mut gain = 1.0_f64;
    for window in windows {
        if window.start > window.end || window.end > 10_000_000 {
            return Err("invalid inclusive hold interval");
        }
        let distance = if frame < window.start {
            window.start - frame
        } else {
            frame.saturating_sub(window.end)
        };
        let q = f64::from(distance.min(ramp)) / f64::from(ramp);
        gain = gain.min(q * q * (3.0 - 2.0 * q));
    }
    Ok(gain)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn w(start: u32, end: u32) -> HoldWindow {
        HoldWindow { start, end }
    }
    #[test]
    fn all_eight_supplied_vectors_and_inclusive_hold() {
        for (frame, expected) in [
            (0, 1.0),
            (10, 1.0),
            (15, 0.5),
            (20, 0.0),
            (30, 0.0),
            (40, 0.0),
            (45, 0.5),
            (50, 1.0),
        ] {
            assert_eq!(reading_gain(frame, &[w(20, 40)], 10).unwrap(), expected);
        }
        for frame in 20..=40 {
            assert_eq!(reading_gain(frame, &[w(20, 40)], 10).unwrap(), 0.0);
        }
    }
    #[test]
    fn empty_schedules_hold_no_effect() {
        assert_eq!(reading_gain(20, &[], 10).unwrap(), 1.0);
    }
    #[test]
    fn overlapping_union_and_input_order_duplicates_agree() {
        for frame in 0..100 {
            assert_eq!(
                reading_gain(frame, &[w(20, 40), w(35, 60)], 10),
                reading_gain(frame, &[w(20, 60)], 10)
            );
            assert_eq!(
                reading_gain(frame, &[w(30, 35), w(3, 7), w(60, 80)], 8),
                reading_gain(frame, &[w(60, 80), w(3, 7), w(30, 35), w(30, 35)], 8)
            );
        }
    }
    #[test]
    fn each_side_is_monotonic() {
        let before: Vec<f64> = (0..=20)
            .map(|f| reading_gain(f, &[w(20, 40)], 20).unwrap())
            .collect();
        let after: Vec<f64> = (40..=60)
            .map(|f| reading_gain(f, &[w(20, 40)], 20).unwrap())
            .collect();
        assert!(before.windows(2).all(|p| p[0] >= p[1]));
        assert!(after.windows(2).all(|p| p[0] <= p[1]));
    }
    #[test]
    fn all_invalid_inputs_are_rejected_even_after_a_zero_gain_window() {
        assert!(reading_gain(10_000_001, &[], 10).is_err());
        assert!(reading_gain(0, &[], 0).is_err());
        assert!(reading_gain(0, &[], 1_000_001).is_err());
        assert!(reading_gain(0, &[w(0, 0); 1025], 10).is_err());
        assert!(reading_gain(0, &[w(0, 0), w(5, 2)], 10).is_err());
        assert!(reading_gain(0, &[w(0, 10_000_001)], 10).is_err());
    }
    #[test]
    fn four_hundred_schedules_match_an_integer_rational_oracle() {
        let mut state = 127u64;
        let mut draw = |limit: u32| {
            state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
            ((state >> 32) % u64::from(limit)) as u32
        };
        for _ in 0..400 {
            let frame = draw(300);
            let ramp = 1 + draw(49);
            let count = draw(7);
            let windows: Vec<HoldWindow> = (0..count)
                .map(|_| {
                    let start = draw(250);
                    w(start, start + draw(50))
                })
                .collect();
            let mut oracle = 1.0_f64;
            for window in &windows {
                let d = if frame < window.start {
                    window.start - frame
                } else {
                    frame.saturating_sub(window.end)
                }
                .min(ramp);
                let (d, r) = (u128::from(d), u128::from(ramp));
                oracle = oracle.min((d * d * (3 * r - 2 * d)) as f64 / (r * r * r) as f64);
            }
            let got = reading_gain(frame, &windows, ramp).unwrap();
            assert!((got - oracle).abs() <= 1e-14);
            assert!((0.0..=1.0).contains(&got));
        }
    }
}
