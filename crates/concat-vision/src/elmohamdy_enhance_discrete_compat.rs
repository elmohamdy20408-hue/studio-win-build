// SPDX-License-Identifier: AGPL-3.0-or-later
//! Compatibility for the desktop's authored integer1/2/4size selector.
//! These are the original upstream discrete rules, not aliases for the newer
//! continuous2Kscale API. Keep both contracts until the desktop migration is
//! completed and tested as a separate change.

/// Original discrete selector's longest output side. This is NOT MAX_LONG.
/// Continuous-scale callers retain their MAX_LONG/MAX_SHORT policy unchanged.
pub const LONGEST_SIDE: u32 = 4096;
/// The original discrete factors supported by the model/desktop selector.
pub const SIZES: [u32; 3] = [1, 2, 4];

/// A restored frame at1xalways fits,including an already oversized source.
/// Larger factors useu64multiplication,so arbitraryu32inputs cannot wrap.
pub fn fits(width: u32, height: u32, factor: u32) -> bool {
    factor <= 1 || u64::from(width.max(height)) * u64::from(factor) <= u64::from(LONGEST_SIDE)
}

/// Original Auto:2xif the longest side fits4096,otherwise restore at1x.
pub fn factor_for(width: u32, height: u32) -> u32 {
    if fits(width, height, 2) { 2 } else { 1 }
}

/// Original requested discrete factor.0isAuto;otherwise choose the largest
/// supported factor not above the request that fits,falling back to1x.
pub fn factor_of(asked: u32, width: u32, height: u32) -> u32 {
    if asked == 0 {
        return factor_for(width, height);
    }
    SIZES
        .iter()
        .copied()
        .filter(|&factor| factor <= asked && fits(width, height, factor))
        .max()
        .unwrap_or(1)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn discrete_boundaries_portrait_and_landscape() {
        assert_eq!(factor_for(1920, 1080), 2);
        assert_eq!(factor_for(1080, 1920), 2);
        assert_eq!(factor_for(2048, 2048), 2);
        assert_eq!(factor_for(2049, 1), 1);
        assert!(fits(1024, 1024, 4));
        assert!(!fits(1025, 1, 4));
        assert!(fits(1, 4096, 1));
        assert!(fits(8192, 8192, 1));
        assert_eq!(factor_of(4, 640, 360), 4);
        assert_eq!(factor_of(4, 1920, 1080), 2);
        assert_eq!(factor_of(4, 3840, 2160), 1);
        assert_eq!(factor_of(3, 640, 360), 2);
        assert_eq!(factor_of(0, 1920, 1080), factor_for(1920, 1080));
    }
    #[test]
    fn zero_and_extreme_inputs_preserve_original_contract_without_wrap() {
        assert!(fits(0, 0, u32::MAX));
        assert_eq!(factor_for(0, 0), 2);
        assert_eq!(factor_of(u32::MAX, 0, 0), 4);
        assert!(!fits(u32::MAX, u32::MAX, u32::MAX));
        assert_eq!(factor_of(u32::MAX, u32::MAX, u32::MAX), 1);
        assert!(fits(u32::MAX, u32::MAX, 0));
    }
}
