// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bounded atomic native title insertion. Linear keys only, no desktop binding.
//! Uses the existing title placement and key commands with actual minted IDs.
//! Placement may move to a free gap on a named lane, as AddTextClip does.
//! Valid specs do not prove painted ink, safe area, readability or AV sync.
use super::{Command, CommandError, IdMint, Outcome, apply as apply_command};
use crate::model::{KEY_EPSILON, KeyEase, KeyProperty, Project, TextStyle};
use serde::{Deserialize, Serialize};

/// A native linear key. `at` is normalized clip progress, not seconds.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TitleKeySpec {
    /// One of opacity, offsetX, offsetY or scale.
    pub property: KeyProperty,
    /// Normalized progress in 0..=1.
    pub at: f64,
    /// Value in the supported property range.
    pub value: f64,
}

/// One original title. All fields explicit; selected input sizes are bounded.
/// Runs are refused; a whole title has one style. No ASR or automatic timing.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct KeyedTitleSpec {
    /// Named existing lane, or automatic native placement.
    pub track_id: Option<String>,
    /// Automatic placement above occupied lanes when true.
    pub above: bool,
    /// Requested start in seconds, 0..=86400.
    pub start: f64,
    /// Duration in seconds, 0.1..=3600, ending by 86400.
    pub duration: f64,
    /// Initial vertical offset, frame-height fraction -1..=1.
    pub offset_y: f64,
    /// One whole-title native style; runs are refused.
    pub style: TextStyle,
    /// 1..=32 validated linear keys.
    pub keys: Vec<TitleKeySpec>,
}

impl KeyedTitleSpec {
    /// All numeric input fields, including plate dimensions and keys.
    pub(super) fn has_non_finite(&self) -> bool {
        let s = &self.style;
        [
            self.start,
            self.duration,
            self.offset_y,
            s.font_size,
            s.font_weight,
            s.opacity,
            s.stroke_width,
            s.line_height,
            s.tracking,
            s.max_width,
            s.max_height,
            s.background_radius,
            s.background_padding_x,
            s.background_padding_y,
        ]
        .iter()
        .any(|x| !x.is_finite())
            || self
                .keys
                .iter()
                .any(|k| !k.at.is_finite() || !k.value.is_finite())
    }
}

fn invalid(reason: &str) -> CommandError {
    CommandError::InvalidKeyedTitles {
        reason: reason.into(),
    }
}
fn range(n: f64, lo: f64, hi: f64) -> bool {
    n.is_finite() && (lo..=hi).contains(&n)
}
fn hex(s: &str, allow_empty: bool) -> bool {
    (allow_empty && s.is_empty())
        || ((s.len() == 7 || s.len() == 9)
            && s.starts_with('#')
            && s[1..].bytes().all(|b| b.is_ascii_hexdigit()))
}
fn validate(titles: &[KeyedTitleSpec]) -> Result<(), CommandError> {
    if !(1..=8).contains(&titles.len()) {
        return Err(invalid("expected 1..=8 titles"));
    }
    for t in titles {
        if !range(t.start, 0., 86400.)
            || !range(t.duration, 0.1, 3600.)
            || t.start + t.duration > 86400.
            || !range(t.offset_y, -1., 1.)
        {
            return Err(invalid("invalid timeline span or offset"));
        }
        if t.track_id
            .as_ref()
            .is_some_and(|s| s.is_empty() || s.len() > 128)
        {
            return Err(invalid("invalid track identifier"));
        }
        let s = &t.style;
        if s.content.trim().is_empty()
            || s.content.chars().count() > 512
            || s.font_family.trim().is_empty()
            || s.font_family.len() > 256
            || !s.runs.is_empty()
            || !hex(&s.color, false)
            || !hex(&s.stroke_color, false)
            || !hex(&s.background, true)
            || !range(s.font_size, 0.01, 0.3)
            || !range(s.font_weight, 100., 900.)
            || !range(s.opacity, 0., 1.)
            || !range(s.stroke_width, 0., 0.05)
            || !range(s.line_height, 0.5, 4.)
            || !range(s.tracking, -0.05, 0.05)
            || !range(s.max_width, 0., 1.)
            || !range(s.max_height, 0., 1.)
            || !range(s.background_radius, 0., 0.2)
            || !range(s.background_padding_x, 0., 0.2)
            || !range(s.background_padding_y, 0., 0.2)
        {
            return Err(invalid("invalid or unsupported title style"));
        }
        if !(1..=32).contains(&t.keys.len()) {
            return Err(invalid("expected 1..=32 keys per title"));
        }
        for (i, k) in t.keys.iter().enumerate() {
            let supported = match k.property {
                KeyProperty::Opacity => range(k.value, 0., 1.),
                KeyProperty::OffsetX | KeyProperty::OffsetY => range(k.value, -1., 1.),
                KeyProperty::Scale => range(k.value, 0.1, 4.),
                _ => false,
            };
            if !range(k.at, 0., 1.) || !supported {
                return Err(invalid("invalid or unsupported linear key"));
            }
            if t.keys[..i]
                .iter()
                .any(|old| old.property == k.property && (old.at - k.at).abs() <= KEY_EPSILON)
            {
                return Err(invalid(
                    "keys on one property collide within native tolerance",
                ));
            }
        }
    }
    Ok(())
}

