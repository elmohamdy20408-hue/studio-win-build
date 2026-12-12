// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Jareer Abdullah

//! Lanes: adding, removing and muting or hiding them.
//!
//! One arm per command, exactly as [`super::apply`] routes them here;
//! everything these arms share lives in the parent module.

use super::*;

/// Applies one of this module's commands. Any other is a routing error.
pub(super) fn apply(
    project: &mut Project,
    mint: &mut IdMint,
    command: Command,
) -> Result<Outcome, CommandError> {
    match command {
        Command::SetTrackRole { track_id, role } => {
            // Validation precedes lookup and every mutation. Editor history is
            // not a rollback mechanism for a command that returns Err.
            let role = crate::track_roles::validate_track_role(&role)
                .map_err(|reason| CommandError::InvalidTrackRole {
                    reason: reason.into(),
                })?
                .to_owned();
            let key = crate::track_roles::TRACK_ROLE_KEY;
            let value = serde_json::Value::String(role);
            let applied = project
                .active_mut()
                .tracks
                .iter_mut()
                .find(|track| track.id == track_id)
                .is_some_and(|track| {
                    if track.extra.get(key) == Some(&value) {
                        return false;
                    }
                    track.extra.insert(key.into(), value);
                    true
                });
            Ok(Outcome {
                created_id: None,
                applied,
            })
        }
        Command::ClearTrackRole { track_id } => {
            let applied = project
                .active_mut()
                .tracks
                .iter_mut()
                .find(|track| track.id == track_id)
                .is_some_and(|track| {
                    track
                        .extra
                        .remove(crate::track_roles::TRACK_ROLE_KEY)
                        .is_some()
                });
            Ok(Outcome {
                created_id: None,
                applied,
            })
        }
        Command::AddTrack { bottom } => {
            let timeline = project.active_mut();
            let id = mint.next("t");
            let track = Track {
                id: id.clone(),
                visible: true,
                muted: false,
                extra: Default::default(),
            };
            // The stack is stored bottom first: the last track is the lane
            // drawn on top.
            if bottom {
                timeline.tracks.insert(0, track);
            } else {
                timeline.tracks.push(track);
            }
            Ok(Outcome {
                created_id: Some(id),
                applied: true,
            })
        }

        Command::RemoveTrack { track_id } => {
            let timeline = project.active_mut();
            if timeline.tracks.len() <= 1 {
                return Err(CommandError::LastTrack);
            }
            let track_count = timeline.tracks.len();
            timeline.tracks.retain(|track| track.id != track_id);
            timeline.clips.retain(|clip| clip.track_id != track_id);
            // Clips only ever sit on existing tracks, so an unknown id - the
            // tolerated no-op - removes neither.
            let applied = timeline.tracks.len() != track_count;
            Ok(Outcome {
                created_id: None,
                applied,
            })
        }

        Command::SetTrackFlag {
            track_id,
            flag,
            value,
        } => {
            let timeline = project.active_mut();
            let applied = timeline
                .tracks
                .iter_mut()
                .find(|track| track.id == track_id)
                .is_some_and(|track| match flag {
                    TrackFlag::Visible => assign(&mut track.visible, value),
                    TrackFlag::Muted => assign(&mut track.muted, value),
                });
            Ok(Outcome {
                created_id: None,
                applied,
            })
        }

        _ => unreachable!("commands::apply routes only this module's commands here"),
    }
}
