// SPDX-License-Identifier: AGPL-3.0-or-later
//! ES-WT-0001: one atomic animated whole title, not per-word animation.
//! Shared by the Studio card adapter and its native export fixture.
use concat_project::Command;
use concat_project::commands::elmohamdy_keyed_titles::{KeyedTitleSpec, TitleKeySpec};
use concat_project::model::{KeyProperty, TextStyle};

pub const CARD_ID: &str = "elmohamdy_working_titles.animated";

/// Opacity plus a short vertical settle, held in the centre, then faded out.
/// The command owns validation and placement. Invalid input must not mutate.
/// Normalized keys survive duration edits; one command is one undo step.
pub fn insertion(
    track_id: Option<String>,
    start: f64,
    duration: f64,
    offset_y: f64,
    style: TextStyle,
) -> Command {
    let mut keys = Vec::new();
    for (property, samples) in [
        (
            KeyProperty::Opacity,
            [(0.0, 0.0), (0.15, 1.0), (0.85, 1.0), (1.0, 0.0)],
        ),
        (
            KeyProperty::OffsetY,
            [(0.0, 0.08), (0.15, 0.0), (0.85, 0.0), (1.0, 0.0)],
        ),
    ] {
        keys.extend(samples.map(|(at, value)| TitleKeySpec {
            property,
            at,
            value,
        }));
    }
    Command::InsertKeyedTitles {
        titles: vec![KeyedTitleSpec {
            track_id,
            above: true,
            start,
            duration,
            offset_y,
            style,
            keys,
        }],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use concat_project::{DocumentSettings, Editor};

    #[test]
    fn command_keys_undo_redo_and_reopen() {
        let mut editor = Editor::new();
        let settings = DocumentSettings {
            name: "Working title fixture".into(),
            width: 320,
            height: 180,
            rate_num: 30,
            rate_den: 1,
            canvas: [0, 0, 0, 255],
                    ..Default::default()
        };
        let before = editor.to_document(&settings);
        let id = editor
            .apply(insertion(None, 0.0, 3.0, 0.0, TextStyle::default()))
            .unwrap()
            .created_id
            .unwrap();
        let after = editor.to_document(&settings);
        let clip = editor.project().active().clip(&id).unwrap();
        assert_eq!(clip.keys.len(), 8);
        assert_eq!(clip.value_at(KeyProperty::Opacity, 0.0), 0.0);
        assert_eq!(clip.value_at(KeyProperty::Opacity, 0.5), 1.0);
        assert_eq!(clip.value_at(KeyProperty::Opacity, 1.0), 0.0);
        assert_eq!(clip.value_at(KeyProperty::OffsetY, 0.0), 0.08);
        assert_eq!(clip.value_at(KeyProperty::OffsetY, 0.5), 0.0);
        assert!(editor.undo());
        assert_eq!(editor.to_document(&settings), before);
        assert!(!editor.can_undo());
        assert!(editor.redo());
        assert_eq!(editor.to_document(&settings), after);
        let bytes = serde_json::to_vec(&after).unwrap();
        let value = serde_json::from_slice(&bytes).unwrap();
        let reopened = Editor::from_document(&value).unwrap();
        assert_eq!(reopened.to_document(&settings), after);
    }

    #[test]
    fn invalid_input_is_atomic() {
        let mut editor = Editor::new();
        let settings = DocumentSettings {
            name: "Working title fixture".into(),
            width: 320,
            height: 180,
            rate_num: 30,
            rate_den: 1,
            canvas: [0, 0, 0, 255],
                    ..Default::default()
        };
        let before = editor.to_document(&settings);
        for duration in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            assert!(
                editor
                    .apply(insertion(None, 0.0, duration, 0.0, TextStyle::default()))
                    .is_err()
            );
            assert_eq!(editor.to_document(&settings), before);
            assert!(!editor.can_undo());
        }
        assert!(
            editor
                .apply(insertion(
                    Some("missing-lane".into()),
                    0.0,
                    3.0,
                    0.0,
                    TextStyle::default()
                ))
                .is_err()
        );
        assert_eq!(editor.to_document(&settings), before);
        assert!(!editor.can_undo());
    }
}
