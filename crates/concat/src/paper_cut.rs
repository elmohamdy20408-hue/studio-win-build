// SPDX-License-Identifier: AGPL-3.0-or-later
//! Plain native paper-cut plan parser. Never imports or runs text as code.
use concat_project::commands::PaperCutShot;

pub fn parse(text: &str) -> Result<Vec<PaperCutShot>, String> {
    let mut shots = Vec::new();
    for (i, line) in text.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let fields: Vec<_> = line.splitn(4, '|').map(str::trim).collect();
        if fields.len() < 3 || fields[0].is_empty() {
            return Err(format!(
                "Line {}: use media-id | in seconds | out seconds [| optional reason]",
                i + 1
            ));
        }
        let source_in: f64 = fields[1]
            .parse()
            .map_err(|_| format!("Line {}: invalid in-point", i + 1))?;
        let source_out: f64 = fields[2]
            .parse()
            .map_err(|_| format!("Line {}: invalid out-point", i + 1))?;
        if !source_in.is_finite() || !source_out.is_finite() {
            return Err(format!("Line {}: points must be finite", i + 1));
        }
        let rationale = fields.get(3).copied().unwrap_or("");
        shots.push(PaperCutShot {
            media_id: fields[0].into(),
            source_in,
            source_out,
            rationale: rationale.into(),
        });
        if shots.len() > 200 {
            return Err("Use at most 200 source ranges".into());
        }
    }
    if shots.is_empty() {
        return Err("Add at least one deliberate source range".into());
    }
    Ok(shots)
}

/// Check actual current picture bounds, not stale saved container/audio lengths.
/// No source or project is changed. Unknown picture bounds fail closed.
pub fn verify_sources(
    project: &concat_project::model::Project,
    shots: &[PaperCutShot],
) -> Result<(), String> {
    let mut bounds = std::collections::HashMap::new();
    for shot in shots {
        let media = project
            .media_by_id(&shot.media_id)
            .ok_or("A planned source is no longer in Media")?;
        let duration = if let Some(duration) = bounds.get(&shot.media_id) {
            *duration
        } else {
            let summary = concat_host::media::probe(&media.path)
                .map_err(|_| "Could not read a planned source. No cut was created")?;
            let duration = summary
                .video
                .and_then(|v| v.duration)
                .filter(|d| d.is_finite() && *d > 0.0)
                .ok_or(
                    "Could not verify a planned source's picture duration. No cut was created",
                )?;
            bounds.insert(shot.media_id.clone(), duration);
            duration
        };
        if !shot.source_out.is_finite() || shot.source_out > duration {
            return Err(format!(
                "{}: out-point exceeds the actual picture duration ({duration:.3} s). No cut was created.",
                shot.media_id
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parses_ordered_repeated_source_ranges_and_literal_reason() {
        let s = parse("m1 | 2 | 4 | establish place\n\nm1|7|8|detail | then action").unwrap();
        assert_eq!(s.len(), 2);
        assert_eq!(s[1].source_in, 7.0);
        assert_eq!(s[1].rationale, "detail | then action");
    }
    #[test]
    fn optional_reasons_do_not_change_or_filter_source_ranges() {
        for text in ["m1|2|4", "m1|2|4|", "m1|2|4|   "] {
            let ranges = parse(text).unwrap();
            assert_eq!(ranges.len(), 1);
            assert_eq!(ranges[0].source_in, 2.0);
            assert_eq!(ranges[0].source_out, 4.0);
            assert!(ranges[0].rationale.is_empty());
        }
        let mixed = parse("m1|2|4\nm1|7|8|Different answer, not a duplicate").unwrap();
        assert_eq!(mixed.len(), 2);
        assert_eq!(mixed[1].rationale, "Different answer, not a duplicate");
    }
    #[test]
    fn rejects_empty_malformed_and_nonfinite_lines() {
        for s in [
            "",
            "m1|2",
            "m1|NaN|3|reason",
            "m1|2|inf|reason",
            "m1|2|3|reason\nm2|4",
            " |2|3|reason",
            "m1|words|3|reason",
        ] {
            assert!(parse(s).is_err(), "{s}");
        }
    }
}

/// Read-only original editorial intent, separate from the clip's current timing.
pub fn editorial_readout(clip: &concat_project::model::Clip) -> String {
    let Some(v) = clip.extra.get("elmohamdyPaperCut") else {
        return String::new();
    };
    let (Some(start), Some(end), Some(reason)) = (
        v.get("sourceIn").and_then(|x| x.as_f64()),
        v.get("sourceOut").and_then(|x| x.as_f64()),
        v.get("rationale").and_then(|x| x.as_str()),
    ) else {
        return String::new();
    };
    if !start.is_finite() || !end.is_finite() || start < 0.0 || end <= start {
        return String::new();
    }
    format!(
        "Original planned source range: {start:.3} to {end:.3} s (out exclusive).\nReason: {}\nCurrent clip: source in {:.3} s, timeline length {:.3} s, speed {:.3}x.\nPlan is historical intent, not live timing or a quality rating.",
        if reason.trim().is_empty() {
            "not provided".to_owned()
        } else {
            reason.chars().take(2000).collect::<String>()
        },
        clip.source_start,
        clip.duration,
        clip.speed
    )
}

#[cfg(test)]
mod readout_tests {
    use super::*;
    use concat_project::model::{Clip, ClipKind};
    #[test]
    fn original_plan_and_current_trim_are_distinct() {
        let mut c = Clip::blank("c1", "t1", ClipKind::Video, "Camera", 0.0, 0.25);
        c.source_start = 1.875;
        c.extra.insert("elmohamdyPaperCut".into(),serde_json::json!({"sourceIn":1,"sourceOut":3,"rationale":"Establish place <not markup>"}));
        let s = editorial_readout(&c);
        assert!(s.contains("1.000 to 3.000"));
        assert!(s.contains("source in 1.875"));
        assert!(s.contains("length 0.250"));
        assert!(s.contains("<not markup>"));
        assert!(s.contains("historical intent"));
    }
    #[test]
    fn an_optional_empty_reason_does_not_hide_the_original_range() {
        let mut c = Clip::blank("c1", "t1", ClipKind::Video, "Camera", 0.0, 2.0);
        c.source_start = 1.0;
        c.extra.insert(
            "elmohamdyPaperCut".into(),
            serde_json::json!({"version":1,"sourceIn":1,"sourceOut":3,"rationale":""}),
        );
        let text = editorial_readout(&c);
        assert!(text.contains("1.000 to 3.000"));
        assert!(text.contains("Reason: not provided"));
        assert!(text.contains("historical intent"));
    }
    #[test]
    fn absent_or_malformed_metadata_is_not_an_editorial_plan() {
        let mut c = Clip::blank("c1", "t1", ClipKind::Video, "Camera", 0.0, 1.0);
        assert!(editorial_readout(&c).is_empty());
        for v in [
            serde_json::json!({"sourceIn":3,"sourceOut":1,"rationale":"reversed"}),
            serde_json::json!({"sourceIn":1,"sourceOut":3,"rationale":42}),
            serde_json::json!({"sourceIn":"bad","sourceOut":3,"rationale":"bad"}),
        ] {
            c.extra.insert("elmohamdyPaperCut".into(), v);
            assert!(editorial_readout(&c).is_empty());
        }
    }
}
