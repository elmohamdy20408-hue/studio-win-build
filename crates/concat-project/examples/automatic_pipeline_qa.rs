use concat_project::commands::{
    animated_counter::{CounterSpec, DigitsSpec, EaseSpec},
    auto_edit::Plan,
    documentary_motion::{Mode, Spec},
};
use concat_project::model::{MediaItem, MediaKind, VideoSettings};
use concat_project::{Command, DocumentSettings, Editor};
fn main() {
    let root = std::path::PathBuf::from(std::env::args().nth(1).expect("QA root"));
    let settings = DocumentSettings {
        name: "Automatic pipeline QA".into(),
        width: 640,
        height: 360,
        rate_num: 25,
        rate_den: 1,
        canvas: [0, 0, 0, 255],
            ..Default::default()
    };
    let mut project = Editor::with_video(VideoSettings {
        width: 640,
        height: 360,
        rate_num: 25,
        rate_den: 1,
        ..Default::default()
    })
    .project()
    .clone();
    project.media = (1..=2)
        .map(|i| MediaItem {
            id: format!("m{i}"),
            name: format!("source{i}"),
            path: root.join(format!("source{i}.png")).to_string_lossy().into(),
            kind: MediaKind::Image,
            width: Some(640),
            height: Some(360),
            ..Default::default()
        })
        .collect();
    let mut editor =
        Editor::from_document(&concat_project::doc::to_document(&settings, &project)).unwrap();
    let plan = Plan {
        version: 1,
        media_ids: vec!["m1".into(), "m2".into()],
        source_durations: Default::default(),
        shot_seconds: 2.,
        keep_audio: false,
        center_sources: true,
        card: Spec {
            version: 1,
            mode: Mode::Smooth,
            start_frame: 0,
            duration_frames: 50,
            enter_frames: 10,
            exit_frames: 10,
            rate_num: 25,
            rate_den: 1,
            title: "Elmohamdy Studio".into(),
            subtitle: "Native automatic source-order QA".into(),
            font_family: "sans-serif".into(),
            grid: false,
        },
        counter: Some(CounterSpec {
            version: 1,
            from: 0.,
            to: 100.,
            start_frame: 50,
            duration_frames: 50,
            decimals: 0,
            digits: DigitsSpec::Western,
            grouping: false,
            ease: EaseSpec::Linear,
            prefix: String::new(),
            suffix: "%".into(),
            font_family: "sans-serif".into(),
            rate_num: 25,
            rate_den: 1,
        }),
    };
    editor
        .apply(Command::AssembleAutomaticEdit { plan })
        .unwrap();
    std::fs::write(
        root.join("concat.json"),
        serde_json::to_vec_pretty(&editor.to_document(&settings)).unwrap(),
    )
    .unwrap();
    println!("native candidate document generated");
}
