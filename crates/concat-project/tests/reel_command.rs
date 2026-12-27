//! The reel command, checked on a real project: one clip per window, each
//! where the window said, the timeline as long as the windows together, and
//! one undo for the whole thing.

use std::sync::Arc;

use concat_project::commands::{Command, ReelWindow};
use concat_project::doc::{to_document, DocumentSettings};
use concat_project::model::{MediaItem, MediaKind, Project};
use concat_project::Editor;

fn media(id: &str, seconds: f64) -> MediaItem {
    MediaItem {
        id: id.to_owned(),
        name: id.to_owned(),
        path: format!("/{id}.mp4"),
        kind: MediaKind::Video,
        width: Some(1080),
        height: Some(1920),
        duration: Some(seconds),
        ..MediaItem::default()
    }
}

fn editor() -> Editor {
    let mut project = Project::new();
    Arc::make_mut(&mut project.timelines[0]).video.rate_num = 30;
    Arc::make_mut(&mut project.timelines[0]).video.rate_den = 1;
    project.media = vec![media("m1", 6.0), media("m2", 6.0)];
    let settings = DocumentSettings {
        name: "Reel QA".to_owned(),
        width: 1080,
        height: 1920,
        rate_num: 30,
        rate_den: 1,
        ..Default::default()
    };
    Editor::from_document(&to_document(&settings, &project)).expect("opens")
}

fn windows() -> Vec<ReelWindow> {
    vec![
        ReelWindow { media_id: "m1".to_owned(), source_start: 0.0, frames: 45 },
        ReelWindow { media_id: "m2".to_owned(), source_start: 2.0, frames: 30 },
        ReelWindow { media_id: "m1".to_owned(), source_start: 3.0, frames: 36 },
    ]
}

#[test]
fn a_reel_is_one_clip_a_window_one_undo_and_the_lengths_it_was_given() {
    let mut editor = editor();
    let before = editor.project().clone();
    let id = editor
        .apply(Command::AssembleReel { windows: windows(), keep_audio: false })
        .expect("assembles")
        .created_id
        .expect("a timeline id");
    let project = editor.project();
    assert_eq!(project.timelines.len(), 2, "a new timeline, the old one kept");
    assert_eq!(project.media, before.media, "no media was rewritten");
    assert_eq!(project.timelines[0], before.timelines[0], "the old timeline is untouched");
    assert_eq!(project.active_timeline_id, id);
    let timeline = project.active();
    assert_eq!(timeline.clips.len(), 3);
    let placed: Vec<(f64, f64, f64)> = timeline
        .clips
        .iter()
        .map(|clip| (clip.start, clip.duration, clip.source_start))
        .collect();
    let expected = [(0.0, 1.5, 0.0), (1.5, 1.0, 2.0), (2.5, 1.2, 3.0)];
    for (placed, expected) in placed.iter().zip(expected) {
        assert!(
            (placed.0 - expected.0).abs() < 1e-9
                && (placed.1 - expected.1).abs() < 1e-9
                && (placed.2 - expected.2).abs() < 1e-9,
            "each clip sits where the windows put it: {placed:?} against {expected:?}"
        );
    }
    assert!(
        (timeline.duration() - 3.7).abs() < 1e-9,
        "the reel is as long as its windows: {}",
        timeline.duration()
    );
    assert!(timeline.clips.iter().all(|clip| clip.volume == 0.0), "muted as asked");
    assert!(editor.undo(), "one undo");
    assert_eq!(editor.project(), &before);
    assert!(editor.redo());
    assert_eq!(editor.project().active_timeline_id, id);
}

#[test]
fn a_window_past_the_end_of_its_source_is_refused_before_anything_changes() {
    let mut editor = editor();
    let before = editor.project().clone();
    let mut windows = windows();
    windows[2].source_start = 5.0; // 5.0 + 1.2 s is past the 6 s source
    assert!(
        editor.apply(Command::AssembleReel { windows, keep_audio: false }).is_err(),
        "a window that runs past its source is refused"
    );
    assert_eq!(editor.project(), &before, "and nothing was changed");
}

#[test]
fn a_window_shorter_than_a_frame_is_refused() {
    let mut editor = editor();
    let mut windows = windows();
    windows[0].frames = 0;
    assert!(editor.apply(Command::AssembleReel { windows, keep_audio: false }).is_err());
}
