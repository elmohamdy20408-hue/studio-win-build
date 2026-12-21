// SPDX-License-Identifier: AGPL-3.0-or-later
//! Host-boundary failure tests, not native or artifact qualification.
use super::*;
use concat_project::commands::PaperCutShot;
use concat_project::model::{MediaItem, MediaKind};

pub(super) fn fixture() -> (tempfile::TempDir, Session) {
    let folder = tempfile::tempdir().unwrap();
    let settings = DocumentSettings {
        name: "Assembly guard unit fixture".into(),
        width: 1920,
        height: 1080,
        rate_num: 24,
        rate_den: 1,
        canvas: [0, 0, 0, 255],
            ..Default::default()
    };
    let mut project = Project::new();
    project.media = ["m10", "m11"]
        .into_iter()
        .map(|id| MediaItem {
            id: id.into(),
            name: "Missing camera unit fixture".into(),
            path: folder
                .path()
                .join(format!("{id}.mp4"))
                .to_string_lossy()
                .into_owned(),
            kind: MediaKind::Video,
            duration: Some(10.0),
            width: Some(1920),
            height: Some(1080),
            ..Default::default()
        })
        .collect();
    let editor =
        Editor::from_document(&concat_project::doc::to_document(&settings, &project)).unwrap();
    let session = Session {
        path: folder.path().to_string_lossy().into_owned(),
        settings,
        editor,
        upgraded: Vec::new(),
        retired: Default::default(),
    };
    (folder, session)
}
fn paper() -> Command {
    Command::AssemblePaperCut {
        shots: vec![PaperCutShot {
            media_id: "m10".into(),
            source_in: 0.0,
            source_out: 1.0,
            rationale: String::new(),
        }],
        keep_audio: false,
    }
}
fn rename(session: &Session, name: &str) -> Command {
    Command::RenameTimeline {
        timeline_id: session.project().active_timeline_id.clone(),
        name: name.into(),
    }
}

#[test]
fn session_refuses_all_three_assemblies_when_current_picture_is_unverifiable() {
    let Command::AssemblePaperCut { shots, .. } = paper() else {
        unreachable!()
    };
    for command in [
        paper(),
        Command::AssembleCropFlash { shots },
        Command::AssembleFirstCut {
            media_ids: vec!["m10".into(), "m11".into()],
            source_durations: Default::default(),
            shot_seconds: 2.0,
            keep_audio: false,
            center_sources: true,
        },
    ] {
        let (_folder, mut session) = fixture();
        let before = session.project().clone();
        let error = session
            .apply(command)
            .err()
            .expect("missing picture must refuse");
        assert!(error.contains("current picture duration"));
        assert_eq!(session.project(), &before);
        assert!(!session.view().can_undo);
        assert!(!session.view().can_redo);
        assert!(!error.contains("m10.mp4"));
    }
}

#[test]
fn session_nested_failure_keeps_project_and_existing_redo() {
    let (folder, mut session) = fixture();
    session.apply(rename(&session, "Before refusal")).unwrap();
    session.apply(rename(&session, "Retained redo")).unwrap();
    session.undo();
    let before = session.project().clone();
    let old = session.view();
    let error = session
        .apply(Command::Batch {
            commands: vec![
                Command::AddTimeline,
                Command::Batch {
                    commands: vec![
                        Command::UpdateMediaPath {
                            media_id: "m10".into(),
                            new_path: folder
                                .path()
                                .join("relinked-missing.mp4")
                                .to_string_lossy()
                                .into_owned(),
                        },
                        paper(),
                    ],
                },
            ],
        })
        .err()
        .expect("nested assembly must not bypass the host guard");
    assert!(error.contains("current picture duration"));
    assert_eq!(session.project(), &before);
    assert_eq!(session.view().can_undo, old.can_undo);
    assert_eq!(session.view().can_redo, old.can_redo);
    session.redo();
    assert_eq!(session.project().active().name, "Retained redo");
}

#[test]
#[ignore = "requires an explicitly selected real camera fixture; not native qualification"]
fn real_camera_picture_bounds_refuse_stale_metadata_without_clamping() {
    use sha2::{Digest, Sha256};
    use std::io::Read;
    fn file_hash(path: &str) -> String {
        let mut file = std::fs::File::open(path).unwrap();
        let mut digest = Sha256::new();
        let mut buffer = [0u8; 65536];
        loop {
            let count = file.read(&mut buffer).unwrap();
            if count == 0 {
                break;
            }
            digest.update(&buffer[..count]);
        }
        format!("{:x}", digest.finalize())
    }
    let path = std::env::var("ELMO_REAL_PICTURE_FIXTURE")
        .expect("select a real camera fixture explicitly");
    let hash_before = file_hash(&path);
    let actual = crate::media::probe(&path)
        .unwrap()
        .video
        .unwrap()
        .duration
        .unwrap();
    assert!(actual.is_finite() && actual >= 1.0);
    let (_folder, mut template) = fixture();
    let mut project = template.project().clone();
    for media in &mut project.media {
        media.path = path.clone();
        media.duration = Some(actual + 2.0); // Deliberately stale unit metadata, never written to the source.
    }
    let document = concat_project::doc::to_document(&template.settings, &project);
    let rate = project.active().video.rate();
    let bad_out = ((actual * rate).floor() + 1.0) / rate;
    let good_out = (actual * rate).floor() / rate;
    let shot = |out| PaperCutShot {
        media_id: "m10".into(),
        source_in: 0.0,
        source_out: out,
        rationale: String::new(),
    };
    let paper = |out| Command::AssemblePaperCut {
        shots: vec![shot(out)],
        keep_audio: false,
    };
    let crop = |out| Command::AssembleCropFlash {
        shots: vec![shot(out)],
    };
    let first = |fresh| Command::AssembleFirstCut {
        media_ids: vec!["m10".into(), "m11".into()],
        source_durations: if fresh {
            [("m10".into(), actual), ("m11".into(), actual)].into()
        } else {
            Default::default()
        },
        shot_seconds: actual.min(30.0),
        keep_audio: false,
        center_sources: true,
    };
    for (invalid, valid) in [
        (paper(bad_out), paper(good_out)),
        (crop(bad_out), crop(good_out)),
        (first(false), first(true)),
    ] {
        // This is the former host route: pure core accepts plausible saved metadata.
        let mut pure = Editor::from_document(&document).unwrap();
        pure.apply(invalid.clone()).unwrap();
        assert!(
            pure.project()
                .active()
                .clips
                .iter()
                .any(|clip| clip.source_start + clip.duration > actual)
        );
        template.editor = Editor::from_document(&document).unwrap();
        let before = template.project().clone();
        assert!(template.apply(invalid).is_err());
        assert_eq!(template.project(), &before);
        assert!(!template.view().can_undo);
        template.apply(valid).unwrap();
        let after = template.project().clone();
        assert_eq!(after.media, before.media);
        assert_eq!(
            &after.timelines[..before.timelines.len()],
            &before.timelines
        );
        assert!(
            after
                .active()
                .clips
                .iter()
                .all(|clip| clip.source_start + clip.duration <= actual)
        );
        template.undo();
        assert_eq!(template.project(), &before);
        assert!(!template.view().can_undo);
        template.redo();
        assert_eq!(template.project(), &after);
    }
    assert_eq!(file_hash(&path), hash_before);
    println!(
        "real-camera host regression: picture_duration={actual:?}, rate={rate:?}, source_sha256={hash_before}, pure_core_overshoots=3, host_refusals=3, valid_host_assemblies=3, undo_redo_pairs=3, source_unchanged=true; no native UI or export claim"
    );
}
