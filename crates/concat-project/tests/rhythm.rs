//! The rhythm comparison, checked against numbers: ten percent either way is
//! inside the twenty, a quarter is not, and a reference with no cuts has no
//! cut rhythm to follow.
mod tests {
use concat_project::rhythm::*;

fn rhythm(words: f64, cuts: f64) -> Rhythm {
    Rhythm { words_per_second: words, cuts_per_second: cuts }
}

#[test]
fn the_same_rhythm_is_no_distance_at_all() {
    let one = rhythm(2.5, 0.8);
    let comparison = compare(one, one);
    assert_eq!(comparison.words, 0.0);
    assert_eq!(comparison.cuts, 0.0);
    assert!(comparison.within_tolerance());
}

#[test]
fn ten_percent_either_way_is_inside_twenty() {
    let reference = rhythm(3.0, 1.0);
    let slow = compare(reference, rhythm(2.7, 0.9));
    assert!((slow.words - 0.1).abs() < 1e-9);
    assert!((slow.cuts - 0.1).abs() < 1e-9);
    assert!(slow.within_tolerance());
    let fast = compare(reference, rhythm(3.3, 1.1));
    assert!(fast.within_tolerance());
}

#[test]
fn a_quarter_off_is_outside_twenty() {
    let comparison = compare(rhythm(4.0, 1.0), rhythm(5.0, 1.0));
    assert!((comparison.words - 0.25).abs() < 1e-9);
    assert!(!comparison.within_tolerance());
    assert_eq!(comparison.worst(), 0.25);
}

#[test]
fn one_measure_outside_is_enough_to_be_outside() {
    let comparison = compare(rhythm(2.0, 1.0), rhythm(2.0, 1.3));
    assert!(comparison.words <= TOLERANCE);
    assert!(comparison.cuts > TOLERANCE);
    assert!(!comparison.within_tolerance());
}

#[test]
fn a_reference_that_never_cuts_has_no_cut_rhythm_to_follow() {
    // An unbroken take: the produced film's cuts are measured against
    // none, and a film that cuts at all is infinitely far from it.
    let comparison = compare(rhythm(2.0, 0.0), rhythm(2.0, 0.5));
    assert_eq!(comparison.cuts, f64::INFINITY);
    assert!(!comparison.within_tolerance());
    // A produced film that also never cuts is a match on that measure.
    let quiet = compare(rhythm(2.0, 0.0), rhythm(2.0, 0.0));
    assert_eq!(quiet.cuts, 0.0);
    assert!(quiet.within_tolerance());
}

#[test]
fn a_reference_of_nothing_is_never_a_match() {
    let comparison = compare(rhythm(0.0, 0.0), rhythm(2.0, 1.0));
    assert_eq!(comparison.words, f64::INFINITY);
    assert!(!comparison.within_tolerance());
}
}

