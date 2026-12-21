//! Bounded automatic assembly of supplied source order plus native motion.
//! Not semantic shot selection, intent interpretation, sound direction or full montage.
use super::{Command, CommandError, IdMint, Outcome, documentary_motion};
use crate::model::Project;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Plan {
    pub version: u8,
    pub media_ids: Vec<String>,
    /// Host must re-probe actual video picture bounds before submitting.
    pub source_durations: BTreeMap<String, f64>,
    /// Each source window floors separately to whole project frames, matching FirstCut.
    pub shot_seconds: f64,
    pub keep_audio: bool,
    pub center_sources: bool,
    pub card: documentary_motion::Spec,
    /// Optional supplied counter, native editable segments in the same transaction.
    #[serde(default)]
    pub counter: Option<super::animated_counter::CounterSpec>,
}
impl Plan {
    /// Produces one command. Caller applies once, preserving one undo step.
    /// Source paths and media facts are not verified by this pure compiler.
    fn compile(&self, project: &Project) -> Result<Command, CommandError> {
        let invalid = |reason: &str| CommandError::InvalidDocumentaryMotion {
            reason: reason.into(),
        };
        if self.version != 1 {
            return Err(invalid("unsupported automatic edit plan version"));
        }
        self.card.validate()?;
        let video = project.active().video;
        if !video.is_sane() {
            return Err(invalid("invalid project frame settings"));
        }
        if video.rate_num != i64::from(self.card.rate_num)
            || video.rate_den != i64::from(self.card.rate_den)
        {
            return Err(invalid("plan and timeline frame rates differ"));
        }
        if self.card.start_frame != 0 {
            return Err(invalid("opening card must start at frame zero"));
        }
        if !self.shot_seconds.is_finite()
            || !(0.25..=30.0).contains(&self.shot_seconds)
            || !(2..=200).contains(&self.media_ids.len())
        {
            return Err(invalid("invalid source count or pacing"));
        }
        // Explicit picture bounds are required for every video. Historical saved
        // duration alone is not an assertion about the available picture stream.
        let mut seen = std::collections::HashSet::new();
        let mut total_frames = 0_u64;
        let shot_frames = (self.shot_seconds * video.rate()).floor() as u64;
        for id in &self.media_ids {
            if !seen.insert(id) {
                return Err(invalid("duplicate source"));
            }
            let m = project.media_by_id(id).ok_or(CommandError::MediaGone)?;
            if m.kind == crate::model::MediaKind::Video {
                if !self.source_durations.contains_key(id) {
                    return Err(invalid("missing verified picture bound"));
                }
                let bound = super::first_cut::source_bound(m, &self.source_durations)?;
                let frames = shot_frames.min((bound * video.rate()).floor() as u64);
                if frames < (super::MIN_CLIP_DURATION * video.rate()).ceil().max(1.) as u64 {
                    return Err(invalid("source is shorter than a supported frame"));
                }
                total_frames += frames;
            } else if m.kind == crate::model::MediaKind::Image {
                total_frames += shot_frames;
            } else {
                return Err(invalid("audio-only source cannot form a picture cut"));
            }
        }
        if total_frames < u64::from(self.card.duration_frames) {
            return Err(invalid("opening motion cannot outlast assembled pictures"));
        }
        if let Some(counter) = &self.counter {
            counter.validate()?;
            if counter.rate_num != self.card.rate_num || counter.rate_den != self.card.rate_den {
                return Err(invalid("counter and assembly rates differ"));
            }
            let counter_end = u64::from(counter.start_frame) + u64::from(counter.duration_frames);
            if counter_end > total_frames {
                return Err(invalid("counter cannot outlast assembled pictures"));
            }
        }
        let mut commands = vec![
            Command::AssembleFirstCut {
                media_ids: self.media_ids.clone(),
                source_durations: self.source_durations.clone(),
                shot_seconds: self.shot_seconds,
                keep_audio: self.keep_audio,
                center_sources: self.center_sources,
            },
            Command::InsertDocumentaryMotion {
                spec: self.card.clone(),
            },
        ];
        if let Some(spec) = &self.counter {
            commands.push(Command::InsertAnimatedCounter { spec: spec.clone() });
        }
        Ok(Command::Batch { commands })
    }
}

