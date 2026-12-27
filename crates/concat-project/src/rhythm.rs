//! Rhythm, as a reference clip has it and as a cut film has it: how many
//! words are said a second and how many cuts land a second, and how far one
//! is from the other.
//!
//! The person asked for a reference clip's rhythm to be measured and the
//! result compared against it within twenty percent. This module owns the
//! arithmetic of that comparison - the measuring itself is done by the
//! transcriber, for words, and by the picture sampler, for cuts.

/// How far a produced film may be from its reference and still count as
/// following it.
pub const TOLERANCE: f64 = 0.20;

/// A film's rhythm: what it says, and how often it cuts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rhythm {
    /// Words said a second of the film.
    pub words_per_second: f64,
    /// Cuts a second of the film.
    pub cuts_per_second: f64,
}

/// How far a produced film sits from its reference, on each of the two
/// measures, as fractions of the reference: 0.1 is ten percent off.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Comparison {
    /// The words a second, as a fraction of the reference's.
    pub words: f64,
    /// The cuts a second, as a fraction of the reference's.
    pub cuts: f64,
}

impl Comparison {
    /// Whether both measures are inside [`TOLERANCE`].
    pub fn within_tolerance(&self) -> bool {
        self.words <= TOLERANCE && self.cuts <= TOLERANCE
    }

    /// The larger of the two, as a fraction of the reference.
    pub fn worst(&self) -> f64 {
        self.words.max(self.cuts)
    }
}

/// How far `produced` sits from `reference`, measure by measure.
///
/// A reference with no cuts a second - one unbroken take - has no cut
/// rhythm to follow, so the cut measure is the produced film's own distance
/// from zero; the same for a reference with no words. A reference that
/// measures exactly zero on both is not a reference at all and is reported
/// as an infinite distance, never as a match.
pub fn compare(reference: Rhythm, produced: Rhythm) -> Comparison {
    let distance = |reference: f64, produced: f64| -> f64 {
        if !reference.is_finite() || !produced.is_finite() {
            return f64::INFINITY;
        }
        if reference <= 0.0 {
            // Nothing to follow: any rhythm at all is infinitely far from
            // none, and none from none is a match.
            return if produced <= 0.0 { 0.0 } else { f64::INFINITY };
        }
        ((produced - reference) / reference).abs()
    };
    Comparison {
        words: distance(reference.words_per_second, produced.words_per_second),
        cuts: distance(reference.cuts_per_second, produced.cuts_per_second),
    }
}
