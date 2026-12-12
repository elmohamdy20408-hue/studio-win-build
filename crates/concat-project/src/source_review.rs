// SPDX-License-Identifier: AGPL-3.0-or-later
//! Non-destructive source-review foundation for the existing paper-cut workflow.
//!
//! This module has no timeline, file or media mutation. Decisions and labels are
//! human input. Preview flags compare ranges mechanically, not their meaning.
//! Native persistence, UI and command-schema integration are separate gates.
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Maximum Unicode scalar values in each optional human annotation string.
/// Matches the existing Paper cut reason limit. Updates reject, never truncate.
pub const MAX_NOTE_SCALARS: usize = 2000;
/// Internal model limits, not a claim about native large-project usability.
pub const MAX_ORIGINAL_RANGES: usize = 10_000;
/// Range, media and group identities are opaque and retained literally.
pub const MAX_ID_SCALARS: usize = 128;
/// Groups may overlap, within a bounded total membership budget.
pub const MAX_GROUPS: usize = 1_000;
/// Total memberships across groups, counting overlapping references each time.
pub const MAX_GROUP_MEMBERSHIPS: usize = 20_000;
/// Repeated selections count toward this limit; none are silently dropped.
pub const MAX_PREVIEW_SELECTIONS: usize = 10_000;
/// Aggregate UTF-8 bytes of string values, excluding object keys.
pub const MAX_TEXT_BYTES: usize = 4 * 1024 * 1024;
const MAX_METADATA_NODES: usize = 150_000;
const MAX_METADATA_DEPTH: usize = 12;
// Known field keys plus every possible bounded note identity fit below this.
const MAX_METADATA_KEY_BYTES: usize = 5 * 1024 * 1024;

/// An original, explicit source range. Seconds retain the document's f64 terms.
/// Import only through the validated review envelope, not a leaf reader.
/// ```compile_fail
/// let _: concat_project::source_review::SourceRange =
///     serde_json::from_value(serde_json::json!({})).unwrap();
/// ```
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceRange {
    /// Stable range identity, distinct from the media identity.
    pub id: String,
    /// Existing source identity. Repeated media and alternate takes are legal.
    pub media_id: String,
    /// Inclusive original in-point, unchanged by review.
    pub source_in: f64,
    /// Exclusive original out-point, unchanged by review.
    pub source_out: f64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RangeInput {
    id: String,
    media_id: String,
    source_in: serde_json::Number,
    source_out: serde_json::Number,
}

impl TryFrom<RangeInput> for SourceRange {
    type Error = String;

    fn try_from(input: RangeInput) -> Result<Self, Self::Error> {
        fn seconds(number: serde_json::Number) -> Result<f64, String> {
            let value = number
                .as_f64()
                .ok_or_else(|| "Invalid source seconds".to_owned())?;
            // JSON integer terms must not silently round when entering the f64
            // ledger. All u64/i64 values fit in i128 for the reverse check.
            if number
                .as_i64()
                .is_some_and(|n| i128::from(n) != value as i128)
                || number
                    .as_u64()
                    .is_some_and(|n| i128::from(n) != value as i128)
            {
                return Err("Source seconds cannot lose integer precision".into());
            }
            Ok(value)
        }
        let range = Self {
            id: input.id,
            media_id: input.media_id,
            source_in: seconds(input.source_in)?,
            source_out: seconds(input.source_out)?,
        };
        validate_range(&range)?;
        Ok(range)
    }
}

/// Explicit human choice. An absent choice means not reviewed, not rejected.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Decision {
    /// Worth keeping, without automatically assembling it.
    Keep,
    /// Human rejection note, never source deletion or implicit filtering.
    Reject,
    /// Leave the decision for later.
    Defer,
}

/// Optional human annotations, preserved literally, including empty strings.
/// Each string is limited to [`MAX_NOTE_SCALARS`]. No quality, emotion or
/// duplicate scores. An absent string and an explicitly empty one stay distinct.
/// Import only through the validated review envelope.
/// ```compile_fail
/// let _: concat_project::source_review::SourceNote =
///     serde_json::from_value(serde_json::json!({})).unwrap();
/// ```
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceNote {
    /// None is unreviewed.
    pub decision: Option<Decision>,
    /// An optional editorial explanation, preserved literally.
    pub reason: Option<String>,
    /// Human scene label for retrieval, not an inferred classification.
    pub scene: Option<String>,
    /// Human subject label for retrieval.
    pub subject: Option<String>,
    /// Human grouping of alternate answers/takes, never a duplicate marker.
    pub alternate_set: Option<String>,
}

/// The human's intended use for a group, never inferred from its pictures.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum GroupKind {
    /// Linked action kept in its original source order.
    SequentialMiniSequence,
    /// Standalone illustrative coverage, ordered later in an explicit assembly.
    IllustrativeSet,
}

/// An editable group whose members retain the ledger's original relative order.
/// Groups are nonexclusive: a range may belong to several human groups.
/// Import only through the validated review envelope.
/// ```compile_fail
/// let _: concat_project::source_review::RangeGroup =
///     serde_json::from_value(serde_json::json!({})).unwrap();
/// ```
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RangeGroup {
    /// Human-supplied stable group identity.
    pub id: String,
    /// Explicit human grouping choice.
    pub kind: GroupKind,
    /// Original range identities, not newly trimmed or reordered ranges.
    pub range_ids: Vec<String>,
}

/// Review notes over an immutable original-range ledger.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceReview {
    original_ranges: Vec<SourceRange>,
    #[serde(skip)]
    range_index: BTreeMap<String, usize>,
    #[serde(skip)]
    text_bytes_total: usize,
    #[serde(skip)]
    memberships_total: usize,
    notes: BTreeMap<String, SourceNote>,
    groups: Vec<RangeGroup>,
}

// This versioned envelope is preparation only. No project storage or command
// calls these methods yet. Unknown imports must remain untouched by callers.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MetadataInput {
    version: u32,
    review: ReviewInput,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ReviewInput {
    original_ranges: Vec<RangeInput>,
    #[serde(default)]
    notes: BTreeMap<String, NoteInput>,
    #[serde(default)]
    groups: Vec<GroupInput>,
}

