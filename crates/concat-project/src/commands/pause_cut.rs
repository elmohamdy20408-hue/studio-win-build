// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Jareer Abdullah and Concat contributors

//! Pause cutter for talking-head takes. Given the time of each spoken word
//! (from `scripts/auto-captions/transcribe.py`, or typed), it removes every
//! gap between two words that is longer than `maxGap`, leaving `keep` seconds
//! of air on each side, on the named clips and on every lane those clips sit
//! on, and closes the hole so what follows moves left. It only cuts where no
//! word is spoken: no word is ever removed, and picture and sound on the
//! named lanes stay together. One undo step puts it all back.
//!
//! Word times are the speech recogniser's estimates. Review the cut: a
//! pause that is part of the delivery can be longer than the limit.

use super::strength_curve::invalid_card;
use super::{Command, CommandError, IdMint, Outcome, apply as apply_command};
use crate::model::Project;
use serde::{Deserialize, Serialize};

const EPS: f64 = 1e-6;
const MAX_WORDS: usize = 5000;

/// One spoken word's span on the timeline, seconds.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SpokenWord {
    /// When it starts.
    pub start: f64,
    /// When it ends.
    pub end: f64,
}

/// Cut the pauses out of a take.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PauseCutSpec {
    /// The take's clips (picture and its sound), 1 to 20.
    pub clip_ids: Vec<String>,
    /// Word spans in time order.
    pub words: Vec<SpokenWord>,
    /// Longest gap kept, seconds, 0.3 to 5; 0 for 0.6.
    #[serde(default)]
    pub max_gap: f64,
    /// Air kept on each side of a cut, seconds, 0 to 0.3; 0 for 0.08.
    #[serde(default)]
    pub keep: f64,
}

impl PauseCutSpec {
    pub(super) fn has_non_finite(&self) -> bool {
        !(self.max_gap.is_finite()
            && self.keep.is_finite()
            && self.words.iter().all(|w| w.start.is_finite() && w.end.is_finite()))
    }
}

/// The spans to remove: gaps longer than `max_gap`, shrunk by `keep` each
/// side, at least 0.1 s long.
pub fn pause_ranges(words: &[SpokenWord], max_gap: f64, keep: f64) -> Vec<(f64, f64)> {
    words
        .windows(2)
        .filter(|w| w[1].start - w[0].end > max_gap)
        .map(|w| (w[0].end + keep, w[1].start - keep))
        .filter(|(a, b)| b - a >= 0.1)
        .collect()
}

pub(super) fn apply(
    project: &mut Project,
    mint: &mut IdMint,
    spec: PauseCutSpec,
) -> Result<Outcome, CommandError> {
    let max_gap = if spec.max_gap == 0.0 { 0.6 } else { spec.max_gap };
    let keep = if spec.keep == 0.0 { 0.08 } else { spec.keep };
    let ordered = spec
        .words
        .windows(2)
        .all(|w| w[0].start <= w[1].start && w[0].end <= w[1].end + EPS);
    if spec.clip_ids.is_empty()
        || spec.clip_ids.len() > 20
        || spec.words.len() < 2
        || spec.words.len() > MAX_WORDS
        || !(0.3..=5.0).contains(&max_gap)
        || !(0.0..=0.3).contains(&keep)
        || !ordered
        || spec.words.iter().any(|w| w.start < 0.0 || w.end < w.start)
    {
        return Err(invalid_card(
            "name 1 to 20 clips and 2 or more words in time order; maxGap 0.3 to 5, keep 0 to 0.3",
        ));
    }
    let mut lanes = Vec::new();
    for id in &spec.clip_ids {
        let clip = project
            .active()
            .clips
            .iter()
            .find(|c| &c.id == id)
            .ok_or_else(|| invalid_card("a named clip is not on the timeline"))?;
        if !lanes.contains(&clip.track_id) {
            lanes.push(clip.track_id.clone());
        }
    }
    let ranges = pause_ranges(&spec.words, max_gap, keep);
    if ranges.is_empty() {
        return Ok(Outcome::default());
    }
    let mut staged = project.clone();
    let mut staged_mint = mint.clone();
    // Latest pause first, so earlier times are not moved by the cuts made.
    for (a, b) in ranges.iter().rev().copied() {
        for at in [b, a] {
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
                    && c.start >= a - EPS
                    && c.start + c.duration <= b + EPS
            })
            .map(|c| c.id.clone())
            .collect();
        if !gone.is_empty() {
            apply_command(
                &mut staged,
                &mut staged_mint,
                Command::RemoveClips { clip_ids: gone, ripple: true },
            )?;
        }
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

    fn w(s: f64, e: f64) -> SpokenWord {
        SpokenWord { start: s, end: e }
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
    fn only_gaps_over_the_limit_become_cuts_with_air_kept() {
        let words = [w(0.0, 1.0), w(1.2, 2.0), w(4.0, 5.0), w(5.1, 6.0), w(9.0, 10.0)];
        let r = pause_ranges(&words, 0.6, 0.1);
        assert_eq!(r.len(), 2);
        assert!((r[0].0 - 2.1).abs() < 1e-9 && (r[0].1 - 3.9).abs() < 1e-9);
        assert!((r[1].0 - 6.1).abs() < 1e-9 && (r[1].1 - 8.9).abs() < 1e-9);
    }

    #[test]
    fn the_take_shortens_by_exactly_the_cut_pauses_and_undoes_in_one_step() {
        let (mut e, id) = take();
        let words = vec![w(0.0, 1.0), w(1.2, 2.0), w(4.0, 5.0), w(5.1, 6.0), w(9.0, 10.0)];
        e.apply(Command::CutPauses {
            spec: PauseCutSpec { clip_ids: vec![id], words, max_gap: 0.6, keep: 0.1 },
        })
        .unwrap();
        let tl = e.project().active();
        let total: f64 = tl.clips.iter().map(|c| c.duration).sum();
        assert!((total - (20.0 - 1.8 - 2.8)).abs() < 1e-6, "total {total}");
        let end = tl.clips.iter().map(|c| c.start + c.duration).fold(0.0, f64::max);
        assert!((end - total).abs() < 1e-6, "no hole is left: end {end}");
        assert!(e.undo());
        let tl = e.project().active();
        assert_eq!(tl.clips.len(), 1);
        assert!((tl.clips[0].duration - 20.0).abs() < 1e-9);
    }

    #[test]
    fn bad_input_and_unknown_clips_are_refused_without_change() {
        let (mut e, id) = take();
        let ok = vec![w(0.0, 1.0), w(3.0, 4.0)];
        let bad = |ids: Vec<String>, words: Vec<SpokenWord>, g: f64| {
            Command::CutPauses { spec: PauseCutSpec { clip_ids: ids, words, max_gap: g, keep: 0.0 } }
        };
        assert!(e.apply(bad(vec![], ok.clone(), 0.6)).is_err());
        assert!(e.apply(bad(vec!["nope".into()], ok.clone(), 0.6)).is_err());
        assert!(e.apply(bad(vec![id.clone()], vec![w(2.0, 3.0), w(0.0, 1.0)], 0.6)).is_err());
        assert!(e.apply(bad(vec![id.clone()], ok, 9.0)).is_err());
        assert_eq!(e.project().active().clips.len(), 1);
    }
}
