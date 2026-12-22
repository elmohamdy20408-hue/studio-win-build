// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Jareer Abdullah and Concat contributors

//! The frame the automatic edit makes for a take.
//!
//! The button runs from the start screen, where no project exists, so there is
//! no frame to take the size from. It used to fall back to 1080x1920, which
//! turned a landscape interview into a vertical film and cropped the sides off
//! every frame before anything else happened. With no frame chosen the take
//! follows its own picture; the vertical default stays only for a source that
//! will not probe, where there is nothing better to go on.

/// The size of the film for a take.
///
/// `chosen` is the window's frame when a project is open, `probed` is the
/// source's own picture size when it could be read. A size under two pixels
/// on either side is not a picture, so it counts as no answer.
pub fn frame_for(chosen: Option<(u32, u32)>, probed: Option<(u32, u32)>) -> (u32, u32) {
    let usable = |size: Option<(u32, u32)>| {
        size.filter(|(width, height)| *width >= 2 && *height >= 2)
    };
    usable(chosen)
        .or_else(|| usable(probed))
        .unwrap_or((1080, 1920))
}

#[cfg(test)]
mod tests {
    use super::frame_for;

    #[test]
    fn a_landscape_take_stays_landscape_when_no_frame_is_chosen() {
        assert_eq!(frame_for(None, Some((802, 720))), (802, 720));
        assert_eq!(frame_for(None, Some((1920, 1080))), (1920, 1080));
    }

    #[test]
    fn a_chosen_frame_wins_over_the_take() {
        assert_eq!(frame_for(Some((1080, 1920)), Some((1920, 1080))), (1080, 1920));
    }

    #[test]
    fn a_source_that_will_not_probe_falls_back_to_vertical() {
        assert_eq!(frame_for(None, None), (1080, 1920));
        assert_eq!(frame_for(None, Some((0, 0))), (1080, 1920));
        assert_eq!(frame_for(None, Some((1, 720))), (1080, 1920));
    }

    #[test]
    fn a_chosen_frame_that_is_not_a_picture_falls_through_to_the_take() {
        assert_eq!(frame_for(Some((0, 0)), Some((1280, 720))), (1280, 720));
    }
}
