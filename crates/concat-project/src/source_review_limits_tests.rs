// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bounded model checks only, not project persistence or native qualification.
use super::*;

fn ranges(count: usize) -> Vec<SourceRange> {
    (0..count)
        .map(|i| SourceRange {
            id: format!("r{i}"),
            media_id: "m".into(),
            source_in: 0.0,
            source_out: 2.0,
        })
        .collect()
}
fn group(id: &str, members: Vec<String>) -> RangeGroup {
    RangeGroup {
        id: id.into(),
        kind: GroupKind::SequentialMiniSequence,
        range_ids: members,
    }
}
fn unchanged_refusal(value: serde_json::Value) {
    let before = value.clone();
    let error = SourceReview::from_metadata(&value).unwrap_err();
    assert!(!error.contains("private-import-text"));
    assert_eq!(value, before);
}
fn byte_text(bytes: usize) -> String {
    let mut text = "🎬".repeat(bytes / 4);
    text.push_str(match bytes % 4 {
        1 => "a",
        2 => "ع",
        3 => "中",
        _ => "",
    });
    assert_eq!(text.len(), bytes);
    assert!(text.chars().count() <= MAX_NOTE_SCALARS);
    text
}
fn byte_note(mut bytes: usize) -> SourceNote {
    let mut fields = Vec::new();
    for _ in 0..4 {
        let take = bytes.min(MAX_NOTE_SCALARS * 4);
        fields.push(Some(byte_text(take)));
        bytes -= take;
    }
    assert_eq!(bytes, 0);
    SourceNote {
        reason: fields[0].clone(),
        scene: fields[1].clone(),
        subject: fields[2].clone(),
        alternate_set: fields[3].clone(),
        ..SourceNote::default()
    }
}

#[test]
fn explicit_signed_zero_changes_are_reported_without_normalization() {
    for (original, requested) in [(-0.0_f64, 0.0_f64), (0.0, -0.0)] {
        let review = SourceReview::new(vec![SourceRange {
            id: "r".into(),
            media_id: "m".into(),
            source_in: original,
            source_out: 2.0,
        }])
        .unwrap();
        let selection = |value| AssemblySelection {
            range_id: "r".into(),
            source_in: value,
            source_out: None,
        };
        for unchanged in [None, Some(original)] {
            let preview = review.preview_selections(&[selection(unchanged)]).unwrap();
            assert!(preview.changed_bounds.is_empty());
            assert_eq!(preview.ranges[0].source_in.to_bits(), original.to_bits());
        }
        let preview = review
            .preview_selections(&[selection(Some(requested))])
            .unwrap();
        assert_eq!(preview.changed_bounds.len(), 1);
        assert_eq!(preview.ranges[0].source_in.to_bits(), requested.to_bits());
        assert_eq!(
            preview.changed_bounds[0].original.source_in.to_bits(),
            original.to_bits()
        );
        assert_eq!(
            preview.changed_bounds[0].requested.source_in.to_bits(),
            requested.to_bits()
        );
        assert_eq!(
            review.original_ranges()[0].source_in.to_bits(),
            original.to_bits()
        );
    }
}

#[test]
fn original_range_count_and_identity_scalar_limits_reject_not_truncate() {
    let review = SourceReview::new(ranges(MAX_ORIGINAL_RANGES)).unwrap();
    assert_eq!(
        SourceReview::from_metadata(&review.to_metadata().unwrap()).unwrap(),
        review
    );
    assert!(SourceReview::new(ranges(MAX_ORIGINAL_RANGES + 1)).is_err());
    for field in [0, 1] {
        let mut range = ranges(1).remove(0);
        let exact = "🎬".repeat(MAX_ID_SCALARS);
        if field == 0 {
            range.id = exact.clone();
        } else {
            range.media_id = exact.clone();
        }
        let review = SourceReview::new(vec![range.clone()]).unwrap();
        assert_eq!(
            SourceReview::from_metadata(&review.to_metadata().unwrap()).unwrap(),
            review
        );
        if field == 0 {
            range.id.push('x');
        } else {
            range.media_id.push('x');
        }
        assert!(SourceReview::new(vec![range]).is_err());
    }
}

