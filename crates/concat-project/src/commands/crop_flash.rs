// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bounded static-mask experiment, not tracked object isolation.
use super::*;

pub(super) fn apply(
    project: &mut Project,
    mint: &mut IdMint,
    shots: Vec<PaperCutShot>,
) -> Result<Outcome, CommandError> {
    if shots.len() != 1 {
        return Err(CommandError::InvalidPaperCut {
            reason: "crop-flash spike needs exactly one source range".into(),
        });
    }
    let rate = project.active().video.rate();
    let frames = ((shots[0].source_out - shots[0].source_in) * rate).round();
    if !rate.is_finite() || frames < 18.0 {
        return Err(CommandError::InvalidPaperCut {
            reason: "crop-flash range needs at least 18 timeline frames".into(),
        });
    }
    // Reuse source validation and separate-timeline assembly. No mutations before its validation.
    let name = next_numbered(
        "Crop flash spike",
        project.timelines.iter().map(|t| t.name.clone()),
    );
    let result = paper_cut::apply(project, mint, shots, true)?;
    let tl = Arc::make_mut(project.timelines.last_mut().expect("new timeline"));
    tl.name = name;
    let mut overlay = (*tl.clips[0]).clone();
    let start_frame = ((frames - 6.0) / 2.0).floor();
    let track_id = mint.next("t");
    tl.tracks.push(Track {
        id: track_id.clone(),
        ..Track::default()
    });
    overlay.id = mint.next("c");
    overlay.track_id = track_id;
    overlay.name = "Static rectangle / crop / RGB invert (6 frames)".into();
    overlay.source_start += start_frame / rate;
    overlay.start = start_frame / rate;
    overlay.duration = 6.0 / rate;
    overlay.volume = 0.0;
    overlay.crop = Some(Crop {
        left: 0.1,
        top: 0.05,
        right: 0.15,
        bottom: 0.05,
    });
    overlay.mask = Some(ClipMask::of(crate::model::MaskShape::Rectangle));
    overlay
        .video_effects
        .push(AppliedFilter::new("elmohamdy.rgb-invert"));
    overlay.extra.insert("elmohamdyCropFlash".into(), serde_json::json!({"version":1,"frames":6,"mask":"static rectangle","tracking":false,"tutorialEquivalence":false}));
    tl.clips.push(Arc::new(overlay));
    tl.extra.insert("elmohamdyCropFlash".into(),serde_json::json!({"version":1,"tracking":false,"note":"Manual static crop/mask/invert experiment only"}));
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Editor;
    fn editor() -> Editor {
        let mut p = Project::new();
        p.media.push(MediaItem {
            id: "m1".into(),
            name: "camera".into(),
            path: "/qa/camera.mp4".into(),
            kind: MediaKind::Video,
            width: Some(1920),
            height: Some(1080),
            duration: Some(10.0),
            ..MediaItem::default()
        });
        Editor::from_document(&crate::doc::to_document(
            &crate::doc::DocumentSettings {
                name: "Spike".into(),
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
    fn shot() -> PaperCutShot {
        PaperCutShot {
            media_id: "m1".into(),
            source_in: 1.0,
            source_out: 3.0,
            rationale: "Static workflow experiment".into(),
        }
    }
    #[test]
    fn duplicate_overlay_six_frames_preserves_original_and_one_undo() {
        let mut e = editor();
        let before = e.project().clone();
        e.apply(Command::AssembleCropFlash {
            shots: vec![shot()],
        })
        .unwrap();
        let p = e.project();
        assert_eq!(p.timelines.len(), 2);
        assert_eq!(p.timelines[0], before.timelines[0]);
        assert_eq!(p.media, before.media);
        let tl = p.active();
        assert_eq!(tl.tracks.len(), 2);
        let b = &tl.clips[0];
        let o = &tl.clips[1];
        assert_eq!(b.duration, 2.0);
        assert_eq!(o.duration, 6.0 / tl.video.rate());
        assert_eq!(o.source_start, b.source_start + o.start);
        assert_ne!(b.track_id, o.track_id);
        assert!(b.crop.is_none() && b.mask.is_none());
        assert!(o.crop.is_some() && o.mask.is_some());
        assert_eq!(o.volume, 0.0);
        assert_eq!(o.video_effects[0].id, "elmohamdy.rgb-invert");
        let after = p.clone();
        e.undo();
        assert_eq!(*e.project(), before);
        e.redo();
        assert_eq!(*e.project(), after);
    }
    #[test]
    fn rejects_bad_count_short_and_invalid_without_mutation() {
        for shots in [
            vec![],
            vec![shot(), shot()],
            vec![PaperCutShot {
                source_out: 1.5,
                ..shot()
            }],
            vec![PaperCutShot {
                source_out: 20.0,
                ..shot()
            }],
        ] {
            let mut e = editor();
            let before = e.project().clone();
            assert!(e.apply(Command::AssembleCropFlash { shots }).is_err());
            assert_eq!(*e.project(), before);
        }
    }
}