// Private input shapes are consumed only by the review envelope reader.
// Public leaves have no Deserialize implementation.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct NoteInput {
    decision: Option<Decision>,
    reason: Option<String>,
    scene: Option<String>,
    subject: Option<String>,
    alternate_set: Option<String>,
}
impl From<NoteInput> for SourceNote {
    fn from(input: NoteInput) -> Self {
        Self {
            decision: input.decision,
            reason: input.reason,
            scene: input.scene,
            subject: input.subject,
            alternate_set: input.alternate_set,
        }
    }
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct GroupInput {
    id: String,
    kind: GroupKind,
    range_ids: Vec<String>,
}
impl From<GroupInput> for RangeGroup {
    fn from(input: GroupInput) -> Self {
        Self {
            id: input.id,
            kind: input.kind,
            range_ids: input.range_ids,
        }
    }
}

fn valid_id(id: &str) -> bool {
    id.chars().take(MAX_ID_SCALARS + 1).count() <= MAX_ID_SCALARS && !id.trim().is_empty()
}
fn validate_range(range: &SourceRange) -> Result<(), String> {
    if !valid_id(&range.id)
        || !valid_id(&range.media_id)
        || !range.source_in.is_finite()
        || !range.source_out.is_finite()
        || range.source_in < 0.0
        || range.source_out <= range.source_in
    {
        return Err("Original ranges need bounded nonblank ids and finite positive bounds".into());
    }
    Ok(())
}
fn note_bytes(note: &SourceNote) -> usize {
    [
        &note.reason,
        &note.scene,
        &note.subject,
        &note.alternate_set,
    ]
    .into_iter()
    .flatten()
    .map(String::len)
    .sum::<usize>()
        + match note.decision {
            Some(Decision::Keep) => "keep".len(),
            Some(Decision::Reject) => "reject".len(),
            Some(Decision::Defer) => "defer".len(),
            None => 0,
        }
}
fn group_bytes(group: &RangeGroup) -> usize {
    group.id.len()
        + group.range_ids.iter().map(String::len).sum::<usize>()
        + match group.kind {
            GroupKind::SequentialMiniSequence => "sequentialMiniSequence".len(),
            GroupKind::IllustrativeSet => "illustrativeSet".len(),
        }
}

// Bound traversal before cloning/deserializing an already-parsed Value. This
// does not recover parser work or duplicate keys lost before this boundary.
fn check_raw_budget(value: &serde_json::Value) -> Result<(), String> {
    fn scan(
        value: &serde_json::Value,
        depth: usize,
        nodes: &mut usize,
        bytes: &mut usize,
        key_bytes: &mut usize,
    ) -> Result<(), String> {
        *nodes += 1;
        if depth > MAX_METADATA_DEPTH || *nodes > MAX_METADATA_NODES {
            return Err("Source-review metadata exceeds structural limits".into());
        }
        match value {
            serde_json::Value::String(text) => {
                *bytes = bytes.saturating_add(text.len());
                if *bytes > MAX_TEXT_BYTES {
                    return Err("Source-review text exceeds its aggregate byte limit".into());
                }
            }
            serde_json::Value::Array(items) => {
                for item in items {
                    scan(item, depth + 1, nodes, bytes, key_bytes)?;
                }
            }
            serde_json::Value::Object(items) => {
                for (key, item) in items {
                    *key_bytes = key_bytes.saturating_add(key.len());
                    if key.len() > MAX_ID_SCALARS * 4 || *key_bytes > MAX_METADATA_KEY_BYTES {
                        return Err("Source-review metadata keys exceed their byte limits".into());
                    }
                    scan(item, depth + 1, nodes, bytes, key_bytes)?;
                }
            }
            _ => {}
        }
        Ok(())
    }
    scan(value, 0, &mut 0, &mut 0, &mut 0)
}

/// One explicit selection in a prospective assembly, never an original edit.
/// Absent bounds use the complete original range. Supplied bounds may only trim
/// inside it. This internal type has no JSON reader or API schema yet.
#[derive(Clone, Debug, PartialEq)]
pub struct AssemblySelection {
    /// Original range identity; repeated selections are retained.
    pub range_id: String,
    /// Inclusive requested in-point, or the original in-point when absent.
    pub source_in: Option<f64>,
    /// Exclusive requested out-point, or the original out-point when absent.
    pub source_out: Option<f64>,
}

/// A requested trim, separate from the immutable original ledger.
#[derive(Clone, Debug, PartialEq)]
pub struct BoundsChange {
    /// Zero-based assembly position, so repeated range identities are distinct.
    pub assembly_index: usize,
    /// Original identity, media and bounds, unchanged.
    pub original: SourceRange,
    /// The same identity and media with the explicitly requested bounds.
    pub requested: SourceRange,
}

/// Read-only preview of an explicit prospective assembly, never an edit.
#[derive(Clone, Debug, PartialEq)]
pub struct AssemblyPreview {
    /// Requested original ranges, in the deliberately requested assembly order.
    pub ranges: Vec<SourceRange>,
    /// Original ranges omitted from this proposed assembly, in ledger order.
    pub omitted_range_ids: Vec<String>,
    /// True when the assembly reverses any original relative order.
    pub reordered: bool,
    /// Unique IDs selected more than once, in original ledger order.
    /// Every requested occurrence is still retained in `ranges`.
    pub repeated_range_ids: Vec<String>,
    /// Unique selected IDs lacking Keep, in requested first-occurrence order.
    /// Includes Reject and Defer. Join flag lists by ID, never by position.
    pub not_kept_range_ids: Vec<String>,
    /// Requested trims in assembly order, with both original and requested bounds.
    pub changed_bounds: Vec<BoundsChange>,
}

impl SourceReview {
    /// Capture explicit originals. No notes, scores or categories are invented.
    /// This checks range shape only, not current media availability or pictures.
    pub fn new(original_ranges: Vec<SourceRange>) -> Result<Self, String> {
        if original_ranges.len() > MAX_ORIGINAL_RANGES {
            return Err("Original range count exceeds its limit".into());
        }
        let mut range_index = BTreeMap::new();
        let mut bytes = 0_usize;
        for (index, range) in original_ranges.iter().enumerate() {
            validate_range(range)?;
            bytes = bytes
                .saturating_add(range.id.len())
                .saturating_add(range.media_id.len());
            if bytes > MAX_TEXT_BYTES || range_index.insert(range.id.clone(), index).is_some() {
                return Err("Original ranges exceed text limits or repeat an id".into());
            }
        }
        Ok(Self {
            original_ranges,
            range_index,
            text_bytes_total: bytes,
            memberships_total: 0,
            notes: BTreeMap::new(),
            groups: Vec::new(),
        })
    }

