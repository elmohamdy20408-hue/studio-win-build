// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Jareer Abdullah and Concat contributors

//! Elmohamdy Studio animated counter: one atomic, bounded edit that adds a
//! single new track of contiguous editable text clips counting from one value
//! to another. No templates, generation, sound or source mutation. The math is
//! [`concat_core::enp_motion_math::Counter`]; this file only maps frames to
//! clips and never mutates existing material.
//!
//! The core [`Digits`] and [`Ease`] enums derive only `Clone, Copy, Debug,
//! PartialEq` — they are not `Serialize`/`Deserialize` and do not implement
//! `JsonSchema`. To keep the core untouched, this module declares its own
//! serializable wrapper enums (`DigitsSpec`, `EaseSpec`) and maps them
//! explicitly onto the core enums at the one place a [`Counter`] is built.
use super::{Command, CommandError, IdMint, Outcome, apply as apply_command};
use crate::model::{Project, TextStyle};
use concat_core::enp_motion_math::{Counter, Digits, Ease};
use serde::{Deserialize, Serialize};

/// Serializable, schema-compatible stand-in for the core [`Digits`] enum,
/// which itself derives neither serde nor `JsonSchema`. Mapped explicitly
/// onto the core enum in [`CounterSpec::counter`]; the core math is unchanged.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum DigitsSpec {
    Western,
    Arabic,
}

impl From<DigitsSpec> for Digits {
    fn from(d: DigitsSpec) -> Self {
        match d {
            DigitsSpec::Western => Digits::Western,
            DigitsSpec::Arabic => Digits::Arabic,
        }
    }
}

/// Serializable, schema-compatible stand-in for the core [`Ease`] enum.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum EaseSpec {
    Linear,
    OutQuart,
    InOutCubic,
}

impl From<EaseSpec> for Ease {
    fn from(e: EaseSpec) -> Self {
        match e {
            EaseSpec::Linear => Ease::Linear,
            EaseSpec::OutQuart => Ease::OutQuart,
            EaseSpec::InOutCubic => Ease::InOutCubic,
        }
    }
}

/// Serializable wire wrapper around the core [`Counter`] math, plus the layout
/// fields the command needs. `deny_unknown_fields` keeps the wire strict.
/// The enum fields are the local [`DigitsSpec`]/[`EaseSpec`] wrappers because
/// the core enums carry no serde or `JsonSchema` impls; the mapping to the
/// core types happens only in [`CounterSpec::counter`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CounterSpec {
    pub version: u8,
    pub from: f64,
    pub to: f64,
    pub start_frame: u32,
    pub duration_frames: u32,
    pub decimals: u8,
    pub digits: DigitsSpec,
    pub grouping: bool,
    pub ease: EaseSpec,
    pub prefix: String,
    pub suffix: String,
    pub font_family: String,
    pub rate_num: u32,
    pub rate_den: u32,
}

impl CounterSpec {
    /// The per-frame counter used for rendering: the whole clip counts over
    /// `duration_frames - 1` steps, so the FIRST VISIBLE frame shows `from`
    /// and the FINAL VISIBLE frame reaches `to` exactly.
    pub(super) fn counter(&self) -> Counter {
        Counter {
            from: self.from,
            to: self.to,
            start_frame: self.start_frame,
            // The denominator is the number of visible frames minus one.
            count_frames: self.duration_frames.saturating_sub(1).max(1),
            decimals: self.decimals,
            digits: self.digits.into(),
            grouping: self.grouping,
            ease: self.ease.into(),
            prefix: self.prefix.clone(),
            suffix: self.suffix.clone(),
        }
    }

    /// Preflight finite check used by `Command::has_non_finite` before any
    /// staging, matching the other Elmohamdy spec commands.
    pub fn has_non_finite(&self) -> bool {
        !self.from.is_finite() || !self.to.is_finite()
    }