#[test]
fn malformed_private_range_inputs_refuse_through_the_only_public_reader() {
    let base = SourceReview::new(ranges(1)).unwrap().to_metadata().unwrap();
    for (key, bad) in [
        ("id", serde_json::json!(" ")),
        (
            "mediaId",
            serde_json::json!("🎬".repeat(MAX_ID_SCALARS + 1)),
        ),
        ("sourceIn", serde_json::json!(-1)),
        ("sourceOut", serde_json::json!(0)),
    ] {
        let mut value = base.clone();
        value["review"]["originalRanges"][0][key] = bad;
        unchanged_refusal(value);
    }
}

#[test]
fn group_count_limit_allows_replacement_in_place_and_retains_opaque_ids() {
    let mut review = SourceReview::new(ranges(1)).unwrap();
    for i in 0..MAX_GROUPS {
        review
            .set_group(group(&format!("g{i}"), vec!["r0".into()]))
            .unwrap();
    }
    let before = review.to_metadata().unwrap();
    assert!(
        review
            .set_group(group("overflow", vec!["r0".into()]))
            .is_err()
    );
    assert_eq!(review.to_metadata().unwrap(), before);
    let mut replacement = group("g3", vec!["r0".into()]);
    replacement.kind = GroupKind::IllustrativeSet;
    review.set_group(replacement).unwrap();
    assert_eq!(review.groups()[3].id, "g3");
    assert_eq!(review.groups()[3].kind, GroupKind::IllustrativeSet);
    assert_eq!(review.groups().len(), MAX_GROUPS);
    assert_eq!(
        SourceReview::from_metadata(&review.to_metadata().unwrap()).unwrap(),
        review
    );
    let mut literal = SourceReview::new(ranges(1)).unwrap();
    for id in ["g", "g "] {
        literal.set_group(group(id, vec!["r0".into()])).unwrap();
    }
    assert_eq!(literal.groups().len(), 2);
    let before = literal.to_metadata().unwrap();
    assert!(
        literal
            .set_group(group(&"🎬".repeat(MAX_ID_SCALARS + 1), vec!["r0".into()]))
            .is_err()
    );
    assert_eq!(literal.to_metadata().unwrap(), before);
}

#[test]
fn total_group_membership_budget_counts_overlaps_and_replacements_exactly() {
    let mut review = SourceReview::new(ranges(MAX_ORIGINAL_RANGES)).unwrap();
    let members = review
        .original_ranges()
        .iter()
        .map(|r| r.id.clone())
        .collect::<Vec<_>>();
    review.set_group(group("one", members.clone())).unwrap();
    review.set_group(group("two", members.clone())).unwrap();
    assert_eq!(
        review
            .groups()
            .iter()
            .map(|g| g.range_ids.len())
            .sum::<usize>(),
        MAX_GROUP_MEMBERSHIPS
    );
    assert_eq!(
        SourceReview::from_metadata(&review.to_metadata().unwrap()).unwrap(),
        review
    );
    let before = review.to_metadata().unwrap();
    assert!(review.set_group(group("three", vec!["r0".into()])).is_err());
    assert_eq!(review.to_metadata().unwrap(), before);
    review.set_group(group("one", members)).unwrap();
    review.set_group(group("one", vec!["r0".into()])).unwrap();
    review.set_group(group("three", vec!["r0".into()])).unwrap();
    assert_eq!(review.groups()[0].id, "one");
    assert_eq!(review.groups()[2].id, "three");
}

#[test]
fn aggregate_text_limit_roundtrips_exactly_and_refuses_note_growth_atomically() {
    let mut review = SourceReview::new(ranges(160)).unwrap();
    for i in 0..160 {
        let bytes = (MAX_TEXT_BYTES - review.text_bytes()).min(MAX_NOTE_SCALARS * 4 * 4);
        if bytes == 0 {
            break;
        }
        review.set_note(&format!("r{i}"), byte_note(bytes)).unwrap();
    }
    assert_eq!(review.text_bytes(), MAX_TEXT_BYTES);
    let value = review.to_metadata().unwrap();
    assert_eq!(SourceReview::from_metadata(&value).unwrap(), review);
    let before = review.to_metadata().unwrap();
    assert!(
        review
            .set_note(
                "r159",
                SourceNote {
                    reason: Some("x".into()),
                    ..SourceNote::default()
                }
            )
            .is_err()
    );
    assert_eq!(review.to_metadata().unwrap(), before);
    assert!(review.set_group(group("g", vec!["r0".into()])).is_err());
    assert_eq!(review.to_metadata().unwrap(), before);
    review.set_note("r0", SourceNote::default()).unwrap();
    review.set_group(group("g", vec!["r0".into()])).unwrap();
    assert_eq!(
        SourceReview::from_metadata(&review.to_metadata().unwrap()).unwrap(),
        review
    );
}