    /// Append explicit originals without rewriting earlier identities or bounds.
    /// Empty input is an unchanged success. Validate the complete batch before
    /// changing the ledger, indexes or aggregate budget. No labels are inferred.
    /// Returns whether any originals were appended; this is not a history token.
    pub fn append_originals(&mut self, ranges: Vec<SourceRange>) -> Result<bool, String> {
        if self.original_ranges.len().saturating_add(ranges.len()) > MAX_ORIGINAL_RANGES {
            return Err("Original range count exceeds its limit".into());
        }
        let mut appended_index = BTreeMap::new();
        let mut bytes = self.text_bytes_total;
        for (offset, range) in ranges.iter().enumerate() {
            validate_range(range)?;
            bytes = bytes
                .saturating_add(range.id.len())
                .saturating_add(range.media_id.len());
            if bytes > MAX_TEXT_BYTES
                || self.range_index.contains_key(&range.id)
                || appended_index
                    .insert(range.id.clone(), self.original_ranges.len() + offset)
                    .is_some()
            {
                return Err("Original ranges exceed text limits or repeat an id".into());
            }
        }
        let changed = !ranges.is_empty();
        self.range_index.append(&mut appended_index);
        self.original_ranges.extend(ranges);
        self.text_bytes_total = bytes;
        Ok(changed)
    }

    /// Produce the versioned metadata value without writing a project or file.
    /// Direct Serialize remains a diagnostic view, not the storage envelope.
    pub fn to_metadata(&self) -> Result<serde_json::Value, String> {
        #[derive(Serialize)]
        struct Envelope<'a> {
            version: u32,
            review: &'a SourceReview,
        }
        serde_json::to_value(Envelope {
            version: 1,
            review: self,
        })
        .map_err(|_| "Source-review metadata could not be serialized".into())
    }

    /// Read only the known metadata format, then validate every reference.
    /// This borrows the original value; errors never repair, erase or rewrite it.
    /// No raw malformed imported text is included in error messages.
    pub fn from_metadata(value: &serde_json::Value) -> Result<Self, String> {
        check_raw_budget(value)?;
        let input: MetadataInput = serde_json::from_value(value.clone())
            .map_err(|_| "Unrecognized source-review metadata".to_owned())?;
        if input.version != 1 {
            return Err("Unsupported source-review metadata version".into());
        }
        if input.review.original_ranges.len() > MAX_ORIGINAL_RANGES
            || input.review.notes.len() > MAX_ORIGINAL_RANGES
            || input.review.groups.len() > MAX_GROUPS
        {
            return Err("Source-review metadata count exceeds its limit".into());
        }
        let ranges = input
            .review
            .original_ranges
            .into_iter()
            .map(SourceRange::try_from)
            .collect::<Result<Vec<_>, _>>()?;
        let mut review = Self::new(ranges)?;
        for (id, note) in input.review.notes {
            review.set_note(&id, note.into())?;
        }
        let mut group_ids = BTreeSet::new();
        for group in input.review.groups {
            if !group_ids.insert(group.id.clone()) {
                return Err("Imported source-review group ids must be unique".into());
            }
            review.set_group(group.into())?;
        }
        Ok(review)
    }

    /// The original order and bounds, exposed read-only.
    pub fn original_ranges(&self) -> &[SourceRange] {
        &self.original_ranges
    }

    /// Current human groups, exposed read-only.
    pub fn groups(&self) -> &[RangeGroup] {
        &self.groups
    }

    /// A human annotation, if one was explicitly supplied.
    pub fn note(&self, id: &str) -> Option<&SourceNote> {
        self.notes.get(id)
    }

    fn index(&self, id: &str) -> Result<usize, String> {
        self.range_index
            .get(id)
            .copied()
            .ok_or_else(|| "A referenced source range is not in the original ledger".into())
    }

    /// Replace only the specified human note. Unknown identities reject first.
    pub fn set_note(&mut self, id: &str, note: SourceNote) -> Result<(), String> {
        self.index(id)?;
        if [
            &note.reason,
            &note.scene,
            &note.subject,
            &note.alternate_set,
        ]
        .into_iter()
        .flatten()
        .any(|text| text.chars().take(MAX_NOTE_SCALARS + 1).count() > MAX_NOTE_SCALARS)
        {
            return Err("Review text is limited to 2000 Unicode scalar values per field".into());
        }
        let replaced = self.notes.get(id).map_or(0, note_bytes);
        let bytes = self.text_bytes_total - replaced + note_bytes(&note);
        if bytes > MAX_TEXT_BYTES {
            return Err("Source-review text exceeds its aggregate byte limit".into());
        }
        self.notes.insert(id.into(), note);
        self.text_bytes_total = bytes;
        Ok(())
    }

    /// Remove only an explicitly identified annotation, never its source range.
    /// An unknown original rejects. A known original with no note is unchanged.
    /// Clearing a note differs from storing an explicitly empty note.
    pub fn clear_note(&mut self, id: &str) -> Result<bool, String> {
        self.index(id)?;
        let Some(note) = self.notes.remove(id) else {
            return Ok(false);
        };
        self.text_bytes_total -= note_bytes(&note);
        Ok(true)
    }

    #[cfg(test)]
    fn text_bytes(&self) -> usize {
        self.text_bytes_total
    }

    /// Create or replace a human group, without moving or changing originals.
    /// Reordering belongs only to a prospective new assembly, not this ledger.
    pub fn set_group(&mut self, group: RangeGroup) -> Result<(), String> {
        if !valid_id(&group.id)
            || group.range_ids.is_empty()
            || group.range_ids.len() > MAX_ORIGINAL_RANGES
        {
            return Err(
                "Give the group a bounded nonblank id and a bounded nonempty range list".into(),
            );
        }
        let replaced = self.groups.iter().find(|old| old.id == group.id);
        let memberships = self.memberships_total - replaced.map_or(0, |old| old.range_ids.len())
            + group.range_ids.len();
        let bytes = self.text_bytes_total - replaced.map_or(0, group_bytes) + group_bytes(&group);
        if (replaced.is_none() && self.groups.len() >= MAX_GROUPS)
            || memberships > MAX_GROUP_MEMBERSHIPS
            || bytes > MAX_TEXT_BYTES
        {
            return Err("Source-review groups exceed count, membership or text limits".into());
        }
        let indices = group
            .range_ids
            .iter()
            .map(|id| self.index(id))
            .collect::<Result<Vec<_>, _>>()?;
        if indices.windows(2).any(|pair| pair[0] >= pair[1]) {
            return Err("Group members must retain unique original source order".into());
        }
        if let Some(old) = self.groups.iter_mut().find(|old| old.id == group.id) {
            *old = group;
        } else {
            self.groups.push(group);
        }
        self.text_bytes_total = bytes;
        self.memberships_total = memberships;
        Ok(())
    }