pub(super) fn apply(
    project: &mut Project,
    mint: &mut IdMint,
    plan: Plan,
) -> Result<Outcome, CommandError> {
    let command = plan.compile(project)?;
    let plan_card_frames = plan.card.duration_frames;
    let plan_fps = plan.card.rate_num;
    let mut staged = project.clone();
    let mut staged_mint = mint.clone();
    let outcome = super::apply(&mut staged, &mut staged_mint, command)?;
    validate_staged(&staged, plan_card_frames, plan_fps)?;
    *project = staged;
    *mint = staged_mint;
    Ok(outcome)
}

/// Validate the actual transaction result independently of the planner prediction.
fn validate_staged(project: &Project, card_frames: u32, fps: u32) -> Result<(), CommandError> {
    let invalid = |reason: &str| CommandError::InvalidDocumentaryMotion {
        reason: reason.into(),
    };
    let timeline = project.active();
    let mut pictures: Vec<_> = timeline
        .clips
        .iter()
        .filter(|c| {
            matches!(
                c.kind,
                crate::model::ClipKind::Video | crate::model::ClipKind::Image
            )
        })
        .collect();
    if pictures.is_empty() {
        return Err(invalid("assembled pictures missing"));
    }
    if pictures.iter().any(|c| {
        !c.start.is_finite() || !c.duration.is_finite() || c.start < 0. || c.duration <= 0.
    }) {
        return Err(invalid("invalid assembled picture geometry"));
    }
    pictures.sort_by(|a, b| a.start.total_cmp(&b.start));
    let mut end = 0.;
    for c in pictures {
        if (c.start - end).abs() > 1e-8 {
            return Err(invalid("assembled pictures are not contiguous"));
        }
        end = c.start + c.duration;
    }
    let duration = f64::from(card_frames) / f64::from(fps);
    if end + 1e-9 < duration {
        return Err(invalid("assembled pictures shorter than opening motion"));
    }
    let titles: Vec<_> = timeline
        .clips
        .iter()
        .filter(|c| {
            c.extra
                .get("elmohamdyDocumentaryRole")
                .and_then(|v| v.as_str())
                == Some("editable title")
        })
        .collect();
    if titles.len() != 1
        || titles[0].text.is_none()
        || !titles[0].start.is_finite()
        || !titles[0].duration.is_finite()
        || titles[0].start.abs() > 1e-9
        || (titles[0].duration - duration).abs() > 1e-9
    {
        return Err(invalid("opening title geometry differs from plan"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{MediaItem, MediaKind, VideoSettings};
    use crate::{DocumentSettings, Editor};
    fn setup() -> (Editor, Plan, DocumentSettings) {
        let mut project = Editor::with_video(VideoSettings {
            rate_num: 25,
            rate_den: 1,
            ..Default::default()
        })
        .project()
        .clone();
        project.media = ["m1", "m2"]
            .into_iter()
            .map(|id| MediaItem {
                id: id.into(),
                name: id.into(),
                path: format!("/{id}.mp4"),
                kind: MediaKind::Video,
                width: Some(640),
                height: Some(360),
                duration: Some(4.),
                ..Default::default()
            })
            .collect();
        let settings = DocumentSettings {
            name: "Auto edit QA".into(),
            width: 640,
            height: 360,
            rate_num: 25,
            rate_den: 1,
            canvas: [0, 0, 0, 255],
                    ..Default::default()
        };
        let editor = Editor::from_document(&crate::doc::to_document(&settings, &project)).unwrap();
        let plan = Plan {
            version: 1,
            media_ids: vec!["m1".into(), "m2".into()],
            source_durations: BTreeMap::from([("m1".into(), 4.), ("m2".into(), 4.)]),
            shot_seconds: 2.,
            keep_audio: true,
            center_sources: true,
            card: documentary_motion::Spec {
                version: 1,
                mode: documentary_motion::Mode::Smooth,
                start_frame: 0,
                duration_frames: 50,
                enter_frames: 10,
                exit_frames: 10,
                rate_num: 25,
                rate_den: 1,
                title: "Supplied title / عنوان".into(),
                subtitle: "Editable source-order cut".into(),
                font_family: "sans-serif".into(),
                grid: false,
            },
            counter: None,
        };
        (editor, plan, settings)
    }
    #[test]
    fn automatic_cut_motion_one_undo_reopen_and_preserve_old_timeline() {
        let (mut e, p, s) = setup();
        let before = e.to_document(&s);
        let old = e.project().timelines[0].clone();
        e.apply(Command::AssembleAutomaticEdit { plan: p }).unwrap();
        assert_eq!(e.project().timelines.len(), 2);
        assert_eq!(e.project().timelines[0], old);
        let active = e.project().active();
        assert_eq!(
            active
                .clips
                .iter()
                .filter(|c| c.kind == crate::model::ClipKind::Video)
                .count(),
            2
        );
        assert!(active.clips.iter().any(|c| c.text.is_some()));
        let saved = e.to_document(&s);
        let reopened = Editor::from_document(&saved).unwrap();
        assert_eq!(reopened.to_document(&s), saved);
        e.undo();
        assert_eq!(e.to_document(&s), before);
        e.redo();
        assert_eq!(e.to_document(&s), saved);
    }
    #[test]
    fn late_command_failure_discards_assembled_timeline() {
        let (mut e, p, s) = setup();
        let before = e.to_document(&s);
        let mut cmd = p.compile(e.project()).unwrap();
        if let Command::Batch { commands } = &mut cmd {
            if let Command::InsertDocumentaryMotion { spec } = &mut commands[1] {
                spec.rate_num = 24;
            }
        }
        assert!(e.apply(cmd).is_err());
        assert_eq!(e.to_document(&s), before);
    }
    #[test]
    fn invalid_plan_and_missing_bounds_reject_without_edit() {
        let (mut e, p, s) = setup();
        let before = e.to_document(&s);
        for change in 0..6 {
            let mut bad = p.clone();
            match change {
                0 => bad.version = 2,
                1 => bad.card.start_frame = 1,
                2 => bad.shot_seconds = f64::NAN,
                3 => {
                    bad.source_durations.clear();
                }
                4 => bad.media_ids[1] = "absent".into(),
                _ => bad.card.duration_frames = 200,
            };
            assert!(bad.compile(e.project()).is_err());
        }
        assert_eq!(e.to_document(&s), before);
        assert!(!e.undo());
    }
    #[test]
    fn source_bound_and_frame_boundary_vectors() {
        let (e, p, _) = setup();
        for n in [f64::NAN, f64::INFINITY, 0., -1., 0.001] {
            let mut bad = p.clone();
            bad.source_durations.insert("m1".into(), n);
            assert!(bad.compile(e.project()).is_err());
        }
        let mut exact = p.clone();
        exact.card.duration_frames = 100;
        assert!(exact.compile(e.project()).is_ok());
        exact.card.duration_frames = 101;
        assert!(exact.compile(e.project()).is_err());
        let mut fractional = p.clone();
        fractional.shot_seconds = 1.01;
        fractional.card.duration_frames = 50;
        assert!(fractional.compile(e.project()).is_ok());
        fractional.card.duration_frames = 51;
        assert!(fractional.compile(e.project()).is_err());
    }
    #[test]
    fn images_and_late_failure_preserve_mint_and_undo() {
        let (mut e, mut p, s) = setup();
        let mut project = e.project().clone();
        project.media[0].kind = MediaKind::Image;
        project.media[0].duration = None;
        e = Editor::from_document(&crate::doc::to_document(&s, &project)).unwrap();
        p.source_durations.remove("m1");
        e.apply(Command::AssembleAutomaticEdit { plan: p.clone() })
            .unwrap();
        assert_eq!(
            e.project()
                .active()
                .clips
                .iter()
                .filter(|c| c.kind == crate::model::ClipKind::Image)
                .count(),
            1
        );
        let mut project = project.clone();
        project.media[0].placeholder = true;
        let before = project.clone();
        let mut ids = IdMint::default();
        let mut expected = ids.clone();
        assert!(apply(&mut project, &mut ids, p).is_err());
        assert_eq!(project, before);
        assert_eq!(ids.next("probe"), expected.next("probe"));
    }

    #[test]
    fn wire_round_trip_and_no_failed_undo_entry() {
        let (mut e, p, s) = setup();
        let before = e.to_document(&s);
        let command = Command::AssembleAutomaticEdit { plan: p };
        let wire = serde_json::to_value(&command).unwrap();
        assert_eq!(wire["op"], "assembleAutomaticEdit");
        let decoded: Command = serde_json::from_value(wire.clone()).unwrap();
        e.apply(decoded).unwrap();
        assert!(e.undo());
        assert_eq!(e.to_document(&s), before);
        assert!(!e.undo());
        let mut invalid = wire;
        invalid["plan"]["invented"] = serde_json::json!(1);
        assert!(serde_json::from_value::<Command>(invalid).is_err());
    }

    #[test]
    fn actual_staging_postconditions_reject_gaps_overlaps_nan_and_card_shift() {
        let (e, p, _) = setup();
        let mut project = e.project().clone();
        let mut ids = IdMint::default();
        apply(&mut project, &mut ids, p).unwrap();
        assert!(validate_staged(&project, 50, 25).is_ok());
        for fault in 0..6 {
            let mut bad = project.clone();
            let t = bad.active_mut();
            let pic: Vec<_> = t
                .clips
                .iter()
                .enumerate()
                .filter(|(_, c)| c.kind == crate::model::ClipKind::Video)
                .map(|(i, _)| i)
                .collect();
            match fault {
                0 => std::sync::Arc::make_mut(&mut t.clips[pic[1]]).start += 1.,
                1 => std::sync::Arc::make_mut(&mut t.clips[pic[1]]).start -= 0.2,
                2 => std::sync::Arc::make_mut(&mut t.clips[pic[0]]).duration = f64::NAN,
                3 => std::sync::Arc::make_mut(&mut t.clips[pic[0]]).start = -1.,
                4 => {
                    let title = t
                        .clips
                        .iter_mut()
                        .find(|c| {
                            c.extra
                                .get("elmohamdyDocumentaryRole")
                                .and_then(|v| v.as_str())
                                == Some("editable title")
                        })
                        .unwrap();
                    std::sync::Arc::make_mut(title).start = 1.;
                }
                _ => t.clips.retain(|c| {
                    c.extra
                        .get("elmohamdyDocumentaryRole")
                        .and_then(|v| v.as_str())
                        != Some("editable title")
                }),
            };
            assert!(validate_staged(&bad, 50, 25).is_err(), "fault {fault}");
        }
    }

    #[test]
    fn late_placeholder_failure_preserves_real_editor_history() {
        let (e, p, s) = setup();
        let mut project = e.project().clone();
        project.media[0].placeholder = true;
        let mut e = Editor::from_document(&crate::doc::to_document(&s, &project)).unwrap();
        let before = e.to_document(&s);
        assert!(e.apply(Command::AssembleAutomaticEdit { plan: p }).is_err());
        assert_eq!(e.to_document(&s), before);
        assert!(!e.undo());
    }

    #[test]
    fn supplied_counter_is_part_of_one_automatic_transaction() {
        use super::super::animated_counter::{CounterSpec, DigitsSpec, EaseSpec};
        let (mut e, mut p, s) = setup();
        let before = e.to_document(&s);
        p.counter = Some(CounterSpec {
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
            suffix: String::new(),
            font_family: "sans-serif".into(),
            rate_num: 25,
            rate_den: 1,
        });
        let mut too_long = p.clone();
        too_long.counter.as_mut().unwrap().duration_frames = 51;
        assert!(too_long.compile(e.project()).is_err());
        let cmd = Command::AssembleAutomaticEdit { plan: p };
        let json = serde_json::to_string(&cmd).unwrap();
        e.apply(serde_json::from_str(&json).unwrap()).unwrap();
        let c: Vec<_> = e
            .project()
            .active()
            .clips
            .iter()
            .filter(|c| {
                c.extra.get("elmohamdyCounterRole").and_then(|v| v.as_str()) == Some("counter")
            })
            .collect();
        assert!(!c.is_empty());
        assert_eq!(c[0].text.as_ref().unwrap().content, "0");
        assert_eq!(c.last().unwrap().text.as_ref().unwrap().content, "100");
        assert!((c.last().unwrap().start + c.last().unwrap().duration - 4.).abs() < 1e-9);
        let saved = e.to_document(&s);
        assert_eq!(
            Editor::from_document(&saved).unwrap().to_document(&s),
            saved
        );
        assert!(e.undo());
        assert_eq!(e.to_document(&s), before);
        assert!(!e.undo());
        assert!(e.redo());
        assert_eq!(e.to_document(&s), saved);
    }
}
