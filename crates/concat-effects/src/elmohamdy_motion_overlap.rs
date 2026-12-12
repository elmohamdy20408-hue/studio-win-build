//! Scheduling facts for explicit half-open frame intervals, not motion continuity.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Interval { pub start: i64, pub end: i64 }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Relationship {
    pub shared_frames: u32,
    pub gap_frames: u32,
    pub meets_at_boundary: bool,
}
fn valid(i: Interval) -> bool {
    i.start >= 0 && i.start < i.end && i.end <= i32::MAX as i64
}
/// Requires nonempty intervals within 0..=i32::MAX frames. Input order is free.
/// A zero gap can mean overlap or boundary contact; inspect all three fields.
/// Does not inspect keyframes, velocities, easing, parent transforms or attention.
pub fn compare(a: Interval, b: Interval) -> Result<Relationship, &'static str> {
    if !valid(a) || !valid(b) { return Err("nonempty bounded frame intervals required"); }
    let lo = a.start.max(b.start);
    let hi = a.end.min(b.end);
    Ok(Relationship {
        shared_frames: if hi > lo { (hi - lo) as u32 } else { 0 },
        gap_frames: if a.end < b.start { (b.start - a.end) as u32 }
            else if b.end < a.start { (a.start - b.end) as u32 } else { 0 },
        meets_at_boundary: a.end == b.start || b.end == a.start,
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    fn i(start:i64,end:i64)->Interval { Interval{start,end} }
    #[test] fn literals_and_order() {
        for (a,b,expected) in [
            (i(2,5),i(7,9),Relationship{shared_frames:0,gap_frames:2,meets_at_boundary:false}),
            (i(2,5),i(5,9),Relationship{shared_frames:0,gap_frames:0,meets_at_boundary:true}),
            (i(2,9),i(4,6),Relationship{shared_frames:2,gap_frames:0,meets_at_boundary:false}),
            (i(2,9),i(2,9),Relationship{shared_frames:7,gap_frames:0,meets_at_boundary:false}),
        ] { assert_eq!(compare(a,b),Ok(expected)); assert_eq!(compare(b,a),Ok(expected)); }
    }
    #[test] fn invalid_preflight_extremes() {
        for bad in [i(-1,1),i(1,1),i(2,1),i(0,i32::MAX as i64+1),i(i64::MIN,i64::MAX),i(i64::MAX,i64::MIN)] {
            assert!(compare(bad,i(0,1)).is_err()); assert!(compare(i(0,1),bad).is_err());
        }
    }
    #[test] fn maximum_boundary() {
        let m=i32::MAX as i64;
        assert_eq!(compare(i(0,m),i(0,m)).unwrap().shared_frames,i32::MAX as u32);
        assert_eq!(compare(i(0,1),i(m-1,m)).unwrap().gap_frames,(m-2) as u32);
        assert!(compare(i(0,m-1),i(m-1,m)).unwrap().meets_at_boundary);
    }
    #[test] fn exhaustive_frame_set_oracle() {
        use std::collections::BTreeSet;
        let mut intervals=Vec::new();
        for start in 0..10 { for end in start+1..=10 { intervals.push(i(start,end)); } }
        assert_eq!(intervals.len(),55);
        for &a in &intervals { for &b in &intervals {
            let aa:BTreeSet<_>=(a.start..a.end).collect();
            let bb:BTreeSet<_>=(b.start..b.end).collect();
            let shared=aa.intersection(&bb).count() as u32;
            let nearest=aa.iter().flat_map(|x|bb.iter().map(move |y|(x-y).abs())).min().unwrap();
            let gap=if shared>0 {0} else {(nearest-1) as u32};
            let boundary=shared==0 && nearest==1;
            assert_eq!(compare(a,b).unwrap(),Relationship{shared_frames:shared,gap_frames:gap,meets_at_boundary:boundary});
        } }
    }
}
