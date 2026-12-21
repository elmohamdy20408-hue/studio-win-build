// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Jareer Abdullah and Concat contributors

//! Original anatomy plates - front, back and side - drawn from ellipses
//! only, with named muscle regions. A region is lit orange by name, the
//! rest stay beige, and a lit region fades in and out. The plates are a
//! simplified schematic figure made for this editor, not copied from any
//! atlas, and they label nothing as fact: regions are shapes with names.
//!
//! The plate library is [`regions`]: the names each plate answers to.

use super::strength_curve::{Paint, Piece, bake, invalid_card};
use super::{CommandError, IdMint, Outcome};
use crate::model::{KeyProperty, Project, ShapeKind, ShapeStyle};
use serde::{Deserialize, Serialize};

const BEIGE: &str = "#dcc7a4";
const BASE: &str = "#c6ad86";
const ORANGE: &str = "#ff7a1a";

/// Which plate.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Plate {
    /// Seen from the front.
    Front,
    /// Seen from behind.
    Back,
    /// Seen from the right side.
    Side,
}

/// The plate and what is lit.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MusclePlateSpec {
    /// The plate.
    pub plate: Plate,
    /// Region names to light, any case; see [`regions`].
    pub active: Vec<String>,
    /// Seconds of fade-in for lit regions.
    pub fade_in: f64,
    /// Seconds of fade-out at the end.
    pub fade_out: f64,
    /// The figure's height as a frame-height fraction, 0.2 to 0.9.
    pub height: f64,
    /// Figure centre, frame-height fraction from the frame centre.
    pub center_y: f64,
    /// Figure centre, frame-width fraction from the frame centre.
    pub center_x: f64,
    /// Where it starts, seconds.
    pub start: f64,
    /// How long it stays, seconds.
    pub duration: f64,
}

impl MusclePlateSpec {
    pub(super) fn has_non_finite(&self) -> bool {
        ![
            self.fade_in,
            self.fade_out,
            self.height,
            self.center_x,
            self.center_y,
            self.start,
            self.duration,
        ]
        .iter()
        .all(|v| v.is_finite())
    }
}

/// An ellipse in plate units: x in -0.5..0.5, y in -0.8..0.8 (down).
type Part = (f64, f64, f64, f64, f64);

struct Region {
    name: &'static str,
    parts: &'static [Part],
}

struct PlateData {
    base: &'static [Part],
    regions: &'static [Region],
}

const FRONT: PlateData = PlateData {
    base: &[
        (0.0, -0.68, 0.15, 0.19, 0.0),
        (0.0, -0.55, 0.07, 0.08, 0.0),
        (0.0, -0.24, 0.36, 0.56, 0.0),
        (-0.29, -0.10, 0.07, 0.30, 8.0),
        (0.29, -0.10, 0.07, 0.30, -8.0),
        (0.0, 0.0, 0.30, 0.14, 0.0),
        (-0.09, 0.46, 0.09, 0.30, 0.0),
        (0.09, 0.46, 0.09, 0.30, 0.0),
    ],
    regions: &[
        Region {
            name: "shoulders",
            parts: &[
                (-0.21, -0.43, 0.12, 0.10, 0.0),
                (0.21, -0.43, 0.12, 0.10, 0.0),
            ],
        },
        Region {
            name: "chest",
            parts: &[(0.0, -0.37, 0.28, 0.14, 0.0)],
        },
        Region {
            name: "abs",
            parts: &[(0.0, -0.17, 0.14, 0.26, 0.0)],
        },
        Region {
            name: "biceps",
            parts: &[
                (-0.29, -0.31, 0.07, 0.17, 6.0),
                (0.29, -0.31, 0.07, 0.17, -6.0),
            ],
        },
        Region {
            name: "quads",
            parts: &[
                (-0.10, 0.19, 0.13, 0.40, -3.0),
                (0.10, 0.19, 0.13, 0.40, 3.0),
            ],
        },
        Region {
            name: "calves",
            parts: &[
                (-0.09, 0.57, 0.08, 0.20, 0.0),
                (0.09, 0.57, 0.08, 0.20, 0.0),
            ],
        },
    ],
};

