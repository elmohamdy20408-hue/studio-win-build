// SPDX-License-Identifier: AGPL-3.0-or-later
//! Optional track labels only. These never route or classify media.
#[path = "track_role_ignorables.rs"]
mod ignorables;
use unicode_properties::{GeneralCategory, GeneralCategoryGroup, UnicodeGeneralCategory};

/// One namespaced extension field, shared by commands and readers.
pub const TRACK_ROLE_KEY: &str = "elmohamdyTrackRole";

/// Do not render malformed imported metadata as a label.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrackRole<'a> {
    Absent,
    Label(&'a str),
    Unrecognized,
}

/// Validate before touching a project. Boundary Unicode spaces are trimmed; controls and line breaks reject;
/// no normalization or truncation is performed. The category table is the
/// pinned unicode-properties 0.1.4 table (Unicode 17), not the OS tables.
pub fn validate_track_role(input: &str) -> Result<&str, &'static str> {
    let label = input.trim();
    if label.is_empty() || label.chars().count() > 80 {
        return Err("Use 1 to 80 characters for a track role.");
    }
    let allowed_format = |c| {
        matches!(
            c,
            '\u{200c}' | '\u{200d}' | '\u{200e}' | '\u{200f}' | '\u{061c}'
        )
    };
    if input.chars().any(|c| {
        let allowed_category = matches!(
            c.general_category_group(),
            GeneralCategoryGroup::Letter
                | GeneralCategoryGroup::Mark
                | GeneralCategoryGroup::Number
                | GeneralCategoryGroup::Punctuation
                | GeneralCategoryGroup::Symbol
        ) || c.general_category() == GeneralCategory::SpaceSeparator;
        (!allowed_category && !allowed_format(c))
            || (ignorables::default_ignorable(c) && !allowed_format(c))
            || c == '\u{2800}'
    }) {
        return Err(
            "Track roles cannot contain controls, invisible fillers or unsupported characters.",
        );
    }
    if !label.chars().any(|c| {
        matches!(
            c.general_category_group(),
            GeneralCategoryGroup::Letter | GeneralCategoryGroup::Number
        ) && c != '\u{0640}'
    }) {
        return Err("Include at least one letter or number in a track role.");
    }
    Ok(label)
}

impl crate::model::Track {
    /// Unknown JSON types and invalid labels stay stored but are not displayed.
    pub fn role(&self) -> TrackRole<'_> {
        match self.extra.get(TRACK_ROLE_KEY) {
            None => TrackRole::Absent,
            Some(serde_json::Value::String(value)) => match validate_track_role(value) {
                Ok(label) => TrackRole::Label(label),
                Err(_) => TrackRole::Unrecognized,
            },
            Some(_) => TrackRole::Unrecognized,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Command, DocumentSettings, Editor};
    use serde_json::{Value, json};

    fn settings() -> DocumentSettings {
        DocumentSettings {
            name: "Role QA".into(),
            width: 1920,
            height: 1080,
            rate_num: 24,
            rate_den: 1,
            canvas: [0, 0, 0, 255],
        }
            ..Default::default()
    }
    fn fixture() -> Editor {
        Editor::new()
    }
    fn first(e: &Editor) -> String {
        e.project().active().tracks[0].id.clone()
    }
    fn set(id: &str, label: &str) -> Command {
        Command::SetTrackRole {
            track_id: id.into(),
            role: label.into(),
        }
    }

    #[test]
    fn role_noop_has_no_phantom_history_step() {
        let mut e = fixture();
        let before = e.project().clone();
        let id = first(&e);
        e.apply(set(&id, "VO")).unwrap();
        assert!(!e.apply(set(&id, " VO ")).unwrap().applied);
        assert!(e.undo());
        assert_eq!(e.project(), &before);
        assert!(!e.can_undo());
    }

    #[test]
    fn role_invisible_fillers_are_rejected_even_beside_letters() {
        for c in [
            '\u{3164}',
            '\u{115f}',
            '\u{1160}',
            '\u{ffa0}',
            '\u{034f}',
            '\u{17b4}',
            '\u{17b5}',
            '\u{180b}',
            '\u{180f}',
            '\u{fe00}',
            '\u{fe0f}',
            '\u{e0100}',
            '\u{e01ef}',
            '\u{2800}',
            '\u{e000}',
            '\u{0378}',
        ] {
            assert!(validate_track_role(&c.to_string()).is_err(), "{c:?}");
            assert!(validate_track_role(&format!("A{c}")).is_err(), "A{c:?}");
        }
        assert_eq!(unicode_properties::UNICODE_VERSION, (17, 0, 0));
        assert!(ignorables::default_ignorable('\u{3164}'));
        assert!(validate_track_role("\u{a0}").is_err());
        assert!(validate_track_role("\u{3000}").is_err());
        assert_eq!(
            validate_track_role(&format!(" {} ", "A".repeat(80)))
                .unwrap()
                .chars()
                .count(),
            80
        );
        assert!(validate_track_role(&format!("A{}", "\u{0301}".repeat(79))).is_ok());
    }

