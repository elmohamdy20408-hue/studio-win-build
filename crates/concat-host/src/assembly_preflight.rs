// SPDX-License-Identifier: AGPL-3.0-or-later
//! Current-file checks at the host boundary, never editorial selection or repair.
use concat_project::commands::{Command, CommandError};
use concat_project::model::{MediaKind, Project};
use std::collections::{HashMap, HashSet};

pub(crate) fn verify(project: &Project, command: &Command) -> Result<(), CommandError> {
    verify_with(project, command, &mut |path| {
        crate::media::probe(path)
            .ok()
            .and_then(|summary| summary.video)
            .and_then(|video| video.duration)
            .ok_or(())
    })
}

fn verify_with(
    project: &Project,
    command: &Command,
    probe: &mut impl FnMut(&str) -> Result<f64, ()>,
) -> Result<(), CommandError> {
    let paper_error = |reason: &str| CommandError::InvalidPaperCut {
        reason: reason.into(),
    };
    let first_error = |reason: &str| CommandError::InvalidFirstCut {
        reason: reason.into(),
    };
    // This cache lasts one leaf only. A later relink or replacement, even in
    // the same batch, must trigger a new current-file check.
    let mut bounds = HashMap::<String, f64>::new();
    let mut picture_bound = |path: &str| -> Result<f64, ()> {
        if let Some(bound) = bounds.get(path) {
            return Ok(*bound);
        }
        let bound = probe(path)?;
        if !bound.is_finite() || bound <= 0.0 {
            return Err(());
        }
        bounds.insert(path.to_owned(), bound);
        Ok(bound)
    };
    match command {
        Command::AssemblePaperCut { shots, .. } | Command::AssembleCropFlash { shots } => {
            if shots.is_empty() || shots.len() > 200 {
                return Err(paper_error("provide 1..=200 deliberate source ranges"));
            }
            if matches!(command, Command::AssembleCropFlash { .. }) && shots.len() != 1 {
                return Err(paper_error(
                    "crop-flash spike needs exactly one source range",
                ));
            }
            for shot in shots {
                let media = project
                    .media_by_id(&shot.media_id)
                    .ok_or(CommandError::MediaGone)?;
                if media.placeholder || media.path.is_empty() || media.kind != MediaKind::Video {
                    return Err(paper_error(
                        "each range must reference existing picture video",
                    ));
                }
                let actual = picture_bound(&media.path).map_err(|_| paper_error(
                    "could not verify a planned source's current picture duration; no cut was created"
                ))?;
                if !shot.source_out.is_finite() || shot.source_out > actual {
                    return Err(paper_error(
                        "a planned out-point exceeds current picture duration; no cut was created",
                    ));
                }
            }
        }
        Command::AssembleFirstCut {
            media_ids,
            source_durations,
            ..
        } => {
            if !(2..=200).contains(&media_ids.len()) {
                return Err(first_error("select 2..=200 videos or images"));
            }
            let mut seen = HashSet::new();
            for id in media_ids {
                if !seen.insert(id) {
                    return Err(first_error("each source may appear only once"));
                }
                let media = project.media_by_id(id).ok_or(CommandError::MediaGone)?;
                if media.placeholder || media.path.is_empty() {
                    return Err(first_error(
                        "sources must be real picture media, not empty slots",
                    ));
                }
                match media.kind {
                    MediaKind::Video => {
                        // Reuse the core's exact saved/requested limit. Never
                        // silently shorten, re-center or rewrite a plan.
                        let planned_bound = concat_project::commands::first_cut_source_bound(
                            media,
                            source_durations,
                        )?;
                        let actual = picture_bound(&media.path).map_err(|_| first_error(
                            "could not verify a selected video's current picture duration; no cut was created"
                        ))?;
                        if planned_bound > actual {
                            return Err(first_error(
                                "planned source duration exceeds current picture duration; retry with freshly probed bounds; no cut was created",
                            ));
                        }
                    }
                    MediaKind::Image => {
                        if !std::path::Path::new(&media.path).is_file() {
                            return Err(first_error(
                                "a selected image is missing; no cut was created",
                            ));
                        }
                    }
                    MediaKind::Audio => {
                        return Err(first_error("audio-only media cannot form a picture cut"));
                    }
                }
            }
        }
        // Batch containers are walked by concat-project against staged state.
        // Other commands keep their existing behavior without any probe.
        _ => {}
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use concat_project::commands::PaperCutShot;
    use concat_project::model::MediaItem;

    fn fixture() -> Project {
        let mut project = Project::new();
        project.media = ["m10", "m11"]
            .into_iter()
            .map(|id| MediaItem {
                id: id.into(),
                name: "Camera".into(),
                path: format!("/{id}.mp4"),
                kind: MediaKind::Video,
                duration: Some(10.0),
                width: Some(1920),
                height: Some(1080),
                ..Default::default()
            })
            .collect();
        project
    }
    fn shot(out: f64) -> PaperCutShot {
        PaperCutShot {
            media_id: "m10".into(),
            source_in: 0.0,
            source_out: out,
            rationale: String::new(),
        }
    }
    fn paper(shots: Vec<PaperCutShot>) -> Command {
        Command::AssemblePaperCut {
            shots,
            keep_audio: false,
        }
    }
    fn first(bounds: &[(&str, f64)]) -> Command {
        Command::AssembleFirstCut {
            media_ids: vec!["m10".into(), "m11".into()],
            source_durations: bounds
                .iter()
                .map(|(id, value)| ((*id).into(), *value))
                .collect(),
            shot_seconds: 2.0,
            keep_audio: false,
            center_sources: true,
        }
    }

    #[test]
    fn actual_picture_not_saved_or_audio_length_controls_explicit_ranges() {
        let project = fixture();
        for command in [
            paper(vec![shot(6.0)]),
            Command::AssembleCropFlash {
                shots: vec![shot(6.0)],
            },
        ] {
            assert!(verify_with(&project, &command, &mut |_| Ok(5.0)).is_err());
        }
        assert!(verify_with(&project, &paper(vec![shot(5.0)]), &mut |_| Ok(5.0)).is_ok());
        assert_eq!(project.media[0].duration, Some(10.0));
    }
    #[test]
    fn unavailable_unknown_nonfinite_or_nonpositive_picture_fails_closed() {
        for answer in [Err(()), Ok(f64::NAN), Ok(f64::INFINITY), Ok(0.0), Ok(-1.0)] {
            assert!(verify_with(&fixture(), &paper(vec![shot(1.0)]), &mut |_| answer).is_err());
            assert!(verify_with(&fixture(), &first(&[]), &mut |_| answer).is_err());
        }
    }
    #[test]
    fn repeated_ranges_are_preserved_but_one_leaf_probes_each_path_once() {
        let command = paper(vec![shot(1.0), shot(2.0), shot(1.0)]);
        let original = command.clone();
        let mut calls = 0;
        verify_with(&fixture(), &command, &mut |_| {
            calls += 1;
            Ok(10.0)
        })
        .unwrap();
        assert_eq!(calls, 1);
        assert_eq!(command, original);
    }
    #[test]
    fn first_cut_does_not_accept_stale_or_false_bounds_or_repair_timing() {
        let project = fixture();
        for command in [first(&[]), first(&[("m10", 9.0), ("m11", 9.0)])] {
            let original = command.clone();
            assert!(verify_with(&project, &command, &mut |_| Ok(5.0)).is_err());
            assert_eq!(command, original);
        }
        for command in [
            first(&[("m10", 5.0), ("m11", 5.0)]),
            first(&[("m10", 2.0), ("m11", 3.0)]),
        ] {
            let original = command.clone();
            verify_with(&project, &command, &mut |_| Ok(5.0)).unwrap();
            assert_eq!(command, original);
        }
        verify_with(&project, &first(&[]), &mut |_| Ok(10.0)).unwrap();
    }
    #[test]
    fn incomplete_or_invalid_explicit_first_cut_bounds_are_not_filled() {
        for bounds in [
            vec![("m10", 2.0)],
            vec![("m10", f64::NAN), ("m11", 2.0)],
            vec![("m10", 0.0), ("m11", 2.0)],
            vec![("m10", -1.0), ("m11", 2.0)],
        ] {
            assert!(verify_with(&fixture(), &first(&bounds), &mut |_| Ok(10.0)).is_err());
        }
    }
    #[test]
    fn excessive_counts_and_nonassembly_edits_do_not_probe() {
        for command in [
            paper(vec![]),
            paper(vec![shot(1.0); 201]),
            Command::AssembleCropFlash {
                shots: vec![shot(1.0); 2],
            },
        ] {
            assert!(
                verify_with(&fixture(), &command, &mut |_| panic!(
                    "invalid count must not probe"
                ))
                .is_err()
            );
        }
        verify_with(&fixture(), &Command::AddTimeline, &mut |_| {
            panic!("ordinary edit must not probe")
        })
        .unwrap();
        let mut too_many = first(&[]);
        let Command::AssembleFirstCut { media_ids, .. } = &mut too_many else {
            unreachable!()
        };
        *media_ids = vec!["m10".into(); 201];
        assert!(
            verify_with(&fixture(), &too_many, &mut |_| panic!(
                "invalid count must not probe"
            ))
            .is_err()
        );
    }
    #[test]
    fn placeholder_missing_and_audio_sources_are_refused_without_inventing_media() {
        for kind in [MediaKind::Audio, MediaKind::Image] {
            let mut project = fixture();
            project.media[0].kind = kind;
            assert!(
                verify_with(&project, &paper(vec![shot(1.0)]), &mut |_| panic!(
                    "not video"
                ))
                .is_err()
            );
        }
        let mut project = fixture();
        project.media[0].placeholder = true;
        assert!(
            verify_with(&project, &paper(vec![shot(1.0)]), &mut |_| panic!(
                "placeholder"
            ))
            .is_err()
        );
        project.media.clear();
        assert_eq!(
            verify_with(&project, &paper(vec![shot(1.0)]), &mut |_| panic!(
                "missing"
            )),
            Err(CommandError::MediaGone)
        );
    }
    #[test]
    fn first_cut_checks_existing_and_missing_images_without_a_video_probe() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("unit-image.jpg");
        std::fs::write(&path, include_bytes!("../assets/card-still.jpg")).unwrap();
        let mut project = fixture();
        for media in &mut project.media {
            media.kind = MediaKind::Image;
            media.path = path.to_string_lossy().into_owned();
            media.duration = None;
        }
        verify_with(&project, &first(&[]), &mut |_| {
            panic!("still images must not trigger a video-duration probe")
        })
        .unwrap();
        // Shape checks remain the core's job, rather than a second host validator.
        project.media[0].width = None;
        verify_with(&project, &first(&[]), &mut |_| panic!("not video")).unwrap();
        project.media[0].path = folder
            .path()
            .join("missing.jpg")
            .to_string_lossy()
            .into_owned();
        let error = verify_with(&project, &first(&[]), &mut |_| panic!("not video"))
            .expect_err("missing still must refuse");
        assert!(error.to_string().contains("selected image is missing"));
    }
    #[test]
    fn each_leaf_checks_the_relinked_path_again() {
        let mut project = fixture();
        let mut paths = Vec::new();
        let mut probe = |path: &str| {
            paths.push(path.to_owned());
            Ok(10.0)
        };
        verify_with(&project, &paper(vec![shot(1.0)]), &mut probe).unwrap();
        project.media[0].path = "/relinked.mp4".into();
        verify_with(&project, &paper(vec![shot(1.0)]), &mut probe).unwrap();
        assert_eq!(paths, ["/m10.mp4", "/relinked.mp4"]);
    }
}
