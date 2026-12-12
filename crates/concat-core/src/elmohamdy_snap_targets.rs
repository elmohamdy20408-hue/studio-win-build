//! Explicit ordered exact targets from a read-only native timeline snapshot.
use crate::{ClipId, Rational, Timeline};
use std::collections::HashSet;
const LIMIT: usize = 4096;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Origin,
    Playhead,
    ClipStart(ClipId),
    ClipEnd(ClipId),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Target {
    pub time: Rational,
    pub kind: Kind,
}
#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    TooManyItems,
    MissingTrack,
    MissingClip,
    InvalidSnapshot,
    InvalidTime,
    Overflow,
}
fn end(start: Rational, duration: Rational) -> Result<Rational, Error> {
    let an = start.numerator() as i128;
    let ad = start.denominator() as i128;
    let bn = duration.numerator() as i128;
    let bd = duration.denominator() as i128;
    let n = an
        .checked_mul(bd)
        .and_then(|a| bn.checked_mul(ad).and_then(|b| a.checked_add(b)))
        .ok_or(Error::Overflow)?;
    let d = ad.checked_mul(bd).ok_or(Error::Overflow)?;
    Rational::checked_new(n, d).ok_or(Error::Overflow)
}
/// Deterministic order is origin, playhead, then track/insertion ordered clip
/// start/end. Equal times retain distinct identities. <=4096tracks/clips/excludes.
/// Full unique membership and all clip times preflight before result allocation.
/// Bounded membership HashSet allocation happens during preflight. Handles are
/// local to this timeline; IDs do not establish cross-project provenance.
/// No project mutation.
pub fn collect(
    t: &Timeline,
    playhead: Rational,
    excluded: &[ClipId],
) -> Result<Vec<Target>, Error> {
    if t.track_ids().len() > LIMIT || t.clip_count() > LIMIT || excluded.len() > LIMIT {
        return Err(Error::TooManyItems);
    }
    if playhead.is_negative() {
        return Err(Error::InvalidTime);
    }
    let mut seen = HashSet::with_capacity(t.clip_count());
    let mut count = 0usize;
    for &id in t.track_ids() {
        let track = t.track(id).ok_or(Error::MissingTrack)?;
        for &id in track.clips() {
            count = count.checked_add(1).ok_or(Error::TooManyItems)?;
            if count > LIMIT {
                return Err(Error::TooManyItems);
            }
            if !seen.insert(id) {
                return Err(Error::InvalidSnapshot);
            }
            let c = t.clip(id).ok_or(Error::MissingClip)?;
            if c.start.is_negative() || c.duration.is_negative() || c.duration.is_zero() {
                return Err(Error::InvalidTime);
            }
            end(c.start, c.duration)?;
        }
    }
    if count != t.clip_count() {
        return Err(Error::InvalidSnapshot);
    }
    for id in excluded {
        if !seen.contains(id) {
            return Err(Error::MissingClip);
        }
    }
    let mut targets = Vec::with_capacity(2 + 2 * count);
    targets.push(Target {
        time: Rational::ZERO,
        kind: Kind::Origin,
    });
    targets.push(Target {
        time: playhead,
        kind: Kind::Playhead,
    });
    for &id in t.track_ids() {
        let track = t.track(id).ok_or(Error::MissingTrack)?;
        for &id in track.clips() {
            if excluded.contains(&id) {
                continue;
            }
            let c = t.clip(id).ok_or(Error::MissingClip)?;
            targets.push(Target {
                time: c.start,
                kind: Kind::ClipStart(id),
            });
            targets.push(Target {
                time: end(c.start, c.duration)?,
                kind: Kind::ClipEnd(id),
            });
        }
    }
    Ok(targets)
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Clip, Track, TrackKind, timeline::MediaRef};
    fn r(n: i64, d: i64) -> Rational {
        Rational::new(n, d)
    }
    fn add(
        t: &mut Timeline,
        track: crate::TrackId,
        start: Rational,
        duration: Rational,
    ) -> ClipId {
        t.add_clip(
            track,
            Clip::new(MediaRef::new("unopened.png"), start, duration),
        )
        .unwrap()
    }
    #[test]
    fn order_exact_fractions_duplicate_times_and_exclusion() {
        let mut t = Timeline::hd();
        let a = t.add_track(Track::new("A", TrackKind::Video));
        let b = t.add_track(Track::new("B", TrackKind::Audio));
        let x = add(&mut t, a, r(1, 3), r(1, 6));
        let y = add(&mut t, b, Rational::ZERO, r(1, 2));
        assert_eq!(
            collect(&t, Rational::ZERO, &[]).unwrap(),
            vec![
                Target {
                    time: Rational::ZERO,
                    kind: Kind::Origin
                },
                Target {
                    time: Rational::ZERO,
                    kind: Kind::Playhead
                },
                Target {
                    time: r(1, 3),
                    kind: Kind::ClipStart(x)
                },
                Target {
                    time: r(1, 2),
                    kind: Kind::ClipEnd(x)
                },
                Target {
                    time: Rational::ZERO,
                    kind: Kind::ClipStart(y)
                },
                Target {
                    time: r(1, 2),
                    kind: Kind::ClipEnd(y)
                }
            ]
        );
        let got = collect(&t, r(2, 3), &[x, x]).unwrap();
        assert_eq!(got.len(), 4);
        assert_eq!(got[2].kind, Kind::ClipStart(y));
        assert_eq!(t.clip(x).unwrap().start, r(1, 3));
    }
    #[test]
    fn invalid_time_and_end_overflow_even_if_excluded() {
        for (start, duration, error) in [
            (r(-1, 1), r(1, 1), Error::InvalidTime),
            (r(0, 1), r(0, 1), Error::InvalidTime),
            (r(0, 1), r(-1, 1), Error::InvalidTime),
            (r(i64::MAX, 1), r(1, 1), Error::Overflow),
        ] {
            let mut t = Timeline::hd();
            let track = t.add_track(Track::new("A", TrackKind::Video));
            let id = add(&mut t, track, start, duration);
            assert_eq!(collect(&t, r(0, 1), &[id]), Err(error));
        }
        assert_eq!(
            collect(&Timeline::hd(), r(-1, 1), &[]),
            Err(Error::InvalidTime)
        );
    }
    #[test]
    fn deleted_identity_and_empty_snapshot() {
        let mut t = Timeline::hd();
        let track = t.add_track(Track::new("A", TrackKind::Video));
        let id = add(&mut t, track, r(0, 1), r(1, 1));
        t.remove_clip(id);
        assert_eq!(collect(&t, r(0, 1), &[id]), Err(Error::MissingClip));
        assert_eq!(collect(&t, r(0, 1), &[]).unwrap().len(), 2);
    }
    #[test]
    fn declared_resource_boundaries() {
        let mut t = Timeline::hd();
        let track = t.add_track(Track::new("A", TrackKind::Video));
        let mut first = None;
        for _ in 0..4096 {
            let id = add(&mut t, track, r(0, 1), r(1, 1));
            first.get_or_insert(id);
        }
        assert_eq!(collect(&t, r(0, 1), &[]).unwrap().len(), 8194);
        assert_eq!(
            collect(&t, r(0, 1), &vec![first.unwrap(); 4097]),
            Err(Error::TooManyItems)
        );
        add(&mut t, track, r(0, 1), r(1, 1));
        assert_eq!(collect(&t, r(0, 1), &[]), Err(Error::TooManyItems));
        let mut t = Timeline::hd();
        for _ in 0..4097 {
            t.add_track(Track::new("A", TrackKind::Video));
        }
        assert_eq!(collect(&t, r(0, 1), &[]), Err(Error::TooManyItems));
    }
}
