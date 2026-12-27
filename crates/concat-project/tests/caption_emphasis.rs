//! The caption's important word: which word a line emphasises, and the
//! run that makes it bigger. The rule is pure, so it is tested here rather
//! than through the app.
mod tests {
use concat_project::caption_emphasis::*;

fn emphasised(line: &str) -> String {
    let (start, end) = important_word(line).expect("a word");
    // Slice back out by character count to prove the range is chars.
    line.chars().skip(start).take(end - start).collect()
}

#[test]
fn the_longest_carrying_word_wins_in_english() {
    assert_eq!(emphasised("the edit is really working"), "working");
    assert_eq!(emphasised("this is what I mean"), "mean");
}

#[test]
fn the_longest_carrying_word_wins_in_arabic() {
    assert_eq!(emphasised("النهاردة الشغل طلع حلو جدا"), "النهاردة");
    assert_eq!(emphasised("في الشغل حاجة غريبة"), "الشغل");
}

#[test]
fn a_figure_counts_for_more_than_its_letters() {
    // "12" is shorter than "seconds" but a figure is what is kept.
    assert_eq!(emphasised("wait 12 seconds"), "12");
    assert_eq!(emphasised("costs 4000 pounds"), "4000");
}

#[test]
fn punctuation_travels_with_the_word_but_is_not_scored() {
    assert_eq!(emphasised("so, that's it."), "that's");
    assert_eq!(emphasised("الشغل، خلص"), "الشغل");
}

#[test]
fn a_line_of_nothing_but_function_words_still_has_one() {
    // Every word scores the same, so the first is the one.
    assert_eq!(emphasised("and the of"), "and");
}

#[test]
fn a_line_with_no_word_has_none() {
    assert_eq!(important_word(""), None);
    assert_eq!(important_word("   "), None);
    assert_eq!(important_word("،، !"), None);
}

#[test]
fn one_word_is_its_own_emphasis() {
    assert_eq!(important_word("خلاص"), Some((0, 4)));
    assert_eq!(important_word("Done"), Some((0, 4)));
}

#[test]
fn runs_land_on_the_right_line_of_two() {
    let runs = runs_for("the edit\nreally works", SCALE);
    assert_eq!(runs.len(), 2);
    // "the edit": "edit" is the carrying word, characters 4..8.
    assert_eq!((runs[0].start, runs[0].end), (4, 8));
    assert_eq!(runs[0].style.font_scale, Some(SCALE));
    // "really works" starts after "the edit" and its newline: 8 + 1.
    assert_eq!((runs[1].start, runs[1].end), (9, 15));
}

#[test]
fn the_bigger_scale_gives_way_to_the_smaller_one_only_when_it_must() {
    let plain = Fit { width: 900.0, rows: 1 };
    // The bigger step fits the width and keeps one row: it is the one.
    assert_eq!(
        scale_that_fits(plain, Fit { width: 940.0, rows: 1 }, Fit { width: 920.0, rows: 1 }, 950.0),
        Some(SCALE)
    );
    // Too wide at 1.3x, inside at 1.15x: the smaller step.
    assert_eq!(
        scale_that_fits(plain, Fit { width: 1010.0, rows: 1 }, Fit { width: 940.0, rows: 1 }, 950.0),
        Some(NARROW_SCALE)
    );
    // An emphasis that re-wraps the line - a third row - is not taken even
    // when it would be narrower: the caption keeps the shape it was given.
    assert_eq!(
        scale_that_fits(plain, Fit { width: 880.0, rows: 2 }, Fit { width: 860.0, rows: 2 }, 950.0),
        None
    );
    // Neither step fits: no emphasis at all, rather than a clipped word.
    assert_eq!(
        scale_that_fits(plain, Fit { width: 1200.0, rows: 1 }, Fit { width: 1100.0, rows: 1 }, 950.0),
        None
    );
}

#[test]
fn a_scale_that_changes_nothing_writes_no_run() {
    assert!(runs_for("the edit", 1.0).is_empty());
    assert!(runs_for("the edit", f64::NAN).is_empty());
}
}

