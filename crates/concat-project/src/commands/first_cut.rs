// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bounded source-window assembly, not creative montage or genre detection.
use super::*;

/// The existing saved/requested duration limit used by First cut planning.
///
/// This is a pure validation helper, not proof of current file availability
/// or picture duration. Hosts must verify its result against current media.
pub fn source_bound(
    media: &MediaItem,
    source_durations: &std::collections::BTreeMap<String, f64>,
) -> Result<f64, CommandError> {
    let invalid = |reason: &str| CommandError::InvalidFirstCut {
        reason: reason.into(),
    };
    let saved = media
        .duration
        .filter(|d| d.is_finite() && *d > 0.0)
        .ok_or_else(|| invalid("video duration must be known and positive"))?;
    match source_durations.get(&media.id) {
        Some(bound) if bound.is_finite() && *bound > 0.0 => Ok(saved.min(*bound)),
        Some(_) => Err(invalid(
            "verified picture duration must be finite and positive",
        )),
        None if !source_durations.is_empty() => Err(invalid("a verified picture bound is missing")),
        None => Ok(saved),
    }
}

/// Build a separate editable timeline without changing existing timelines or media.
pub(super) fn apply(
    project: &mut Project,
    mint: &mut IdMint,
    media_ids: Vec<String>,
    source_durations: std::collections::BTreeMap<String, f64>,
    shot_seconds: f64,
    keep_audio: bool,
    center_sources: bool,
) -> Result<Outcome, CommandError> {
    let invalid = |reason: &str| CommandError::InvalidFirstCut {
        reason: reason.to_owned(),
    };
    if !(2..=200).contains(&media_ids.len()) {
        return Err(invalid("select 2..=200 videos or images"));
    }
    if !shot_seconds.is_finite() || !(0.25..=30.0).contains(&shot_seconds) {
        return Err(invalid("shot length must be 0.25..=30 seconds"));
    }
    let video = project.active().video;
    if !video.is_sane() {
        return Err(invalid("timeline frame settings are invalid"));
    }
    let rate = video.rate();
    let shot_frames = (shot_seconds * rate).floor() as u64;
    let minimum_frames = (MIN_CLIP_DURATION * rate).ceil().max(1.0) as u64;
    if shot_frames < minimum_frames {
        return Err(invalid("shot length is shorter than a supported frame"));
    }
    let mut seen = HashSet::new();
    let mut items = Vec::new();
    for id in media_ids {
        if !seen.insert(id.clone()) {
            return Err(invalid("each source may appear only once"));
        }
        let media = project.media_by_id(&id).ok_or(CommandError::MediaGone)?;
        if media.placeholder
            || media.path.is_empty()
            || media.width.unwrap_or(0) == 0
            || media.height.unwrap_or(0) == 0
        {
            return Err(invalid(
                "sources must be real picture media, not empty slots",
            ));
        }
        let (frames, source_frame) = match media.kind {
            MediaKind::Video => {
                let seconds = source_bound(media, &source_durations)?;
                let available = (seconds * rate).floor() as u64;
                let frames = available.min(shot_frames);
                let source_frame = if center_sources {
                    (available - frames) / 2
                } else {
                    0
                };
                (frames, source_frame)
            }
            MediaKind::Image => (shot_frames, 0),
            MediaKind::Audio => return Err(invalid("audio-only media cannot form a picture cut")),
        };
        if frames < minimum_frames {
            return Err(invalid(
                "a source is shorter than a supported timeline frame",
            ));
        }
        items.push((media.clone(), frames, source_frame));
    }
    // Validation is complete before minting or changing anything.
    let timeline_id = mint.next("tl");
    let track_id = mint.next("t");
    let name = next_numbered(
        "First cut",
        project.timelines.iter().map(|t| t.name.clone()),
    );
    let mut timeline = Timeline {
        id: timeline_id.clone(),
        name,
        video,
        tracks: vec![Track {
            id: track_id.clone(),
            ..Track::default()
        }],
        ..Timeline::default()
    };
    let mut at_frames = 0_u64;
    for (media, frames, source_frame) in items {
        let kind = match media.kind {
            MediaKind::Video => ClipKind::Video,
            _ => ClipKind::Image,
        };
        let mut clip = Clip::blank(
            mint.next("c"),
            track_id.clone(),
            kind,
            media.name.clone(),
            at_frames as f64 / rate,
            frames as f64 / rate,
        );
        clip.source_start = source_frame as f64 / rate;
        clip.media_id = media.id;
        clip.volume = if keep_audio { 1.0 } else { 0.0 };
        timeline.clips.push(Arc::new(clip));
        at_frames += frames;
    }
    project.timelines.push(Arc::new(timeline));
    project.active_timeline_id = timeline_id.clone();
    Ok(Outcome {
        created_id: Some(timeline_id),
        applied: true,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Editor;

    fn media(id: &str, seconds: f64) -> MediaItem {
        MediaItem {
            id: id.to_owned(),
            name: id.to_owned(),
            path: format!("/{id}.mp4"),
            kind: MediaKind::Video,
            width: Some(1920),
            height: Some(1080),
            duration: Some(seconds),
            ..MediaItem::default()
        }
    }
    fn settings() -> crate::doc::DocumentSettings {
        crate::doc::DocumentSettings {
            name: "First cut QA".into(),
            width: 1920,
            height: 1080,
            rate_num: 24,
            rate_den: 1,
            canvas: [0, 0, 0, 255],
        }
            ..Default::default()
    }
    fn fixture() -> Editor {
        let mut p = Project::new();
        Arc::make_mut(&mut p.timelines[0]).video.rate_num = 24;
        Arc::make_mut(&mut p.timelines[0]).video.rate_den = 1;
        p.media = vec![
            media("m100", 5.05),
            media("m101", 1.03),
            MediaItem {
                kind: MediaKind::Image,
                duration: None,
                ..media("m102", 0.0)
            },
        ];
        let mut e = Editor::from_document(&crate::doc::to_document(&settings(), &p)).unwrap();
        e.apply(Command::AddClip {
            media_id: "m100".into(),
            track_id: "T1".into(),
            start: 0.0,
            ripple: false,
        })
        .unwrap();
        e
    }
    fn command(seconds: f64, ids: &[&str]) -> Command {
        Command::AssembleFirstCut {
            source_durations: Default::default(),
            media_ids: ids.iter().map(|s| s.to_string()).collect(),
            shot_seconds: seconds,
            center_sources: false,
            keep_audio: false,
        }
    }
    #[test]
    fn first_cut_is_new_frame_aligned_editable_and_one_undo() {
        let mut e = fixture();
        let before = e.project().clone();
        let id = e
            .apply(command(2.0, &["m100", "m101"]))
            .unwrap()
            .created_id
            .unwrap();
        let p = e.project();
        assert_eq!(p.timelines.len(), 2);
        assert_eq!(p.media, before.media);
        assert_eq!(p.timelines[0], before.timelines[0]);
        assert_eq!(p.active_timeline_id, id);
        let t = p.active();
        assert_eq!(t.clips.len(), 2);
        assert_eq!(t.clips[0].duration, 2.0);
        assert_eq!(t.clips[1].duration, 24.0 / 24.0);
        assert_eq!(t.clips[1].start, 2.0);
        assert_eq!(t.clips[1].source_start, 0.0);
        assert_eq!(t.clips[1].volume, 0.0);
        assert!(e.undo());
        assert_eq!(e.project(), &before);
        assert!(e.redo());
        assert_eq!(e.project().active_timeline_id, id);
    }
    #[test]
    fn fresh_picture_bound_clamps_stale_audio_length_without_rewriting_media() {
        let mut e = fixture();
        let before = e.project().clone();
        e.apply(Command::AssembleFirstCut {
            media_ids: vec!["m100".into(), "m101".into()],
            source_durations: [("m100".into(), 4.7), ("m101".into(), 0.9)].into(),
            shot_seconds: 6.0,
            center_sources: false,
            keep_audio: true,
        })
        .unwrap();
        let p = e.project();
        assert_eq!(
            p.active().clips[0].duration,
            (4.7 * p.active().video.rate()).floor() / p.active().video.rate()
        );
        assert_eq!(
            p.active().clips[1].duration,
            (0.9 * p.active().video.rate()).floor() / p.active().video.rate()
        );
        assert_eq!(p.media, before.media);
        assert_eq!(p.timelines[0], before.timelines[0]);
        assert!(e.undo());
        assert_eq!(*e.project(), before);
    }

    #[test]
    fn picture_tail_regression_at_24fps_and_invalid_verified_bounds() {
        let mut p = Project::new();
        Arc::make_mut(&mut p.timelines[0]).video.rate_num = 24;
        Arc::make_mut(&mut p.timelines[0]).video.rate_den = 1;
        p.media = vec![media("m100", 5.758549), media("m101", 10.216009)];
        let before = p.clone();
        let mut mint = IdMint::default();
        apply(
            &mut p,
            &mut mint,
            vec!["m100".into(), "m101".into()],
            [("m100".into(), 5.7), ("m101".into(), 10.0)].into(),
            6.0,
            true,
            false,
        )
        .unwrap();
        assert_eq!(p.active().clips[0].duration, 136.0 / 24.0);
        assert_eq!(p.active().clips[1].start, 136.0 / 24.0);
        assert_eq!(p.active().clips[1].duration, 6.0);
        for bound in [f64::NAN, f64::INFINITY, 0.0, -1.0] {
            let mut p = before.clone();
            let mut mint = IdMint::default();
            assert!(
                apply(
                    &mut p,
                    &mut mint,
                    vec!["m100".into(), "m101".into()],
                    [("m100".into(), bound), ("m101".into(), 10.0)].into(),
                    6.0,
                    true,
                    false,
                )
                .is_err()
            );
            assert_eq!(p, before);
        }
        let mut p = before.clone();
        let mut mint = IdMint::default();
        assert!(
            apply(
                &mut p,
                &mut mint,
                vec!["m100".into(), "m101".into()],
                [("m100".into(), 5.7)].into(),
                6.0,
                true,
                false,
            )
            .is_err()
        );
        assert_eq!(p, before);
    }

    #[test]
    fn first_cut_rejects_bad_input_without_changing_project_or_mint() {
        let mut e = fixture();
        let before = e.project().clone();
        for c in [
            command(2.0, &[]),
            command(2.0, &["m100"]),
            command(2.0, &["m100", "m100"]),
            command(2.0, &["m100", "missing"]),
            command(0.0, &["m100", "m101"]),
            command(f64::NAN, &["m100", "m101"]),
        ] {
            assert!(e.apply(c).is_err());
            assert_eq!(e.project(), &before);
        }
        let mut a = before.clone();
        let mut b = before.clone();
        let mut ma = IdMint::default();
        let mut mb = ma.clone();
        assert!(
            apply(
                &mut a,
                &mut ma,
                vec!["m100".into(), "missing".into()],
                Default::default(),
                2.0,
                true,
                false,
            )
            .is_err()
        );
        assert_eq!(ma.next("test"), mb.next("test"));
        assert_eq!(a, b);
        b.media[0].placeholder = true;
        assert!(
            apply(
                &mut b,
                &mut mb,
                vec!["m100".into(), "m101".into()],
                Default::default(),
                2.0,
                true,
                false,
            )
            .is_err()
        );
    }
    #[test]
    fn first_cut_stills_sound_and_document_roundtrip() {
        let mut e = fixture();
        e.apply(Command::AssembleFirstCut {
            source_durations: Default::default(),
            media_ids: vec!["m102".into(), "m100".into()],
            shot_seconds: 2.0,
            center_sources: false,
            keep_audio: true,
        })
        .unwrap();
        assert_eq!(e.project().active().clips[0].kind, ClipKind::Image);
        assert_eq!(e.project().active().clips[0].duration, 2.0);
        assert_eq!(e.project().active().clips[1].volume, 1.0);
        let doc = e.to_document(&settings());
        let reopened = Editor::from_document(&doc).unwrap();
        assert_eq!(reopened.project().active(), e.project().active());
        assert_eq!(reopened.project().media, e.project().media);
    }
    #[test]
    fn first_cut_rejects_unknown_audio_short_or_nonfinite_sources() {
        for replacement in [
            MediaItem {
                duration: None,
                ..media("m100", 0.0)
            },
            MediaItem {
                kind: MediaKind::Audio,
                ..media("m100", 4.0)
            },
            media("m100", 0.001),
            media("m100", f64::INFINITY),
        ] {
            let mut p = Project::new();
            p.media = vec![replacement, media("m101", 5.0)];
            let before = p.clone();
            let mut mint = IdMint::default();
            assert!(
                apply(
                    &mut p,
                    &mut mint,
                    vec!["m100".into(), "m101".into()],
                    Default::default(),
                    2.0,
                    true,
                    false,
                )
                .is_err()
            );
            // Infinity is comparable; no NaNs are stored in this fixture.
            assert_eq!(p, before);
        }
    }
    #[test]
    fn centered_windows_are_frame_bounded_and_originals_unchanged() {
        let mut e = fixture();
        let before = e.project().clone();
        e.apply(Command::AssembleFirstCut {
            media_ids: vec!["m100".into(), "m101".into(), "m102".into()],
            source_durations: [("m100".into(), 4.7), ("m101".into(), 0.9)].into(),
            shot_seconds: 2.0,
            keep_audio: true,
            center_sources: true,
        })
        .unwrap();
        let p = e.project();
        let t = p.active();
        assert_eq!(t.clips[0].source_start, 32.0 / 24.0);
        assert_eq!(t.clips[0].duration, 2.0);
        assert_eq!(t.clips[1].source_start, 0.0);
        assert_eq!(t.clips[1].duration, 21.0 / 24.0);
        assert_eq!(t.clips[2].source_start, 0.0);
        assert_eq!(t.clips[2].duration, 2.0);
        assert_eq!(p.media, before.media);
        assert_eq!(p.timelines[0], before.timelines[0]);
        let after = p.clone();
        let reopened = Editor::from_document(&e.to_document(&settings())).unwrap();
        assert_eq!(reopened.project(), &after);
        assert!(e.undo());
        assert_eq!(e.project(), &before);
        assert!(e.redo());
        assert_eq!(e.project(), &after);
    }

    #[test]
    fn centered_short_tail_uses_only_whole_available_frames() {
        let mut e = fixture();
        e.apply(Command::AssembleFirstCut {
            media_ids: vec!["m100".into(), "m101".into()],
            source_durations: [("m100".into(), 5.7), ("m101".into(), 1.03)].into(),
            shot_seconds: 0.25,
            keep_audio: false,
            center_sources: true,
        })
        .unwrap();
        for clip in &e.project().active().clips {
            let source = e.project().media_by_id(&clip.media_id).unwrap();
            let available = (source.duration.unwrap() * 24.0).floor();
            let frame = clip.source_start * 24.0;
            assert!((frame - frame.round()).abs() < 1e-9);
            assert!(frame >= 0.0);
            assert!(frame + clip.duration * 24.0 <= available);
            assert_eq!(clip.volume, 0.0);
        }
    }

    #[test]
    fn legacy_first_cut_commands_default_to_source_heads() {
        let c = command(2.0, &["m100", "m101"]);
        let mut v = serde_json::to_value(c).unwrap();
        let object = v.as_object_mut().unwrap();
        object.remove("center_sources");
        object.remove("centerSources");
        let c: Command = serde_json::from_value(v).unwrap();
        let mut e = fixture();
        e.apply(c).unwrap();
        assert!(
            e.project()
                .active()
                .clips
                .iter()
                .all(|c| c.source_start == 0.0)
        );
    }
}
