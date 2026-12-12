// SPDX-License-Identifier: AGPL-3.0-or-later
//! Isolated lifecycle candidate checks. No project, API, media or GUI execution.
use super::*;

fn ranges(n: usize) -> Vec<SourceRange> {
    (0..n)
        .map(|i| SourceRange {
            id: format!("r{i}"),
            media_id: "m".into(),
            source_in: 0.0,
            source_out: 2.0,
        })
        .collect()
}
fn group(id: &str, members: &[&str]) -> RangeGroup {
    RangeGroup {
        id: id.into(),
        kind: GroupKind::SequentialMiniSequence,
        range_ids: members.iter().map(|s| s.to_string()).collect(),
    }
}
fn ledger(r: &SourceReview) -> Vec<(String, String, u64, u64)> {
    r.original_ranges()
        .iter()
        .map(|x| {
            (
                x.id.clone(),
                x.media_id.clone(),
                x.source_in.to_bits(),
                x.source_out.to_bits(),
            )
        })
        .collect()
}
fn encoded(r: &SourceReview) -> Vec<u8> {
    serde_json::to_vec(&r.to_metadata().unwrap()).unwrap()
}
fn check(r: &SourceReview) {
    let restored = SourceReview::from_metadata(&r.to_metadata().unwrap()).unwrap();
    assert_eq!(&restored, r);
    assert_eq!(ledger(&restored), ledger(r));
    assert_eq!(r.range_index.len(), r.original_ranges.len());
    for (i, x) in r.original_ranges.iter().enumerate() {
        assert_eq!(r.index(&x.id).unwrap(), i);
    }
    let bytes = r
        .original_ranges
        .iter()
        .map(|x| x.id.len() + x.media_id.len())
        .sum::<usize>()
        + r.notes.values().map(note_bytes).sum::<usize>()
        + r.groups.iter().map(group_bytes).sum::<usize>();
    assert_eq!(r.text_bytes_total, bytes);
    assert_eq!(
        r.memberships_total,
        r.groups.iter().map(|g| g.range_ids.len()).sum::<usize>()
    );
}
fn byte_text(n: usize) -> String {
    let mut s = "🎬".repeat(n / 4);
    s.push_str(match n % 4 {
        0 => "",
        1 => "x",
        2 => "ع",
        _ => "中",
    });
    s
}
fn at_text_limit() -> SourceReview {
    let mut r = SourceReview::new(ranges(200)).unwrap();
    r.set_group(group("g", &["r0", "r1"])).unwrap();
    let mut remaining = MAX_TEXT_BYTES - r.text_bytes_total;
    for i in 0..200 {
        let mut fields: Vec<Option<String>> = Vec::new();
        for _ in 0..4 {
            let n = remaining.min(MAX_NOTE_SCALARS * 4);
            fields.push((n > 0).then(|| byte_text(n)));
            remaining -= n;
        }
        let note = SourceNote {
            decision: None,
            reason: fields[0].take(),
            scene: fields[1].take(),
            subject: fields[2].take(),
            alternate_set: fields[3].take(),
        };
        r.set_note(&format!("r{i}"), note).unwrap();
        if remaining == 0 {
            break;
        }
    }
    assert_eq!(remaining, 0);
    assert_eq!(r.text_bytes_total, MAX_TEXT_BYTES);
    check(&r);
    r
}