const BACK: PlateData = PlateData {
    base: &[
        (0.0, -0.68, 0.15, 0.19, 0.0),
        (0.0, -0.55, 0.07, 0.08, 0.0),
        (0.0, -0.24, 0.36, 0.56, 0.0),
        (-0.29, -0.10, 0.07, 0.30, 8.0),
        (0.29, -0.10, 0.07, 0.30, -8.0),
        (-0.09, 0.62, 0.08, 0.10, 0.0),
        (0.09, 0.62, 0.08, 0.10, 0.0),
    ],
    regions: &[
        Region {
            name: "traps",
            parts: &[(0.0, -0.46, 0.20, 0.10, 0.0)],
        },
        Region {
            name: "shoulders",
            parts: &[
                (-0.21, -0.42, 0.12, 0.10, 0.0),
                (0.21, -0.42, 0.12, 0.10, 0.0),
            ],
        },
        Region {
            name: "lats",
            parts: &[
                (-0.12, -0.26, 0.13, 0.26, -10.0),
                (0.12, -0.26, 0.13, 0.26, 10.0),
            ],
        },
        Region {
            name: "triceps",
            parts: &[
                (-0.29, -0.31, 0.07, 0.17, 6.0),
                (0.29, -0.31, 0.07, 0.17, -6.0),
            ],
        },
        Region {
            name: "glutes",
            parts: &[(-0.09, 0.0, 0.16, 0.16, 0.0), (0.09, 0.0, 0.16, 0.16, 0.0)],
        },
        Region {
            name: "hamstrings",
            parts: &[
                (-0.10, 0.25, 0.13, 0.32, -3.0),
                (0.10, 0.25, 0.13, 0.32, 3.0),
            ],
        },
        Region {
            name: "calves",
            parts: &[
                (-0.09, 0.50, 0.08, 0.18, 0.0),
                (0.09, 0.50, 0.08, 0.18, 0.0),
            ],
        },
    ],
};

const SIDE: PlateData = PlateData {
    base: &[
        (0.02, -0.68, 0.15, 0.19, 0.0),
        (0.02, -0.55, 0.07, 0.08, 0.0),
        (0.0, -0.24, 0.24, 0.56, 0.0),
        (0.02, -0.10, 0.07, 0.30, 0.0),
        (0.0, 0.64, 0.16, 0.07, 0.0),
    ],
    regions: &[
        Region {
            name: "shoulders",
            parts: &[(0.02, -0.43, 0.10, 0.10, 0.0)],
        },
        Region {
            name: "chest",
            parts: &[(0.08, -0.35, 0.10, 0.14, 0.0)],
        },
        Region {
            name: "abs",
            parts: &[(0.07, -0.16, 0.08, 0.22, 0.0)],
        },
        Region {
            name: "glutes",
            parts: &[(-0.09, 0.0, 0.12, 0.16, 0.0)],
        },
        Region {
            name: "quads",
            parts: &[(0.04, 0.22, 0.10, 0.36, 4.0)],
        },
        Region {
            name: "hamstrings",
            parts: &[(-0.05, 0.24, 0.09, 0.32, -3.0)],
        },
        Region {
            name: "calves",
            parts: &[(-0.04, 0.51, 0.08, 0.20, 0.0)],
        },
    ],
};

fn data(plate: Plate) -> &'static PlateData {
    match plate {
        Plate::Front => &FRONT,
        Plate::Back => &BACK,
        Plate::Side => &SIDE,
    }
}

/// The region names a plate answers to.
pub fn regions(plate: Plate) -> Vec<&'static str> {
    data(plate).regions.iter().map(|r| r.name).collect()
}

fn blob(w: f64, h: f64, color: &str) -> ShapeStyle {
    ShapeStyle {
        kind: ShapeKind::Circle,
        width: w,
        height: h,
        fill: color.to_owned(),
        stroke_width: 0.0,
        ..ShapeStyle::default()
    }
}