    pub(super) fn validate(&self) -> Result<(), CommandError> {
        if self.version != 1 {
            return Err(invalid("unsupported counter spec version"));
        }
        if !matches!((self.rate_num, self.rate_den), (24, 1) | (25, 1) | (30, 1)) {
            return Err(invalid("qualification rates are 24, 25 or 30 fps"));
        }
        let fps = self.rate_num;
        // Between 1 and 10 seconds, at most 300 frames, starting within 1 hour.
        if self.duration_frames < fps
            || self.duration_frames > fps * 10
            || self.duration_frames > 300
            || self.duration_frames < 2
            || self.start_frame > fps * 3600
        {
            return Err(invalid(
                "duration must be 1-10 seconds (max 300 frames), start within 1 hour",
            ));
        }
        if self.decimals > 3 {
            return Err(invalid("decimals must be 0-3"));
        }
        if self.font_family.trim().is_empty() || self.font_family.chars().count() > 100 {
            return Err(invalid("invalid font family"));
        }
        // Finite, bounded values and bounded prefix/suffix come from the core.
        self.counter()
            .validate()
            .map_err(|_| invalid("invalid counter values"))?;
        Ok(())
    }
}

fn invalid(reason: &str) -> CommandError {
    CommandError::InvalidAnimatedCounter {
        reason: reason.into(),
    }
}

fn text(content: &str, font: &str) -> TextStyle {
    TextStyle {
        content: content.into(),
        font_family: font.into(),
        // Editable placeholder defaults for a counter title; every other
        // field takes the model's `TextStyle::default()` so this compiles
        // and stays correct as the real style gains fields.
        font_size: 0.08,
        max_width: 0.0,
        max_height: 0.0,
        ..TextStyle::default()
    }
}