#[test]
fn model_text_budget_includes_wire_enum_values() {
    let mut review = SourceReview::new(ranges(1)).unwrap();
    review
        .set_note(
            "r0",
            SourceNote {
                decision: Some(Decision::Reject),
                reason: Some("ع".into()),
                ..SourceNote::default()
            },
        )
        .unwrap();
    review.set_group(group("g", vec!["r0".into()])).unwrap();
    fn strings(value: &serde_json::Value) -> usize {
        match value {
            serde_json::Value::String(s) => s.len(),
            serde_json::Value::Array(a) => a.iter().map(strings).sum(),
            serde_json::Value::Object(o) => o.values().map(strings).sum(),
            _ => 0,
        }
    }
    assert_eq!(review.text_bytes(), strings(&review.to_metadata().unwrap()));
}

#[test]
fn preview_count_limit_retains_every_allowed_repeat_without_mutating_review() {
    let review = SourceReview::new(ranges(1)).unwrap();
    let before = review.to_metadata().unwrap();
    let order = vec!["r0".to_owned(); MAX_PREVIEW_SELECTIONS];
    let preview = review.preview_assembly(&order).unwrap();
    assert_eq!(preview.ranges.len(), MAX_PREVIEW_SELECTIONS);
    assert_eq!(preview.repeated_range_ids, vec!["r0"]);
    assert!(!preview.reordered);
    assert!(
        review
            .preview_assembly(&vec!["r0".into(); MAX_PREVIEW_SELECTIONS + 1])
            .is_err()
    );
    let selections = vec![
        AssemblySelection {
            range_id: "r0".into(),
            source_in: None,
            source_out: None
        };
        MAX_PREVIEW_SELECTIONS + 1
    ];
    assert!(review.preview_selections(&selections).is_err());
    assert_eq!(review.to_metadata().unwrap(), before);
}

#[test]
fn raw_value_budget_checks_depth_nodes_text_and_key_size_before_clone() {
    let exact = serde_json::Value::String("x".repeat(MAX_TEXT_BYTES));
    check_raw_budget(&exact).unwrap();
    let too_long = serde_json::Value::String("x".repeat(MAX_TEXT_BYTES + 1));
    assert!(check_raw_budget(&too_long).is_err());
    let exact_nodes =
        serde_json::Value::Array(vec![serde_json::Value::Null; MAX_METADATA_NODES - 1]);
    check_raw_budget(&exact_nodes).unwrap();
    let too_many = serde_json::Value::Array(vec![serde_json::Value::Null; MAX_METADATA_NODES]);
    assert!(check_raw_budget(&too_many).is_err());
    let mut deep = serde_json::Value::Null;
    for _ in 0..MAX_METADATA_DEPTH {
        deep = serde_json::json!([deep]);
    }
    check_raw_budget(&deep).unwrap();
    deep = serde_json::json!([deep]);
    assert!(check_raw_budget(&deep).is_err());
    let key = "x".repeat(MAX_ID_SCALARS * 4 + 1);
    unchanged_refusal(serde_json::json!({key: "private-import-text"}));
}

#[test]
fn imported_count_and_text_limits_refuse_without_rewriting_values() {
    let base = SourceReview::new(ranges(1)).unwrap().to_metadata().unwrap();
    let mut range_overflow = base.clone();
    range_overflow["review"]["originalRanges"] =
        serde_json::to_value(ranges(MAX_ORIGINAL_RANGES + 1)).unwrap();
    unchanged_refusal(range_overflow);
    let mut groups = base.clone();
    groups["review"]["groups"] = serde_json::to_value(
        (0..=MAX_GROUPS)
            .map(|i| group(&format!("g{i}"), vec!["r0".into()]))
            .collect::<Vec<_>>(),
    )
    .unwrap();
    unchanged_refusal(groups);
    let mut text = base;
    text["review"]["notes"]["r0"] =
        serde_json::json!({"reason": "private-import-text".repeat(MAX_TEXT_BYTES / 19 + 2)});
    unchanged_refusal(text);
}

