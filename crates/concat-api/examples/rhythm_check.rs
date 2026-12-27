//! Measure the rhythm of each film named, then say how far each later film
//! sits from the first, which is the reference.
//!
//!     cargo run -p concat-api --example rhythm_check -- <reference> <film>... [language]
//!
//! Each film is measured once, in this one process: the transcriber loads
//! its model per run, and loading it twice to measure twice is minutes of
//! waiting for nothing.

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
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() < 2 {
        eprintln!("usage: rhythm_check <reference> <film>... [language]");
        std::process::exit(2);
    }
    // A trailing two-letter language code is the transcriber's, not a film.
    let mut language: Option<String> = None;
    if args
        .last()
        .is_some_and(|last| last.len() <= 3 && last.chars().all(|c| c.is_ascii_alphabetic()))
    {
        language = args.pop();
    }
    let language = language.as_deref();
    let mut api = Api::new(Arc::new(|_event: concat_api::Event| {})).expect("an api");
    let mut measured: Vec<(String, RhythmReport)> = Vec::new();
    for path in &args {
        let report = api.rhythm(path, language, true).expect("a rhythm");
        print_one(path, &report);
        measured.push((path.clone(), report));
    }
    let reference = rhythm_of(&measured[0].1);
    for (path, report) in &measured[1..] {
        let comparison = compare(reference, rhythm_of(report));
        println!(
            "distance {path} from {}: words {:.1}%, cuts {:.1}% (worst {:.1}%, tolerance {:.0}%) -> {}",
            measured[0].0,
            comparison.words * 100.0,
            comparison.cuts * 100.0,
            comparison.worst() * 100.0,
            TOLERANCE * 100.0,
            if comparison.within_tolerance() { "inside" } else { "outside" }
        );
    }
}
