//! Which word in a caption line is the one to make bigger.
//!
//! The person asked for captions where the important word of a line is
//! larger than the rest, not a line in one size. This module decides which
//! word that is and writes the run that makes it bigger; it paints
//! nothing and owns no timing.
//!
//! The rule, chosen so it can be checked rather than felt:
//!
//! * Words are whitespace-delimited, as the caption writer already splits
//!   them, and a word's letters are counted without its punctuation.
//! * Function words in both languages - "the", "and", "of" and their
//!   Arabic counterparts, "في", "من", "على" - score nothing, so a line
//!   cannot land on one just because it is the longest.
//! * A word carrying a digit scores two more: a figure is what a viewer
//!   is meant to take away.
//! * The highest score wins; a tie goes to the word said first, so the
//!   same line always emphasises the same word.

use crate::model::{RunStyle, TextRun};

/// How much bigger the emphasised word is, as a multiple of the line's own
/// size, where the line still fits the frame.
pub const SCALE: f64 = 1.3;

/// The smaller step, for a line whose emphasised word at [`SCALE`] would
/// run past the frame's safe width: better a word a seventh bigger than a
/// caption touching the edge.
pub const NARROW_SCALE: f64 = 1.15;

/// What a word carrying a figure adds to its score: enough to put "12"
/// level with a seven-letter word, not enough to beat a long one.
const DIGIT_BONUS: i32 = 5;

/// Words that carry the sentence rather than its meaning. Compared
/// case-insensitively and without their punctuation. Both scripts, because
/// a caption is whatever was said.
const FUNCTION_WORDS: &[&str] = &[
    // English
    "a", "an", "the", "and", "or", "but", "of", "to", "in", "on", "at", "is", "are", "was",
    "were", "be", "been", "being", "am", "it", "its", "this", "that", "these", "those", "i",
    "you", "he", "she", "we", "they", "me", "him", "her", "us", "them", "my", "your", "his",
    "their", "our", "for", "with", "from", "by", "as", "so", "if", "then", "than", "there",
    "here", "do", "does", "did", "not", "no", "have", "has", "had", "will", "would", "can",
    "could", "should", "just", "very", "about", "into", "up", "out", "off", "all", "any",
    "what", "when", "where", "who", "whom", "whose", "which", "how", "why",
    // Arabic: pronouns, prepositions, conjunctions and the common helpers.
    "في", "من", "على", "إلى", "الى", "عن", "مع", "هو", "هي", "هم", "هما", "أنا", "انا",
    "إحنا", "احنا", "إن", "ان", "أن", "اللي", "التي", "الذي", "هذا", "هذه", "ذلك", "دي",
    "ده", "دا", "كان", "كانت", "يكون", "تكون", "ما", "لا", "لم", "لن", "قد", "كل", "بعد",
    "قبل", "بين", "ثم", "أو", "او", "و", "يا", "عشان", "علشان", "كمان", "برضه", "بس",
    "لو", "إنما", "عند", "عندي", "عندك", "فيه", "فيها", "منه", "منها", "عليه", "عليها",
];

/// The word to emphasise in one caption line: its range in characters, as
/// the runs count them.
///
/// `None` for a line with no word in it - an empty line, or punctuation
/// only - where there is nothing to make bigger.
pub fn important_word(line: &str) -> Option<(usize, usize)> {
    let mut best: Option<(i32, usize, usize)> = None;
    let mut at = 0usize;
    for word in line.split_whitespace() {
        // `split_whitespace` skips runs of space; find where this word sits.
        let start = line[at..].find(word).map(|offset| at + offset)?;
        at = start + word.len();
        let (letters_start, letters_end) = trimmed(line, start, start + word.len());
        if letters_start >= letters_end {
            continue;
        }
        let letters = &line[letters_start..letters_end];
        let score = score(letters);
        let candidate = (score, letters_start, letters_end);
        best = match best {
            Some(best) if best.0 >= score => Some(best),
            _ => Some(candidate),
        };
    }
    let (_, start, end) = best?;
    // The run counts characters; the setter takes byte offsets.
    Some((
        line[..start].chars().count(),
        line[..end].chars().count(),
    ))
}

/// The word's score: its letters, two more for a figure, nothing for a
/// function word.
fn score(letters: &str) -> i32 {
    let mut count = 0i32;
    let mut digit = false;
    for ch in letters.chars() {
        if ch.is_alphanumeric() {
            count += 1;
            digit |= ch.is_ascii_digit();
        }
    }
    if is_function_word(letters) {
        // Still longer than nothing, so a line of nothing but function
        // words emphasises its longest one rather than failing.
        count -= 100;
    }
    if digit { count += DIGIT_BONUS; }
    count
}

fn is_function_word(letters: &str) -> bool {
    let lower = letters.to_lowercase();
    FUNCTION_WORDS.iter().any(|word| *word == lower)
}

/// The letters of the word at `start..end`, without the punctuation that
/// travels with it - the comma a word was said with is not part of it.
fn trimmed(line: &str, start: usize, end: usize) -> (usize, usize) {
    let mut from = start;
    let mut to = end;
    while from < to {
        let ch = line[from..].chars().next().unwrap_or(' ');
        if ch.is_alphanumeric() { break; }
        from += ch.len_utf8();
    }
    while to > from {
        let ch = line[..to].chars().next_back().unwrap_or(' ');
        if ch.is_alphanumeric() { break; }
        to -= ch.len_utf8();
    }
    (from, to)
}

/// The runs that make one caption's important word bigger, one per line of
/// it, at `scale`. Empty when there is nothing to emphasise or the scale
/// changes nothing.
pub fn runs_for(content: &str, scale: f64) -> Vec<TextRun> {
    if !(scale.is_finite() && scale > 1.0) {
        return Vec::new();
    }
    let mut runs = Vec::new();
    let mut at = 0usize;
    for line in content.split('\n') {
        if let Some((start, end)) = important_word(line) {
            runs.push(TextRun {
                start: at + start,
                end: at + end,
                style: RunStyle { font_scale: Some(scale), ..RunStyle::default() },
            });
        }
        at += line.chars().count() + 1; // the newline the split took
    }
    runs
}

/// Which scale to give a line, from what the line measures at each
/// candidate size: the bigger one when it fits inside `limit`, the smaller
/// when the bigger one does not, and nothing when neither does - the line
/// itself is then too wide and the caller shrinks it as it always has.
pub fn scale_that_fits(at_scale: f64, at_narrow: f64, limit: f64) -> Option<f64> {
    if at_scale <= limit {
        Some(SCALE)
    } else if at_narrow <= limit {
        Some(NARROW_SCALE)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        assert_eq!(scale_that_fits(900.0, 800.0, 950.0), Some(SCALE));
        assert_eq!(scale_that_fits(1000.0, 800.0, 950.0), Some(NARROW_SCALE));
        assert_eq!(scale_that_fits(1200.0, 1100.0, 950.0), None);
    }

    #[test]
    fn a_scale_that_changes_nothing_writes_no_run() {
        assert!(runs_for("the edit", 1.0).is_empty());
        assert!(runs_for("the edit", f64::NAN).is_empty());
    }
}