    /// Remove only a group, retaining all originals, notes and other groups.
    /// The remaining groups keep their order. A valid absent id is unchanged;
    /// an invalid id rejects. The id is literal, with no trimming or rewriting.
    pub fn remove_group(&mut self, id: &str) -> Result<bool, String> {
        if !valid_id(id) {
            return Err("Give the group a bounded nonblank id".into());
        }
        let Some(index) = self.groups.iter().position(|group| group.id == id) else {
            return Ok(false);
        };
        let group = self.groups.remove(index);
        self.text_bytes_total -= group_bytes(&group);
        self.memberships_total -= group.range_ids.len();
        Ok(true)
    }

    /// Compare an explicit whole-range assembly order without applying it.
    /// Reject/Defer never silently filter requested ranges; they become flags.
    /// Current picture bounds and timeline-frame checks still belong to the
    /// existing native paper-cut preflight before an actual assembly.
    pub fn preview_assembly(&self, order: &[String]) -> Result<AssemblyPreview, String> {
        if order.len() > MAX_PREVIEW_SELECTIONS {
            return Err("Assembly preview selection count exceeds its limit".into());
        }
        let selections = order
            .iter()
            .map(|id| AssemblySelection {
                range_id: id.clone(),
                source_in: None,
                source_out: None,
            })
            .collect::<Vec<_>>();
        self.preview_selections(&selections)
    }

    /// Compare explicit whole ranges or trims without applying or approving them.
    /// Every supplied bound must be finite, ordered and inside its original.
    /// Nothing is clamped, quantized, inferred, deduplicated or silently filtered.
    /// These are source seconds, not a frame-valid or meaning-preserving cut.
    /// A host must still show every change for human review and run native media
    /// and frame preflight before assembly. No acknowledgment is created here.
    pub fn preview_selections(
        &self,
        selections: &[AssemblySelection],
    ) -> Result<AssemblyPreview, String> {
        if selections.len() > MAX_PREVIEW_SELECTIONS {
            return Err("Assembly preview selection count exceeds its limit".into());
        }
        let indices = selections
            .iter()
            .map(|selection| self.index(&selection.range_id))
            .collect::<Result<Vec<_>, _>>()?;
        let mut ranges = Vec::with_capacity(selections.len());
        let mut changed_bounds = Vec::new();
        for (assembly_index, (selection, index)) in selections.iter().zip(&indices).enumerate() {
            let original = &self.original_ranges[*index];
            let mut requested = original.clone();
            requested.source_in = selection.source_in.unwrap_or(original.source_in);
            requested.source_out = selection.source_out.unwrap_or(original.source_out);
            if !requested.source_in.is_finite()
                || !requested.source_out.is_finite()
                || requested.source_in < original.source_in
                || requested.source_out > original.source_out
                || requested.source_out <= requested.source_in
            {
                return Err(
                    "Requested bounds must stay finite and inside their original range".into(),
                );
            }
            if requested.source_in.to_bits() != original.source_in.to_bits()
                || requested.source_out.to_bits() != original.source_out.to_bits()
            {
                changed_bounds.push(BoundsChange {
                    assembly_index,
                    original: original.clone(),
                    requested: requested.clone(),
                });
            }
            ranges.push(requested);
        }
        let mut counts = BTreeMap::<usize, usize>::new();
        for index in &indices {
            *counts.entry(*index).or_default() += 1;
        }
        let omitted_range_ids = self
            .original_ranges
            .iter()
            .enumerate()
            .filter(|(i, _)| !counts.contains_key(i))
            .map(|(_, r)| r.id.clone())
            .collect();
        let repeated_range_ids = self
            .original_ranges
            .iter()
            .enumerate()
            .filter(|(i, _)| counts.get(i).copied().unwrap_or(0) > 1)
            .map(|(_, r)| r.id.clone())
            .collect();
        let mut seen = BTreeSet::new();
        let not_kept_range_ids = selections
            .iter()
            .map(|selection| &selection.range_id)
            .filter(|id| {
                seen.insert((*id).clone())
                    && self.note(id).and_then(|n| n.decision) != Some(Decision::Keep)
            })
            .cloned()
            .collect();
        Ok(AssemblyPreview {
            ranges,
            omitted_range_ids,
            reordered: indices.windows(2).any(|pair| pair[0] > pair[1]),
            repeated_range_ids,
            not_kept_range_ids,
            changed_bounds,
        })
    }
}

#[cfg(test)]
#[path = "source_review_lifecycle_tests.rs"]
mod lifecycle_tests;

