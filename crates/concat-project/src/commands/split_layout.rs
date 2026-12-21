// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Jareer Abdullah and Concat contributors

//! Split layout template: two slots with rounded frames on a dark or
//! chalk-green backdrop, inside safe margins. The backdrop goes under every
//! lane, the frames over, so footage placed in a slot shows through the
//! frame ring. Swapping content is [`swap`]: two clips trade their
//! placement (scale, offset, turn, stretch, crop, mask), so whatever sits
//! in slot A moves to slot B and back, as one undo step.
//!
//! The slot rectangles are [`slot_rects`], one function both the bake and
//! any placement tool read, so they cannot drift.

use super::strength_curve::{Paint, Piece, bake, invalid_card};
use super::{Command, CommandError, IdMint, Outcome};
use crate::model::{Project, ShapeKind, ShapeStyle};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// Side margins as a share of the frame width.
pub const SAFE_X: f64 = 0.06;
/// Top margin as a share of the frame height (status bar, caption zone).
pub const SAFE_TOP: f64 = 0.09;
/// Bottom margin as a share of the frame height (platform buttons, text).
pub const SAFE_BOTTOM: f64 = 0.16;

/// How the two slots sit.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SplitDirection {
    /// One above the other.
    Stacked,
    /// One beside the other.
    SideBySide,
}

/// The backdrop.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SplitBackdrop {
    /// Near-black.
    Dark,
    /// Deep chalkboard green.
    ChalkGreen,
}

/// The layout.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SplitLayoutSpec {
    /// Stacked or side by side.
    pub direction: SplitDirection,
    /// Dark or chalk green.
    pub backdrop: SplitBackdrop,
    /// Space between the slots, frame-height fraction, 0.01 to 0.1.
    pub gap: f64,
    /// Where it starts, seconds.
    pub start: f64,
    /// How long it stays, seconds, at least 0.1.
    pub duration: f64,
}

impl SplitLayoutSpec {
    pub(super) fn has_non_finite(&self) -> bool {
        ![self.gap, self.start, self.duration]
            .iter()
            .all(|v| v.is_finite())
    }
}

/// A slot's rectangle: centre and size, in frame-height units from the
/// frame centre (x is width fraction times the aspect).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Rect {
    /// Centre, rightwards.
    pub cx: f64,
    /// Centre, downwards.
    pub cy: f64,
    /// Width.
    pub w: f64,
    /// Height.
    pub h: f64,
}

/// The two slots, A first (top, or left).
pub fn slot_rects(direction: SplitDirection, gap: f64, aspect: f64) -> [Rect; 2] {
    let left = -aspect / 2.0 + SAFE_X * aspect;
    let right = aspect / 2.0 - SAFE_X * aspect;
    let top = -0.5 + SAFE_TOP;
    let bottom = 0.5 - SAFE_BOTTOM;
    let (w, h) = (right - left, bottom - top);
    match direction {
        SplitDirection::Stacked => {
            let sh = (h - gap) / 2.0;
            [
                Rect {
                    cx: 0.0,
                    cy: top + sh / 2.0,
                    w,
                    h: sh,
                },
                Rect {
                    cx: 0.0,
                    cy: bottom - sh / 2.0,
                    w,
                    h: sh,
                },
            ]
        }
        SplitDirection::SideBySide => {
            let sw = (w - gap) / 2.0;
            [
                Rect {
                    cx: left + sw / 2.0,
                    cy: (top + bottom) / 2.0,
                    w: sw,
                    h,
                },
                Rect {
                    cx: right - sw / 2.0,
                    cy: (top + bottom) / 2.0,
                    w: sw,
                    h,
                },
            ]
        }
    }
}

fn frame(r: Rect) -> ShapeStyle {
    ShapeStyle {
        kind: ShapeKind::Square,
        width: r.w,
        height: r.h,
        corner_radius: 0.12,
        fill: String::new(),
        stroke: "#f3f1e8".to_owned(),
        stroke_width: 0.004,
        ..ShapeStyle::default()
    }
}

