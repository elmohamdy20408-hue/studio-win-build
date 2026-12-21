// SPDX-License-Identifier: AGPL-3.0-or-later
//! Native export/decode checks for source-only followups. NOT a GUI invocation.
#[path = "../../concat/src/studio/elmohamdy_working_titles_emphasis.rs"]
mod emphasis;
#[path = "../../concat/src/studio/elmohamdy_working_titles_staged.rs"]
mod staged;
use concat_host::{
    dirs::AppDirs,
    export::{self, ExportSpec},
    projects,
    session::Session,
    titles::Titles,
};
use concat_media::{DecodeOptions, Decoder, FrameSource, VideoCodec};
use concat_project::{Command, model::TextStyle};
use concat_text::{
    Fonts, elmohamdy_phrase::Keyword, elmohamdy_semantic_emphasis::Change,
    elmohamdy_staged_callouts::Schedule,
};
use std::{path::Path, sync::atomic::AtomicBool};

fn style(text: &str) -> TextStyle {
    TextStyle {
        content: text.into(),
        font_family: "Hanken Grotesk".into(),
        font_size: 0.075,
        font_weight: 700.0,
        color: "#ffffff".into(),
        shadow: false,
        max_width: 0.85,
        line_height: 1.3,
        ..TextStyle::default()
    }
}

#[derive(Debug)]
struct Stats {
    ink: usize,
    yellow: usize,
    cyan: usize,
}
fn export_check(
    out: &Path,
    name: &str,
    command: Command,
    expected: usize,
    samples: &[usize],
) -> Vec<Stats> {
    let info =
        projects::create(out.to_str().unwrap(), name, 640, 360, 30, 1, [0, 0, 0, 255], "").unwrap();
    let mut session = Session::open_info(&info).unwrap();
    let before = serde_json::to_value(session.project()).unwrap();
    session.apply(command).unwrap();
    let after = serde_json::to_value(session.project()).unwrap();
    assert!(!session.undo().can_undo);
    assert_eq!(serde_json::to_value(session.project()).unwrap(), before);
    session.redo();
    assert_eq!(serde_json::to_value(session.project()).unwrap(), after);
    session.save(None).unwrap();
    let reopened = Session::open(session.path(), session.settings()).unwrap();
    assert_eq!(serde_json::to_value(reopened.project()).unwrap(), after);
    let painter = Titles::new(&AppDirs::under(&out.join("app")));
    let clips = painter
        .clips(reopened.project(), 640, 360)
        .into_iter()
        .map(|t| t.clip)
        .collect();
    let dest = out.join(format!("{name}.mp4"));
    let spec = ExportSpec {
        output: dest.to_string_lossy().into(),
        crf: 14,
        preset: "ultrafast".into(),
        codec: VideoCodec::H264,
        ..ExportSpec::default()
    };
    let request = export::request(&reopened, &spec, clips);
    let written = export::run(&request, &AtomicBool::new(false), |_| {}).unwrap();
    let mut decoder = Decoder::open(Path::new(&written), &DecodeOptions::default()).unwrap();
    let mut stats = Vec::new();
    while let Some(frame) = decoder.next_frame().unwrap() {
        assert_eq!((frame.width(), frame.height()), (640, 360));
        let index = stats.len();
        let mut stat = Stats {
            ink: 0,
            yellow: 0,
            cyan: 0,
        };
        for p in frame.pixels().chunks_exact(4) {
            if p[0].max(p[1]).max(p[2]) > 40 {
                stat.ink += 1;
            }
            if p[0] > 100 && p[1] > 80 && u16::from(p[2]) * 2 < u16::from(p[0]) {
                stat.yellow += 1;
            }
            if p[1] > 100 && p[2] > 100 && u16::from(p[0]) * 2 < u16::from(p[1]) {
                stat.cyan += 1;
            }
        }
        if samples.contains(&index) {
            let f = std::fs::File::create(out.join(format!("{name}-{index:03}.png"))).unwrap();
            let mut p = png::Encoder::new(f, 640, 360);
            p.set_color(png::ColorType::Rgba);
            p.set_depth(png::BitDepth::Eight);
            p.write_header()
                .unwrap()
                .write_image_data(frame.pixels())
                .unwrap();
        }
        stats.push(stat);
    }
    assert_eq!(stats.len(), expected);
    std::fs::write(out.join(format!("{name}-stats.txt")), format!("{stats:#?}")).unwrap();
    stats
}
fn main() {
    let arg = std::env::args().nth(1).expect("output folder");
    let out = Path::new(&arg);
    std::fs::create_dir_all(out).unwrap();
    let rows = [
        ("First authored phrase", -0.2),
        ("Second authored phrase", 0.0),
        ("Third authored phrase", 0.2),
    ]
    .into_iter()
    .map(|(text, offset_y)| staged::Row {
        style: style(text),
        offset_y,
    })
    .collect();
    let command = staged::insertion(
        rows,
        Schedule::new(30, 15, 3, 6, 30, 6).unwrap(),
        staged::Rate { num: 30, den: 1 },
        0.05,
    )
    .unwrap();
    let s = export_check(
        out,
        "staged",
        command,
        102,
        &[29, 36, 44, 51, 59, 66, 90, 101],
    );
    assert!(s[..30].iter().all(|s| s.ink == 0));
    assert!(s[36].ink > 100);
    assert!(s[51].ink > s[36].ink + 100);
    assert!(s[66].ink > s[51].ink + 100);
    assert!(s[101].ink < s[90].ink);
    let changes = vec![
        Change {
            start: 45,
            end: 60,
            keywords: vec![Keyword {
                characters: 0..5,
                color: "#ffd24a".into(),
            }],
        },
        Change {
            start: 75,
            end: 90,
            keywords: vec![Keyword {
                characters: 13..18,
                color: "#58d2d0".into(),
            }],
        },
    ];
    let plan = emphasis::prepare(
        &Fonts::new(),
        style("Start with a clear step"),
        &changes,
        Schedule::new(30, 0, 1, 6, 78, 6).unwrap(),
        (30, 1),
        640,
        360,
        0.0,
    )
    .unwrap();
    let e = export_check(
        out,
        "emphasis",
        plan.command,
        120,
        &[29, 30, 44, 45, 59, 60, 74, 75, 89, 90, 119],
    );
    assert!(e[..30].iter().all(|s| s.ink == 0));
    assert!(
        e[30..].iter().all(|s| s.ink > 100),
        "no blank-frame segment seams"
    );
    assert!(e[45].yellow > 30 && e[59].yellow > 30);
    assert!(e[44].yellow < 10 && e[60].yellow < 10);
    assert!(e[75].cyan > 30 && e[89].cyan > 30);
    assert!(e[74].cyan < 10 && e[90].cyan < 10);
    println!(
        "PASS staged102frames and emphasis120frames; native one-undo/redo/save/reopen; actual H264 exports and full decodes; staged appearance/shared fade; token-color boundaries/no blank seams. NOT GUI or B qualification."
    );
}
