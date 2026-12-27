//! Measure a reference clip's rhythm and a produced film's, and say how far
//! the produced one sits from the reference on each measure.
//!
//!     cargo run -p concat-api --example rhythm_check -- <reference.mp4> <produced.mp4> [language]

use concat_api::{Api, RhythmReport};
use concat_project::rhythm::{compare, Rhythm, TOLERANCE};
use std::sync::Arc;

fn rhythm_of(report: &RhythmReport) -> Rhythm {
    Rhythm {
        words_per_second: report.words_per_second,
        cuts_per_second: report.cuts_per_second,
    }
}

fn print_one(label: &str, report: &RhythmReport) {
    println!(
        "{label}: {:.3} s, {} words over {:.3} s of speech = {:.3} words/s, {} cuts = {:.3} cuts/s ({} heard, model {}{})",
        report.seconds,
        report.words,
        report.speaking_seconds,
        report.words_per_second,
        report.cuts,
        report.cuts_per_second,
        report.language.as_deref().unwrap_or("?"),
        report.model,
        if report.model_downloaded { ", downloaded" } else { "" }
    );
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() < 2 {
        eprintln!("usage: rhythm_check <reference> <produced> [language]");
        std::process::exit(2);
    }
    let language = args.get(2).map(String::as_str);
    let mut api = Api::new(Arc::new(|_event: concat_api::Event| {})).expect("an api");
    let reference = api.rhythm(&args[0], language, true).expect("the reference's rhythm");
    let produced = api.rhythm(&args[1], language, true).expect("the produced film's rhythm");
    print_one("reference", &reference);
    print_one("produced", &produced);
    let comparison = compare(rhythm_of(&reference), rhythm_of(&produced));
    println!(
        "distance: words {:.1}% , cuts {:.1}% (worst {:.1}%, tolerance {:.0}%) -> {}",
        comparison.words * 100.0,
        comparison.cuts * 100.0,
        comparison.worst() * 100.0,
        TOLERANCE * 100.0,
        if comparison.within_tolerance() { "inside" } else { "outside" }
    );
}
