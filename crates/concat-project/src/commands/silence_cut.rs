// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Jareer Abdullah and Concat contributors

//! Cutting the silence out of a talking-head take.
//!
//! [`Command::CutPauses`](super::Command::CutPauses) works from word times,
//! which needs a transcriber; this works from the silent spans themselves,
//! which the host measures from the file's sound. Both end in the same three
//! edits per gap - split at its end, split at its start, remove what lies
//! between - applied latest gap first so the earlier times are not moved by
//! the cuts already made, and both are one undo step.
//!
//! The spans arrive in timeline seconds, already pulled in by whatever air
//! the caller wants kept on each side of a word. Nothing here decides what
//! silence is: it only removes what it is told to, on the lanes the named
//! clips sit on, so picture and its sound stay together.

use super::strength_curve::invalid_card;
use super::{Command, CommandError, IdMint, Outcome, apply as apply_command};
use crate::model::Project;
use serde::{Deserialize, Serialize};

const EPS: f64 = 1e-6;
const MAX_SPANS: usize = 400;
const MIN_SPAN: f64 = 0.05;

/// One stretch to remove, in timeline seconds.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SilentSpan {
    /// Where the silence starts.
    pub start: f64,
    /// Where it ends.
    pub end: f64,
}

/// Cut the silence out of a take.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SilenceCutSpec {
    /// The take's clips (picture and its sound), 1 to 20.
    pub clip_ids: Vec<String>,
    /// The stretches to remove, in time order and not overlapping.
    pub spans: Vec<SilentSpan>,
}

impl SilenceCutSpec {
    pub(super) fn has_non_finite(&self) -> bool {
        self.spans
            .iter()
            .any(|span| !span.start.is_finite() || !span.end.is_finite())
    }
}

/// Whether the spans are ones a cut can be made from: in order, not
/// overlapping, and each long enough to be worth a cut.
fn spans_are_cuttable(spans: &[SilentSpan]) -> bool {
    if spans.is_empty() || spans.len() > MAX_SPANS {
        return false;
    }
    let mut previous_end = f64::NEG_INFINITY;
    for span in spans {
        if span.start < 0.0 || span.end - span.start < MIN_SPAN || span.start < previous_end - EPS {
            return false;
        }
        previous_end = span.end;
    }
    true
}

/// The refusal a person reads when this cut cannot be made as asked.
fn invalid_cut(reason: &str) -> CommandError {
    CommandError::InvalidSilenceCut {
        reason: reason.to_owned(),
    }
}