#[test]
fn append_retains_literal_ledger_signed_zero_notes_and_group_order() {
    let mut originals = ranges(3);
    originals[0].source_in = -0.0;
    let mut r = SourceReview::new(originals).unwrap();
    let note = SourceNote {
        decision: Some(Decision::Defer),
        reason: Some("  keep the whole action  ".into()),
        scene: Some("".into()),
        subject: None,
        alternate_set: Some("take A".into()),
    };
    r.set_note("r1", note.clone()).unwrap();
    r.set_group(group("g1", &["r0", "r2"])).unwrap();
    r.set_group(group("g2", &["r1"])).unwrap();
    let original = ledger(&r);
    let groups = r.groups.clone();
    assert!(
        r.append_originals(vec![SourceRange {
            id: "  لقطة\0  ".into(),
            media_id: "m".into(),
            source_in: -0.0,
            source_out: 1.25
        }])
        .unwrap()
    );
    assert_eq!(&ledger(&r)[..3], &original);
    assert_eq!(r.groups, groups);
    assert_eq!(r.note("r1"), Some(&note));
    assert_eq!(r.original_ranges()[3].id, "  لقطة\0  ");
    assert_eq!(
        r.original_ranges()[3].source_in.to_bits(),
        (-0.0f64).to_bits()
    );
    assert!(r.note("  لقطة\0  ").is_none());
    r.set_note("  لقطة\0  ", SourceNote::default()).unwrap();
    r.set_group(group("joined", &["r2", "  لقطة\0  "])).unwrap();
    check(&r);
}
#[test]
fn empty_append_is_unchanged_and_reports_false() {
    let mut r = SourceReview::new(ranges(2)).unwrap();
    let before = encoded(&r);
    assert!(!r.append_originals(Vec::new()).unwrap());
    assert_eq!(encoded(&r), before);
    check(&r);
}
#[test]
fn append_duplicate_existing_or_in_batch_refuses_the_whole_batch() {
    for additions in [
        vec![ranges(1).remove(0)],
        vec![ranges(3).remove(2), ranges(3).remove(2)],
        vec![ranges(3).remove(2), ranges(1).remove(0)],
    ] {
        let mut r = SourceReview::new(ranges(2)).unwrap();
        let before = encoded(&r);
        let bits = ledger(&r);
        assert!(r.append_originals(additions).is_err());
        assert_eq!(encoded(&r), before);
        assert_eq!(ledger(&r), bits);
        check(&r);
    }
}
#[test]
fn bad_append_values_refuse_even_after_a_valid_prefix() {
    let mut invalid = Vec::new();
    for id in [
        "".to_string(),
        " \n ".to_string(),
        "ع".repeat(MAX_ID_SCALARS + 1),
    ] {
        let mut x = ranges(1).remove(0);
        x.id = id;
        invalid.push(x);
    }
    let mut x = ranges(1).remove(0);
    x.id = "bad-media".into();
    x.media_id = " ".into();
    invalid.push(x);
    for (a, b) in [
        (f64::NAN, 1.0),
        (0.0, f64::INFINITY),
        (-1.0, 2.0),
        (2.0, 2.0),
        (2.0, 1.0),
    ] {
        invalid.push(SourceRange {
            id: "bad-bounds".into(),
            media_id: "m".into(),
            source_in: a,
            source_out: b,
        });
    }
    for bad in invalid {
        let mut r = SourceReview::new(ranges(2)).unwrap();
        let before = encoded(&r);
        let mut prefix = ranges(3).remove(2);
        prefix.source_in = -0.0;
        assert!(r.append_originals(vec![prefix, bad]).is_err());
        assert_eq!(encoded(&r), before);
        check(&r);
    }
}
#[test]
fn append_honors_exact_original_count_and_refuses_one_more() {
    let mut r = SourceReview::new(ranges(MAX_ORIGINAL_RANGES - 1)).unwrap();
    assert!(
        r.append_originals(vec![ranges(MAX_ORIGINAL_RANGES).pop().unwrap()])
            .unwrap()
    );
    assert_eq!(r.original_ranges.len(), MAX_ORIGINAL_RANGES);
    let before = encoded(&r);
    assert!(
        r.append_originals(vec![SourceRange {
            id: "extra".into(),
            media_id: "m".into(),
            source_in: 0.0,
            source_out: 1.0
        }])
        .is_err()
    );
    assert_eq!(encoded(&r), before);
    check(&r);
}
#[test]
fn append_counts_existing_notes_groups_and_utf8_bytes_then_clear_reclaims_budget() {
    let mut r = at_text_limit();
    let before = encoded(&r);
    let original = ledger(&r);
    let groups = r.groups.clone();
    let addition = SourceRange {
        id: "new".into(),
        media_id: "m".into(),
        source_in: 0.0,
        source_out: 1.0,
    };
    assert!(r.append_originals(vec![addition.clone()]).is_err());
    assert_eq!(encoded(&r), before);
    let reclaim = note_bytes(r.note("r0").unwrap());
    assert_eq!(reclaim, MAX_NOTE_SCALARS * 4 * 4);
    assert!(r.clear_note("r0").unwrap());
    assert_eq!(r.text_bytes_total, MAX_TEXT_BYTES - reclaim);
    assert!(r.append_originals(vec![addition]).unwrap());
    assert_eq!(&ledger(&r)[..original.len()], &original);
    assert_eq!(r.groups, groups);
    check(&r);
}
#[test]
fn clear_note_distinguishes_absence_and_explicit_empty_without_touching_sources() {
    let mut r = SourceReview::new(ranges(3)).unwrap();
    r.set_group(group("g", &["r0", "r2"])).unwrap();
    let original = ledger(&r);
    let groups = r.groups.clone();
    let before = encoded(&r);
    assert!(!r.clear_note("r1").unwrap());
    assert_eq!(encoded(&r), before);
    r.set_note("r1", SourceNote::default()).unwrap();
    assert!(r.note("r1").is_some());
    assert!(r.clear_note("r1").unwrap());
    assert!(r.note("r1").is_none());
    assert_eq!(encoded(&r), before);
    r.set_note(
        "r1",
        SourceNote {
            decision: Some(Decision::Reject),
            reason: Some("".into()),
            ..SourceNote::default()
        },
    )
    .unwrap();
    assert!(r.clear_note("r1").unwrap());
    assert_eq!(ledger(&r), original);
    assert_eq!(r.groups, groups);
    check(&r);
}
#[test]
fn clear_unknown_original_refuses_without_changing_anything() {
    let mut r = SourceReview::new(ranges(2)).unwrap();
    r.set_note("r0", SourceNote::default()).unwrap();
    let before = encoded(&r);
    for id in ["missing", "", "  r0  "] {
        assert!(r.clear_note(id).is_err());
        assert_eq!(encoded(&r), before);
    }
    check(&r);
}
#[test]
fn group_removal_has_an_explicit_literal_id_and_keeps_other_order_notes_and_sources() {
    let mut r = SourceReview::new(ranges(3)).unwrap();
    r.set_note(
        "r0",
        SourceNote {
            reason: Some("keep this annotation".into()),
            ..SourceNote::default()
        },
    )
    .unwrap();
    for id in ["left", " mid ", "right"] {
        r.set_group(group(id, &["r0", "r2"])).unwrap();
    }
    let original = ledger(&r);
    let note = r.note("r0").cloned();
    let before_bytes = r.text_bytes_total;
    let removed_bytes = group_bytes(&r.groups[1]);
    assert!(!r.remove_group("mid").unwrap());
    assert!(r.remove_group(" mid ").unwrap());
    assert_eq!(
        r.groups.iter().map(|g| g.id.as_str()).collect::<Vec<_>>(),
        ["left", "right"]
    );
    assert_eq!(r.text_bytes_total, before_bytes - removed_bytes);
    assert_eq!(r.memberships_total, 4);
    assert_eq!(ledger(&r), original);
    assert_eq!(r.note("r0").cloned(), note);
    assert!(!r.remove_group(" mid ").unwrap());
    check(&r);
}
#[test]
fn invalid_group_removal_refuses_atomically() {
    let mut r = SourceReview::new(ranges(2)).unwrap();
    r.set_group(group("g", &["r0"])).unwrap();
    let before = encoded(&r);
    for id in ["".into(), " \n ".into(), "ع".repeat(MAX_ID_SCALARS + 1)] {
        assert!(r.remove_group(&id).is_err());
        assert_eq!(encoded(&r), before);
    }
    check(&r);
}
#[test]
fn removal_reclaims_exact_group_count_and_membership_capacity() {
    let mut r = SourceReview::new(ranges(1)).unwrap();
    for i in 0..MAX_GROUPS {
        r.set_group(group(&format!("g{i}"), &["r0"])).unwrap();
    }
    assert!(r.set_group(group("extra", &["r0"])).is_err());
    assert!(r.remove_group("g500").unwrap());
    r.set_group(group("extra", &["r0"])).unwrap();
    assert_eq!(r.groups.len(), MAX_GROUPS);
    assert_eq!(r.groups.last().unwrap().id, "extra");
    check(&r);
    let mut r = SourceReview::new(ranges(MAX_ORIGINAL_RANGES)).unwrap();
    let ids = r
        .original_ranges
        .iter()
        .map(|x| x.id.clone())
        .collect::<Vec<_>>();
    for id in ["one", "two"] {
        r.set_group(RangeGroup {
            id: id.into(),
            kind: GroupKind::IllustrativeSet,
            range_ids: ids.clone(),
        })
        .unwrap();
    }
    assert_eq!(r.memberships_total, MAX_GROUP_MEMBERSHIPS);
    assert!(r.set_group(group("three", &["r0"])).is_err());
    assert!(r.remove_group("one").unwrap());
    r.set_group(RangeGroup {
        id: "three".into(),
        kind: GroupKind::SequentialMiniSequence,
        range_ids: ids,
    })
    .unwrap();
    assert_eq!(r.memberships_total, MAX_GROUP_MEMBERSHIPS);
    assert_eq!(r.groups[0].id, "two");
    check(&r);
}
#[test]
fn remove_group_reclaims_text_budget_without_changing_annotations() {
    let mut r = at_text_limit();
    let notes = r.notes.clone();
    let original = ledger(&r);
    let reclaim = group_bytes(&r.groups[0]);
    assert!(r.remove_group("g").unwrap());
    assert_eq!(r.text_bytes_total, MAX_TEXT_BYTES - reclaim);
    assert_eq!(r.notes, notes);
    assert_eq!(ledger(&r), original);
    assert!(
        r.append_originals(vec![SourceRange {
            id: "new".into(),
            media_id: "m".into(),
            source_in: 0.0,
            source_out: 1.0
        }])
        .unwrap()
    );
    check(&r);
}

