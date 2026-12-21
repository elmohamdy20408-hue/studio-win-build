// SPDX-License-Identifier: AGPL-3.0-or-later
//! ES-WT-0001 native session/export fixture. This is NOT a real GUI invocation.
//! Original text on a generated flat canvas; no creator assets.
#[path = "../../concat/src/studio/elmohamdy_working_titles.rs"]
mod elmohamdy_working_titles;
use concat_host::{
    dirs::AppDirs,
    export::{self, ExportSpec},
    projects,
    session::Session,
    titles::Titles,
};
use concat_media::{DecodeOptions, Decoder, FrameSource, VideoCodec};
use concat_project::model::TextStyle;
use std::{path::Path, sync::atomic::AtomicBool};

fn main() {
    let out_arg = std::env::args().nth(1).expect("output folder");
    let out = Path::new(&out_arg);
    std::fs::create_dir_all(out).unwrap();
    let info = projects::create(
        out.to_str().unwrap(),
        "Working title fixture",
        640,
        360,
        30,
        1,
        [0, 0, 0, 255],
        ""
    )
    .unwrap();
    let mut session = Session::open_info(&info).unwrap();
    let before = serde_json::to_value(session.project()).unwrap();
    let style = TextStyle {
        content: "Original animated title".into(),
        font_family: "Hanken Grotesk".into(),
        font_size: 0.06,
        font_weight: 700.0,
        color: "#ffffff".into(),
        shadow: false,
        max_width: 0.85,
        ..TextStyle::default()
    };
    let id = session
        .apply(elmohamdy_working_titles::insertion(
            None,
            0.0,
            3.0,
            0.0,
            style.clone(),
        ))
        .unwrap()
        .created_id
        .unwrap();
    let after = serde_json::to_value(session.project()).unwrap();
    assert_eq!(session.project().active().clip(&id).unwrap().keys.len(), 8);
    assert!(!session.undo().can_undo);
    assert_eq!(serde_json::to_value(session.project()).unwrap(), before);
    assert!(session.redo().can_undo);
    assert_eq!(serde_json::to_value(session.project()).unwrap(), after);
    assert!(
        session
            .apply(elmohamdy_working_titles::insertion(
                None, 0.0, -1.0, 0.0, style
            ))
            .is_err()
    );
    assert_eq!(serde_json::to_value(session.project()).unwrap(), after);
    session.save(None).unwrap();
    let reopened = Session::open(session.path(), session.settings()).unwrap();
    assert_eq!(serde_json::to_value(reopened.project()).unwrap(), after);
    let painter = Titles::new(&AppDirs::under(&out.join("app")));
    let live = painter.clips_live(reopened.project(), 640, 360);
    assert_eq!(live.len(), 1);
    assert!(
        live[0]
            .frame
            .as_ref()
            .unwrap()
            .pixels()
            .chunks_exact(4)
            .any(|p| p[3] > 0)
    );
    let titles = painter
        .clips(reopened.project(), 640, 360)
        .into_iter()
        .map(|t| t.clip)
        .collect();
    let spec = ExportSpec {
        output: out.join("working-title.mp4").to_string_lossy().into(),
        crf: 16,
        preset: "ultrafast".into(),
        codec: VideoCodec::H264,
        ..ExportSpec::default()
    };
    let request = export::request(&reopened, &spec, titles);
    let written = export::run(&request, &AtomicBool::new(false), |_| {}).expect("real export");
    let mut decoder = Decoder::open(Path::new(&written), &DecodeOptions::default()).unwrap();
    let mut brightness = Vec::new();
    let mut count = 0;
    while let Some(frame) = decoder.next_frame().unwrap() {
        assert_eq!((frame.width(), frame.height()), (640, 360));
        brightness.push(
            frame
                .pixels()
                .chunks_exact(4)
                .map(|p| u64::from(p[0]) + u64::from(p[1]) + u64::from(p[2]))
                .sum::<u64>(),
        );
        if [0, 5, 14, 45, 76, 84, 89].contains(&count) {
            let file = std::fs::File::create(out.join(format!("decoded-{count:02}.png"))).unwrap();
            let mut png = png::Encoder::new(file, 640, 360);
            png.set_color(png::ColorType::Rgba);
            png.set_depth(png::BitDepth::Eight);
            png.write_header()
                .unwrap()
                .write_image_data(frame.pixels())
                .unwrap();
        }
        count += 1;
    }
    assert_eq!(count, 90, "3s at 30 fps");
    assert!(brightness[45] > 100_000, "middle contains visible ink");
    assert!(brightness[0] < brightness[45] / 20, "start transparent");
    assert!(brightness[5] < brightness[45] * 8 / 10, "entry fade");
    assert!(brightness[89] < brightness[45] / 2, "exit fade");
    std::fs::write(
        out.join("decoded-brightness.json"),
        serde_json::to_vec_pretty(&brightness).unwrap(),
    )
    .unwrap();
    println!(
        "PASS {}: actual session/save/reopen/one undo-redo/invalid input; live title paint; real H264 export; 90 decoded 640x360 frames; ink/fade checks. NOT GUI invocation or B-level qualification.",
        elmohamdy_working_titles::CARD_ID
    );
}