pub(super) fn apply(
    project: &mut Project,
    mint: &mut IdMint,
    titles: Vec<KeyedTitleSpec>,
) -> Result<Outcome, CommandError> {
    validate(&titles)?;
    // Stage both. Failure, including a vanished lane after an earlier title,
    // changes neither the document nor the mint. No guess about ID suffixes.
    let mut staged = project.clone();
    let mut staged_mint = mint.clone();
    let mut last = None;
    for t in titles {
        let id = apply_command(
            &mut staged,
            &mut staged_mint,
            Command::AddTextClip {
                track_id: t.track_id,
                above: t.above,
                start: t.start,
                style: Some(t.style),
                duration: Some(t.duration),
                offset_y: Some(t.offset_y),
            },
        )?
        .created_id
        .ok_or_else(|| invalid("native insertion returned no ID"))?;
        for key in t.keys {
            apply_command(
                &mut staged,
                &mut staged_mint,
                Command::SetClipKey {
                    clip_id: id.clone(),
                    property: key.property,
                    at: key.at,
                    value: key.value,
                    ease: KeyEase::LINEAR,
                },
            )?;
        }
        last = Some(id);
    }
    *project = staged;
    *mint = staged_mint;
    Ok(Outcome {
        created_id: last,
        applied: true,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{DocumentSettings, Editor};
    fn spec() -> KeyedTitleSpec {
        KeyedTitleSpec {
            track_id: None,
            above: true,
            start: 0.,
            duration: 3.,
            offset_y: 0.,
            style: TextStyle {
                content: "Original training title".into(),
                ..TextStyle::default()
            },
            keys: [(0., 0.), (0.1, 1.), (0.9, 1.), (1., 0.)]
                .into_iter()
                .map(|(at, value)| TitleKeySpec {
                    property: KeyProperty::Opacity,
                    at,
                    value,
                })
                .collect(),
        }
    }
    fn command(titles: Vec<KeyedTitleSpec>) -> Command {
        Command::InsertKeyedTitles { titles }
    }
    #[test]
    fn one_atomic_undo_redo_and_byte_json_reopen() {
        let mut e = Editor::new();
        let settings = DocumentSettings {
            name: "Original keyed-title tests".into(),
            width: 360,
            height: 640,
            rate_num: 30,
            rate_den: 1,
            canvas: [0, 0, 0, 255],
                    ..Default::default()
        };
        let before = e.to_document(&settings);
        let mut b = spec();
        b.style.content = "Second original title".into();
        b.start = 1.;
        let id = e
            .apply(command(vec![spec(), b]))
            .unwrap()
            .created_id
            .unwrap();
        assert_eq!(e.project().active().clips.len(), 2);
        let c = e.project().active().clip(&id).unwrap();
        assert_eq!(c.keys.len(), 4);
        assert_eq!(c.value_at(KeyProperty::Opacity, 0.5), 1.);
        let after = e.to_document(&settings);
        assert!(e.undo());
        assert_eq!(e.to_document(&settings), before);
        assert!(!e.can_undo());
        assert!(e.redo());
        assert_eq!(e.to_document(&settings), after);
        assert!(!e.can_redo());
        let bytes = serde_json::to_vec(&after).unwrap();
        let reopened = Editor::from_document(&serde_json::from_slice(&bytes).unwrap()).unwrap();
        assert_eq!(reopened.to_document(&settings), after);
    }
    #[test]
    fn late_track_failure_preserves_project_history_redo_and_mint() {
        let mut e = Editor::new();
        let settings = DocumentSettings {
            name: "Original keyed-title tests".into(),
            width: 360,
            height: 640,
            rate_num: 30,
            rate_den: 1,
            canvas: [0, 0, 0, 255],
                    ..Default::default()
        };
        e.apply(command(vec![spec()])).unwrap();
        assert!(e.undo());
        let before = e.to_document(&settings);
        let mut bad = spec();
        bad.track_id = Some("missing-lane".into());
        assert_eq!(
            e.apply(command(vec![spec(), bad])),
            Err(CommandError::TrackGone)
        );
        assert_eq!(e.to_document(&settings), before);
        assert!(e.can_redo());
        assert!(!e.can_undo());
        assert!(e.redo());
        // A direct command-level failure must also leave the staged mint intact.
        let mut p = Project::with_video(Default::default());
        let mut m = IdMint::default();
        let mut expected = m.clone();
        let mut bad = spec();
        bad.track_id = Some("missing-lane".into());
        assert_eq!(
            apply(&mut p, &mut m, vec![spec(), bad]),
            Err(CommandError::TrackGone)
        );
        assert_eq!(m.next("c"), expected.next("c"));
    }

    #[test]
    fn bounds_nonfinite_and_key_collision_reject_without_edits() {
        let mut cases: Vec<Vec<KeyedTitleSpec>> = vec![vec![], vec![spec(); 9]];
        let mut add = |change: fn(&mut KeyedTitleSpec)| {
            let mut t = spec();
            change(&mut t);
            cases.push(vec![t]);
        };
        add(|t| t.start = -1.);
        add(|t| t.start = 86400.);
        add(|t| t.duration = 0.099);
        add(|t| t.duration = 3600.01);
        add(|t| t.offset_y = 1.01);
        add(|t| t.style.content = " ".into());
        add(|t| t.style.content = "x".repeat(513));
        add(|t| t.style.font_family = "x".repeat(257));
        add(|t| t.style.color = "red".into());
        add(|t| t.style.background = "#bad!bad".into());
        add(|t| t.style.font_size = 0.31);
        add(|t| t.style.background_padding_x = 0.21);
        add(|t| t.keys.clear());
        add(|t| t.keys = vec![t.keys[0].clone(); 33]);
        add(|t| t.keys[0].property = KeyProperty::Volume);
        add(|t| t.keys[0].value = 1.1);
        add(|t| t.keys[0].at = -0.1);
        add(|t| t.keys[1].at = KEY_EPSILON);
        add(|t| t.track_id = Some("x".repeat(129)));
        for titles in cases {
            let mut e = Editor::new();
            let before = e.project().clone();
            assert!(e.apply(command(titles)).is_err());
            assert_eq!(e.project(), &before);
            assert!(!e.can_undo());
            assert!(!e.can_redo());
        }
        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            for field in 0..16 {
                let mut t = spec();
                let target = match field {
                    0 => &mut t.start,
                    1 => &mut t.duration,
                    2 => &mut t.offset_y,
                    3 => &mut t.style.font_size,
                    4 => &mut t.style.font_weight,
                    5 => &mut t.style.opacity,
                    6 => &mut t.style.stroke_width,
                    7 => &mut t.style.line_height,
                    8 => &mut t.style.tracking,
                    9 => &mut t.style.max_width,
                    10 => &mut t.style.max_height,
                    11 => &mut t.style.background_radius,
                    12 => &mut t.style.background_padding_x,
                    13 => &mut t.style.background_padding_y,
                    14 => &mut t.keys[0].at,
                    _ => &mut t.keys[0].value,
                };
                *target = bad;
                let c = command(vec![t]);
                assert!(c.has_non_finite());
                assert_eq!(Editor::new().apply(c), Err(CommandError::NotANumber));
            }
        }
    }
    #[test]
    fn normalized_linear_keys_serde_and_native_placement_contract() {
        let mut e = Editor::new();
        let mut t = spec();
        t.keys = vec![
            TitleKeySpec {
                property: KeyProperty::OffsetY,
                at: 0.,
                value: 0.2,
            },
            TitleKeySpec {
                property: KeyProperty::OffsetY,
                at: 1.,
                value: 0.,
            },
            TitleKeySpec {
                property: KeyProperty::Opacity,
                at: 0.,
                value: 0.,
            },
            TitleKeySpec {
                property: KeyProperty::Opacity,
                at: 1.,
                value: 1.,
            },
            TitleKeySpec {
                property: KeyProperty::Scale,
                at: 0.,
                value: 1.,
            },
            TitleKeySpec {
                property: KeyProperty::Scale,
                at: 1.,
                value: 1.1,
            },
        ];
        let c = command(vec![t]);
        let bytes = serde_json::to_vec(&c).unwrap();
        let c: Command = serde_json::from_slice(&bytes).unwrap();
        let id = e.apply(c).unwrap().created_id.unwrap();
        let clip = e.project().active().clip(&id).unwrap();
        assert_eq!(clip.keys.len(), 6);
        assert_eq!(clip.value_at(KeyProperty::OffsetY, 0.5), 0.1);
        assert_eq!(clip.value_at(KeyProperty::Opacity, 0.5), 0.5);
        assert_eq!(clip.value_at(KeyProperty::Scale, 0.5), 1.05);
        let track = clip.track_id.clone();
        let mut t = spec();
        t.track_id = Some(track);
        t.start = 0.;
        let id = e.apply(command(vec![t])).unwrap().created_id.unwrap();
        assert!(e.project().active().clip(&id).unwrap().start >= 3.);
        let id = e.apply(command(vec![spec()])).unwrap().created_id.unwrap();
        assert_eq!(e.project().active().clip(&id).unwrap().start, 0.);
        let mut json = serde_json::to_value(spec()).unwrap();
        json["unexpected"] = true.into();
        assert!(serde_json::from_value::<KeyedTitleSpec>(json).is_err());
    }
    #[test]
    fn undo_then_insert_uses_actual_fresh_ids_and_nested_batch_rolls_back_project() {
        let mut e = Editor::new();
        let first = e.apply(command(vec![spec()])).unwrap().created_id.unwrap();
        assert!(e.undo());
        let second = e.apply(command(vec![spec()])).unwrap().created_id.unwrap();
        assert_ne!(first, second);
        assert_eq!(e.project().active().clips.len(), 1);
        assert_eq!(e.project().active().clip(&second).unwrap().keys.len(), 4);
        assert!(!e.can_redo());
        let before = e.project().clone();
        let mut bad = spec();
        bad.track_id = Some("gone".into());
        assert!(
            e.apply(Command::Batch {
                commands: vec![command(vec![spec()]), command(vec![bad])]
            })
            .is_err()
        );
        assert_eq!(e.project(), &before);
    }
    #[test]
    fn maximum_selected_counts_and_just_outside_key_tolerance_are_preserved() {
        let mut t = spec();
        t.style.content = "أ".repeat(512);
        t.keys = (0..32)
            .map(|i| TitleKeySpec {
                property: KeyProperty::Opacity,
                at: i as f64 / 31.,
                value: (i % 2) as f64,
            })
            .collect();
        let mut e = Editor::new();
        e.apply(command(vec![t; 8])).unwrap();
        assert_eq!(e.project().active().clips.len(), 8);
        assert!(
            e.project()
                .active()
                .clips
                .iter()
                .all(|c| c.keys.len() == 32)
        );
        let mut t = spec();
        t.keys[1].at = KEY_EPSILON + 0.000001;
        let id = e.apply(command(vec![t])).unwrap().created_id.unwrap();
        assert_eq!(e.project().active().clip(&id).unwrap().keys.len(), 4);
    }
}
