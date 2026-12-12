// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Jareer Abdullah and Concat contributors

//! Fixtures for the CI render check (`scripts/render-verify/`): one command
//! per finished card, as the API takes it. The test rewrites the files and
//! reads them back through `Command`, so a renamed field breaks the build
//! here rather than in CI.

#![cfg(test)]

use super::Command;
use super::gauge::{GaugeSpec, TrackSample};
use super::count_up::CountUpSpec;
use super::canvas_template::CanvasTemplateSpec;
use super::info_cards::{FootnoteSpec, OptionCardsSpec, SectionChipsSpec};
use super::kinetic_captions::{CaptionWord, KineticSpec};
use super::muscle_plate::{MusclePlateSpec, Plate};
use super::split_layout::{SplitBackdrop, SplitDirection, SplitLayoutSpec};
use super::strength_curve::{CurvePoint, StrengthCurveSpec, YouDot};
use super::top_view::{CardPoint, TopLabel, TopViewSpec};
use std::path::PathBuf;

fn word(t: &str, s: f64) -> CaptionWord {
    CaptionWord {
        text: t.into(),
        start: s,
        end: s + 0.35,
    }
}

fn fixtures() -> Vec<(&'static str, Command)> {
    let p = |label: &str, height| CurvePoint {
        label: label.into(),
        height,
    };
    let c = |x, y| CardPoint { x, y };
    vec![
        (
            "item1-strength-curve",
            Command::InsertStrengthCurve {
                spec: StrengthCurveSpec {
                    points: vec![
                        p("Bottom", 0.9),
                        p("Halfway", 0.45),
                        p("Almost up", 0.3),
                        p("Lockout", 0.15),
                    ],
                    title: "Where the lift is hardest".into(),
                    footnote: "Rough approximation, not measured data".into(),
                    you: Some(YouDot {
                        from: 0.0,
                        to: 3.0,
                        ride_start: 1.5,
                        ride_end: 3.5,
                        label: String::new(),
                    }),
                    center_y: 0.0,
                    start: 0.5,
                    duration: 4.0,
                },
            },
        ),
        (
            "item2-split-layout",
            Command::InsertSplitLayout {
                spec: SplitLayoutSpec {
                    direction: SplitDirection::Stacked,
                    backdrop: SplitBackdrop::ChalkGreen,
                    gap: 0.03,
                    start: 0.5,
                    duration: 4.0,
                },
            },
        ),
        (
            "item3-muscle-plate-back-glutes",
            Command::InsertMusclePlate {
                spec: MusclePlateSpec {
                    plate: Plate::Back,
                    active: vec!["glutes".into()],
                    fade_in: 0.5,
                    fade_out: 0.5,
                    height: 0.6,
                    center_x: 0.0,
                    center_y: 0.0,
                    start: 0.5,
                    duration: 4.0,
                },
            },
        ),
        (
            "item4-top-view",
            Command::InsertTopViewCard {
                spec: TopViewSpec {
                    title: "Bar path from above".into(),
                    labels: vec![
                        TopLabel {
                            text: "Start".into(),
                            at: c(-0.7, 0.6),
                        },
                        TopLabel {
                            text: "Finish".into(),
                            at: c(0.7, -0.6),
                        },
                    ],
                    path: vec![c(-0.6, 0.4), c(-0.1, 0.1), c(0.6, -0.4)],
                    center_y: 0.0,
                    start: 0.5,
                    duration: 4.0,
                },
            },
        ),
        (
            "item5-kinetic-captions",
            Command::InsertKineticCaptions {
                spec: KineticSpec {
                    words: vec![
                        word("Squat", 0.6),
                        word("deeper", 1.0),
                        word("than", 1.4),
                        word("you", 1.8),
                        word("think", 2.2),
                    ],
                    accent: vec![1],
                    font_size: 0.0,
                    center_y: 0.0,
                    max_line_width: 0.0,
                    style: String::new(),
                },
            },
        ),
        (
            "item5-kinetic-captions-arabic",
            Command::InsertKineticCaptions {
                spec: KineticSpec {
                    words: vec![
                        word("مرحبا", 0.6),
                        word("بكم", 1.0),
                        word("في", 1.4),
                        word("القناة", 1.8),
                    ],
                    accent: vec![3],
                    font_size: 0.045,
                    center_y: 0.0,
                    max_line_width: 0.0,
                    style: String::new(),
                },
            },
        ),
        (
            "item6-gauge-tracked",
            Command::InsertGauge {
                spec: GaugeSpec {
                    value: 72.0,
                    min: 0.0,
                    max: 100.0,
                    decimals: 0,
                    caption: "Effort".into(),
                    x: 0.0,
                    y: -0.12,
                    track: (0..40)
                        .map(|i| {
                            let f = i as f64 / 39.0;
                            let jitter = ((i * 7 % 5) as f64 - 2.0) * 0.0015;
                            TrackSample {
                                at: f,
                                x: -0.15 + 0.3 * f + jitter,
                                y: 0.1 + jitter,
                            }
                        })
                        .collect(),
                    start: 0.5,
                    duration: 4.0,
                },
            },
        ),
        (
            "item7-option-cards",
            Command::InsertOptionCards {
                spec: OptionCardsSpec {
                    options: vec![
                        "Barbell squat".into(),
                        "Goblet squat".into(),
                        "Leg press".into(),
                    ],
                    marked: Some(1),
                    center_y: 0.0,
                    start: 0.5,
                    duration: 4.0,
                },
            },
        ),
        (
            "item8-section-chips-rtl",
            Command::InsertSectionChips {
                spec: SectionChipsSpec {
                    titles: vec!["الإعداد".into(), "النزول".into()],
                    arabic_digits: true,
                    center_y: -0.1,
                    start: 0.5,
                    duration: 4.0,
                },
            },
        ),
        (
            "count-up-pill",
            Command::InsertCountUp {
                spec: CountUpSpec {
                    label: "Cost so far".into(),
                    prefix: "$".into(),
                    suffix: String::new(),
                    from: 0.0,
                    to: 4.5,
                    decimals: 2,
                    steps: 12,
                    tone: "#e8442f".into(),
                    center_y: -0.2,
                    start: 0.5,
                    duration: 6.0,
                },
            },
        ),
        (
            "canvas-tutorial-layout",
            Command::InsertCanvasTemplate {
                spec: CanvasTemplateSpec {
                    layout: "yt-tutorial-thumb".into(),
                    texts: ["Slot one", "Slot two", "Slot three", "Step A", "Step B", "Step C", "Slot seven"]
                        .iter()
                        .map(|s| s.to_string())
                        .collect(),
                    start: 0.5,
                    duration: 4.0,
                },
            },
        ),
        (
            "item9-footnote",
            Command::InsertFootnoteStrip {
                spec: FootnoteSpec {
                    text: "Rough guide only, your form may differ".into(),
                    start: 0.5,
                    duration: 4.0,
                },
            },
        ),
    ]
}

#[test]
fn fixtures_are_written_and_read_back() {
    let dir =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../scripts/render-verify/commands");
    std::fs::create_dir_all(&dir).unwrap();
    for (name, command) in fixtures() {
        let json = serde_json::to_string_pretty(&command).unwrap();
        std::fs::write(dir.join(format!("{name}.json")), &json).unwrap();
        let back: Command = serde_json::from_str(&json).unwrap();
        assert_eq!(back, command, "{name} roundtrips");
        assert!(json.contains("\"op\""), "{name} is tagged with op");
    }
}
