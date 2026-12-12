// SPDX-License-Identifier: AGPL-3.0-or-later
//! Ordinary host-boundary tests with an embedded synthetic file, never native qualification.
use super::*;
use concat_project::commands::PaperCutShot;
use concat_project::model::MediaKind;

const PICTURE: &[u8] = include_bytes!("../assets/assembly-picture-unit.mp4");

fn fixture() -> (tempfile::TempDir, Session) {
    let (folder, mut session) = super::assembly_preflight_tests::fixture();
    let path = folder.path().join("unit-picture.mp4");
    std::fs::write(&path, PICTURE).unwrap();
    let mut project = session.project().clone();
    let video = &mut std::sync::Arc::make_mut(&mut project.timelines[0]).video;
    video.rate_num = 24;
    video.rate_den = 1;
    for media in &mut project.media {
        media.path = path.to_string_lossy().into_owned();
        media.name = "Generated blue unit fixture".into();
        media.duration = Some(3.0); // Intentionally longer than the one-second picture.
        media.width = Some(64);
        media.height = Some(48);
    }
    session.editor = Editor::from_document(&concat_project::doc::to_document(
        &session.settings,
        &project,
    ))
    .unwrap();
    (folder, session)
}

fn shot(id: &str, out: f64) -> PaperCutShot {
    PaperCutShot {
        media_id: id.into(),
        source_in: 0.0,
        source_out: out,
        rationale: String::new(),
    }
}

fn first(fresh: bool) -> Command {
    Command::AssembleFirstCut {
        media_ids: vec!["m10".into(), "m11".into()],
        source_durations: if fresh {
            [("m10".into(), 1.0), ("m11".into(), 1.0)].into()
        } else {
            Default::default()
        },
        shot_seconds: 0.5,
        keep_audio: false,
        center_sources: false,
    }
}

#[test]
fn embedded_picture_success_for_each_assembly_has_one_exact_undo_redo() {
    for command in [
        Command::AssemblePaperCut {
            shots: vec![shot("m10", 1.0)],
            keep_audio: false,
        },
        Command::AssembleCropFlash {
            shots: vec![shot("m10", 1.0)],
        },
        first(true),
    ] {
        let expected_ranges = match &command {
            Command::AssembleFirstCut { .. } => vec![(0.0, 0.5), (0.0, 0.5)],
            Command::AssembleCropFlash { .. } => vec![(0.0, 1.0), (9.0 / 24.0, 6.0 / 24.0)],
            _ => vec![(0.0, 1.0)],
        };
        let (_folder, mut session) = fixture();
        let summary = crate::media::probe(&session.project().media[0].path).unwrap();
        let video = summary.video.unwrap();
        assert_eq!(video.duration, Some(1.0));
        assert_eq!((video.width, video.height), (64, 48));
        assert_eq!(video.frame_rate, 24.0);
        assert_eq!(video.frame_rate_fraction, "24/1");
        assert_eq!(video.codec, "h264");
        let before = session.document();
        let original = session.project().clone();
        session.apply(command).unwrap();
        let after = session.document();
        assert_ne!(after, before);
        assert_eq!(session.project().media, original.media);
        assert_eq!(
            session.project().timelines.len(),
            original.timelines.len() + 1
        );
        assert_eq!(
            &session.project().timelines[..original.timelines.len()],
            &original.timelines
        );
        let actual_ranges = session
            .project()
            .active()
            .clips
            .iter()
            .map(|clip| (clip.source_start, clip.duration))
            .collect::<Vec<_>>();
        assert_eq!(actual_ranges, expected_ranges);
        session.undo();
        assert_eq!(session.document(), before);
        assert!(!session.can_undo());
        session.redo();
        assert_eq!(session.document(), after);
        assert!(!session.can_redo());
        assert_eq!(std::fs::read(&original.media[0].path).unwrap(), PICTURE);
    }
}

