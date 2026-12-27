//! The caption's important word, measured in the pixels the painter drew:
//! it is bigger than the words around it, it sits on their baseline, and
//! they do not grow with it. The second test asks the writer's fit rule
//! over a range of caption sizes and checks, in paint, that every scale it
//! accepts keeps the line inside the frame's safe width and in the rows the
//! caption already had.
//!
//! The style is built by the rule the caption writer uses, painted through
//! the same path the timeline paints a title, and the ink of each word is
//! read back out of the frame. Nothing here trusts the style it asked for.

use concat_host::titles::paint_title;
use concat_project::caption_emphasis::{
    important_word, runs_for, scale_that_fits, Fit, NARROW_SCALE, SCALE,
};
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

/// The rows the painter put the words in: one y per row.
fn rows(frame: &concat_text::RenderedFrame) -> usize {
    let mut ys: Vec<i32> = frame.words.iter().map(|word| word.y).collect();
    ys.sort_unstable();
    ys.dedup();
    ys.len()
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
    println!(
        "important word ink: plain {} px (rows {}..{}), emphasised {} px (rows {}..{}), ratio {ratio:.3}",
        plain_bottom - plain_top,
        plain_top,
        plain_bottom,
        big_bottom - big_top,
        big_top,
        big_bottom
    );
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
    println!(
        "baseline: emphasised word bottom {big_bottom} px, its neighbour {neighbour_bottom} px, difference {} px",
        (big_bottom - neighbour_bottom).abs()
    );
    println!(
        "neighbour ink: {plain_height:.0} px plain, {big_height:.0} px emphasised, ratio {neighbour_ratio:.3}"
    );
    assert!(
        (0.97..1.03).contains(&neighbour_ratio),
        "its neighbour keeps its size: {neighbour_ratio}"
    );
}

/// The writer's fit rule, asked over a range of sizes on a portrait frame:
/// whatever scale it accepts is painted inside the safe width and in the
/// rows the plain line had. The smaller step is reachable, and when neither
/// step fits the line keeps its plain look.
#[test]
fn every_scale_the_rule_accepts_is_painted_inside_the_frame() {
    let limit = 0.88 * 1080.0;
    let line = "النهاردة الشغل طلع حلو جدا والساعة كانت بتجري";
    let mut accepted = 0;
    let mut smaller_step = 0;
    let mut refused = 0;
    for step in 0..=40 {
        let mut style = caption(line);
        style.font_size = 0.030 + f64::from(step) * 0.001;
        let plain_frame = paint_title(&style, 1080, 1920).expect("paints");
        let plain = Fit {
            width: f64::from(plain_frame.block_width),
            rows: rows(&plain_frame),
        };
        style.runs = runs_for(&style.content, SCALE);
        let big_frame = paint_title(&style, 1080, 1920).expect("paints");
        let at_scale = Fit {
            width: f64::from(big_frame.block_width),
            rows: rows(&big_frame),
        };
        style.runs = runs_for(&style.content, NARROW_SCALE);
        let narrow_frame = paint_title(&style, 1080, 1920).expect("paints");
        let at_narrow = Fit {
            width: f64::from(narrow_frame.block_width),
            rows: rows(&narrow_frame),
        };
        let size = style.font_size;
        match scale_that_fits(plain, at_scale, at_narrow, limit) {
            Some(scale) => {
                accepted += 1;
                let (frame, fit) = if scale == SCALE {
                    (&big_frame, at_scale)
                } else {
                    smaller_step += 1;
                    (&narrow_frame, at_narrow)
                };
                assert!(
                    fit.width <= limit,
                    "at size {size} the accepted {scale}x line is {width} px wide, past the {limit} px safe width",
                    width = fit.width
                );
                assert_eq!(
                    rows(frame),
                    plain.rows,
                    "at size {size} the accepted {scale}x line keeps the caption's rows"
                );
            }
            None => {
                refused += 1;
                assert!(
                    at_scale.width > limit
                        || at_narrow.width > limit
                        || at_scale.rows > plain.rows
                        || at_narrow.rows > plain.rows,
                    "at size {size} no step was taken although one fits"
                );
            }
        }
    }
    assert!(accepted > 0, "some size takes an emphasis");
    assert!(refused > 0, "some size refuses one");
    println!(
        "fit rule over 41 sizes: {accepted} took an emphasis, {smaller_step} of those the 1.15x step, {refused} refused it"
    );
}
