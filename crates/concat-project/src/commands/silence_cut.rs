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
/// The most spans one cut takes. A take with more pauses than this is cut in
/// batches by [`cut`], so the ceiling bounds one command's work without
/// putting a ceiling on the length of a lecture.
pub const MAX_SPANS: usize = 400;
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
    let mut previous_end = f64::NEG_INFINITY;
    for span in spans {
        if span.start < 0.0 || span.end - span.start < MIN_SPAN || span.start < previous_end - EPS {
            return false;
        }
        previous_end = span.end;
    }
    true
}

/// The cut as the command that makes it, in the order the engine must apply
/// it: the latest pauses first, in batches one cut takes. A take whose pauses
/// fit in one cut is cut with one command exactly as before; a lecture with
/// more pauses than [`MAX_SPANS`] is cut in several, still as one undo step
/// and one line in the edit log.
///
/// Every batch names the same clips: the head of a split keeps the clip's id,
/// so the clip named here is still the one holding the earlier pauses when
/// the next batch is applied.
pub fn cut(clip_ids: Vec<String>, spans: Vec<SilentSpan>) -> Command {
    let mut commands: Vec<Command> = spans
        .chunks(MAX_SPANS)
        .rev()
        .map(|batch| Command::CutSilences {
            spec: SilenceCutSpec { clip_ids: clip_ids.clone(), spans: batch.to_vec() },
        })
        .collect();
    match commands.len() {
        0 => Command::Batch { commands },
        1 => commands.pop().expect("one command"),
        _ => Command::Batch { commands },
    }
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
    if spec.clip_ids.is_empty() || spec.clip_ids.len() > 20 {
        return Err(invalid_cut("name 1 to 20 clips to cut the silence out of"));
    }
    if spec.spans.is_empty() {
        return Err(invalid_cut("give at least one silent span to cut"));
    }
    if spec.spans.len() > MAX_SPANS {
        return Err(invalid_cut(&format!(
            "that is {} pauses and one cut takes {MAX_SPANS}: cut them in batches, the way the automatic edit does",
            spec.spans.len()
        )));
    }
    if !spans_are_cuttable(&spec.spans) {
        return Err(invalid_cut(
            "the silent spans must be in time order, not overlapping, and each at least 0.05 s",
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
        take_of(20.0)
    }

    fn take_of(seconds: f64) -> (Editor, String) {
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
                    duration: Some(seconds),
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

    #[test]
    fn a_take_that_fits_in_one_cut_is_cut_with_one_command() {
        let spans: Vec<SilentSpan> = (0..5).map(|i| s(i as f64, i as f64 + 0.5)).collect();
        assert!(matches!(cut(vec!["c1".into()], spans), Command::CutSilences { .. }));
    }

    /// Pauses a lecture might really have: `count` of them, each an eighth of
    /// a second, one every quarter second. Both numbers are exact in binary,
    /// so a span's length is exactly what it was given and the cut's own
    /// arithmetic is the only thing the test measures.
    fn many_pauses(count: usize) -> Vec<SilentSpan> {
        // Half a second in, so the first pause is not at the take's own start.
        (0..count).map(|i| s(i as f64 * 0.25 + 0.5, i as f64 * 0.25 + 0.625)).collect()
    }

    #[test]
    fn more_pauses_than_one_cut_takes_are_batched_latest_first() {
        let spans = many_pauses(900);
        let Command::Batch { commands } = cut(vec!["c1".into()], spans.clone()) else {
            panic!("900 pauses are more than one cut takes");
        };
        assert_eq!(commands.len(), 3, "900 pauses, {MAX_SPANS} a batch");
        let mut seen = Vec::new();
        let mut batches = Vec::new();
        for command in &commands {
            let Command::CutSilences { spec } = command else { panic!("a batch is a cut") };
            assert!(spec.spans.len() <= MAX_SPANS, "{} spans in one cut", spec.spans.len());
            assert_eq!(spec.clip_ids, vec!["c1".to_string()]);
            assert!(spec.spans.windows(2).all(|w| w[0].end <= w[1].start + EPS), "in time order");
            seen.extend(spec.spans.iter().cloned());
            batches.push(spec.spans.clone());
        }
        // The latest pause goes first, the earliest last, and every pause
        // goes once: the batches are the take's own pauses, in order.
        assert_eq!(batches.first().unwrap().last().unwrap(), spans.last().unwrap());
        assert_eq!(batches.last().unwrap().first().unwrap(), spans.first().unwrap());
        assert_eq!(seen.len(), 900);
        seen.sort_by(|a, b| a.start.partial_cmp(&b.start).unwrap());
        assert_eq!(seen, spans);
    }

    #[test]
    fn a_take_with_more_pauses_than_one_cut_takes_is_cut_whole() {
        // 900 pauses of an eighth of a second, one every quarter: 112.5 s
        // of a 250 s take, cut in three batches.
        let (mut e, id) = take_of(250.0);
        let spans = many_pauses(900);
        e.apply(cut(vec![id], spans)).unwrap();
        let tl = e.project().active();
        let total: f64 = tl.clips.iter().map(|c| c.duration).sum();
        assert!((total - (250.0 - 900.0 * 0.125)).abs() < 1e-6, "total {total}");
        let end = tl.clips.iter().map(|c| c.start + c.duration).fold(0.0, f64::max);
        assert!((end - total).abs() < 1e-6, "no hole is left: end {end}");
        assert_eq!(tl.clips.len(), 901, "every pause is cut");
        assert!(e.undo());
        let tl = e.project().active();
        assert_eq!(tl.clips.len(), 1);
        assert!((tl.clips[0].duration - 250.0).abs() < 1e-9);
    }
}