#[test]
fn stale_leading_window_is_conservatively_refused_until_explicit_bounds_are_fresh() {
    let (_folder, mut session) = fixture();
    let before = session.document();
    // A short leading window fits, but the declared plan still carries a stale bound.
    let mut pure = Editor::from_document(&before).unwrap();
    pure.apply(first(false)).unwrap();
    assert!(
        pure.project()
            .active()
            .clips
            .iter()
            .all(|clip| { clip.source_start == 0.0 && clip.duration == 0.5 })
    );
    let error = session
        .apply(first(false))
        .err()
        .expect("stale plan must refuse");
    assert!(error.contains("retry with freshly probed bounds"));
    assert_eq!(session.document(), before);
    assert!(!session.can_undo());
    assert!(!session.can_redo());
    session.apply(first(true)).unwrap();
    assert!(
        session
            .project()
            .active()
            .clips
            .iter()
            .all(|clip| { clip.source_start == 0.0 && clip.duration == 0.5 })
    );
}

#[test]
fn batch_add_then_nested_assembly_uses_the_new_media_and_is_atomic() {
    for out in [2.0, 1.0] {
        let (folder, mut session) = fixture();
        let path = folder.path().join("new-unit-picture.mp4");
        std::fs::write(&path, PICTURE).unwrap();
        let mut item = crate::media::probe(&path.to_string_lossy())
            .unwrap()
            .to_new_media();
        item.duration = Some(3.0); // The staged import is deliberately stale too.
        let add = Command::AddMedia { item };
        let before = session.document();
        let original = session.project().clone();
        // Derive the minted identity from the same starting editor, not a hardcoded id.
        let mut prediction = Editor::from_document(&before).unwrap();
        let id = prediction.apply(add.clone()).unwrap().created_id.unwrap();
        let result = session.apply(Command::Batch {
            commands: vec![
                add.clone(),
                Command::Batch {
                    commands: vec![Command::AssemblePaperCut {
                        shots: vec![shot(&id, out)],
                        keep_audio: false,
                    }],
                },
            ],
        });
        if out > 1.0 {
            assert!(
                result
                    .err()
                    .expect("staged overrun must refuse")
                    .contains("current picture duration")
            );
            assert_eq!(session.document(), before);
            assert!(!session.can_undo());
            assert!(!session.can_redo());
            // Failed staged work does not make a consumed identity reusable.
            let next = session.apply(add).unwrap().created_id.unwrap();
            let number = |value: &str| value.strip_prefix('m').unwrap().parse::<u64>().unwrap();
            assert!(number(&next) > number(&id));
            assert!(session.project().media.iter().any(|media| media.id == next));
            session.undo();
            assert_eq!(session.document(), before);
        } else {
            result.unwrap();
            let after = session.document();
            assert_eq!(session.project().media.len(), original.media.len() + 1);
            assert_eq!(session.project().active().clips[0].media_id, id);
            assert!(session.project().media.iter().any(|media| media.id == id));
            session.undo();
            assert_eq!(session.document(), before);
            assert!(!session.can_undo());
            session.redo();
            assert_eq!(session.document(), after);
            assert!(!session.can_redo());
        }
        assert_eq!(std::fs::read(path).unwrap(), PICTURE);
    }
}

// Minimal generated PCM, no downloaded audio, encoder process or new binary asset.
fn silent_wav() -> Vec<u8> {
    let data_len = 1600u32; // 800 mono 16-bit samples at 8 kHz, one tenth second.
    let mut bytes = Vec::new();
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&(36 + data_len).to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt ");
    bytes.extend_from_slice(&16u32.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&8000u32.to_le_bytes());
    bytes.extend_from_slice(&16000u32.to_le_bytes());
    bytes.extend_from_slice(&2u16.to_le_bytes());
    bytes.extend_from_slice(&16u16.to_le_bytes());
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&data_len.to_le_bytes());
    bytes.resize(44 + data_len as usize, 0);
    bytes
}