#[test]
fn append_uses_scalar_limits_and_counts_multibyte_id_values_exactly() {
    let mut r = SourceReview::new(ranges(1)).unwrap();
    let before = r.text_bytes_total;
    let id = "ع".repeat(MAX_ID_SCALARS);
    let media = "🎬".repeat(MAX_ID_SCALARS);
    assert!(
        r.append_originals(vec![SourceRange {
            id: id.clone(),
            media_id: media.clone(),
            source_in: 0.0,
            source_out: 1.0
        }])
        .unwrap()
    );
    assert_eq!(r.text_bytes_total, before + id.len() + media.len());
    assert_eq!(r.original_ranges()[1].id, id);
    assert_eq!(r.original_ranges()[1].media_id, media);
    let snapshot = encoded(&r);
    assert!(
        r.append_originals(vec![SourceRange {
            id: "oversized-media".into(),
            media_id: "🎬".repeat(MAX_ID_SCALARS + 1),
            source_in: 0.0,
            source_out: 1.0
        }])
        .is_err()
    );
    assert_eq!(encoded(&r), snapshot);
    check(&r);
}
#[test]
fn mixed_lifecycle_sequence_keeps_counters_and_reader_in_sync() {
    let mut originals = ranges(1);
    originals[0].source_in = -0.0;
    let mut r = SourceReview::new(originals).unwrap();
    let root = ledger(&r);
    for i in 0..128 {
        let id = format!(" literal {i} ");
        let group_id = format!("g{}", i % 7);
        assert!(
            r.append_originals(vec![SourceRange {
                id: id.clone(),
                media_id: "m".into(),
                source_in: -0.0,
                source_out: 1.0
            }])
            .unwrap()
        );
        r.set_note(
            &id,
            SourceNote {
                decision: Some(Decision::Defer),
                reason: Some(format!("ع 🎬 {i}")),
                scene: Some("".into()),
                subject: None,
                alternate_set: None,
            },
        )
        .unwrap();
        r.set_group(group(&group_id, &["r0", &id])).unwrap();
        if i % 3 == 0 {
            assert!(r.clear_note(&id).unwrap());
            assert!(!r.clear_note(&id).unwrap());
        }
        if i % 4 == 0 {
            assert!(r.remove_group(&group_id).unwrap());
            assert!(!r.remove_group(&group_id).unwrap());
        }
        assert_eq!(&ledger(&r)[..1], &root);
        check(&r);
    }
}