pub(super) fn apply(
    project: &mut Project,
    mint: &mut IdMint,
    spec: SilenceCutSpec,
) -> Result<Outcome, CommandError> {
    if spec.clip_ids.is_empty() || spec.clip_ids.len() > 20 || !spans_are_cuttable(&spec.spans) {
        return Err(invalid_cut(
            "name 1 to 20 clips and give 1 or more silent spans in time order, each at least 0.05 s",
        ));
    }
    let mut lanes = Vec::new();
    for id in &spec.clip_ids {
        let clip = project
            .active()
            .clips
            .iter()
            .find(|c| &c.id == id)
            .ok_or_else(|| invalid_cut("a named clip is not on the timeline"))?;
        if !lanes.contains(&clip.track_id) {
            lanes.push(clip.track_id.clone());
        }
    }
    let mut staged = project.clone();
    let mut staged_mint = mint.clone();
    let mut cut = false;
    // Latest span first, so earlier times are not moved by the cuts made.
    for span in spec.spans.iter().rev() {
        for at in [span.end, span.start] {
            let ids: Vec<String> = staged
                .active()
                .clips
                .iter()
                .filter(|c| {
                    lanes.contains(&c.track_id)
                        && c.start < at - EPS
                        && c.start + c.duration > at + EPS
                })
                .map(|c| c.id.clone())
                .collect();
            if !ids.is_empty() {
                apply_command(
                    &mut staged,
                    &mut staged_mint,
                    Command::SplitClips { clip_ids: ids, time: at },
                )?;
            }
        }
        let gone: Vec<String> = staged
            .active()
            .clips
            .iter()
            .filter(|c| {
                lanes.contains(&c.track_id)
                    && c.start >= span.start - EPS
                    && c.start + c.duration <= span.end + EPS
            })
            .map(|c| c.id.clone())
            .collect();
        if !gone.is_empty() {
            apply_command(
                &mut staged,
                &mut staged_mint,
                Command::RemoveClips { clip_ids: gone, ripple: true },
            )?;
            cut = true;
        }
    }
    if !cut {
        return Ok(Outcome::default());
    }
    *project = staged;
    *mint = staged_mint;
    Ok(Outcome { created_id: None, applied: true })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::NewMedia;
    use crate::model::{MediaKind, VideoSettings};
    use crate::{Command, Editor};

    fn s(start: f64, end: f64) -> SilentSpan {
        SilentSpan { start, end }
    }

    fn take() -> (Editor, String) {
        let mut e = Editor::with_video(VideoSettings {
            width: 1920,
            height: 1080,
            ..VideoSettings::default()
        });
        let media = e
            .apply(Command::AddMedia {
                item: NewMedia {
                    path: "/take.mov".into(),
                    name: "take.mov".into(),
                    duration: Some(20.0),
                    kind: MediaKind::Video,
                    width: Some(1920),
                    height: Some(1080),
                    frame_rate: Some(30.0),
                    frame_rate_fraction: Some("30/1".into()),
                    video_codec: Some("h264".into()),
                    audio_codec: Some("aac".into()),
                    has_audio: true,
                    audio_tracks: Vec::new(),
                    origin: None,
                    color_space: Default::default(),
                },
            })
            .unwrap()
            .created_id
            .unwrap();
        let track = e.project().active().tracks[0].id.clone();
        let id = e
            .apply(Command::AddClip { media_id: media, track_id: track, start: 0.0, ripple: false })
            .unwrap()
            .created_id
            .unwrap();
        (e, id)
    }

    #[test]
    fn the_take_shortens_by_the_spans_and_undoes_in_one_step() {
        let (mut e, id) = take();
        e.apply(Command::CutSilences {
            spec: SilenceCutSpec { clip_ids: vec![id], spans: vec![s(2.0, 4.0), s(6.0, 7.0)] },
        })
        .unwrap();
        let tl = e.project().active();
        let total: f64 = tl.clips.iter().map(|c| c.duration).sum();
        assert!((total - (20.0 - 2.0 - 1.0)).abs() < 1e-6, "total {total}");
        let end = tl.clips.iter().map(|c| c.start + c.duration).fold(0.0, f64::max);
        assert!((end - total).abs() < 1e-6, "no hole is left: end {end}");
        // The picture after the cut is the picture that was there: the third
        // piece starts 3 s into the file, not at the join.
        let mut pieces: Vec<_> = tl.clips.iter().collect();
        pieces.sort_by(|a, b| a.start.partial_cmp(&b.start).unwrap());
        assert_eq!(pieces.len(), 3);
        assert!((pieces[1].source_start - 4.0).abs() < 1e-6, "{:?}", pieces[1].source_start);
        assert!((pieces[2].source_start - 7.0).abs() < 1e-6, "{:?}", pieces[2].source_start);
        assert!(e.undo());
        let tl = e.project().active();
        assert_eq!(tl.clips.len(), 1);
        assert!((tl.clips[0].duration - 20.0).abs() < 1e-9);
    }

    #[test]
    fn spans_out_of_order_overlapping_or_too_short_are_refused() {
        let (mut e, id) = take();
        let bad = |spans: Vec<SilentSpan>| Command::CutSilences {
            spec: SilenceCutSpec { clip_ids: vec![id.clone()], spans },
        };
        assert!(e.apply(bad(vec![s(4.0, 5.0), s(2.0, 3.0)])).is_err());
        assert!(e.apply(bad(vec![s(2.0, 5.0), s(4.0, 6.0)])).is_err());
        assert!(e.apply(bad(vec![s(2.0, 2.01)])).is_err());
        assert!(e.apply(bad(vec![])).is_err());
        assert!(e
            .apply(Command::CutSilences {
                spec: SilenceCutSpec { clip_ids: vec!["nope".into()], spans: vec![s(2.0, 3.0)] },
            })
            .is_err());
        assert_eq!(e.project().active().clips.len(), 1);
    }

    #[test]
    fn a_span_that_covers_no_clip_changes_nothing() {
        let (mut e, id) = take();
        let before = e.project().active().clips.len();
        e.apply(Command::CutSilences {
            spec: SilenceCutSpec { clip_ids: vec![id], spans: vec![s(30.0, 31.0)] },
        })
        .unwrap();
        assert_eq!(e.project().active().clips.len(), before);
    }
}