pub(super) fn apply(
    project: &mut Project,
    mint: &mut IdMint,
    spec: SplitLayoutSpec,
) -> Result<Outcome, CommandError> {
    if !(0.01..=0.1).contains(&spec.gap)
        || !(0.0..=86400.0).contains(&spec.start)
        || !(0.1..=600.0).contains(&spec.duration)
    {
        return Err(invalid_card("gap, start or duration out of range"));
    }
    let v = project.active().video;
    if v.width == 0 || v.height == 0 {
        return Err(invalid_card("timeline frame size unknown"));
    }
    let aspect = v.width as f64 / v.height as f64;
    let end = spec.start + spec.duration;
    let fill = match spec.backdrop {
        SplitBackdrop::Dark => "#101214",
        SplitBackdrop::ChalkGreen => "#1f3a2d",
    };
    let mut pieces = vec![Piece {
        name: "Split backdrop",
        paint: Paint::Shape(ShapeStyle {
            kind: ShapeKind::Square,
            width: aspect + 0.02,
            height: 1.02,
            fill: fill.to_owned(),
            stroke_width: 0.0,
            ..ShapeStyle::default()
        }),
        start: spec.start,
        end,
        x: 0.0,
        y: 0.0,
        rot: 0.0,
        bottom: true,
        extra: Vec::new(),
        ride: Vec::new(),
    }];
    for (i, r) in slot_rects(spec.direction, spec.gap, aspect)
        .iter()
        .enumerate()
    {
        pieces.push(Piece {
            name: if i == 0 {
                "Slot A frame"
            } else {
                "Slot B frame"
            },
            paint: Paint::Shape(frame(*r)),
            start: spec.start,
            end,
            x: r.cx / aspect,
            y: r.cy,
            rot: 0.0,
            bottom: false,
            extra: Vec::new(),
            ride: Vec::new(),
        });
    }
    bake(project, mint, &pieces)
}