#[test]
fn oversized_append_batch_refuses_after_a_valid_prefix_without_index_or_budget_drift() {
    let mut r = at_text_limit();
    assert!(r.remove_group("g").unwrap());
    check(&r);
    assert_eq!(MAX_TEXT_BYTES - r.text_bytes_total, 27);
    let before = encoded(&r);
    let first = SourceRange {
        id: "newA".into(),
        media_id: "m".into(),
        source_in: -0.0,
        source_out: 1.0,
    };
    let second = SourceRange {
        id: "n".repeat(23),
        media_id: "m".into(),
        source_in: 0.0,
        source_out: 1.0,
    };
    assert!(
        r.append_originals(vec![first.clone(), second.clone()])
            .is_err()
    );
    assert_eq!(encoded(&r), before);
    assert!(r.index(&first.id).is_err());
    assert!(r.index(&second.id).is_err());
    check(&r);
    assert!(r.append_originals(vec![first]).unwrap());
    check(&r);
}
#[test]
fn clearing_and_restoring_a_note_reclaims_and_reuses_the_exact_budget() {
    let mut r = at_text_limit();
    let before = encoded(&r);
    let note = r.note("r0").unwrap().clone();
    let reclaim = note_bytes(&note);
    assert!(r.clear_note("r0").unwrap());
    assert_eq!(r.text_bytes_total, MAX_TEXT_BYTES - reclaim);
    check(&r);
    r.set_note("r0", note).unwrap();
    assert_eq!(r.text_bytes_total, MAX_TEXT_BYTES);
    assert_eq!(encoded(&r), before);
    check(&r);
}
#[test]
fn original_and_group_identity_namespaces_remain_separate() {
    let mut r = SourceReview::new(ranges(2)).unwrap();
    r.set_group(group("shared-id", &["r0"])).unwrap();
    check(&r);
    assert!(
        r.append_originals(vec![SourceRange {
            id: "shared-id".into(),
            media_id: "m".into(),
            source_in: 0.0,
            source_out: 1.0
        }])
        .unwrap()
    );
    check(&r);
    r.set_note(
        "shared-id",
        SourceNote {
            reason: Some("explicit annotation".into()),
            ..SourceNote::default()
        },
    )
    .unwrap();
    check(&r);
    assert!(r.clear_note("shared-id").unwrap());
    assert_eq!(r.groups()[0].id, "shared-id");
    check(&r);
    assert!(r.remove_group("shared-id").unwrap());
    assert!(r.index("shared-id").is_ok());
    assert_eq!(r.original_ranges().len(), 3);
    check(&r);
}