pub(super) fn apply(
    project: &mut Project,
    mint: &mut IdMint,
    s: CounterSpec,
) -> Result<Outcome, CommandError> {
    s.validate()?;
    // Reject a rate mismatch rather than quietly shifting authored frame ticks.
    let video = &project.active().video;
    if video.rate_num != i64::from(s.rate_num) || video.rate_den != i64::from(s.rate_den) {
        return Err(invalid("counter rate must match the active project"));
    }
    let mut staged = project.clone();
    let mut ids = mint.clone();
    let fps = f64::from(s.rate_num);
    let start = f64::from(s.start_frame) / fps;
    let counter = s.counter();

    // One dedicated lane above existing material. Existing tracks and clips
    // are never moved, retimed or edited.
    let track = apply_command(&mut staged, &mut ids, Command::AddTrack { bottom: false })?
        .created_id
        .ok_or_else(|| invalid("track ID missing"))?;

    // Displayed text for every visible local frame 0..N-1. The denominator is
    // N-1, so local frame 0 shows `from` and the final VISIBLE frame N-1
    // reaches `to` exactly.
    let frames: Vec<String> = (0..s.duration_frames)
        .map(|i| counter.text(s.start_frame + i))
        .collect::<Result<_, _>>()
        .map_err(|_| invalid("counter rendering failed"))?;

    // Coalesce runs of equal displayed values into contiguous clips. Every
    // run is at least one frame long, so a single-frame run makes a clip of
    // exactly one frame (1/24..1/30 s), which is above the model's shortest
    // clip of one frame at sixty (1/60 s) at every qualified rate.
    let mut last = None;
    let mut run_start = 0usize;
    while run_start < frames.len() {
        let mut run_end = run_start + 1;
        while run_end < frames.len() && frames[run_end] == frames[run_start] {
            run_end += 1;
        }
        let clip_start = start + f64::from(run_start as u32) / fps;
        let clip_duration = f64::from((run_end - run_start) as u32) / fps;
        let id = apply_command(
            &mut staged,
            &mut ids,
            Command::AddTextClip {
                track_id: Some(track.clone()),
                above: true,
                start: clip_start,
                style: Some(text(&frames[run_start], &s.font_family)),
                duration: Some(clip_duration),
                offset_y: Some(0.),
            },
        )?
        .created_id
        .ok_or_else(|| invalid("clip ID missing"))?;
        let clip = staged
            .active_mut()
            .clip_mut(&id)
            .ok_or_else(|| invalid("created clip missing"))?;
        clip.offset_x = 0.;
        clip.offset_y = 0.;
        clip.extra
            .insert("elmohamdyCounterRole".into(), serde_json::json!("counter"));
        clip.extra
            .insert("elmohamdyCounterVersion".into(), serde_json::json!(1));
        clip.extra.insert(
            "elmohamdyCounterLocalFirstFrame".into(),
            serde_json::json!(run_start),
        );
        clip.extra.insert(
            "elmohamdyCounterLocalLastFrame".into(),
            serde_json::json!(run_end - 1),
        );
        clip.extra.insert(
            "elmohamdyCounterStartFrame".into(),
            serde_json::json!(s.start_frame),
        );
        last = Some(id);
        run_start = run_end;
    }

    // Independently check the actual staged native clips before committing.
    let actual: Vec<_> = staged
        .active()
        .clips
        .iter()
        .filter(|c| c.track_id == track)
        .collect();
    if actual.is_empty() {
        return Err(invalid("counter clips missing"));
    }
    let mut frame = 0_u32;
    for c in actual {
        if !c.start.is_finite() || !c.duration.is_finite() || c.duration <= 0. {
            return Err(invalid("counter geometry invalid"));
        }
        let n = (c.duration * fps).round() as u32;
        let expected_start = start + f64::from(frame) / fps;
        if n == 0
            || (c.start - expected_start).abs() > 1e-9
            || (c.duration - f64::from(n) / fps).abs() > 1e-9
            || frame + n > s.duration_frames
        {
            return Err(invalid("counter timing differs from plan"));
        }
        let content = c
            .text
            .as_ref()
            .map(|t| t.content.as_str())
            .ok_or_else(|| invalid("counter text missing"))?;
        if frames[frame as usize..(frame + n) as usize]
            .iter()
            .any(|t| t != content)
        {
            return Err(invalid("counter text differs from planned visible frames"));
        }
        frame += n;
    }
    if frame != s.duration_frames {
        return Err(invalid("counter duration differs from plan"));
    }
    for original in &project.active().clips {
        if staged.active().clip(&original.id) != Some(original.as_ref()) {
            return Err(invalid("existing clip changed"));
        }
    }

    // Commit only after every subcommand succeeded: a failure anywhere above
    // returns before this line, leaving `*project` and `*mint` untouched.
    *project = staged;
    *mint = ids;
    Ok(Outcome {
        created_id: last,
        applied: true,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::VideoSettings;

    fn spec(fps: u32) -> CounterSpec {
        CounterSpec {
            version: 1,
            from: 0.,
            to: 100.,
            start_frame: 0,
            duration_frames: fps * 5,
            decimals: 0,
            digits: DigitsSpec::Western,
            grouping: false,
            ease: EaseSpec::Linear,
            prefix: String::new(),
            suffix: String::new(),
            font_family: "sans-serif".into(),
            rate_num: fps,
            rate_den: 1,
        }
    }

    fn project(fps: u32) -> Project {
        Project::with_video(VideoSettings {
            rate_num: i64::from(fps),
            rate_den: 1,
            ..VideoSettings::default()
        })
    }

    fn counter_texts(p: &Project) -> Vec<String> {
        p.active()
            .clips
            .iter()
            .filter(|c| c.text.is_some())
            .map(|c| c.text.as_ref().unwrap().content.clone())
            .collect()
    }

    #[test]
    fn first_frame_is_from_and_final_visible_frame_is_to() {
        for fps in [24u32, 25, 30] {
            let s = spec(fps);
            let c = s.counter();
            assert_eq!(c.text(s.start_frame).unwrap(), "0");
            let last = s.start_frame + s.duration_frames - 1;
            assert_eq!(c.text(last).unwrap(), "100");
            // Past-end frames clamp in the core (saturating_sub): the final
            // VISIBLE frame N-1 is exactly `to`; frames beyond are out of the
            // clip's range and never rendered.
            assert_eq!(c.value(last + 1).unwrap(), 100.);
        }
    }

    #[test]
    fn rejects_less_than_two_frames_and_bounds() {
        let mut vectors = vec![];
        let mut s = spec(24);
        s.duration_frames = 1;
        vectors.push(s.clone());
        let mut s = spec(24);
        s.duration_frames = 0;
        vectors.push(s.clone());
        let mut s = spec(24);
        s.duration_frames = 301;
        vectors.push(s.clone());
        let mut s = spec(24);
        s.duration_frames = 24 * 11;
        vectors.push(s.clone());
        let mut s = spec(24);
        s.start_frame = 24 * 3600 + 1;
        vectors.push(s.clone());
        let mut s = spec(24);
        s.decimals = 4;
        vectors.push(s.clone());
        let mut s = spec(24);
        s.from = f64::NAN;
        vectors.push(s.clone());
        let mut s = spec(24);
        s.to = 1e13;
        vectors.push(s.clone());
        let mut s = spec(24);
        s.from = 1e13;
        vectors.push(s.clone());
        let mut s = spec(24);
        s.rate_num = 60;
        vectors.push(s.clone());
        let mut s = spec(24);
        s.rate_den = 0;
        vectors.push(s.clone());
        let mut s = spec(24);
        s.version = 2;
        vectors.push(s.clone());
        let mut s = spec(24);
        s.font_family = " ".into();
        vectors.push(s.clone());
        let mut s = spec(24);
        s.prefix = "x".repeat(33);
        vectors.push(s);
        for bad in vectors {
            assert!(CounterSpec::validate_bad(&bad), "{bad:?}");
        }
    }

    impl CounterSpec {
        fn validate_bad(&self) -> bool {
            self.validate().is_err()
        }
    }

    #[test]
    fn accepts_boundary_specs() {
        for fps in [24u32, 25, 30] {
            let mut s = spec(fps);
            s.duration_frames = fps; // 1 second
            assert!(s.validate().is_ok());
            s.duration_frames = 300.min(fps * 10); // max 300 frames and 10 s
            assert!(s.validate().is_ok());
            s.duration_frames = fps * 10;
            s.start_frame = fps * 3600; // exactly 1 hour
            s.decimals = 3;
            assert!(s.validate().is_ok());
        }
    }

    #[test]
    fn denominator_is_visible_frames_minus_one_and_short_runs_are_rejected() {
        // The N-1 mapping at its smallest: two visible frames step once.
        let s = CounterSpec {
            duration_frames: 2,
            ..spec(24)
        };
        let c = s.counter();
        assert_eq!(c.count_frames, 1);
        assert_eq!(c.text(0).unwrap(), "0");
        assert_eq!(c.text(1).unwrap(), "100");
        // But the command refuses anything under one second, so N < 2 (and
        // every N below the rate) never reaches the model.
        for n in [0u32, 1, 2, 23] {
            let mut p = project(24);
            let mut mint = IdMint::default();
            let before = p.clone();
            let s = CounterSpec {
                duration_frames: n,
                ..spec(24)
            };
            assert!(apply(&mut p, &mut mint, s).is_err(), "N={n}");
            assert_eq!(p, before);
        }
    }

    #[test]
    fn single_frame_runs_respect_the_model_minimum_duration() {
        // The model's shortest clip is one frame at sixty (1/60 s). With
        // every frame displaying a distinct value, every coalesced run is one
        // frame (1/24..1/30 s), still above that real minimum, and the add
        // succeeds through the model's own AddTextClip.
        for fps in [24u32, 25, 30] {
            let mut p = project(fps);
            let mut mint = IdMint::default();
            let s = CounterSpec {
                from: 0.,
                to: 1000.,
                duration_frames: fps,
                ..spec(fps)
            };
            apply(&mut p, &mut mint, s).unwrap();
            let durations: Vec<f64> = p
                .active()
                .clips
                .iter()
                .filter(|c| c.text.is_some())
                .map(|c| c.duration)
                .collect();
            assert_eq!(durations.len(), fps as usize);
            for d in durations {
                assert!((d - 1.0 / f64::from(fps)).abs() < 1e-12);
                assert!(d >= 1.0 / 60.0);
            }
        }
    }

    #[test]
    fn one_new_track_contiguous_clips_and_no_existing_mutation() {
        let mut p = project(24);
        // Existing material: a track and a clip that must stay untouched.
        let mut mint = IdMint::default();
        apply_command(&mut p, &mut mint, Command::AddTrack { bottom: true }).unwrap();
        apply_command(
            &mut p,
            &mut mint,
            Command::AddTextClip {
                track_id: None,
                above: false,
                start: 0.,
                style: Some(text("existing", "sans-serif")),
                duration: Some(2.),
                offset_y: Some(0.),
            },
        )
        .unwrap();
        let before = p.clone();
        let tracks_before = p.active().tracks.len();
        let clips_before = p.active().clips.len();

        let s = spec(24);
        let outcome = apply(&mut p, &mut mint, s).unwrap();
        assert!(outcome.applied);
        // Exactly one new track, plus contiguous counter clips.
        assert_eq!(p.active().tracks.len(), tracks_before + 1);
        assert!(p.active().clips.len() > clips_before);
        // Existing clip untouched.
        assert_eq!(
            p.active().clips[0].text.as_ref().unwrap().content,
            "existing"
        );
        // Contiguity: clips tile [0, 5) with no gaps or overlaps.
        let mut clips: Vec<_> = p.active().clips[clips_before..]
            .iter()
            .map(|c| (c.start, c.duration))
            .collect();
        clips.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
        let mut t = 0.;
        for (start, dur) in &clips {
            assert!((start - t).abs() < 1e-9);
            t += dur;
        }
        assert!((t - 5.).abs() < 1e-9);
        let _ = before;
    }

    #[test]
    fn equal_displayed_values_are_coalesced() {
        // A constant displayed value must stay one editable clip.
        let mut p = project(24);
        let mut mint = IdMint::default();
        let mut s = spec(24);
        s.from = 5.;
        s.to = 5.;
        s.duration_frames = 48;
        apply(&mut p, &mut mint, s).unwrap();
        let texts = counter_texts(&p);
        assert_eq!(texts, vec!["5"]);
        // One clip covering the full duration.
        let clips: Vec<_> = p
            .active()
            .clips
            .iter()
            .filter(|c| c.text.is_some())
            .collect();
        assert_eq!(clips.len(), 1);
        assert!((clips[0].duration - 2.).abs() < 1e-9);
    }

    #[test]
    fn integer_steps_coalesce_into_contiguous_segments() {
        let mut p = project(24);
        let mut mint = IdMint::default();
        let mut s = spec(24);
        s.from = 0.;
        s.to = 10.;
        s.duration_frames = 240; // p = i/239 over 0..10, linear
        s.ease = EaseSpec::Linear;
        apply(&mut p, &mut mint, s).unwrap();
        let texts = counter_texts(&p);
        // Every adjacent pair differs (no redundant splits) and values ascend.
        assert!(texts.len() > 1 && texts.len() <= 12);
        for pair in texts.windows(2) {
            assert_ne!(pair[0], pair[1]);
        }
        assert_eq!(texts[0], "0");
        assert_eq!(*texts.last().unwrap(), "10");
    }

    #[test]
    fn arabic_digits_grouping_prefix_suffix_roundtrip() {
        let mut p = project(24);
        let mut mint = IdMint::default();
        let mut s = spec(24);
        s.digits = DigitsSpec::Arabic;
        s.grouping = true;
        s.prefix = "€".into();
        s.suffix = " وصل".into();
        s.from = 1000.;
        s.to = 2000.;
        s.duration_frames = 240;
        apply(&mut p, &mut mint, s.clone()).unwrap();
        let texts = counter_texts(&p);
        assert!(texts[0].starts_with('€') && texts[0].ends_with(" وصل"));
        assert!(
            texts[0]
                .chars()
                .any(|c| ('\u{0660}'..='\u{0669}').contains(&c))
        );
        // Save / reopen keeps the same document.
        let doc = {
            let editor_doc = serde_json::to_value(&p).unwrap();
            editor_doc
        };
        let reopened: Project = serde_json::from_value(doc).unwrap();
        assert_eq!(reopened, p);
    }

    #[test]
    fn spec_serializes_with_wrappers_and_schema_feature() {
        // The wrappers are what the wire sees; they round-trip without any
        // serde impl on the core enums.
        let s = spec(30);
        let json = serde_json::to_string(&s).unwrap();
        assert!(json.contains(r#""digits":"western""#), "{json}");
        let back: CounterSpec = serde_json::from_str(&json).unwrap();
        assert_eq!(back, s);
        // Unknown fields are refused.
        assert!(
            serde_json::from_str::<CounterSpec>(
                &json.replace("\"version\":1", "\"version\":1,\"bogus\":0")
            )
            .is_err()
        );
        // The mapping lands on the core enums unchanged.
        let c = s.counter();
        assert_eq!(c.digits, Digits::Western);
        assert_eq!(c.ease, Ease::Linear);
        let s = CounterSpec {
            digits: DigitsSpec::Arabic,
            ease: EaseSpec::InOutCubic,
            ..spec(30)
        };
        let c = s.counter();
        assert_eq!(c.digits, Digits::Arabic);
        assert_eq!(c.ease, Ease::InOutCubic);
    }

    #[test]
    fn invalid_input_rolls_back_and_rate_mismatch_is_refused() {
        let mut p = project(24);
        let mut mint = IdMint::default();
        let before = p.clone();
        let mut s = spec(24);
        s.duration_frames = 5000;
        assert!(apply(&mut p, &mut mint, s).is_err());
        assert_eq!(p, before, "failed apply must not mutate the project");
        // Rate mismatch with the active project.
        let s = spec(25);
        assert!(apply(&mut p, &mut mint, s).is_err());
        assert_eq!(p, before);
    }
    #[test]
    fn real_editor_wire_undo_redo_and_document_reopen() {
        use crate::{DocumentSettings, Editor};
        let settings = DocumentSettings {
            name: "Counter QA".into(),
            width: 640,
            height: 360,
            rate_num: 25,
            rate_den: 1,
            canvas: [0, 0, 0, 255],
                    ..Default::default()
        };
        let mut e = Editor::with_video(VideoSettings {
            rate_num: 25,
            rate_den: 1,
            ..Default::default()
        });
        let before = e.to_document(&settings);
        let mut s = spec(25);
        s.start_frame = 125;
        s.duration_frames = 25;
        s.from = 0.;
        s.to = 1000.;
        let wire = serde_json::to_value(Command::InsertAnimatedCounter { spec: s }).unwrap();
        assert_eq!(wire["op"], "insertAnimatedCounter");
        e.apply(serde_json::from_value(wire).unwrap()).unwrap();
        let saved = e.to_document(&settings);
        assert_eq!(
            Editor::from_document(&saved)
                .unwrap()
                .to_document(&settings),
            saved
        );
        let clips = &e.project().active().clips;
        assert_eq!(clips.len(), 25);
        assert!((clips[0].start - 5.).abs() < 1e-9);
        assert_eq!(clips[0].text.as_ref().unwrap().content, "0");
        assert_eq!(clips.last().unwrap().text.as_ref().unwrap().content, "1000");
        assert!(e.undo());
        assert_eq!(e.to_document(&settings), before);
        assert!(!e.undo());
        let mut bad = spec(25);
        bad.from = f64::NAN;
        assert!(
            e.apply(Command::InsertAnimatedCounter { spec: bad })
                .is_err()
        );
        assert_eq!(e.to_document(&settings), before);
        assert!(e.redo());
        assert_eq!(e.to_document(&settings), saved);
    }

    #[test]
    fn nested_late_failure_rolls_back_counter_and_history() {
        use crate::{DocumentSettings, Editor};
        let settings = DocumentSettings {
            name: "Counter rollback".into(),
            width: 640,
            height: 360,
            rate_num: 24,
            rate_den: 1,
            canvas: [0, 0, 0, 255],
                    ..Default::default()
        };
        let mut e = Editor::with_video(VideoSettings {
            rate_num: 24,
            rate_den: 1,
            ..Default::default()
        });
        let before = e.to_document(&settings);
        let mut bad = spec(24);
        bad.duration_frames = 1;
        let cmd = Command::Batch {
            commands: vec![
                Command::InsertAnimatedCounter { spec: spec(24) },
                Command::InsertAnimatedCounter { spec: bad },
            ],
        };
        assert!(e.apply(cmd).is_err());
        assert_eq!(e.to_document(&settings), before);
        assert!(!e.undo());
        let mut p = project(24);
        let original = p.clone();
        let mut ids = IdMint::default();
        let mut expected = ids.clone();
        let mut bad = spec(24);
        bad.to = f64::INFINITY;
        assert!(apply(&mut p, &mut ids, bad).is_err());
        assert_eq!(p, original);
        assert_eq!(ids.next("probe"), expected.next("probe"));
    }
}