#[test]
fn session_core_rejects_missing_or_zero_image_dimensions_after_host_existence_passes() {
    for dimensions in [
        (None, Some(48)),
        (Some(64), None),
        (Some(0), Some(48)),
        (Some(64), Some(0)),
        (Some(64), Some(48)),
    ] {
        let (folder, mut session) = fixture();
        let path = folder.path().join("existing-image.jpg");
        let image = include_bytes!("../assets/card-still.jpg");
        std::fs::write(&path, image).unwrap();
        let mut project = session.project().clone();
        for media in &mut project.media {
            media.kind = MediaKind::Image;
            media.path = path.to_string_lossy().into_owned();
            media.duration = None;
            media.width = dimensions.0;
            media.height = dimensions.1;
        }
        session.editor = Editor::from_document(&concat_project::doc::to_document(
            &session.settings,
            &project,
        ))
        .unwrap();
        let before = session.document();
        let command = first(false);
        crate::assembly_preflight::verify(session.project(), &command).unwrap();
        let result = session.apply(command);
        if dimensions == (Some(64), Some(48)) {
            result.unwrap();
            assert_eq!(session.project().active().clips.len(), 2);
            session.undo();
            assert_eq!(session.document(), before);
        } else {
            assert!(
                result
                    .err()
                    .expect("invalid image dimensions must refuse")
                    .contains("sources must be real picture media")
            );
            assert_eq!(session.document(), before);
            assert!(!session.can_undo());
            assert!(!session.can_redo());
        }
        assert_eq!(std::fs::read(path).unwrap(), image);
    }
}

#[test]
fn real_probe_missing_video_unknown_picture_duration_and_unreadable_files_refuse() {
    enum Case {
        AudioOnly,
        UnknownPicture,
        Unreadable,
    }
    for (case, name, bytes) in [
        (Case::AudioOnly, "audio.wav", silent_wav()),
        (
            Case::UnknownPicture,
            "untimed-picture.h264",
            include_bytes!("../assets/assembly-picture-unit.h264").to_vec(),
        ),
        (Case::Unreadable, "truncated.mp4", PICTURE[..32].to_vec()),
    ] {
        for command in [
            Command::AssemblePaperCut {
                shots: vec![shot("m10", 1.0)],
                keep_audio: false,
            },
            Command::AssembleCropFlash {
                shots: vec![shot("m10", 1.0)],
            },
            first(true),
        ] {
            let (folder, mut session) = fixture();
            let path = folder.path().join(name);
            std::fs::write(&path, &bytes).unwrap();
            let result = crate::media::probe(&path.to_string_lossy());
            match case {
                Case::AudioOnly => {
                    let summary = result.unwrap();
                    assert!(summary.video.is_none());
                    assert!(summary.audio.is_some());
                    assert_eq!(summary.duration, Some(0.1));
                }
                Case::UnknownPicture => {
                    assert_eq!(result.unwrap().video.unwrap().duration, None);
                }
                Case::Unreadable => assert!(result.is_err()),
            }
            // Deliberately stale classification: the actual file is not timed video.
            let mut project = session.project().clone();
            for media in &mut project.media {
                media.path = path.to_string_lossy().into_owned();
            }
            session.editor = Editor::from_document(&concat_project::doc::to_document(
                &session.settings,
                &project,
            ))
            .unwrap();
            let before = session.document();
            assert!(
                session
                    .apply(command)
                    .err()
                    .expect("unverifiable picture must refuse")
                    .contains("current picture duration")
            );
            assert_eq!(session.document(), before);
            assert!(!session.can_undo());
            assert!(!session.can_redo());
            assert_eq!(std::fs::read(path).unwrap(), bytes);
        }
    }
}

#[test]
fn successive_assemblies_reprobe_when_a_temporary_source_is_replaced() {
    let (_folder, mut session) = fixture();
    let path = session.project().media[0].path.clone();
    let command = Command::AssemblePaperCut {
        shots: vec![shot("m10", 1.0)],
        keep_audio: false,
    };
    let before = session.document();
    session.apply(command.clone()).unwrap();
    let after = session.document();
    // This replaces this test's temporary copy only, never the repository asset.
    let replacement = silent_wav();
    std::fs::write(&path, &replacement).unwrap();
    assert!(crate::media::probe(&path).unwrap().video.is_none());
    assert!(
        session
            .apply(command)
            .err()
            .expect("must not reuse the old picture bound")
            .contains("current picture duration")
    );
    assert_eq!(session.document(), after);
    assert!(session.can_undo());
    assert!(!session.can_redo());
    session.undo();
    assert_eq!(session.document(), before);
    assert!(!session.can_undo());
    session.redo(); // History replay is not a new assembly preflight claim.
    assert_eq!(session.document(), after);
    assert_eq!(std::fs::read(path).unwrap(), replacement);
}