    #[test]
    fn role_flat_legacy_and_multitimeline_precedence_are_preserved() {
        let e = fixture();
        let mut d = e.to_document(&settings());
        d["tracks"][0][TRACK_ROLE_KEY] = json!("Flat");
        d["timelines"][0]["tracks"][0][TRACK_ROLE_KEY] = json!("Timeline");
        let multi = Editor::from_document(&d).unwrap();
        assert_eq!(
            multi.project().active().tracks[0].role(),
            TrackRole::Label("Timeline")
        );
        d.as_object_mut().unwrap().remove("timelines");
        d.as_object_mut().unwrap().remove("activeTimelineId");
        let flat = Editor::from_document(&d).unwrap();
        assert_eq!(
            flat.project().active().tracks[0].role(),
            TrackRole::Label("Flat")
        );
        assert_eq!(
            flat.to_document(&settings())["tracks"][0][TRACK_ROLE_KEY],
            json!("Flat")
        );
    }

    #[test]
    fn role_target_is_scoped_to_the_active_timeline() {
        let mut e = fixture();
        let id = first(&e);
        e.apply(set(&id, "Original")).unwrap();
        let original = e.project().active().clone();
        e.apply(Command::AddTimeline).unwrap();
        let second = first(&e);
        e.apply(set(&second, "Other")).unwrap();
        assert_eq!(&*e.project().timelines[0], &original);
        assert_eq!(
            e.project().active().tracks[0].role(),
            TrackRole::Label("Other")
        );
        e.undo();
        assert_eq!(e.project().active().tracks[0].role(), TrackRole::Absent);
        assert_eq!(&*e.project().timelines[0], &original);
    }

    #[test]
    fn role_batch_failure_is_atomic_and_clear_absent_is_noop() {
        let mut e = fixture();
        let id = first(&e);
        let before = e.project().clone();
        assert!(
            !e.apply(Command::ClearTrackRole {
                track_id: id.clone()
            })
            .unwrap()
            .applied
        );
        let bad = Command::Batch {
            commands: vec![set(&id, "VO"), set(&id, "\n")],
        };
        assert!(e.apply(bad).is_err());
        assert_eq!(e.project(), &before);
        assert!(!e.can_undo());
    }

    #[test]
    fn role_unicode_validation_vectors() {
        for s in [
            "A-roll",
            " موسيقى 1 ",
            "Cam\u{a0}A",
            "e\u{301}",
            "A\u{200c}ب",
            "A\u{061c}ب",
        ] {
            assert!(validate_track_role(s).is_ok(), "{s:?}");
        }
        for s in [
            "",
            "  ",
            "\u{200d}",
            "\u{064e}",
            "\u{0640}",
            "🎵",
            "A\nB",
            "\nA",
            "A\t",
            "A\u{202e}B",
            "A\u{2067}B",
            "A\u{200b}B",
            "A\u{feff}B",
            "A\u{ad}B",
            "A\u{2028}B",
            "A\u{13430}B",
            "A\u{2060}B",
        ] {
            assert!(validate_track_role(s).is_err(), "{s:?}");
        }
        assert_eq!(validate_track_role("\u{a0}A\u{a0}").unwrap(), "A");
        assert!(validate_track_role(&"A".repeat(80)).is_ok());
        assert!(validate_track_role(&"A".repeat(81)).is_err());
    }

    #[test]
    fn role_wire_requires_explicit_set_or_clear() {
        for v in [
            json!({"op":"setTrackRole","trackId":"T1"}),
            json!({"op":"setTrackRole","trackId":"T1","role":null}),
            json!({"op":"setTrackRole","trackId":"T1","Role":"VO"}),
        ] {
            assert!(serde_json::from_value::<Command>(v).is_err());
        }
        let c: Command =
            serde_json::from_value(json!({"op":"clearTrackRole","trackId":"T1"})).unwrap();
        assert!(!c.is_view_state());
        assert!(!set("T1", "VO").is_view_state());
    }