#[test]
fn nonalphabetic_ledger_groups_use_ledger_order_and_replace_without_moving() {
    let mut originals = ranges(3);
    for (range, id) in originals.iter_mut().zip(["z", "a", "b"]) {
        range.id = id.into();
    }
    let mut review = SourceReview::new(originals).unwrap();
    review
        .set_group(group("one", vec!["z".into(), "b".into()]))
        .unwrap();
    review.set_group(group("two", vec!["a".into()])).unwrap();
    review
        .set_group(group("one", vec!["z".into(), "a".into()]))
        .unwrap();
    assert_eq!(review.groups()[0].id, "one");
    assert_eq!(review.groups()[1].id, "two");
    let before = review.to_metadata().unwrap();
    assert!(
        review
            .set_group(group("one", vec!["a".into(), "z".into()]))
            .is_err()
    );
    assert_eq!(review.to_metadata().unwrap(), before);
    assert_eq!(SourceReview::from_metadata(&before).unwrap(), review);
}

#[test]
fn overlapping_trimmed_repeats_are_deliberate_and_not_deduplicated() {
    let review = SourceReview::new(ranges(1)).unwrap();
    let selections = [(0.25, 1.0), (0.5, 1.5)].map(|(start, end)| AssemblySelection {
        range_id: "r0".into(),
        source_in: Some(start),
        source_out: Some(end),
    });
    let preview = review.preview_selections(&selections).unwrap();
    assert_eq!(preview.ranges.len(), 2);
    assert_eq!(preview.changed_bounds.len(), 2);
    assert_eq!(preview.repeated_range_ids, vec!["r0"]);
    assert_eq!(preview.changed_bounds[0].assembly_index, 0);
    assert_eq!(preview.changed_bounds[1].assembly_index, 1);
    assert_eq!(review.original_ranges()[0].source_in, 0.0);
}

#[test]
fn numeric_value_precision_feature_canary_is_explicit() {
    let parsed: serde_json::Value = serde_json::from_str("9007199254740993.0").unwrap();
    assert_ne!(
        parsed.to_string(),
        "9007199254740993.0",
        "re-audit source-seconds conversion if serde_json arbitrary_precision preserves numeric text"
    );
    let minus_zero: serde_json::Value = serde_json::from_str("-0").unwrap();
    assert_eq!(minus_zero.as_f64().unwrap().to_bits(), (-0.0_f64).to_bits());
}

#[test]
fn exact_multibyte_id_limit_works_as_note_key_and_group_identity() {
    let id = "🎬".repeat(MAX_ID_SCALARS);
    let mut review = SourceReview::new(vec![SourceRange {
        id: id.clone(),
        media_id: "m".into(),
        source_in: 0.0,
        source_out: 2.0,
    }])
    .unwrap();
    review
        .set_note(
            &id,
            SourceNote {
                decision: Some(Decision::Keep),
                ..SourceNote::default()
            },
        )
        .unwrap();
    review.set_group(group(&id, vec![id.clone()])).unwrap();
    let value = review.to_metadata().unwrap();
    assert_eq!(SourceReview::from_metadata(&value).unwrap(), review);
    assert_eq!(review.groups()[0].id, id);
}

