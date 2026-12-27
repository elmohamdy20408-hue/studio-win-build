//! The caption's important word, measured in the pixels the painter drew:
//! it is bigger than the words around it, it sits on their baseline, and
//! they do not grow with it.
//!
//! The style is built by the rule the caption writer uses, painted through
//! the same path the timeline paints a title, and the ink of each word is
//! read back out of the frame. Nothing here trusts the style it asked for.

use concat_host::titles::paint_title;
use concat_project::caption_emphasis::{important_word, runs_for, SCALE};
use concat_project::model::TextStyle;

/// A word's ink in a painted frame: the top and bottom rows that carry a
/// solid pixel inside its box.
fn ink(frame: &concat_text::RenderedFrame, word: usize) -> (i32, i32) {
    let rect = frame.words[word];
    let (mut top, mut bottom) = (i32::MAX, i32::MIN);
    for y in 0..frame.height as i32 {
        for x in rect.x.max(0)..(rect.x + rect.width as i32).min(frame.width as i32) {
            let at = (y as usize * frame.width as usize + x as usize) * 4;
            if frame.rgba[at + 3] > 200 {
                top = top.min(y);
                bottom = bottom.max(y);
            }
        }
    }
    (top, bottom)
}

fn caption(content: &str) -> TextStyle {
    TextStyle {
        content: content.to_owned(),
        font_family: String::new(),
        font_size: 0.04,
        font_weight: 600.0,
        shadow: false,
        ..Default::default()
    }
}

/// Every word of this line is without a descender, so a word's lowest ink
/// row is the line's baseline.
const LINE: &str = "this edit is more different";

#[test]
fn the_important_word_is_bigger_and_sits_on_the_lines_baseline() {
    let mut style = caption(LINE);
    let plain = paint_title(&style, 1080, 1920).expect("paints");
    let important = important_word(&style.content).expect("a word to emphasise");
    assert_eq!(important, (18, 27), "different is the carrying word");
    style.runs = runs_for(&style.content, SCALE);
    let emphasised = paint_title(&style, 1080, 1920).expect("paints");

    assert_eq!(plain.words.len(), 5, "this edit is more different");
    let word = 4; // "different"
    let (plain_top, plain_bottom) = ink(&plain, word);
    let (big_top, big_bottom) = ink(&emphasised, word);
    let ratio = (big_bottom - big_top) as f32 / (plain_bottom - plain_top).max(1) as f32;
    assert!(
        (1.15..1.45).contains(&ratio),
        "the important word measures about 1.3x its own plain height: {ratio}"
    );

    let (neighbour_top, neighbour_bottom) = ink(&emphasised, word - 1);
    assert!(
        (big_bottom - neighbour_bottom).abs() <= 2,
        "and it sits on the line's baseline: {} against {}",
        big_bottom,
        neighbour_bottom
    );

    let (plain_neighbour_top, plain_neighbour_bottom) = ink(&plain, word - 1);
    let plain_height = (plain_neighbour_bottom - plain_neighbour_top).max(1) as f32;
    let big_height = (neighbour_bottom - neighbour_top).max(1) as f32;
    let neighbour_ratio = big_height / plain_height;
    assert!(
        (0.97..1.03).contains(&neighbour_ratio),
        "its neighbour keeps its size: {neighbour_ratio}"
    );
}

/// A line whose emphasised word at 1.3x would run past the frame's safe
/// width keeps the smaller step: the caption's own writer picks the scale,
/// and the painted line stays inside the frame it was given.
#[test]
fn a_narrow_frame_gets_the_smaller_step_rather_than_a_clipped_word() {
    use concat_project::caption_emphasis::{scale_that_fits, NARROW_SCALE};
    // The writer's safe width, as the caption step measures it: 88 % of
    // the frame. A 1080-wide reel gives 950 px.
    let limit = 0.88 * 1080.0;
    let wide = "النهاردة الشغل طلع حلو جدا والساعة كانت بتجري";
    let mut style = caption(wide);
    style.font_size = 0.055;
    let plain_width = f64::from(paint_title(&style, 1080, 1920).expect("paints").block_width);
    style.runs = runs_for(&style.content, SCALE);
    let big_width = f64::from(paint_title(&style, 1080, 1920).expect("paints").block_width);
    style.runs = runs_for(&style.content, NARROW_SCALE);
    let narrow_width = f64::from(paint_title(&style, 1080, 1920).expect("paints").block_width);
    assert!(
        big_width > plain_width && narrow_width < big_width,
        "the emphasis widens the line: plain {plain_width}, 1.3x {big_width}, 1.15x {narrow_width}"
    );
    let scale = scale_that_fits(big_width, narrow_width, limit);
    if big_width > limit {
        assert_eq!(
            scale,
            Some(NARROW_SCALE),
            "a line whose 1.3x word passes the {limit} px safe width takes the smaller step: {big_width} px"
        );
        assert!(narrow_width <= limit, "and that step fits: {narrow_width} px");
    } else {
        assert_eq!(scale, Some(SCALE), "1.3x fits at {big_width} px");
    }
}