    #[test]
    fn role_set_clear_undo_redo_are_exact() {
        let mut e = fixture();
        let id = first(&e);
        let before = e.project().clone();
        e.apply(set(&id, " VO ")).unwrap();
        assert_eq!(
            e.project().active().tracks[0].role(),
            TrackRole::Label("VO")
        );
        let after = e.project().clone();
        assert!(e.undo());
        assert_eq!(e.project(), &before);
        assert!(e.redo());
        assert_eq!(e.project(), &after);
        e.apply(Command::ClearTrackRole { track_id: id }).unwrap();
        assert_eq!(e.project(), &before);
        assert!(e.undo());
        assert_eq!(e.project(), &after);
    }

    #[test]
    fn role_noop_preserves_redo_and_invalid_is_atomic() {
        let mut e = fixture();
        let id = first(&e);
        e.apply(set(&id, "VO")).unwrap();
        e.apply(set(&id, "Music")).unwrap();
        e.undo();
        let before = e.project().clone();
        assert!(!e.apply(set(&id, " VO ")).unwrap().applied);
        assert!(e.can_redo());
        assert!(e.apply(set(&id, "A\nB")).is_err());
        assert_eq!(e.project(), &before);
        assert!(e.can_redo());
        assert!(e.apply(set("missing", "A\nB")).is_err());
        assert!(!e.apply(set("missing", "VO")).unwrap().applied);
        assert!(e.can_redo());
    }

    #[test]
    fn role_foreign_types_and_flat_mirror_roundtrip() {
        for value in [
            Value::Null,
            json!(3),
            json!({"future":true}),
            json!([1, 2]),
            json!(""),
            json!("A\u{202e}B"),
            json!(" VO "),
        ] {
            let e = fixture();
            let mut d = e.to_document(&settings());
            d["timelines"][0]["tracks"][0][TRACK_ROLE_KEY] = value.clone();
            d["timelines"][0]["tracks"][0]["otherFuture"] = json!({"a":1});
            let mut e = Editor::from_document(&d).unwrap();
            let id = first(&e);
            assert_eq!(
                e.project().active().tracks[0].role(),
                if value == json!(" VO ") {
                    TrackRole::Label("VO")
                } else {
                    TrackRole::Unrecognized
                }
            );
            let saved = e.to_document(&settings());
            assert_eq!(
                saved["tracks"][0].as_object().unwrap().get(TRACK_ROLE_KEY),
                Some(&value)
            );
            assert_eq!(
                saved["timelines"][0]["tracks"][0]
                    .as_object()
                    .unwrap()
                    .get(TRACK_ROLE_KEY),
                Some(&value)
            );
            let before = e.project().clone();
            e.apply(set(&id, "VO")).unwrap();
            e.undo();
            assert_eq!(e.project(), &before);
            e.apply(Command::ClearTrackRole { track_id: id }).unwrap();
            assert!(
                !e.project().active().tracks[0]
                    .extra
                    .contains_key(TRACK_ROLE_KEY)
            );
            e.undo();
            assert_eq!(e.project(), &before);
        }
    }

    #[test]
    fn role_duplicate_labels_remove_restore_and_copy_independence() {
        let mut e = fixture();
        let id = first(&e);
        e.apply(set(&id, "VO")).unwrap();
        let second = e
            .apply(Command::AddTrack { bottom: false })
            .unwrap()
            .created_id
            .unwrap();
        e.apply(set(&second, "VO")).unwrap();
        let before = e.project().clone();
        e.apply(Command::RemoveTrack { track_id: second }).unwrap();
        e.undo();
        assert_eq!(e.project(), &before);
        e.redo();
        e.undo();
        assert_eq!(e.project(), &before);
        let d = e.to_document(&settings());
        let copy = Editor::from_document(&d).unwrap();
        e.apply(set(&id, "Music")).unwrap();
        assert_eq!(copy.project(), &before);
    }
    #[test]
    fn role_unicode_policy_is_exhaustive_over_every_scalar() {
        let mut ignored = 0usize;
        for scalar in 0..=0x10ffff {
            let Some(c) = char::from_u32(scalar) else {
                // U+D800..=U+DFFF are surrogates, not Unicode scalar values.
                // Rust strings cannot contain them, so they are deliberately skipped.
                continue;
            };
            let is_ignored = ignorables::default_ignorable(c);
            ignored += usize::from(is_ignored);
            let permitted_mark = matches!(
                c,
                '\u{200c}' | '\u{200d}' | '\u{200e}' | '\u{200f}' | '\u{061c}'
            );
            let category_ok = matches!(
                c.general_category_group(),
                GeneralCategoryGroup::Letter
                    | GeneralCategoryGroup::Mark
                    | GeneralCategoryGroup::Number
                    | GeneralCategoryGroup::Punctuation
                    | GeneralCategoryGroup::Symbol
            ) || c.general_category() == GeneralCategory::SpaceSeparator;
            let expected = (permitted_mark || category_ok && !is_ignored) && c != '\u{2800}';
            assert_eq!(
                validate_track_role(&format!("A{c}")).is_ok(),
                expected,
                "U+{scalar:04X}"
            );
            let single_expected = matches!(
                c.general_category_group(),
                GeneralCategoryGroup::Letter | GeneralCategoryGroup::Number
            ) && c != '\u{0640}'
                && !is_ignored;
            assert_eq!(
                validate_track_role(&c.to_string()).is_ok(),
                single_expected,
                "single U+{scalar:04X}"
            );
        }
        assert_eq!(ignored, 4174);
        // SIDETIC LETTER N01: Age17.0, Other_Letter, not default-ignorable.
        // https://util.unicode.org/UnicodeJsps/character.jsp?a=10940
        assert_eq!('\u{10940}'.general_category(), GeneralCategory::OtherLetter);
        assert!(validate_track_role("\u{10940}").is_ok());
    }

