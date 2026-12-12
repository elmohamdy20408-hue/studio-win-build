// SPDX-License-Identifier: AGPL-3.0-or-later
//! Regression coverage for the optional read-only host preflight.
use super::*;
use crate::commands::PaperCutShot;
use crate::model::{MediaItem, MediaKind};

fn fixture() -> Editor {
    let mut editor = Editor::new();
    editor.project.media.push(MediaItem {
        id: "m10".into(),
        name: "Camera".into(),
        path: "/original.mp4".into(),
        kind: MediaKind::Video,
        duration: Some(10.0),
        width: Some(1920),
        height: Some(1080),
        ..Default::default()
    });
    editor.mint.adopt_project(&editor.project);
    editor
}

fn relink(path: &str) -> Command {
    Command::UpdateMediaPath {
        media_id: "m10".into(),
        new_path: path.into(),
    }
}

fn paper() -> Command {
    Command::AssemblePaperCut {
        shots: vec![PaperCutShot {
            media_id: "m10".into(),
            source_in: 0.0,
            source_out: 1.0,
            rationale: String::new(),
        }],
        keep_audio: false,
    }
}

fn refuse() -> CommandError {
    CommandError::InvalidPaperCut {
        reason: "test preflight refusal".into(),
    }
}

fn rename(editor: &Editor, name: &str) -> Command {
    Command::RenameTimeline {
        timeline_id: editor.project.active_timeline_id.clone(),
        name: name.into(),
    }
}

#[test]
fn nested_leaves_see_the_current_staged_project_with_one_history_step() {
    let mut editor = fixture();
    let before = editor.project.clone();
    let mut seen = Vec::new();
    editor
        .apply_within_preflight(
            None,
            Command::Batch {
                commands: vec![
                    relink("/first.mp4"),
                    Command::Batch {
                        commands: vec![relink("/second.mp4"), paper()],
                    },
                ],
            },
            &mut |project, command| {
                assert!(!matches!(command, Command::Batch { .. }));
                seen.push(project.media_by_id("m10").unwrap().path.clone());
                Ok(())
            },
        )
        .unwrap();
    assert_eq!(seen, ["/original.mp4", "/first.mp4", "/second.mp4"]);
    assert_eq!(
        editor.project.media_by_id("m10").unwrap().path,
        "/second.mp4"
    );
    assert_eq!(editor.project.timelines.len(), before.timelines.len() + 1);
    assert_eq!(editor.undo.len(), 1);
    let after = editor.project.clone();
    assert!(editor.undo());
    assert_eq!(editor.project, before);
    assert!(!editor.can_undo());
    assert!(editor.redo());
    assert_eq!(editor.project, after);
}

#[test]
fn a_late_nested_refusal_keeps_project_history_and_redo() {
    let mut editor = fixture();
    editor.apply(rename(&editor, "Before refusal")).unwrap();
    editor.apply(rename(&editor, "Preserved redo")).unwrap();
    assert!(editor.undo());
    let before = editor.project.clone();
    let undo_count = editor.undo.len();
    let redo_count = editor.redo.len();
    let result = editor.apply_within_preflight(
        None,
        Command::Batch {
            commands: vec![
                Command::AddTimeline,
                Command::Batch {
                    commands: vec![relink("/staged.mp4"), paper()],
                },
            ],
        },
        &mut |project, command| {
            if matches!(command, Command::AssemblePaperCut { .. }) {
                assert_eq!(project.media_by_id("m10").unwrap().path, "/staged.mp4");
                assert_eq!(project.timelines.len(), before.timelines.len() + 1);
                return Err(refuse());
            }
            Ok(())
        },
    );
    assert_eq!(result, Err(refuse()));
    assert_eq!(editor.project, before);
    assert_eq!(editor.undo.len(), undo_count);
    assert_eq!(editor.redo.len(), redo_count);
    assert!(editor.redo());
    assert_eq!(editor.project.active().name, "Preserved redo");
}

#[test]
fn the_nonfinite_batch_gate_runs_before_any_host_check() {
    let mut editor = fixture();
    let before = editor.project.clone();
    let mut bad = paper();
    let Command::AssemblePaperCut { shots, .. } = &mut bad else {
        unreachable!()
    };
    shots[0].source_out = f64::NAN;
    let mut checks = 0;
    let result = editor.apply_within_preflight(
        None,
        Command::Batch {
            commands: vec![
                relink("/must-not-apply.mp4"),
                Command::Batch {
                    commands: vec![bad],
                },
            ],
        },
        &mut |_, _| {
            checks += 1;
            Ok(())
        },
    );
    assert_eq!(result, Err(CommandError::NotANumber));
    assert_eq!(checks, 0);
    assert_eq!(editor.project, before);
    assert!(!editor.can_undo());
}

#[test]
fn a_checked_noop_does_not_consume_redo_or_add_history() {
    let mut editor = fixture();
    editor.apply(rename(&editor, "Can redo")).unwrap();
    editor.undo();
    let before = editor.project.clone();
    let mut checks = 0;
    let outcome = editor
        .apply_within_preflight(None, rename(&editor, &before.active().name), &mut |_, _| {
            checks += 1;
            Ok(())
        })
        .unwrap();
    assert!(!outcome.applied);
    assert_eq!(checks, 1);
    assert_eq!(editor.project, before);
    assert!(!editor.can_undo());
    assert!(editor.can_redo());
}

#[test]
fn checked_gestures_share_the_existing_history_even_after_a_refusal() {
    let mut editor = fixture();
    let before = editor.project.clone();
    for name in ["First", "Second"] {
        editor
            .apply_within_preflight(Some("rename"), rename(&editor, name), &mut |_, _| Ok(()))
            .unwrap();
    }
    assert_eq!(editor.undo.len(), 1);
    assert_eq!(
        editor.apply_within_preflight(Some("rename"), rename(&editor, "Refused"), &mut |_, _| Err(
            refuse()
        )),
        Err(refuse())
    );
    editor
        .apply_within_preflight(Some("rename"), rename(&editor, "Third"), &mut |_, _| Ok(()))
        .unwrap();
    assert_eq!(editor.undo.len(), 1);
    assert!(editor.undo());
    assert_eq!(editor.project, before);
    assert!(editor.redo());
    assert_eq!(editor.project.active().name, "Third");
}

#[test]
fn view_state_is_checked_but_stays_out_of_history() {
    let mut editor = fixture();
    let first = editor.project.active_timeline_id.clone();
    editor.apply(Command::AddTimeline).unwrap();
    editor.apply(rename(&editor, "Can redo")).unwrap();
    editor.undo();
    let undo_count = editor.undo.len();
    let redo_count = editor.redo.len();
    let before = editor.project.clone();
    let select = Command::SelectTimeline {
        timeline_id: first.clone(),
    };
    assert_eq!(
        editor.apply_within_preflight(None, select.clone(), &mut |_, command| {
            assert!(command.is_view_state());
            Err(refuse())
        }),
        Err(refuse())
    );
    assert_eq!(editor.project, before);
    editor
        .apply_within_preflight(None, select, &mut |_, command| {
            assert!(command.is_view_state());
            Ok(())
        })
        .unwrap();
    assert_eq!(editor.project.active_timeline_id, first);
    assert_eq!(editor.undo.len(), undo_count);
    assert_eq!(editor.redo.len(), redo_count);
}