/// Trades the placement of two clips: scale, offset, turn, stretch, crop
/// and mask. One undo step.
pub(super) fn swap(
    project: &mut Project,
    clip_a: &str,
    clip_b: &str,
) -> Result<Outcome, CommandError> {
    if clip_a == clip_b {
        return Err(invalid_card("pick two different clips to swap"));
    }
    let tl = project.active_mut();
    let find = |id: &str| tl.clips.iter().position(|c| c.id == id);
    let (Some(i), Some(j)) = (find(clip_a), find(clip_b)) else {
        return Err(invalid_card("a clip to swap no longer exists"));
    };
    let placeable = |k: crate::model::ClipKind| {
        matches!(
            k,
            crate::model::ClipKind::Video
                | crate::model::ClipKind::Image
                | crate::model::ClipKind::Shape
                | crate::model::ClipKind::Text
                | crate::model::ClipKind::Layer
        )
    };
    if !placeable(tl.clips[i].kind) || !placeable(tl.clips[j].kind) {
        return Err(invalid_card(
            "only clips with a picture take part in a swap",
        ));
    }
    let (a, b) = (tl.clips[i].clone(), tl.clips[j].clone());
    {
        let ca = Arc::make_mut(&mut tl.clips[i]);
        ca.scale = b.scale;
        ca.offset_x = b.offset_x;
        ca.offset_y = b.offset_y;
        ca.rotation = b.rotation;
        ca.stretch_x = b.stretch_x;
        ca.stretch_y = b.stretch_y;
        ca.crop = b.crop;
        ca.mask = b.mask;
    }
    {
        let cb = Arc::make_mut(&mut tl.clips[j]);
        cb.scale = a.scale;
        cb.offset_x = a.offset_x;
        cb.offset_y = a.offset_y;
        cb.rotation = a.rotation;
        cb.stretch_x = a.stretch_x;
        cb.stretch_y = a.stretch_y;
        cb.crop = a.crop;
        cb.mask = a.mask;
    }
    Ok(Outcome {
        created_id: None,
        applied: true,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::VideoSettings;
    use crate::{DocumentSettings, Editor};

    fn settings() -> DocumentSettings {
        DocumentSettings {
            name: "Split tests".into(),
            width: 1080,
            height: 1920,
            rate_num: 30,
            rate_den: 1,
            canvas: [0, 0, 0, 255],
        }
            ..Default::default()
    }

    fn editor() -> Editor {
        Editor::with_video(VideoSettings {
            width: 1080,
            height: 1920,
            ..VideoSettings::default()
        })
    }

    fn spec(direction: SplitDirection) -> SplitLayoutSpec {
        SplitLayoutSpec {
            direction,
            backdrop: SplitBackdrop::ChalkGreen,
            gap: 0.03,
            start: 0.0,
            duration: 5.0,
        }
    }

    #[test]
    fn slots_sit_inside_safe_margins_and_apart() {
        let aspect = 1080.0 / 1920.0;
        for d in [SplitDirection::Stacked, SplitDirection::SideBySide] {
            let [a, b] = slot_rects(d, 0.03, aspect);
            for r in [a, b] {
                assert!(r.cx - r.w / 2.0 >= -aspect / 2.0 + SAFE_X * aspect - 1e-9);
                assert!(r.cx + r.w / 2.0 <= aspect / 2.0 - SAFE_X * aspect + 1e-9);
                assert!(r.cy - r.h / 2.0 >= -0.5 + SAFE_TOP - 1e-9);
                assert!(r.cy + r.h / 2.0 <= 0.5 - SAFE_BOTTOM + 1e-9);
            }
            let gap = match d {
                SplitDirection::Stacked => (b.cy - b.h / 2.0) - (a.cy + a.h / 2.0),
                SplitDirection::SideBySide => (b.cx - b.w / 2.0) - (a.cx + a.w / 2.0),
            };
            assert!((gap - 0.03).abs() < 1e-9, "gap {gap}");
        }
    }

    #[test]
    fn layout_is_atomic_undoable_reopens_and_backdrop_is_lowest() {
        let mut e = editor();
        let before = e.to_document(&settings());
        e.apply(Command::InsertSplitLayout {
            spec: spec(SplitDirection::Stacked),
        })
        .unwrap();
        let after = e.to_document(&settings());
        let tl = e.project().active();
        assert_eq!(tl.clips.len(), 3);
        let bg = tl
            .clips
            .iter()
            .find(|c| c.name == "Split backdrop")
            .unwrap();
        let bg_index = tl.tracks.iter().position(|t| t.id == bg.track_id).unwrap();
        let frame_index = tl
            .tracks
            .iter()
            .position(|t| {
                t.id == tl
                    .clips
                    .iter()
                    .find(|c| c.name == "Slot A frame")
                    .unwrap()
                    .track_id
            })
            .unwrap();
        assert_ne!(bg_index, frame_index);
        assert!(e.undo());
        assert_eq!(e.to_document(&settings()), before);
        assert!(e.redo());
        assert_eq!(e.to_document(&settings()), after);
        let bytes = serde_json::to_vec(&after).unwrap();
        let reopened = Editor::from_document(&serde_json::from_slice(&bytes).unwrap()).unwrap();
        assert_eq!(reopened.to_document(&settings()), after);
    }

    #[test]
    fn swap_trades_placement_and_undoes() {
        let mut e = editor();
        let a = e
            .apply(Command::AddShapeClip {
                track_id: None,
                above: false,
                start: 0.0,
                style: None,
                duration: Some(2.0),
                name: "a".into(),
            })
            .unwrap()
            .created_id
            .unwrap();
        let b = e
            .apply(Command::AddShapeClip {
                track_id: None,
                above: true,
                start: 0.0,
                style: None,
                duration: Some(2.0),
                name: "b".into(),
            })
            .unwrap()
            .created_id
            .unwrap();
        for (id, x, y, s) in [(&a, 0.1, -0.2, 0.5), (&b, -0.3, 0.25, 0.8)] {
            e.apply(Command::SetClipTransform {
                clip_id: id.clone(),
                scale: Some(s),
                offset_x: Some(x),
                offset_y: Some(y),
                rotation: None,
                stretch_x: None,
                stretch_y: None,
            })
            .unwrap();
        }
        let before = e.to_document(&settings());
        e.apply(Command::SwapSplitSlots {
            clip_a: a.clone(),
            clip_b: b.clone(),
        })
        .unwrap();
        let tl = e.project().active();
        let (ca, cb) = (tl.clip(&a).unwrap(), tl.clip(&b).unwrap());
        assert_eq!((ca.offset_x, ca.offset_y, ca.scale), (-0.3, 0.25, 0.8));
        assert_eq!((cb.offset_x, cb.offset_y, cb.scale), (0.1, -0.2, 0.5));
        assert!(e.undo());
        assert_eq!(e.to_document(&settings()), before);
        assert!(
            e.apply(Command::SwapSplitSlots {
                clip_a: a.clone(),
                clip_b: a
            })
            .is_err()
        );
    }

    #[test]
    fn bad_specs_are_refused() {
        let mut s = spec(SplitDirection::Stacked);
        s.gap = 0.5;
        assert!(
            editor()
                .apply(Command::InsertSplitLayout { spec: s })
                .is_err()
        );
    }
}