#[test]
fn maximum_combined_counts_roundtrip_with_derived_counters_rebuilt() {
    let mut review = SourceReview::new(ranges(MAX_ORIGINAL_RANGES)).unwrap();
    for i in 0..MAX_ORIGINAL_RANGES {
        review
            .set_note(
                &format!("r{i}"),
                SourceNote {
                    decision: Some(Decision::Keep),
                    reason: Some(String::new()),
                    scene: Some(String::new()),
                    subject: Some(String::new()),
                    alternate_set: Some(String::new()),
                },
            )
            .unwrap();
    }
    let members = (0..MAX_GROUP_MEMBERSHIPS / MAX_GROUPS)
        .map(|i| format!("r{i}"))
        .collect::<Vec<_>>();
    for i in 0..MAX_GROUPS {
        review
            .set_group(group(&format!("g{i}"), members.clone()))
            .unwrap();
    }
    let value = review.to_metadata().unwrap();
    assert_eq!(value["review"].as_object().unwrap().len(), 3);
    assert_eq!(review.memberships_total, MAX_GROUP_MEMBERSHIPS);
    let restored = SourceReview::from_metadata(&value).unwrap();
    assert_eq!(restored, review);
    assert_eq!(restored.text_bytes_total, review.text_bytes_total);
    assert_eq!(restored.memberships_total, review.memberships_total);
}

#[test]
fn aggregate_raw_key_budget_has_an_exact_boundary() {
    let mut object = serde_json::Map::new();
    for i in 0..MAX_METADATA_KEY_BYTES / (MAX_ID_SCALARS * 4) {
        let key = format!("{i:05}{}", "x".repeat(MAX_ID_SCALARS * 4 - 5));
        object.insert(key, serde_json::Value::Null);
    }
    let mut value = serde_json::Value::Object(object);
    check_raw_budget(&value).unwrap();
    let i = MAX_METADATA_KEY_BYTES / (MAX_ID_SCALARS * 4);
    value.as_object_mut().unwrap().insert(
        format!("{i:05}{}", "x".repeat(MAX_ID_SCALARS * 4 - 5)),
        serde_json::Value::Null,
    );
    assert!(check_raw_budget(&value).is_err());
    unchanged_refusal(value);
}

#[test]
fn large_literal_identity_note_keys_fit_the_roundtrip_budget() {
    let originals = (0..8000)
        .map(|i| SourceRange {
            id: format!("{i:04}{}", "🎬".repeat(MAX_ID_SCALARS - 4)),
            media_id: "m".into(),
            source_in: 0.0,
            source_out: 2.0,
        })
        .collect::<Vec<_>>();
    let ids = originals.iter().map(|r| r.id.clone()).collect::<Vec<_>>();
    let mut review = SourceReview::new(originals).unwrap();
    for id in ids {
        review.set_note(&id, SourceNote::default()).unwrap();
    }
    let value = review.to_metadata().unwrap();
    check_raw_budget(&value).unwrap();
    assert_eq!(SourceReview::from_metadata(&value).unwrap(), review);
}

#[test]
fn imported_note_count_is_bounded_before_reference_checks() {
    let mut value = SourceReview::new(ranges(1)).unwrap().to_metadata().unwrap();
    let notes = (0..=MAX_ORIGINAL_RANGES)
        .map(|i| (format!("r{i}"), serde_json::json!({})))
        .collect::<serde_json::Map<_, _>>();
    value["review"]["notes"] = serde_json::Value::Object(notes);
    let before = value.clone();
    assert!(
        SourceReview::from_metadata(&value)
            .unwrap_err()
            .contains("count")
    );
    assert_eq!(value, before);
}

#[test]
fn rejected_updates_preserve_derived_counters_as_well_as_serialized_state() {
    let mut review = SourceReview::new(ranges(3)).unwrap();
    review
        .set_note(
            "r0",
            SourceNote {
                decision: Some(Decision::Keep),
                reason: Some("original".into()),
                ..SourceNote::default()
            },
        )
        .unwrap();
    review
        .set_group(group("g", vec!["r0".into(), "r2".into()]))
        .unwrap();
    let before = review.clone();
    assert!(
        review
            .set_note(
                "r0",
                SourceNote {
                    reason: Some("x".repeat(MAX_NOTE_SCALARS + 1)),
                    ..SourceNote::default()
                }
            )
            .is_err()
    );
    assert_eq!(review, before);
    for bad in [
        group("g", vec!["r2".into(), "r0".into()]),
        group("g", vec!["missing".into()]),
        group(" ", vec!["r0".into()]),
        group("g", vec![]),
    ] {
        assert!(review.set_group(bad).is_err());
        assert_eq!(review, before);
    }
    assert_eq!(
        SourceReview::from_metadata(&review.to_metadata().unwrap()).unwrap(),
        before
    );
}
