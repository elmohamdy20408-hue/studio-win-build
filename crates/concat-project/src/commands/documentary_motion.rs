//! Clean-room bounded 2D documentary card insertion. No downloaded templates,
//! generation, camera-parent rig, sound or source mutation. One atomic edit.
use super::{Command, CommandError, IdMint, Outcome, apply as apply_command};
use crate::model::{ClipKey, KeyEase, KeyProperty, Project, ShapeStyle, TextStyle};
use serde::{Deserialize, Serialize};

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Mode {
    Vox12,
    Smooth,
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Spec {
    pub version: u8,
    pub mode: Mode,
    pub start_frame: u32,
    pub duration_frames: u32,
    pub enter_frames: u32,
    pub exit_frames: u32,
    pub rate_num: u32,
    pub rate_den: u32,
    pub title: String,
    pub subtitle: String,
    pub font_family: String,
    pub grid: bool,
}
impl Spec {
    pub(super) fn validate(&self) -> Result<(), CommandError> {
        if !matches!((self.rate_num, self.rate_den), (24, 1) | (25, 1) | (30, 1)) {
            return Err(invalid("qualification rates are 24, 25 or 30 fps"));
        }
        if self.version != 1 {
            return Err(invalid("unsupported scene spec version"));
        }
        let fps = self.rate_num;
        if self.duration_frames < fps
            || self.duration_frames > fps * 10
            || self.start_frame > fps * 3600
            || self.enter_frames < 1
            || self.exit_frames < 1
            || self.enter_frames.saturating_add(self.exit_frames) >= self.duration_frames
            || self.title.trim().is_empty()
            || self.title.chars().count() > 100
            || self.subtitle.chars().count() > 120
            || self.font_family.trim().is_empty()
            || self.font_family.chars().count() > 100
        {
            return Err(invalid("invalid timing, title, subtitle or font"));
        }
        Ok(())
    }
}
fn invalid(reason: &str) -> CommandError {
    CommandError::InvalidDocumentaryMotion {
        reason: reason.into(),
    }
}
fn shape(width: f64, height: f64, fill: &str) -> ShapeStyle {
    ShapeStyle {
        width,
        height,
        fill: fill.into(),
        ..ShapeStyle::default()
    }
}
fn text(content: &str, size: f64, color: &str, font: &str) -> TextStyle {
    TextStyle {
        content: content.into(),
        font_family: font.into(),
        font_size: size,
        color: color.into(),
        shadow: false,
        max_width: 0.72,
        max_height: 0.18,
        ..TextStyle::default()
    }
}

pub(super) fn apply(
    project: &mut Project,
    mint: &mut IdMint,
    s: Spec,
) -> Result<Outcome, CommandError> {
    s.validate()?;
    // Reject a rate mismatch rather than quietly shifting authored frame ticks.
    let video = &project.active().video;
    if video.rate_num != i64::from(s.rate_num) || video.rate_den != i64::from(s.rate_den) {
        return Err(invalid("scene rate must match the active project"));
    }
    let mut staged = project.clone();
    let mut ids = mint.clone();
    let mut last = None;
    let start = f64::from(s.start_frame) / f64::from(s.rate_num);
    let duration = f64::from(s.duration_frames) / f64::from(s.rate_num);
    let enter = f64::from(s.enter_frames) / f64::from(s.duration_frames);
    let exit = 1. - f64::from(s.exit_frames) / f64::from(s.duration_frames);
    // Each layer gets a dedicated lane above existing material. No shifts/ripple.
    let mut insert = |style: Option<ShapeStyle>,
                      words: Option<TextStyle>,
                      name: &str,
                      x: f64,
                      y: f64,
                      moving: bool|
     -> Result<(), CommandError> {
        let track = apply_command(&mut staged, &mut ids, Command::AddTrack { bottom: false })?
            .created_id
            .ok_or_else(|| invalid("track ID missing"))?;
        let cmd = if let Some(style) = style {
            Command::AddShapeClip {
                track_id: Some(track),
                above: true,
                start,
                style: Some(style),
                duration: Some(duration),
                name: name.into(),
            }
        } else {
            Command::AddTextClip {
                track_id: Some(track),
                above: true,
                start,
                style: words,
                duration: Some(duration),
                offset_y: Some(y),
            }
        };
        let id = apply_command(&mut staged, &mut ids, cmd)?
            .created_id
            .ok_or_else(|| invalid("clip ID missing"))?;
        let clip = staged
            .active_mut()
            .clip_mut(&id)
            .ok_or_else(|| invalid("created clip missing"))?;
        clip.offset_x = x;
        clip.offset_y = y;
        clip.extra
            .insert("elmohamdyDocumentaryRole".into(), serde_json::json!(name));
        clip.extra
            .insert("elmohamdyDocumentaryMode".into(), serde_json::json!(s.mode));
        if moving {
            clip.visual_sample_hz = if s.mode == Mode::Vox12 { 12 } else { 0 };
            // Absolute per-layer positions retain the layout throughout the move.
            for (property, values) in [
                (KeyProperty::OffsetX, [-0.65 + x, x, x + 0.018, x + 0.19]),
                (KeyProperty::Opacity, [0., 1., 1., 0.]),
            ] {
                for (i, at) in [0., enter, exit, 1.].into_iter().enumerate() {
                    let ease = match i {
                        1 => KeyEase([0., 0., 0.58, 1.]),
                        3 => KeyEase([0.42, 0., 1., 1.]),
                        _ => KeyEase::LINEAR,
                    };
                    clip.keys.push(ClipKey {
                        property,
                        at,
                        value: values[i],
                        ease,
                    });
                }
            }
        }
        last = Some(id);
        Ok(())
    };
    insert(
        Some(shape(4., 4., "#f7f6f1")),
        None,
        "documentary background",
        0.,
        0.,
        false,
    )?;
    if s.grid {
        for i in -4..=4 {
            insert(
                Some(shape(0.01, 2., "#deded6")),
                None,
                "grid vertical",
                f64::from(i) * 0.1,
                0.,
                false,
            )?;
        }
        for i in -3..=3 {
            insert(
                Some(shape(4., 0.01, "#deded6")),
                None,
                "grid horizontal",
                0.,
                f64::from(i) * 0.13,
                false,
            )?;
        }
    }
    insert(
        Some(shape(0.96, 0.68, "#262626")),
        None,
        "card frame",
        0.,
        0.,
        true,
    )?;
    insert(
        Some(shape(0.94, 0.66, "#ffffff")),
        None,
        "paper card",
        0.,
        0.,
        true,
    )?;
    insert(
        Some(shape(0.80, 0.24, "#e5e6df")),
        None,
        "reconstruction artboard",
        0.,
        -0.14,
        true,
    )?;
    insert(
        None,
        Some(text(
            "Reconstruction / رسم توضيحي",
            0.035,
            "#40413c",
            &s.font_family,
        )),
        "reconstruction label",
        0.,
        -0.14,
        true,
    )?;
    insert(
        None,
        Some(text(&s.title, 0.055, "#161616", &s.font_family)),
        "editable title",
        0.,
        0.065,
        true,
    )?;
    if !s.subtitle.is_empty() {
        insert(
            None,
            Some(text(&s.subtitle, 0.029, "#40413c", &s.font_family)),
            "editable subtitle",
            0.,
            0.15,
            true,
        )?;
    }
    insert(
        Some(shape(0.74, 0.025, "#bd252b")),
        None,
        "accent highlight",
        0.,
        0.245,
        true,
    )?;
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
    use crate::{DocumentSettings, Editor};
    fn spec(fps: u32, mode: Mode) -> Spec {
        Spec {
            version: 1,
            mode,
            start_frame: fps * 2 + 1,
            duration_frames: fps * 4,
            enter_frames: fps / 2,
            exit_frames: fps / 2,
            rate_num: fps,
            rate_den: 1,
            title: "العنوان / Original title".into(),
            subtitle: "Editable / قابل للتعديل".into(),
            font_family: "sans-serif".into(),
            grid: true,
        }
    }
    fn settings(fps: u32) -> DocumentSettings {
        DocumentSettings {
            name: "Documentary QA".into(),
            width: 1280,
            height: 720,
            rate_num: i64::from(fps),
            rate_den: 1,
            canvas: [0, 0, 0, 255],
        }
            ..Default::default()
    }
    fn editor(fps: u32) -> Editor {
        Editor::with_video(VideoSettings {
            rate_num: i64::from(fps),
            rate_den: 1,
            ..VideoSettings::default()
        })
    }
    #[test]
    fn both_modes_three_rates_atomic_undo_reopen_and_native_edit() {
        for fps in [24, 25, 30] {
            for mode in [Mode::Smooth, Mode::Vox12] {
                let mut e = editor(fps);
                let before = e.to_document(&settings(fps));
                e.apply(Command::InsertDocumentaryMotion {
                    spec: spec(fps, mode),
                })
                .unwrap();
                let after = e.to_document(&settings(fps));
                assert_eq!(e.project().active().clips.len(), 24);
                let clips = &e.project().active().clips;
                assert!(clips.iter().all(|c| {
                    (c.start - f64::from(fps * 2 + 1) / f64::from(fps)).abs() < 1e-9
                        && c.duration == 4.
                }));
                assert!(
                    clips
                        .iter()
                        .filter(|c| !c.keys.is_empty())
                        .all(|c| c.visual_sample_hz == if mode == Mode::Vox12 { 12 } else { 0 })
                );
                let title = clips
                    .iter()
                    .find(|c| {
                        c.text
                            .as_ref()
                            .is_some_and(|t| t.content.contains("Original title"))
                    })
                    .unwrap();
                let title_id = title.id.clone();
                let mut style = title.text.clone().unwrap();
                style.content = "Edited native title / عنوان معدل".into();
                assert!(e.undo());
                assert_eq!(e.to_document(&settings(fps)), before);
                assert!(!e.can_undo());
                assert!(e.redo());
                assert_eq!(e.to_document(&settings(fps)), after);
                let mut reopened = Editor::from_document(
                    &serde_json::from_slice(&serde_json::to_vec(&after).unwrap()).unwrap(),
                )
                .unwrap();
                assert_eq!(reopened.to_document(&settings(fps)), after);
                reopened
                    .apply(Command::UpdateClip {
                        clip_id: title_id,
                        patch: serde_json::from_value(serde_json::json!({"text":style})).unwrap(),
                    })
                    .unwrap();
                assert_ne!(reopened.to_document(&settings(fps)), after);
                assert!(reopened.undo());
                assert_eq!(reopened.to_document(&settings(fps)), after);
                assert!(reopened.redo());
            }
        }
    }
    #[test]
    fn invalid_spec_preserves_state_redo_and_id_mint() {
        let mut a = editor(24);
        let mut b = editor(24);
        for e in [&mut a, &mut b] {
            e.apply(Command::InsertDocumentaryMotion {
                spec: spec(24, Mode::Smooth),
            })
            .unwrap();
            assert!(e.undo());
        }
        let before = a.to_document(&settings(24));
        let mut bad = spec(24, Mode::Vox12);
        bad.title = " ".into();
        assert!(
            a.apply(Command::InsertDocumentaryMotion { spec: bad })
                .is_err()
        );
        assert!(a.can_redo());
        assert_eq!(a.to_document(&settings(24)), before);
        let aid = a
            .apply(Command::InsertDocumentaryMotion {
                spec: spec(24, Mode::Vox12),
            })
            .unwrap()
            .created_id;
        let bid = b
            .apply(Command::InsertDocumentaryMotion {
                spec: spec(24, Mode::Vox12),
            })
            .unwrap()
            .created_id;
        assert_eq!(aid, bid);
        assert_eq!(a.to_document(&settings(24)), b.to_document(&settings(24)));
    }
    #[test]
    fn existing_layers_preserved_and_bad_rate_rejected() {
        let mut e = editor(24);
        e.apply(Command::AddTextClip {
            track_id: None,
            above: true,
            start: 0.,
            style: None,
            duration: Some(2.),
            offset_y: None,
        })
        .unwrap();
        let old = e.project().active().clips[0].clone();
        e.apply(Command::InsertDocumentaryMotion {
            spec: spec(24, Mode::Smooth),
        })
        .unwrap();
        assert_eq!(e.project().active().clip(&old.id).unwrap(), old.as_ref());
        let before = e.to_document(&settings(24));
        assert!(
            e.apply(Command::InsertDocumentaryMotion {
                spec: spec(25, Mode::Smooth)
            })
            .is_err()
        );
        assert_eq!(e.to_document(&settings(24)), before);
    }
    #[test]
    fn strict_spec_and_legacy_wire() {
        let mut value = serde_json::to_value(spec(24, Mode::Vox12)).unwrap();
        value["extra"] = serde_json::json!(1);
        assert!(serde_json::from_value::<Spec>(value).is_err());
        let e = editor(24);
        assert!(
            !e.to_document(&settings(24))
                .to_string()
                .contains("visualSampleHz")
        );
    }
}

#[cfg(test)]
mod wire_qualification_tests {
    use super::*;
    use crate::model::VideoSettings;
    use crate::{DOCUMENT_VERSION, DocumentSettings, Editor};
    #[test]
    fn version_two_is_continuous_and_future_version_is_refused() {
        let settings = DocumentSettings {
            name: "wire QA".into(),
            width: 1280,
            height: 720,
            rate_num: 24,
            rate_den: 1,
            canvas: [0, 0, 0, 255],
                    ..Default::default()
        };
        let mut old = Editor::with_video(VideoSettings {
            rate_num: 24,
            ..VideoSettings::default()
        })
        .to_document(&settings);
        old["version"] = serde_json::json!(2);
        let opened = Editor::from_document(&old).unwrap();
        assert!(
            opened
                .project()
                .active()
                .clips
                .iter()
                .all(|c| c.visual_sample_hz == 0)
        );
        let saved = opened.to_document(&settings);
        assert_eq!(saved["version"], DOCUMENT_VERSION);
        assert_eq!(DOCUMENT_VERSION, 3);
        let mut future = saved;
        future["version"] = serde_json::json!(4);
        assert!(Editor::from_document(&future).is_none());
    }
    #[test]
    fn invalid_timing_and_version_vectors_do_not_mutate_project() {
        let valid = Spec {
            version: 1,
            mode: Mode::Vox12,
            start_frame: 0,
            duration_frames: 96,
            enter_frames: 12,
            exit_frames: 12,
            rate_num: 24,
            rate_den: 1,
            title: "Original / أصلي".into(),
            subtitle: String::new(),
            font_family: "sans-serif".into(),
            grid: false,
        };
        let mut vectors = vec![];
        let mut s = valid.clone();
        s.version = 2;
        vectors.push(s);
        let mut s = valid.clone();
        s.enter_frames = 0;
        vectors.push(s);
        let mut s = valid.clone();
        s.enter_frames = 90;
        vectors.push(s);
        let mut s = valid.clone();
        s.exit_frames = u32::MAX;
        vectors.push(s);
        let mut s = valid.clone();
        s.duration_frames = u32::MAX;
        vectors.push(s);
        let mut s = valid.clone();
        s.rate_num = 29;
        vectors.push(s);
        let mut s = valid.clone();
        s.rate_den = 0;
        vectors.push(s);
        let mut s = valid.clone();
        s.start_frame = u32::MAX;
        vectors.push(s);
        let mut s = valid.clone();
        s.title = "أ".repeat(101);
        vectors.push(s);
        let mut s = valid.clone();
        s.font_family = " ".into();
        vectors.push(s);
        for spec in vectors {
            let mut p = Editor::with_video(VideoSettings {
                rate_num: 24,
                ..VideoSettings::default()
            })
            .project()
            .clone();
            let before = p.clone();
            let mut mint = IdMint::default();
            assert!(apply(&mut p, &mut mint, spec).is_err());
            assert_eq!(p, before);
        }
    }
}
