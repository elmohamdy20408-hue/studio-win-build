// SPDX-License-Identifier: AGPL-3.0-or-later
//! ES-WT-0002 source candidate: authored staggered phrases, one shared exit.
//! Separate from 0001 pending its UI gate. No automatic speech timing/layout.
use concat_project::Command;
use concat_project::commands::elmohamdy_keyed_titles::{KeyedTitleSpec, TitleKeySpec};
use concat_project::model::{KEY_EPSILON, KeyProperty, TextStyle};
use concat_text::elmohamdy_staged_callouts::Schedule;

pub const CARD_ID: &str = "elmohamdy_working_titles.staged";

/// Frame rate is rational; 30000/1001 is not silently rounded to 30.
#[derive(Clone, Copy, Debug)]
pub struct Rate {
    pub num: u32,
    pub den: u32,
}
impl Rate {
    fn seconds(self, ticks: u64) -> Result<f64, Error> {
        if self.num == 0 || self.den == 0 || self.num > 240_000 || self.den > 10_000 {
            return Err(Error::Timing);
        }
        let fps = f64::from(self.num) / f64::from(self.den);
        if !(1.0..=240.0).contains(&fps) {
            return Err(Error::Timing);
        }
        let seconds = ticks as f64 * f64::from(self.den) / f64::from(self.num);
        if !seconds.is_finite() || seconds > 86_400.0 {
            return Err(Error::Timing);
        }
        Ok(seconds)
    }
}

/// One whole phrase at an explicit centre-relative frame-height position.
#[derive(Clone, Debug)]
pub struct Row {
    pub style: TextStyle,
    pub offset_y: f64,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    Count,
    Timing,
    Layout,
}

/// Build one existing atomic command, preserving actual returned IDs internally.
/// Entry motion is a downward offset settling into each authored row position.
/// All cues fade out together. Native command style validation still applies.
/// The caller must check rendered ink and safe areas; row offsets are not boxes.
pub fn insertion(
    rows: Vec<Row>,
    schedule: Schedule,
    rate: Rate,
    slide: f64,
) -> Result<Command, Error> {
    if rows.is_empty() || rows.len() > 8 || rows.len() != schedule.bounds().len() {
        return Err(Error::Count);
    }
    if !slide.is_finite() || !(0.0..=0.2).contains(&slide) {
        return Err(Error::Layout);
    }
    let mut titles = Vec::with_capacity(rows.len());
    for (row, b) in rows.into_iter().zip(schedule.bounds()) {
        if !row.offset_y.is_finite()
            || !(-1.0..=1.0).contains(&row.offset_y)
            || row.offset_y + slide > 1.0
        {
            return Err(Error::Layout);
        }
        let duration_ticks = b.end.checked_sub(b.start).ok_or(Error::Timing)?;
        let duration = rate.seconds(duration_ticks)?;
        let start = rate.seconds(b.start)?;
        if !(0.1..=3600.0).contains(&duration) || start + duration > 86400.0 {
            return Err(Error::Timing);
        }
        let enter = (b.hold_start - b.start) as f64 / duration_ticks as f64;
        let exit = (b.exit_start - b.start) as f64 / duration_ticks as f64;
        // Avoid native key-merging tolerance changing the authored schedule.
        if enter <= KEY_EPSILON || exit - enter <= KEY_EPSILON || 1.0 - exit <= KEY_EPSILON {
            return Err(Error::Timing);
        }
        let mut keys = Vec::new();
        for (property, values) in [
            (KeyProperty::Opacity, [0.0, 1.0, 1.0, 0.0]),
            (
                KeyProperty::OffsetY,
                [
                    row.offset_y + slide,
                    row.offset_y,
                    row.offset_y,
                    row.offset_y + slide,
                ],
            ),
        ] {
            keys.extend(
                [0.0, enter, exit, 1.0]
                    .into_iter()
                    .zip(values)
                    .map(|(at, value)| TitleKeySpec {
                        property,
                        at,
                        value,
                    }),
            );
        }
        titles.push(KeyedTitleSpec {
            track_id: None,
            above: true,
            start,
            duration,
            offset_y: row.offset_y,
            style: row.style,
            keys,
        });
    }
    Ok(Command::InsertKeyedTitles { titles })
}