pub(super) fn apply(
    project: &mut Project,
    mint: &mut IdMint,
    spec: MusclePlateSpec,
) -> Result<Outcome, CommandError> {
    let d = spec.duration;
    if !(0.2..=600.0).contains(&d)
        || !(0.0..=86400.0).contains(&spec.start)
        || !(0.2..=0.9).contains(&spec.height)
        || spec.fade_in < 0.0
        || spec.fade_out < 0.0
        || spec.fade_in + spec.fade_out > d
        || !(-0.3..=0.3).contains(&spec.center_y)
        || !(-0.3..=0.3).contains(&spec.center_x)
    {
        return Err(invalid_card("plate size, position or fade out of range"));
    }
    let plate = data(spec.plate);
    let mut lit: Vec<&Region> = Vec::new();
    for name in &spec.active {
        match plate
            .regions
            .iter()
            .find(|r| r.name.eq_ignore_ascii_case(name.trim()))
        {
            Some(r) => {
                if !lit.iter().any(|l| l.name == r.name) {
                    lit.push(r);
                }
            }
            None => {
                return Err(invalid_card(&format!(
                    "no region \"{}\" on this plate; regions: {}",
                    name,
                    regions(spec.plate).join(", ")
                )));
            }
        }
    }
    let v = project.active().video;
    if v.width == 0 || v.height == 0 {
        return Err(invalid_card("timeline frame size unknown"));
    }
    let aspect = v.width as f64 / v.height as f64;
    let unit = spec.height / 1.6;
    let end = spec.start + d;
    let place =
        |p: &Part, name: &'static str, color: &str, extra: Vec<(KeyProperty, f64, f64)>| Piece {
            name,
            paint: Paint::Shape(blob(p.2 * unit, p.3 * unit, color)),
            start: spec.start,
            end,
            x: spec.center_x + p.0 * unit / aspect,
            y: spec.center_y + p.1 * unit,
            rot: p.4,
            bottom: false,
            extra,
            ride: Vec::new(),
        };
    let mut pieces: Vec<Piece> = Vec::new();
    for p in plate.base {
        pieces.push(place(p, "Plate body", BASE, Vec::new()));
    }
    for r in plate.regions {
        for p in r.parts {
            pieces.push(place(p, "Region rest", BEIGE, Vec::new()));
        }
    }
    let fi = spec.fade_in / d;
    let fo = 1.0 - spec.fade_out / d;
    for r in &lit {
        for p in r.parts {
            let mut keys = vec![(KeyProperty::Opacity, 0.0, 0.0)];
            if fi > 0.0 {
                keys.push((KeyProperty::Opacity, fi, 1.0));
            } else {
                keys[0].2 = 1.0;
            }
            if spec.fade_out > 0.0 {
                keys.push((KeyProperty::Opacity, fo, 1.0));
                keys.push((KeyProperty::Opacity, 1.0, 0.0));
            }
            pieces.push(place(p, "Region lit", ORANGE, keys));
        }
    }
    bake(project, mint, &pieces)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::VideoSettings;
    use crate::{Command, DocumentSettings, Editor};

    fn settings() -> DocumentSettings {
        DocumentSettings {
            name: "Plate tests".into(),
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

    fn spec(plate: Plate, active: &[&str]) -> MusclePlateSpec {
        MusclePlateSpec {
            plate,
            active: active.iter().map(|s| s.to_string()).collect(),
            fade_in: 0.5,
            fade_out: 0.5,
            height: 0.6,
            center_x: 0.0,
            center_y: 0.0,
            start: 1.0,
            duration: 4.0,
        }
    }

    #[test]
    fn three_plates_with_the_requested_regions() {
        assert!(regions(Plate::Back).contains(&"glutes"));
        assert!(regions(Plate::Front).contains(&"chest"));
        assert!(regions(Plate::Side).contains(&"quads"));
    }

    #[test]
    fn lit_regions_are_orange_the_rest_beige_and_fade() {
        let mut e = editor();
        e.apply(Command::InsertMusclePlate {
            spec: spec(Plate::Back, &["Glutes"]),
        })
        .unwrap();
        let tl = e.project().active();
        let lit: Vec<_> = tl.clips.iter().filter(|c| c.name == "Region lit").collect();
        assert_eq!(lit.len(), 2, "glutes are two parts");
        for c in &lit {
            let s = c.shape.as_ref().unwrap();
            assert_eq!(s.fill, ORANGE);
            assert_eq!(c.value_at(KeyProperty::Opacity, 0.0), 0.0);
            assert_eq!(c.value_at(KeyProperty::Opacity, 0.5), 1.0);
            assert_eq!(c.value_at(KeyProperty::Opacity, 1.0), 0.0);
            assert!((c.value_at(KeyProperty::Opacity, 0.125) - 1.0).abs() < 1e-9);
        }
        let rest: Vec<_> = tl
            .clips
            .iter()
            .filter(|c| c.name == "Region rest")
            .collect();
        assert!(rest.iter().all(|c| c.shape.as_ref().unwrap().fill == BEIGE));
        assert_eq!(
            rest.len(),
            BACK.regions.iter().map(|r| r.parts.len()).sum::<usize>()
        );
    }

    #[test]
    fn unknown_region_names_the_choices_and_changes_nothing() {
        let mut e = editor();
        let err = e
            .apply(Command::InsertMusclePlate {
                spec: spec(Plate::Side, &["pecs"]),
            })
            .unwrap_err()
            .to_string();
        assert!(err.contains("quads"), "{err}");
        assert_eq!(e.project().active().clips.len(), 0);
    }

    #[test]
    fn figure_stays_inside_the_frame_and_roundtrips() {
        let mut e = editor();
        let before = e.to_document(&settings());
        for p in [Plate::Front, Plate::Back, Plate::Side] {
            e.apply(Command::InsertMusclePlate {
                spec: spec(p, &["calves"]),
            })
            .unwrap_or_else(|err| panic!("plate {p:?}: {err}"));
        }
        let aspect = 1080.0 / 1920.0;
        for c in &e.project().active().clips {
            assert!(c.offset_x.abs() * aspect < aspect / 2.0 && c.offset_y.abs() < 0.5);
        }
        let after = e.to_document(&settings());
        let bytes = serde_json::to_vec(&after).unwrap();
        let reopened = Editor::from_document(&serde_json::from_slice(&bytes).unwrap()).unwrap();
        assert_eq!(reopened.to_document(&settings()), after);
        for _ in 0..3 {
            assert!(e.undo());
        }
        assert_eq!(e.to_document(&settings()), before);
    }

    #[test]
    fn fade_longer_than_the_clip_is_refused() {
        let mut s = spec(Plate::Front, &["chest"]);
        s.fade_in = 3.0;
        s.fade_out = 3.0;
        assert!(
            editor()
                .apply(Command::InsertMusclePlate { spec: s })
                .is_err()
        );
    }
}