#[cfg(test)]
#[path = "source_review_limits_tests.rs"]
mod limit_tests;

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> SourceReview {
        SourceReview::new(
            (0..3)
                .map(|i| SourceRange {
                    id: format!("r{i}"),
                    media_id: "m1".into(),
                    source_in: f64::from(i) * 2.0,
                    source_out: f64::from(i) * 2.0 + 2.0,
                })
                .collect(),
        )
        .unwrap()
    }
    fn ids(values: &[&str]) -> Vec<String> {
        values.iter().map(|s| (*s).into()).collect()
    }
    fn notes_with_text(text: &str) -> [SourceNote; 4] {
        [
            SourceNote {
                reason: Some(text.into()),
                ..SourceNote::default()
            },
            SourceNote {
                scene: Some(text.into()),
                ..SourceNote::default()
            },
            SourceNote {
                subject: Some(text.into()),
                ..SourceNote::default()
            },
            SourceNote {
                alternate_set: Some(text.into()),
                ..SourceNote::default()
            },
        ]
    }

    #[test]
    fn oversized_annotation_updates_refuse_atomically_without_private_text() {
        let mut review = annotated();
        let before = review.to_metadata().unwrap();
        let text = "private-import-text".repeat(150);
        for note in notes_with_text(&text) {
            let error = review.set_note("r1", note).unwrap_err();
            assert!(!error.contains("private-import-text"));
            assert_eq!(review.to_metadata().unwrap(), before);
        }
    }

    #[test]
    fn annotation_limit_counts_unicode_scalars_not_bytes_and_never_truncates() {
        let mut review = fixture();
        for symbol in ["ع", "🎬"] {
            let exact = symbol.repeat(MAX_NOTE_SCALARS);
            assert!(exact.len() > MAX_NOTE_SCALARS);
            for note in notes_with_text(&exact) {
                review.set_note("r0", note.clone()).unwrap();
                assert_eq!(review.note("r0"), Some(&note));
                let restored = SourceReview::from_metadata(&review.to_metadata().unwrap()).unwrap();
                assert_eq!(restored.note("r0"), Some(&note));
            }
            let before = review.to_metadata().unwrap();
            for note in notes_with_text(&symbol.repeat(MAX_NOTE_SCALARS + 1)) {
                assert!(review.set_note("r0", note).is_err());
                assert_eq!(review.to_metadata().unwrap(), before);
            }
        }
    }

    #[test]
    fn empty_and_absent_annotations_remain_distinct_and_literal() {
        let mut review = fixture();
        let note = SourceNote {
            reason: Some(String::new()),
            scene: Some(" \n\t ".into()),
            ..SourceNote::default()
        };
        assert_ne!(note, SourceNote::default());
        review.set_note("r0", note.clone()).unwrap();
        let value = review.to_metadata().unwrap();
        assert_eq!(value["review"]["notes"]["r0"]["reason"], "");
        assert_eq!(value["review"]["notes"]["r0"]["scene"], " \n\t ");
        assert!(value["review"]["notes"]["r0"]["subject"].is_null());
        assert_eq!(
            SourceReview::from_metadata(&value).unwrap().note("r0"),
            Some(&note)
        );
    }

    #[test]
    fn oversized_imported_annotations_refuse_without_rewriting_the_value() {
        let base = annotated().to_metadata().unwrap();
        for field in ["reason", "scene", "subject", "alternateSet"] {
            let mut value = base.clone();
            value["review"]["notes"]["r1"][field] =
                serde_json::json!("private-import-text".repeat(150));
            refused_without_rewrite(value);
        }
    }

    #[test]
    fn decision_and_group_wire_spellings_are_fixed() {
        for (decision, name) in [
            (Decision::Keep, "keep"),
            (Decision::Reject, "reject"),
            (Decision::Defer, "defer"),
        ] {
            let value = serde_json::json!(name);
            assert_eq!(serde_json::to_value(decision).unwrap(), value);
            assert_eq!(serde_json::from_value::<Decision>(value).unwrap(), decision);
        }
        for (kind, name) in [
            (GroupKind::SequentialMiniSequence, "sequentialMiniSequence"),
            (GroupKind::IllustrativeSet, "illustrativeSet"),
        ] {
            let value = serde_json::json!(name);
            assert_eq!(serde_json::to_value(kind).unwrap(), value);
            assert_eq!(serde_json::from_value::<GroupKind>(value).unwrap(), kind);
        }
        assert!(serde_json::from_value::<Decision>(serde_json::json!("Keep")).is_err());
        assert!(serde_json::from_value::<GroupKind>(serde_json::json!("IllustrativeSet")).is_err());
    }

    #[test]
    fn human_groups_may_overlap_without_moving_or_deleting_originals() {
        let mut review = fixture();
        let originals = review.original_ranges().to_vec();
        review
            .set_group(RangeGroup {
                id: "sequence".into(),
                kind: GroupKind::SequentialMiniSequence,
                range_ids: ids(&["r0", "r1"]),
            })
            .unwrap();
        review
            .set_group(RangeGroup {
                id: "coverage".into(),
                kind: GroupKind::IllustrativeSet,
                range_ids: ids(&["r1", "r2"]),
            })
            .unwrap();
        assert_eq!(review.groups().len(), 2);
        assert_eq!(review.groups()[0].range_ids, ids(&["r0", "r1"]));
        assert_eq!(review.groups()[1].range_ids, ids(&["r1", "r2"]));
        assert_eq!(review.original_ranges(), originals);
        assert_eq!(
            SourceReview::from_metadata(&review.to_metadata().unwrap()).unwrap(),
            review
        );
    }

    #[test]
    fn flag_and_note_orders_are_explicit_and_must_not_be_zipped() {
        let fixture = fixture();
        let mut review = SourceReview::new(
            [2, 0, 1]
                .map(|i| fixture.original_ranges()[i].clone())
                .to_vec(),
        )
        .unwrap();
        for id in ["r2", "r0", "r1"] {
            review.set_note(id, SourceNote::default()).unwrap();
        }
        let preview = review
            .preview_assembly(&ids(&["r1", "r0", "r1", "r2", "r0"]))
            .unwrap();
        assert_eq!(preview.repeated_range_ids, ids(&["r0", "r1"]));
        assert_eq!(preview.not_kept_range_ids, ids(&["r1", "r0", "r2"]));
        assert!(preview.omitted_range_ids.is_empty());
        assert!(preview.reordered);
        let value = review.to_metadata().unwrap();
        let note_keys = value["review"]["notes"]
            .as_object()
            .unwrap()
            .keys()
            .cloned()
            .collect::<Vec<_>>();
        assert_eq!(note_keys, ids(&["r0", "r1", "r2"]));
        assert_eq!(
            review
                .original_ranges()
                .iter()
                .map(|r| r.id.clone())
                .collect::<Vec<_>>(),
            ids(&["r2", "r0", "r1"])
        );
    }

    fn selection(id: &str, source_in: Option<f64>, source_out: Option<f64>) -> AssemblySelection {
        AssemblySelection {
            range_id: id.into(),
            source_in,
            source_out,
        }
    }

    #[test]
    fn trim_preview_keeps_originals_and_reports_each_explicit_change() {
        let mut review = annotated();
        review
            .set_note(
                "r2",
                SourceNote {
                    decision: Some(Decision::Keep),
                    ..SourceNote::default()
                },
            )
            .unwrap();
        let before = review.to_metadata().unwrap();
        let preview = review
            .preview_selections(&[
                selection("r2", Some(4.5), Some(5.5)),
                selection("r0", None, Some(1.0)),
                selection("r2", None, None),
            ])
            .unwrap();
        assert_eq!(preview.ranges.len(), 3);
        assert_eq!(preview.omitted_range_ids, ids(&["r1"]));
        assert!(preview.reordered);
        assert_eq!(preview.repeated_range_ids, ids(&["r2"]));
        assert_eq!(preview.not_kept_range_ids, ids(&["r0"]));
        assert_eq!(preview.changed_bounds.len(), 2);
        for (change, index, original_index) in [
            (&preview.changed_bounds[0], 0, 2),
            (&preview.changed_bounds[1], 1, 0),
        ] {
            assert_eq!(change.assembly_index, index);
            assert_eq!(change.original, review.original_ranges()[original_index]);
            assert_eq!(change.requested, preview.ranges[index]);
            assert_eq!(change.original.id, change.requested.id);
            assert_eq!(change.original.media_id, change.requested.media_id);
        }
        assert_eq!(preview.ranges[0].source_in, 4.5);
        assert_eq!(preview.ranges[0].source_out, 5.5);
        assert_eq!(preview.ranges[1].source_in, 0.0);
        assert_eq!(preview.ranges[1].source_out, 1.0);
        assert_eq!(preview.ranges[2], review.original_ranges()[2]);
        assert_eq!(review.to_metadata().unwrap(), before);
    }

    #[test]
    fn complete_range_selection_is_the_existing_whole_range_preview() {
        let review = annotated();
        let order = ids(&["r2", "r0", "r2"]);
        let whole = review.preview_assembly(&order).unwrap();
        let explicit = review
            .preview_selections(&[
                selection("r2", Some(4.0), Some(6.0)),
                selection("r0", Some(0.0), Some(2.0)),
                selection("r2", None, None),
            ])
            .unwrap();
        assert_eq!(whole, explicit);
        assert!(whole.changed_bounds.is_empty());
    }

    #[test]
    fn invalid_trim_requests_refuse_without_clamping_or_review_mutation() {
        let review = annotated();
        let before = review.to_metadata().unwrap();
        for (start, end) in [
            (Some(f64::NAN), None),
            (Some(f64::NEG_INFINITY), None),
            (Some(f64::INFINITY), None),
            (None, Some(f64::NAN)),
            (None, Some(f64::INFINITY)),
            (None, Some(f64::NEG_INFINITY)),
            (Some(-0.01), None),
            (None, Some(2.01)),
            (Some(2.0), None),
            (None, Some(0.0)),
            (Some(1.5), Some(1.0)),
            (Some(0.5), Some(0.5)),
        ] {
            // A valid earlier request must not turn a partial result into a plan.
            let result = review.preview_selections(&[
                selection("r2", Some(4.5), None),
                selection("r0", start, end),
            ]);
            assert!(result.is_err());
            assert_eq!(review.to_metadata().unwrap(), before);
        }
        let unknown = review
            .preview_selections(&[selection("private-import-text", None, None)])
            .unwrap_err();
        assert!(!unknown.contains("private-import-text"));
        assert_eq!(review.to_metadata().unwrap(), before);
    }

    #[test]
    fn repeated_trim_occurrences_are_distinct_and_never_deduplicated() {
        let review = fixture();
        let preview = review
            .preview_selections(&[
                selection("r1", Some(2.25), Some(3.0)),
                selection("r1", Some(3.0), Some(3.75)),
            ])
            .unwrap();
        assert_eq!(preview.ranges.len(), 2);
        assert_eq!(preview.repeated_range_ids, ids(&["r1"]));
        assert_eq!(preview.not_kept_range_ids, ids(&["r1"]));
        assert!(!preview.reordered);
        assert_eq!(preview.changed_bounds[0].assembly_index, 0);
        assert_eq!(preview.changed_bounds[1].assembly_index, 1);
        assert_eq!(
            preview.changed_bounds[0].original,
            preview.changed_bounds[1].original
        );
        assert_ne!(
            preview.changed_bounds[0].requested,
            preview.changed_bounds[1].requested
        );
    }

    #[test]
    fn trim_preview_does_not_quantize_seconds_or_claim_frame_validation() {
        let review = fixture();
        let start = f64::from_bits(0x3f84_7ae1_47ae_147b); // 0.01, not a 24fps boundary.
        let end = f64::from_bits(0x3ff8_0000_0000_0001);
        let preview = review
            .preview_selections(&[selection("r0", Some(start), Some(end))])
            .unwrap();
        assert_eq!(preview.ranges[0].source_in.to_bits(), start.to_bits());
        assert_eq!(preview.ranges[0].source_out.to_bits(), end.to_bits());
        assert_eq!(preview.changed_bounds[0].requested, preview.ranges[0]);
    }

    #[test]
    fn default_bounds_keep_original_bits_and_one_ulp_trim_is_reported() {
        let end = f64::from_bits(2.0_f64.to_bits() + 1);
        let review = SourceReview::new(vec![SourceRange {
            id: "r".into(),
            media_id: "m".into(),
            source_in: -0.0,
            source_out: end,
        }])
        .unwrap();
        let whole = review.preview_assembly(&ids(&["r"])).unwrap();
        assert_eq!(whole.ranges[0].source_in.to_bits(), (-0.0_f64).to_bits());
        assert_eq!(whole.ranges[0].source_out.to_bits(), end.to_bits());
        assert!(whole.changed_bounds.is_empty());
        let trim = review
            .preview_selections(&[selection("r", None, Some(2.0))])
            .unwrap();
        assert_eq!(trim.changed_bounds.len(), 1);
        assert_eq!(
            trim.changed_bounds[0].original.source_out.to_bits(),
            end.to_bits()
        );
        assert_eq!(trim.ranges[0].source_out.to_bits(), 2.0_f64.to_bits());
        assert_eq!(
            review.original_ranges()[0].source_out.to_bits(),
            end.to_bits()
        );
    }

    #[test]
    fn empty_trim_preview_omits_every_original_without_creating_a_cut() {
        let review = annotated();
        let preview = review.preview_selections(&[]).unwrap();
        assert!(preview.ranges.is_empty());
        assert_eq!(preview.omitted_range_ids, ids(&["r0", "r1", "r2"]));
        assert!(preview.changed_bounds.is_empty());
        assert!(preview.repeated_range_ids.is_empty());
        assert!(preview.not_kept_range_ids.is_empty());
        assert!(!preview.reordered);
    }

    #[test]
    fn rejected_and_deferred_trim_requests_remain_in_the_preview() {
        let mut review = fixture();
        for (id, decision) in [("r0", Decision::Reject), ("r1", Decision::Defer)] {
            review
                .set_note(
                    id,
                    SourceNote {
                        decision: Some(decision),
                        ..SourceNote::default()
                    },
                )
                .unwrap();
        }
        let preview = review
            .preview_selections(&[
                selection("r0", Some(0.5), None),
                selection("r1", None, Some(3.5)),
            ])
            .unwrap();
        assert_eq!(preview.ranges.len(), 2);
        assert_eq!(preview.not_kept_range_ids, ids(&["r0", "r1"]));
        assert_eq!(preview.changed_bounds.len(), 2);
    }

    fn annotated() -> SourceReview {
        let mut r = fixture();
        r.set_note(
            "r1",
            SourceNote {
                decision: Some(Decision::Defer),
                reason: Some("  Keep the whole answer\nحوار  ".into()),
                scene: Some("Street".into()),
                subject: Some("Answer".into()),
                alternate_set: Some("Question 1".into()),
            },
        )
        .unwrap();
        r.set_group(RangeGroup {
            id: "g1".into(),
            kind: GroupKind::SequentialMiniSequence,
            range_ids: ids(&["r0", "r2"]),
        })
        .unwrap();
        r
    }

    fn refused_without_rewrite(value: serde_json::Value) {
        let before = value.clone();
        let error = SourceReview::from_metadata(&value).expect_err("refused");
        assert!(!error.contains("private-import-text"));
        assert_eq!(value, before);
    }

    #[test]
    fn versioned_metadata_roundtrip_preserves_literal_notes_and_ranges() {
        let r = annotated();
        let value = r.to_metadata().unwrap();
        assert_eq!(value["version"], 1);
        assert_eq!(
            value["review"]["notes"]["r1"]["reason"],
            "  Keep the whole answer\nحوار  "
        );
        assert!(value["review"].get("rangeIndex").is_none());
        assert_eq!(SourceReview::from_metadata(&value).unwrap(), r);
    }

    #[test]
    fn metadata_range_roundtrip_retains_f64_bits() {
        let r = SourceReview::new(vec![SourceRange {
            id: "r".into(),
            media_id: "m".into(),
            source_in: -0.0,
            source_out: f64::from_bits(0x4000_0000_0000_0001),
        }])
        .unwrap();
        let restored = SourceReview::from_metadata(&r.to_metadata().unwrap()).unwrap();
        assert_eq!(
            restored.original_ranges()[0].source_in.to_bits(),
            r.original_ranges()[0].source_in.to_bits()
        );
        assert_eq!(
            restored.original_ranges()[0].source_out.to_bits(),
            r.original_ranges()[0].source_out.to_bits()
        );
    }

    #[test]
    fn integer_source_bounds_must_not_silently_lose_precision() {
        let base = fixture().to_metadata().unwrap();
        for integer in [9_007_199_254_740_993_u64, u64::MAX] {
            let mut value = base.clone();
            value["review"]["originalRanges"][0]["sourceOut"] = serde_json::json!(integer);
            refused_without_rewrite(value);
        }
        let mut exact = base;
        exact["review"]["originalRanges"][0]["sourceOut"] =
            serde_json::json!(18_014_398_509_481_984_u64);
        let restored = SourceReview::from_metadata(&exact).unwrap();
        assert_eq!(
            restored.original_ranges()[0].source_out,
            18_014_398_509_481_984.0
        );
    }

    #[test]
    fn omitted_review_notes_remain_unreviewed_without_rewriting_input() {
        let mut value = fixture().to_metadata().unwrap();
        value["review"].as_object_mut().unwrap().remove("notes");
        value["review"].as_object_mut().unwrap().remove("groups");
        let before = value.clone();
        let r = SourceReview::from_metadata(&value).unwrap();
        assert!(r.groups().is_empty());
        assert!(r.note("r1").is_none());
        assert_eq!(value, before);
    }

    #[test]
    fn unknown_metadata_fields_are_not_silently_dropped() {
        let base = annotated().to_metadata().unwrap();
        for pointer in [
            "",
            "/review",
            "/review/originalRanges/0",
            "/review/notes/r1",
            "/review/groups/0",
        ] {
            let mut value = base.clone();
            value
                .pointer_mut(pointer)
                .unwrap()
                .as_object_mut()
                .unwrap()
                .insert("future".into(), serde_json::json!("private-import-text"));
            refused_without_rewrite(value);
        }
    }

    #[test]
    fn unknown_versions_and_malformed_typed_values_are_retained_but_refused() {
        let base = annotated().to_metadata().unwrap();
        for version in [
            serde_json::json!(0),
            serde_json::json!(2),
            serde_json::json!(1.0),
            serde_json::json!("1"),
            serde_json::Value::Null,
        ] {
            let mut value = base.clone();
            value["version"] = version;
            refused_without_rewrite(value);
        }
        for (pointer, bad) in [
            (
                "/review/originalRanges/0/sourceOut",
                serde_json::Value::Null,
            ),
            ("/review/originalRanges/0/sourceIn", serde_json::json!(-1)),
            ("/review/notes/r1/reason", serde_json::json!(17)),
            (
                "/review/notes/r1/decision",
                serde_json::json!("private-import-text"),
            ),
            (
                "/review/groups/0/kind",
                serde_json::json!("automaticDuplicate"),
            ),
        ] {
            let mut value = base.clone();
            *value.pointer_mut(pointer).unwrap() = bad;
            refused_without_rewrite(value);
        }
        refused_without_rewrite(serde_json::Value::Null);
        refused_without_rewrite(serde_json::json!("private-import-text"));
    }

    #[test]
    fn imported_duplicate_groups_and_bad_references_are_not_repaired() {
        let base = annotated().to_metadata().unwrap();
        let mut duplicate = base.clone();
        let group = duplicate["review"]["groups"][0].clone();
        duplicate["review"]["groups"]
            .as_array_mut()
            .unwrap()
            .push(group);
        refused_without_rewrite(duplicate);
        let mut bad_note = base.clone();
        bad_note["review"]["notes"]["missing"] = serde_json::json!({});
        refused_without_rewrite(bad_note);
        for members in [
            serde_json::json!(["r0", "missing"]),
            serde_json::json!(["r2", "r0"]),
            serde_json::json!(["r0", "r0"]),
        ] {
            let mut value = base.clone();
            value["review"]["groups"][0]["rangeIds"] = members;
            refused_without_rewrite(value);
        }
    }

    #[test]
    fn derived_range_index_is_rebuilt_and_never_stored() {
        let mut r = SourceReview::new(
            (0..3000)
                .map(|i| SourceRange {
                    id: format!("r{i}"),
                    media_id: "m".into(),
                    source_in: f64::from(i),
                    source_out: f64::from(i) + 1.0,
                })
                .collect(),
        )
        .unwrap();
        r.set_note(
            "r2999",
            SourceNote {
                decision: Some(Decision::Keep),
                ..SourceNote::default()
            },
        )
        .unwrap();
        let value = r.to_metadata().unwrap();
        let restored = SourceReview::from_metadata(&value).unwrap();
        assert_eq!(restored, r);
        let preview = restored.preview_assembly(&ids(&["r2999", "r0"])).unwrap();
        assert!(preview.reordered);
        assert_eq!(preview.ranges.len(), 2);
        assert_eq!(preview.not_kept_range_ids, ids(&["r0"]));
        assert_eq!(value["review"].as_object().unwrap().len(), 3);
    }

    #[test]
    fn originals_start_without_classification_or_decisions() {
        let review = fixture();
        assert!(review.groups().is_empty());
        for r in review.original_ranges() {
            assert!(review.note(&r.id).is_none());
        }
        assert_eq!(review.original_ranges()[2].source_out, 6.0);
    }
    #[test]
    fn human_notes_are_optional_literal_and_do_not_trim_ranges() {
        let mut r = fixture();
        let before = r.original_ranges().to_vec();
        let note = SourceNote {
            decision: Some(Decision::Keep),
            reason: Some("  Whole action, not a quality score  ".into()),
            scene: Some("Street".into()),
            subject: Some("Opening the door".into()),
            alternate_set: None,
        };
        r.set_note("r1", note.clone()).unwrap();
        assert_eq!(r.note("r1"), Some(&note));
        assert_eq!(r.original_ranges(), before);
        assert!(r.note("r0").is_none());
    }
    #[test]
    fn group_edits_preserve_order_and_reject_atomically() {
        let mut r = fixture();
        let group = RangeGroup {
            id: "opening".into(),
            kind: GroupKind::SequentialMiniSequence,
            range_ids: ids(&["r0", "r2"]),
        };
        r.set_group(group.clone()).unwrap();
        let before = r.clone();
        for members in [
            ids(&["r2", "r0"]),
            ids(&["r0", "r0"]),
            ids(&["missing"]),
            vec![],
        ] {
            assert!(
                r.set_group(RangeGroup {
                    range_ids: members,
                    ..group.clone()
                })
                .is_err()
            );
            assert_eq!(r, before);
        }
        r.set_group(RangeGroup {
            kind: GroupKind::IllustrativeSet,
            ..group
        })
        .unwrap();
        assert_eq!(r.groups().len(), 1);
        assert_eq!(r.original_ranges(), before.original_ranges());
    }
    #[test]
    fn invalid_originals_fail_without_coercion() {
        let base = fixture().original_ranges()[0].clone();
        for bad in [
            SourceRange {
                source_in: f64::NAN,
                ..base.clone()
            },
            SourceRange {
                source_out: f64::INFINITY,
                ..base.clone()
            },
            SourceRange {
                source_in: -1.0,
                ..base.clone()
            },
            SourceRange {
                source_out: 0.0,
                ..base.clone()
            },
            SourceRange {
                media_id: String::new(),
                ..base.clone()
            },
        ] {
            assert!(SourceReview::new(vec![bad]).is_err());
        }
        assert!(SourceReview::new(vec![base.clone(), base]).is_err());
    }
    #[test]
    fn explicit_assembly_flags_omission_and_reorder_without_editing() {
        let r = fixture();
        let before = r.clone();
        let p = r.preview_assembly(&ids(&["r2", "r0"])).unwrap();
        assert!(p.reordered);
        assert_eq!(p.omitted_range_ids, ids(&["r1"]));
        assert_eq!(p.ranges[0], r.original_ranges()[2]);
        assert_eq!(r, before);
    }
    #[test]
    fn reject_defer_and_repeats_are_never_filtered() {
        let mut r = fixture();
        r.set_note(
            "r1",
            SourceNote {
                decision: Some(Decision::Reject),
                ..SourceNote::default()
            },
        )
        .unwrap();
        r.set_note(
            "r2",
            SourceNote {
                decision: Some(Decision::Defer),
                ..SourceNote::default()
            },
        )
        .unwrap();
        let p = r.preview_assembly(&ids(&["r1", "r2", "r1"])).unwrap();
        assert_eq!(p.ranges.len(), 3);
        assert_eq!(p.not_kept_range_ids, ids(&["r1", "r2"]));
        assert_eq!(p.repeated_range_ids, ids(&["r1"]));
        assert!(p.reordered, "a repeated earlier original reverses order");
    }
    #[test]
    fn unknown_references_fail_without_changes() {
        let mut r = fixture();
        let before = r.clone();
        assert!(r.set_note("missing", SourceNote::default()).is_err());
        assert!(r.preview_assembly(&ids(&["r0", "missing"])).is_err());
        assert_eq!(r, before);
    }
    #[test]
    fn alternate_answers_are_retained_not_marked_as_duplicates() {
        let mut r = fixture();
        for id in ["r1", "r2"] {
            r.set_note(
                id,
                SourceNote {
                    decision: Some(Decision::Keep),
                    alternate_set: Some("answer to question 1".into()),
                    ..SourceNote::default()
                },
            )
            .unwrap();
        }
        let p = r.preview_assembly(&ids(&["r1", "r2"])).unwrap();
        assert_eq!(p.ranges.len(), 2);
        assert!(!p.reordered);
        assert!(p.repeated_range_ids.is_empty());
        assert!(p.not_kept_range_ids.is_empty());
        let value = serde_json::to_value(&r).unwrap();
        assert_eq!(value["notes"]["r2"]["alternateSet"], "answer to question 1");
    }
}