#[cfg(test)]
mod tests {
    use super::*;
    use concat_project::{DocumentSettings, Editor};
    fn rows() -> Vec<Row> {
        [-0.2, 0.0, 0.2]
            .into_iter()
            .map(|offset_y| Row {
                style: TextStyle::default(),
                offset_y,
            })
            .collect()
    }
    fn settings() -> DocumentSettings {
        DocumentSettings {
            name: "Staged fixture".into(),
            width: 640,
            height: 360,
            rate_num: 30,
            rate_den: 1,
            canvas: [0, 0, 0, 255],
        }
            ..Default::default()
    }
    #[test]
    fn authored_stagger_shared_exit_and_atomic_history() {
        let schedule = Schedule::new(30, 15, 3, 6, 30, 6).unwrap();
        let command = insertion(rows(), schedule, Rate { num: 30, den: 1 }, 0.05).unwrap();
        let mut e = Editor::new();
        let settings = settings();
        let before = e.to_document(&settings);
        e.apply(command).unwrap();
        let after = e.to_document(&settings);
        let clips = &e.project().active().clips;
        assert_eq!(clips.len(), 3);
        for (i, c) in clips.iter().enumerate() {
            let expected_start = 1.0 + i as f64 * 0.5;
            assert!((c.start - expected_start).abs() < 1e-10);
            assert!((c.start + c.duration - 3.4).abs() < 1e-10);
            assert_eq!(c.keys.len(), 8);
            let offset = [-0.2, 0.0, 0.2][i];
            assert!((c.value_at(KeyProperty::OffsetY, 0.5) - offset).abs() < 1e-10);
            let exit = c.keys_on(KeyProperty::Opacity).nth(2).unwrap();
            assert!((c.start + exit.at * c.duration - 3.2).abs() < 1e-10);
        }
        assert!(e.undo());
        assert_eq!(e.to_document(&settings), before);
        assert!(!e.can_undo());
        assert!(e.redo());
        assert_eq!(e.to_document(&settings), after);
        let encoded = after.to_string();
        let value = serde_json::from_str(&encoded).unwrap();
        assert_eq!(
            Editor::from_document(&value)
                .unwrap()
                .to_document(&settings),
            after
        );
    }
    #[test]
    fn rational_rate_and_invalid_inputs() {
        assert!(
            (Rate {
                num: 30000,
                den: 1001
            }
            .seconds(30000)
            .unwrap()
                - 1001.0)
                .abs()
                < 1e-10
        );
        assert_eq!(Rate { num: 0, den: 1 }.seconds(1), Err(Error::Timing));
        assert_eq!(Rate { num: 30, den: 0 }.seconds(1), Err(Error::Timing));
        let s = Schedule::new(0, 15, 3, 6, 30, 6).unwrap();
        assert!(matches!(
            insertion(vec![], s.clone(), Rate { num: 30, den: 1 }, 0.05),
            Err(Error::Count)
        ));
        assert!(matches!(
            insertion(rows(), s.clone(), Rate { num: 30, den: 1 }, f64::NAN),
            Err(Error::Layout)
        ));
        let mut bad = rows();
        bad[0].offset_y = 0.99;
        assert!(matches!(
            insertion(bad, s, Rate { num: 30, den: 1 }, 0.05),
            Err(Error::Layout)
        ));
        let merged = Schedule::new(0, 1, 3, 1, 10000, 1).unwrap();
        assert!(matches!(
            insertion(rows(), merged, Rate { num: 30, den: 1 }, 0.05),
            Err(Error::Timing)
        ));
    }
}
