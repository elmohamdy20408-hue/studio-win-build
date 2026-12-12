//! Read-only native snapshot snap query; not an interactive edit command.
use crate::{
    ClipId, Rational, Timeline, elmohamdy_exact_snap as exact, elmohamdy_snap_targets as targets,
};
#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    InvalidThreshold,
    Snapshot(targets::Error),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Selection {
    pub time: Rational,
    pub target: Option<targets::Target>,
    pub index: Option<usize>,
}
/// Collects the validated snapshot targets and delegates exact selection.
/// Identity and index are retained even when matched time equals query time.
/// Index refers to the filtered ordered target list, not an arena index.
/// No mutation, lock acquisition or stale-snapshot apply operation. Handles
/// carry no cross-project provenance. Boundary and tie policy are mandatory.
/// Allocates targets, membership set and one <=8194 Rational-time vector.
pub fn query(
    t: &Timeline,
    playhead: Rational,
    excluded: &[ClipId],
    time: Rational,
    threshold: Rational,
    boundary: exact::Boundary,
    tie: exact::Tie,
) -> Result<Selection, Error> {
    if threshold.is_negative() {
        return Err(Error::InvalidThreshold);
    }
    let targets = targets::collect(t, playhead, excluded).map_err(Error::Snapshot)?;
    let times: Vec<_> = targets.iter().map(|t| t.time).collect();
    let chosen = exact::select(time, &times, threshold, boundary, tie)
        .map_err(|_| Error::InvalidThreshold)?;
    Ok(Selection {
        time: chosen.time,
        target: chosen.index.map(|i| targets[i]),
        index: chosen.index,
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Clip, Track, TrackKind, timeline::MediaRef};
    use exact::{
        Boundary::{Exclusive, Inclusive},
        Tie::{First, Last},
    };
    fn r(n: i64, d: i64) -> Rational {
        Rational::new(n, d)
    }
    #[test]
    fn exact_zero_identity_and_empty_no_match() {
        let t = Timeline::hd();
        assert_eq!(
            query(&t, r(0, 1), &[], r(0, 1), r(0, 1), Exclusive, First).unwrap(),
            Selection {
                time: r(0, 1),
                target: None,
                index: None
            }
        );
        let s = query(&t, r(0, 1), &[], r(0, 1), r(0, 1), Inclusive, First).unwrap();
        assert_eq!(s.target.unwrap().kind, targets::Kind::Origin);
        assert_eq!(s.index, Some(0));
        let s = query(&t, r(0, 1), &[], r(0, 1), r(0, 1), Inclusive, Last).unwrap();
        assert_eq!(s.target.unwrap().kind, targets::Kind::Playhead);
        assert_eq!(s.index, Some(1));
    }
    #[test]
    fn explicit_policy_exclusion_and_read_only() {
        let mut t = Timeline::hd();
        let track = t.add_track(Track::new("T", TrackKind::Video));
        let clip = t
            .add_clip(
                track,
                Clip::new(MediaRef::new("unopened"), r(2, 3), r(1, 3)),
            )
            .unwrap();
        let s = query(&t, r(1, 3), &[], r(1, 2), r(1, 6), Inclusive, First).unwrap();
        assert_eq!(s.target.unwrap().kind, targets::Kind::Playhead);
        let s = query(&t, r(1, 3), &[], r(1, 2), r(1, 6), Inclusive, Last).unwrap();
        assert_eq!(s.target.unwrap().kind, targets::Kind::ClipStart(clip));
        assert_eq!(
            query(&t, r(1, 3), &[], r(1, 2), r(1, 6), Exclusive, Last)
                .unwrap()
                .target,
            None
        );
        let s = query(&t, r(1, 3), &[clip], r(1, 2), r(1, 6), Inclusive, Last).unwrap();
        assert_eq!(s.target.unwrap().kind, targets::Kind::Playhead);
        assert_eq!(t.clip(clip).unwrap().start, r(2, 3));
        assert_eq!(t.clip_count(), 1);
    }
    #[test]
    fn refuses_snapshot_errors_and_negative_threshold() {
        let mut t = Timeline::hd();
        assert_eq!(
            query(&t, r(0, 1), &[], r(0, 1), r(-1, 1), Inclusive, First),
            Err(Error::InvalidThreshold)
        );
        assert_eq!(
            query(&t, r(-1, 1), &[], r(0, 1), r(1, 1), Inclusive, First),
            Err(Error::Snapshot(targets::Error::InvalidTime))
        );
        let track = t.add_track(Track::new("T", TrackKind::Video));
        t.add_clip(
            track,
            Clip::new(MediaRef::new("unopened"), r(0, 1), r(1, 1)),
        )
        .unwrap();
        *t.track_mut(track).unwrap() = Track::new("replacement", TrackKind::Video);
        assert_eq!(
            query(&t, r(0, 1), &[], r(0, 1), r(1, 1), Inclusive, First),
            Err(Error::Snapshot(targets::Error::InvalidSnapshot))
        );
    }
    #[test]
    fn full_i64_query_extremes_are_safe() {
        let t = Timeline::hd();
        let s = query(
            &t,
            r(i64::MAX, 1),
            &[],
            r(i64::MIN, 1),
            r(i64::MAX, 1),
            Inclusive,
            Last,
        )
        .unwrap();
        assert_eq!(s.time, r(i64::MIN, 1));
        assert_eq!(s.target, None);
    }
}
