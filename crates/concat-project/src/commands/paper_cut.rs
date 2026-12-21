// SPDX-License-Identifier: AGPL-3.0-or-later
//! Source-bound editorial assembly. Plans carry explicit ranges and reasons.
use super::*;

/// One deliberate selection from an existing source video.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PaperCutShot {
    /// Existing video media identifier, never a path to import implicitly.
    pub media_id: String,
    /// Inclusive source in-point in seconds, aligned to an output frame.
    pub source_in: f64,
    /// Exclusive source out-point in seconds, aligned to an output frame.
    pub source_out: f64,
    /// Optional human reason, empty if not supplied.
    #[serde(default)]
    pub rationale: String,
}

/// Validate the complete plan before minting any identifiers or editing.
pub(super) fn apply(
    project: &mut Project,
    mint: &mut IdMint,
    shots: Vec<PaperCutShot>,
    keep_audio: bool,
) -> Result<Outcome, CommandError> {
    let invalid = |reason: &str| CommandError::InvalidPaperCut {
        reason: reason.into(),
    };
    if shots.is_empty() || shots.len() > 200 {
        return Err(invalid("provide 1..=200 deliberate source ranges"));
    }
    let video = project.active().video;
    if !video.is_sane() {
        return Err(invalid("timeline frame settings are invalid"));
    }
    let rate = video.rate();
    let mut items = Vec::with_capacity(shots.len());
    for shot in shots {
        let media = project
            .media_by_id(&shot.media_id)
            .ok_or(CommandError::MediaGone)?;
        if media.placeholder
            || media.path.is_empty()
            || media.kind != MediaKind::Video
            || media.width.unwrap_or(0) == 0
            || media.height.unwrap_or(0) == 0
        {
            return Err(invalid("each range must reference existing picture video"));
        }
        let duration = media
            .duration
            .filter(|d| d.is_finite() && *d > 0.0)
            .ok_or_else(|| invalid("source duration must be known"))?;
        if !shot.source_in.is_finite()
            || !shot.source_out.is_finite()
            || shot.source_in < 0.0
            || shot.source_out <= shot.source_in
            || shot.source_out > duration
        {
            return Err(invalid(
                "source range must be finite, positive and inside the video",
            ));
        }
        if shot.rationale.chars().count() > 2000 {
            return Err(invalid(
                "an optional editorial reason may use at most 2000 characters",
            ));
        }
        let start_frame = (shot.source_in * rate).round();
        let end_frame = (shot.source_out * rate).round();
        if (shot.source_in * rate - start_frame).abs() > 0.00001
            || (shot.source_out * rate - end_frame).abs() > 0.00001
        {
            return Err(invalid("in and out must align to timeline frames"));
        }
        let frames = end_frame - start_frame;
        if frames / rate < MIN_CLIP_DURATION || end_frame > (duration * rate).floor() {
            return Err(invalid("range must contain complete supported frames"));
        }
        items.push((media.clone(), shot, frames));
    }
    let timeline_id = mint.next("tl");
    let track_id = mint.next("t");
    let mut timeline = Timeline {
        id: timeline_id.clone(),
        name: next_numbered(
            "Paper cut",
            project.timelines.iter().map(|t| t.name.clone()),
        ),
        video,
        tracks: vec![Track {
            id: track_id.clone(),
            ..Track::default()
        }],
        ..Timeline::default()
    };
    timeline.extra.insert("elmohamdyAssembly".into(), serde_json::json!({"version":1,"mode":"source-bound-paper-cut","rangePolicy":"inclusive-in-exclusive-out","sound":if keep_audio {"keep"} else {"mute"}}));
    let mut at_frames = 0.0;
    for (media, shot, frames) in items {
        let mut clip = Clip::blank(
            mint.next("c"),
            track_id.clone(),
            ClipKind::Video,
            media.name,
            at_frames / rate,
            frames / rate,
        );
        clip.media_id = media.id;
        clip.source_start = shot.source_in;
        clip.volume = if keep_audio { 1.0 } else { 0.0 };
        clip.extra.insert("elmohamdyPaperCut".into(), serde_json::json!({"version":1,"sourceIn":shot.source_in,"sourceOut":shot.source_out,"rationale":shot.rationale}));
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
    fn fixture() -> Editor {
        let mut p = Project::new();
        p.media = vec![MediaItem {
            id: "m10".into(),
            name: "owned-source.mp4".into(),
            path: "/qa/owned-source.mp4".into(),
            kind: MediaKind::Video,
            width: Some(1920),
            height: Some(1080),
            duration: Some(10.0),
            ..MediaItem::default()
        }];
        Editor::from_document(&crate::doc::to_document(
            &crate::doc::DocumentSettings {
                name: "Paper cut QA".into(),
                width: 1920,
                height: 1080,
                rate_num: 24,
                rate_den: 1,
                canvas: [0, 0, 0, 255],
                            ..Default::default()
            },
            &p,
        ))
        .unwrap()
    }
    fn shot(source_in: f64, source_out: f64) -> PaperCutShot {
        PaperCutShot {
            media_id: "m10".into(),
            source_in,
            source_out,
            rationale: "Establish place before the action detail".into(),
        }
    }
    #[test]
    fn explicit_ranges_preserve_sources_and_reasons_with_one_undo() {
        let mut e = fixture();
        let before = e.project().clone();
        e.apply(Command::AssemblePaperCut {
            shots: vec![shot(2.0, 4.0), shot(7.0, 8.0)],
            keep_audio: true,
        })
        .unwrap();
        assert_eq!(e.project().media, before.media);
        assert_eq!(e.project().timelines[0], before.timelines[0]);
        let t = e.project().active();
        assert_eq!(t.clips.len(), 2);
        assert_eq!(t.clips[0].source_start, 2.0);
        assert_eq!(t.clips[1].source_start, 7.0);
        assert_eq!(t.clips[1].start, 2.0);
        assert_eq!(t.clips[1].volume, 1.0);
        assert_eq!(
            t.clips[0].extra["elmohamdyPaperCut"]["rationale"],
            "Establish place before the action detail"
        );
        let saved = serde_json::to_value(e.project()).unwrap();
        let reopened: Project = serde_json::from_value(saved).unwrap();
        assert_eq!(&reopened, e.project());
        assert!(e.undo());
        assert_eq!(e.project(), &before);
        assert!(e.redo());
        assert_eq!(e.project().active().clips[1].source_start, 7.0);
    }
    #[test]
    fn invalid_ranges_reject_atomically_before_minting() {
        let cases = vec![
            vec![],
            vec![shot(-1.0, 2.0)],
            vec![shot(2.0, 2.0)],
            vec![shot(2.0, 11.0)],
            vec![shot(0.01, 2.0)],
            vec![PaperCutShot {
                rationale: "x".repeat(2001),
                ..shot(0.0, 2.0)
            }],
            vec![shot(0.0, 2.0), shot(5.0, 4.0)],
        ];
        for shots in cases {
            let mut e = fixture();
            let before = e.project().clone();
            let mut p = before.clone();
            let mut a = IdMint::default();
            let mut b = a.clone();
            assert!(apply(&mut p, &mut a, shots.clone(), false).is_err());
            assert_eq!(a.next("test"), b.next("test"));
            assert_eq!(p, before);
            assert!(
                e.apply(Command::AssemblePaperCut {
                    shots,
                    keep_audio: false
                })
                .is_err()
            );
            assert_eq!(e.project(), &before);
        }
    }
    #[test]
    fn an_omitted_optional_reason_preserves_the_full_requested_action() {
        let wire = serde_json::json!({"mediaId":"m10","sourceIn":2.0,"sourceOut":4.0});
        let range: PaperCutShot = serde_json::from_value(wire).unwrap();
        assert!(range.rationale.is_empty());
        let mut e = fixture();
        let before = e.project().clone();
        e.apply(Command::AssemblePaperCut {
            shots: vec![range],
            keep_audio: true,
        })
        .unwrap();
        let t = e.project().active();
        assert_eq!(t.clips.len(), 1);
        assert_eq!(t.clips[0].source_start, 2.0);
        assert_eq!(t.clips[0].duration, 2.0);
        assert_eq!(t.clips[0].volume, 1.0);
        assert_eq!(t.clips[0].extra["elmohamdyPaperCut"]["rationale"], "");
        assert_eq!(e.project().media, before.media);
        assert_eq!(e.project().timelines[0], before.timelines[0]);
        let document = crate::doc::to_document(
            &crate::doc::DocumentSettings {
                name: "Optional reason QA".into(),
                width: 1920,
                height: 1080,
                rate_num: 24,
                rate_den: 1,
                canvas: [0, 0, 0, 255],
                            ..Default::default()
            },
            e.project(),
        );
        let reopened = Editor::from_document(&document).unwrap();
        assert_eq!(reopened.project(), e.project());
        assert!(e.undo());
        assert_eq!(e.project(), &before);
        assert!(e.redo());
        assert_eq!(e.project(), reopened.project());
    }
    #[test]
    fn nonfinite_commands_and_nonvideo_unknown_sources_reject() {
        for n in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let mut e = fixture();
            assert!(
                e.apply(Command::AssemblePaperCut {
                    shots: vec![shot(n, 2.0)],
                    keep_audio: false
                })
                .is_err()
            );
        }
        for kind in [MediaKind::Audio, MediaKind::Image] {
            let e = fixture();
            let mut p = e.project().clone();
            p.media[0].kind = kind;
            let before = p.clone();
            assert!(apply(&mut p, &mut IdMint::default(), vec![shot(0.0, 2.0)], false).is_err());
            assert_eq!(p, before);
        }
    }
}
