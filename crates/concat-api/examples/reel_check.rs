//! Cut a reel from the films named on the command line and measure what came
//! out: the plan's own windows, and the cuts read back off the exported
//! film.
//!
//!     cargo run -p concat-api --example reel_check -- <still.mp4> <moving.mp4> <out-dir> [seconds]

use concat_api::{Api, ReelSpec};
use std::sync::Arc;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() < 2 {
        eprintln!("usage: reel_check <source>... <out-dir> [seconds]");
        std::process::exit(2);
    }
    // An optional trailing length, then the output folder, then the films.
    let (rest, seconds) = match args.last().and_then(|last| last.parse::<f64>().ok()) {
        Some(seconds) => (&args[..args.len() - 1], seconds),
        None => (&args[..], 6.0),
    };
    if rest.len() < 2 {
        eprintln!("usage: reel_check <source>... <out-dir> [seconds]");
        std::process::exit(2);
    }
    let dir = rest[rest.len() - 1].clone();
    let sources: Vec<String> = rest[..rest.len() - 1].to_vec();

    // How much each source moves, printed before anything is planned: the
    // thresholds the pacing uses are calibrated against numbers like these.
    for source in &sources {
        let readings: Vec<String> = (0..3)
            .map(|second| {
                let motion = concat_host::reel_motion::window_motion(source, f64::from(second), 1.0)
                    .unwrap_or(-1.0);
                format!("{second}s {motion:.2}")
            })
            .collect();
        println!("motion: {source} -> {}", readings.join(", "));
    }

    let mut api = Api::new(Arc::new(|event: concat_api::Event| {
        println!("event: {event:?}");
    }))
    .expect("an api");

    let spec = ReelSpec {
        sources: sources.clone(),
        location: Some(dir.clone()),
        width: 1080,
        height: 1920,
        seconds,
        look: "concat.teal-orange".to_owned(),
        keep_audio: false,
    };
    let report = api.reel(&spec).expect("a reel");
    println!(
        "plan: {} shots, shortest {:.3} s, longest {:.3} s, planned {:.3} s",
        report.shots, report.shortest, report.longest, report.planned_seconds
    );
    for (media, start, seconds) in &report.windows {
        println!("window: {media} from {start:.3} s for {seconds:.3} s");
    }
    println!(
        "film: {:.3} s, exported in {:.1} s to {}",
        report.film_seconds, report.total_seconds, report.output
    );

    // The same question asked of the film rather than of the plan: where
    // does its picture change, and how long is each shot between changes?
    let (cuts, per_second) =
        concat_host::reel_motion::cuts_between(&report.output, 0.0, report.film_seconds)
            .expect("the film's cuts");
    let mut edges = vec![0.0];
    edges.extend(cuts.iter().copied());
    edges.push(report.film_seconds);
    let shots: Vec<f64> = edges.windows(2).map(|pair| pair[1] - pair[0]).collect();
    println!(
        "measured: {} cuts, {:.3} cuts/s, {} shots",
        cuts.len(),
        per_second,
        shots.len()
    );
    for (index, shot) in shots.iter().enumerate() {
        println!("measured shot {index}: {shot:.3} s");
    }
    let shortest = shots.iter().copied().fold(f64::INFINITY, f64::min);
    let longest = shots.iter().copied().fold(0.0_f64, f64::max);
    println!("measured: shortest {shortest:.3} s, longest {longest:.3} s");
}