    #[test]
    fn role_policy_matches_independent_unicode17_spot_vectors() {
        // Categories/names were checked against the official UnicodeData17
        // bytes, not unicode-properties. Expected booleans are explicit policy
        // cases and are not computed from this validator's category logic.
        let vectors = include_str!("../../../docs/track-role-unicode17-spot-checks.tsv");
        let mut checked = 0;
        for line in vectors
            .lines()
            .filter(|line| !line.starts_with('#') && !line.is_empty())
        {
            let fields: Vec<_> = line.split('\t').collect();
            assert_eq!(fields.len(), 5);
            let scalar = u32::from_str_radix(fields[0], 16).expect("codepoint");
            let c = char::from_u32(scalar).expect("spot checks are scalar values");
            assert!(matches!(fields[2], "0" | "1") && matches!(fields[3], "0" | "1"));
            assert_eq!(
                validate_track_role(&format!("A{c}B")).is_ok(),
                fields[2] == "1",
                "interior U+{} {} {}",
                fields[0],
                fields[1],
                fields[4]
            );
            assert_eq!(
                validate_track_role(&c.to_string()).is_ok(),
                fields[3] == "1",
                "single U+{} {} {}",
                fields[0],
                fields[1],
                fields[4]
            );
            checked += 1;
        }
        assert_eq!(checked, 48);
    }

    #[test]
    fn role_allowed_marks_at_boundaries_and_repeated_are_deliberate() {
        for mark in ['\u{200c}', '\u{200d}', '\u{200e}', '\u{200f}', '\u{061c}'] {
            assert!(validate_track_role(&format!("{mark}A{mark}")).is_ok());
            assert!(validate_track_role(&format!("A{}", mark.to_string().repeat(79))).is_ok());
        }
        for rejected in ["\nA", "A\t", "\u{85}A", "A\u{2028}", "\u{2029}A"] {
            assert!(validate_track_role(rejected).is_err());
        }
    }

    #[test]
    fn role_missing_inactive_target_is_noop_and_invalid_does_not_mint_ids() {
        let mut e = fixture();
        let inactive_id = first(&e);
        e.apply(set(&inactive_id, "Original")).unwrap();
        e.apply(Command::AddTimeline).unwrap();
        let before = e.project().clone();
        let history = (e.can_undo(), e.can_redo());
        assert!(!e.apply(set(&inactive_id, "Ignored")).unwrap().applied);
        assert!(
            !e.apply(Command::ClearTrackRole {
                track_id: inactive_id
            })
            .unwrap()
            .applied
        );
        assert_eq!(e.project(), &before);
        assert_eq!((e.can_undo(), e.can_redo()), history);
        let mut control = fixture();
        let mut refused = fixture();
        let id = first(&refused);
        assert!(refused.apply(set(&id, "A\u{3164}")).is_err());
        let expected = control
            .apply(Command::AddTrack { bottom: false })
            .unwrap()
            .created_id;
        let actual = refused
            .apply(Command::AddTrack { bottom: false })
            .unwrap()
            .created_id;
        assert_eq!(actual, expected);
        assert_eq!(refused.project(), control.project());
    }

    #[test]
    fn role_json_map_order_canary_requires_sorted_keys() {
        let mut map = serde_json::Map::new();
        map.insert("b".into(), Value::Null);
        map.insert("a".into(), Value::Null);
        assert_eq!(
            map.keys().map(String::as_str).collect::<Vec<_>>(),
            vec!["a", "b"]
        );
    }
}
