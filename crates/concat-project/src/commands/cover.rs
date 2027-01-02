// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Jareer Abdullah

//! Where the cover frame comes from.

use super::*;

/// Sets the second the cover is taken from, or clears the choice.
///
/// The choice is the project's, so it is saved with the edit and read back
/// the next time the project is opened. A second past the end of the
/// timeline is not a frame: it is held inside, and a project with nothing on
/// it keeps whatever it had rather than taking a cover from nowhere.
pub(super) fn apply(
    project: &mut Project,
    _mint: &mut IdMint,
    command: Command,
) -> Result<Outcome, CommandError> {
    let Command::SetCover { at } = command else {
        return Ok(Outcome::default());
    };
    let end = project
        .active()
        .clips
        .iter()
        .map(|clip| clip.start + clip.duration)
        .fold(0.0_f64, f64::max);
    let wanted = match at {
        None => None,
        Some(at) if at.is_finite() => Some(at.clamp(0.0, (end - 0.05).max(0.0))),
        Some(_) => return Ok(Outcome::default()),
    };
    if project.cover_at == wanted {
        return Ok(Outcome {
            created_id: None,
            applied: false,
        });
    }
    project.cover_at = wanted;
    Ok(Outcome {
        created_id: None,
        applied: true,
    })
}
