//! Native exact magnetic target selection, not an interactive GUI implementation.
use crate::Rational;
use std::cmp::Ordering;
#[derive(Debug, PartialEq, Eq)]
pub enum SnapError {
    NegativeThreshold,
}
// Positive fractions compared without a cross product that could overflow u128.
fn ratio_cmp(mut a: u128, mut b: u128, mut c: u128, mut d: u128) -> Ordering {
    let mut flip = false;
    loop {
        let q = (a / b).cmp(&(c / d));
        if q != Ordering::Equal {
            return if flip { q.reverse() } else { q };
        }
        let (r, s) = (a % b, c % d);
        if r == 0 || s == 0 {
            let q = r.cmp(&s);
            return if flip { q.reverse() } else { q };
        }
        a = b;
        b = r;
        c = d;
        d = s;
        flip = !flip;
    }
}
fn distance(a: Rational, b: Rational) -> (u128, u128) {
    let n = i128::from(a.numerator()) * i128::from(b.denominator())
        - i128::from(b.numerator()) * i128::from(a.denominator());
    (
        n.unsigned_abs(),
        a.denominator() as u128 * b.denominator() as u128,
    )
}
/// Whether a target exactly at the threshold is eligible.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Boundary { Exclusive, Inclusive }
/// Input order resolves equal-distance eligible targets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tie { First, Last }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Selection { pub time:Rational, pub index:Option<usize> }
/// Exact native i64 Rational domain. No default threshold/tie policy and no
/// pixel conversion or target collection. Negative thresholds are rejected.
/// Empty/no eligible target returns the input time with no index.
pub fn select(time:Rational,targets:&[Rational],threshold:Rational,boundary:Boundary,tie:Tie)
    ->Result<Selection,SnapError>
{
    if threshold.is_negative() {return Err(SnapError::NegativeThreshold);}
    let limit=(threshold.numerator() as u128,threshold.denominator() as u128);
    let mut best=Selection{time,index:None};
    let mut best_distance=limit;
    for (index,&target) in targets.iter().enumerate() {
        let d=distance(time,target);
        let eligibility=ratio_cmp(d.0,d.1,limit.0,limit.1);
        if eligibility==Ordering::Greater || (eligibility==Ordering::Equal && boundary==Boundary::Exclusive) {continue;}
        let nearest=ratio_cmp(d.0,d.1,best_distance.0,best_distance.1);
        if best.index.is_none() || nearest==Ordering::Less || (nearest==Ordering::Equal && tie==Tie::Last) {
            best=Selection{time:target,index:Some(index)};best_distance=d;
        }
    }
    Ok(best)
}
#[cfg(test)]
mod tests {
    use super::*;
    fn snap_exact(time:Rational,targets:&[Rational],threshold:Rational)->Result<Rational,SnapError>{
        select(time,targets,threshold,Boundary::Inclusive,Tie::Last).map(|s|s.time)
    }
    fn r(a: i64, b: i64) -> Rational {
        Rational::new(a, b)
    }
    #[test]
    fn counterexample_and_boundary() {
        assert_eq!(
            snap_exact(
                r(10_000_000_000_000_000, 1),
                &[r(-1, 1)],
                r(10_000_000_000_000_000, 1)
            ),
            Ok(r(10_000_000_000_000_000, 1))
        );
        assert_eq!(
            snap_exact(
                r(10_000_000_000_000_000, 1),
                &[r(0, 1)],
                r(10_000_000_000_000_000, 1)
            ),
            Ok(r(0, 1))
        );
    }
    #[test]
    fn independent_integer_oracle() {
        for t in -50i64..=50 {
            for threshold in 0..=15 {
                let targets = [r(-17, 1), r(0, 1), r(19, 1), r(47, 1)];
                let mut want = t;
                let mut bound = threshold;
                for x in [-17i64, 0, 19, 47] {
                    if (x - t).abs() <= bound {
                        want = x;
                        bound = (x - t).abs();
                    }
                }
                assert_eq!(
                    snap_exact(r(t, 1), &targets, r(threshold, 1)),
                    Ok(r(want, 1))
                );
            }
        }
    }
    #[test]
    fn independent_fraction_grid() {
        for t in -40i64..=40 {
            for k in 0..=20 {
                let targets = [r(-7, 3), r(2, 5), r(7, 2), r(-7, 3)];
                let mut best = r(t, 7);
                let mut bn = k * 30;
                let mut bd = 210;
                for q in targets {
                    let n = (q.numerator() * 7 - t * q.denominator()).abs();
                    let d = q.denominator() * 7;
                    if n * bd <= bn * d {
                        best = q;
                        bn = n;
                        bd = d;
                    }
                }
                assert_eq!(snap_exact(r(t, 7), &targets, r(k, 7)), Ok(best));
            }
        }
    }
    #[test]
    fn tie_identity_and_refusal() {
        assert_eq!(
            snap_exact(r(0, 1), &[r(-1, 1), r(1, 1)], r(1, 1)),
            Ok(r(1, 1))
        );
        assert_eq!(
            snap_exact(r(0, 1), &[r(1, 1), r(-1, 1)], r(1, 1)),
            Ok(r(-1, 1))
        );
        assert_eq!(snap_exact(r(7, 3), &[], r(0, 1)), Ok(r(7, 3)));
        assert_eq!(
            snap_exact(r(0, 1), &[], r(-1, 1)),
            Err(SnapError::NegativeThreshold)
        );
    }
    #[test]
    fn representational_extremes_no_panic() {
        let lo = r(i64::MIN, 1);
        let hi = r(i64::MAX, 1);
        assert_eq!(snap_exact(lo, &[hi], hi), Ok(lo));
        assert_eq!(snap_exact(lo, &[r(-1, 1)], hi), Ok(r(-1, 1)));
        let a = r(i64::MIN, i64::MAX);
        let b = r(i64::MAX, i64::MAX - 1);
        assert_eq!(snap_exact(a, &[b], r(3, 1)), Ok(b));
        assert_eq!(
            ratio_cmp(u128::MAX, u128::MAX - 1, u128::MAX - 1, u128::MAX),
            Ordering::Greater
        );
    }

    #[test]
    fn explicit_boundaries_ties_zero_and_indices() {
        for tie in [Tie::First,Tie::Last] {
            assert_eq!(select(r(0,1),&[r(1,1)],r(1,1),Boundary::Exclusive,tie).unwrap(),Selection{time:r(0,1),index:None});
            assert_eq!(select(r(0,1),&[r(1,1)],r(1,1),Boundary::Inclusive,tie).unwrap().index,Some(0));
            assert_eq!(select(r(0,1),&[r(0,1)],r(0,1),Boundary::Exclusive,tie).unwrap().index,None);
            assert_eq!(select(r(0,1),&[r(0,1)],r(0,1),Boundary::Inclusive,tie).unwrap().index,Some(0));
        }
        for boundary in [Boundary::Exclusive,Boundary::Inclusive] {
            assert_eq!(select(r(0,1),&[r(-1,1),r(1,1)],r(2,1),boundary,Tie::First).unwrap().index,Some(0));
            assert_eq!(select(r(0,1),&[r(-1,1),r(1,1)],r(2,1),boundary,Tie::Last).unwrap().index,Some(1));
            assert_eq!(select(r(0,1),&[r(0,1),r(0,1)],r(2,1),boundary,Tie::Last).unwrap().index,Some(1));
        }
    }
    #[test]
    fn all_policies_against_ranked_integer_grid() {
        let mut count=0;
        for t in -50i64..=50 {for limit in 0..=15i64 {for boundary in [Boundary::Exclusive,Boundary::Inclusive] {for tie in [Tie::First,Tie::Last] {
            let values=[-17i64,0,19,47];let targets=values.map(|v|r(v,1));
            let want=values.iter().enumerate().filter(|(_,v)|if boundary==Boundary::Exclusive {(**v-t).abs()<limit}else{(**v-t).abs()<=limit})
                .min_by_key(|(idx,v)|((**v-t).abs(),if tie==Tie::First{*idx}else{usize::MAX-*idx})).map(|(idx,_)|idx);
            let got=select(r(t,1),&targets,r(limit,1),boundary,tie).unwrap();
            assert_eq!(got.index,want);assert_eq!(got.time,want.map(|i|targets[i]).unwrap_or(r(t,1)));count+=1;
        }}}}assert_eq!(count,6464);
    }
    #[test]
    fn all_policies_against_common_denominator_oracle() {
        let targets=[r(-7,3),r(2,5),r(7,2),r(-7,3)];
        let values=[-490i64,84,735,-490]; // Exact values on an independent 1/210 grid.
        let mut count=0;
        for t in -40i64..=40 {for k in 0..=20i64 {for boundary in [Boundary::Exclusive,Boundary::Inclusive] {for tie in [Tie::First,Tie::Last] {
            let at=t*30;let limit=k*30;
            let want=values.iter().enumerate().filter(|(_,v)|if boundary==Boundary::Exclusive {(**v-at).abs()<limit}else{(**v-at).abs()<=limit})
                .min_by_key(|(idx,v)|((**v-at).abs(),if tie==Tie::First{*idx}else{usize::MAX-*idx})).map(|(idx,_)|idx);
            let got=select(r(t,7),&targets,r(k,7),boundary,tie).unwrap();assert_eq!(got.index,want);assert_eq!(got.time,want.map(|i|targets[i]).unwrap_or(r(t,7)));count+=1;
        }}}}assert_eq!(count,6804);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShiftSelection {
    pub shift: Rational,
    pub edge_index: usize,
    pub target_index: usize,
}
#[derive(Debug, PartialEq, Eq)]
pub enum ShiftError {
    NegativeThreshold,
    TooManyItems,
    UnrepresentableShift,
}
/// Exact group snap, ordered edge-major then target-major for tie handling.
/// <=256 moving edges and <=8194 targets. No allocation or project mutation.
/// None means no eligible pair; Some with zero shift is still a real match.
/// A winning difference not representable as i64 Rational is refused, never
/// rounded or silently replaced by a different target. Policies are mandatory.
/// O(edges*targets*logM) time and constant extra memory, not a GUI operation.
pub fn select_shift(
    edges: &[Rational],
    targets: &[Rational],
    threshold: Rational,
    boundary: Boundary,
    tie: Tie,
) -> Result<Option<ShiftSelection>, ShiftError> {
    if threshold.is_negative() {
        return Err(ShiftError::NegativeThreshold);
    }
    if edges.len() > 256 || targets.len() > 8194 {
        return Err(ShiftError::TooManyItems);
    }
    let limit = (
        threshold.numerator() as u128,
        threshold.denominator() as u128,
    );
    let mut best = None;
    let mut best_distance = limit;
    for (edge_index, &edge) in edges.iter().enumerate() {
        for (target_index, &target) in targets.iter().enumerate() {
            let d = distance(edge, target);
            let eligibility = ratio_cmp(d.0, d.1, limit.0, limit.1);
            if eligibility == Ordering::Greater
                || (eligibility == Ordering::Equal && boundary == Boundary::Exclusive)
            {
                continue;
            }
            let nearest = ratio_cmp(d.0, d.1, best_distance.0, best_distance.1);
            if best.is_none()
                || nearest == Ordering::Less
                || (nearest == Ordering::Equal && tie == Tie::Last)
            {
                best = Some((edge_index, target_index));
                best_distance = d;
            }
        }
    }
    let Some((edge_index, target_index)) = best else {
        return Ok(None);
    };
    let e = edges[edge_index];
    let t = targets[target_index];
    let n = i128::from(t.numerator()) * i128::from(e.denominator())
        - i128::from(e.numerator()) * i128::from(t.denominator());
    let d = i128::from(t.denominator()) * i128::from(e.denominator());
    let shift = Rational::checked_new(n, d).ok_or(ShiftError::UnrepresentableShift)?;
    Ok(Some(ShiftSelection {
        shift,
        edge_index,
        target_index,
    }))
}
#[cfg(test)]
mod group_tests {
    use super::*;
    fn r(n: i64, d: i64) -> Rational {
        Rational::new(n, d)
    }
    #[test]
    fn policies_order_and_zero_identity() {
        for boundary in [Boundary::Exclusive, Boundary::Inclusive] {
            for tie in [Tie::First, Tie::Last] {
                let s = select_shift(
                    &[r(1, 1), r(3, 1)],
                    &[r(0, 1), r(2, 1), r(4, 1)],
                    r(2, 1),
                    boundary,
                    tie,
                )
                .unwrap()
                .unwrap();
                assert_eq!(
                    (s.edge_index, s.target_index, s.shift),
                    if tie == Tie::First {
                        (0, 0, r(-1, 1))
                    } else {
                        (1, 2, r(1, 1))
                    }
                );
            }
        }
        assert_eq!(
            select_shift(
                &[r(1, 1)],
                &[r(0, 1)],
                r(1, 1),
                Boundary::Exclusive,
                Tie::First
            ),
            Ok(None)
        );
        let s = select_shift(
            &[r(1, 1)],
            &[r(1, 1)],
            r(0, 1),
            Boundary::Inclusive,
            Tie::First,
        )
        .unwrap()
        .unwrap();
        assert_eq!(s.shift, Rational::ZERO);
    }
    #[test]
    fn typed_errors_and_absent_pairs() {
        assert_eq!(
            select_shift(&[], &[], r(-1, 1), Boundary::Inclusive, Tie::First),
            Err(ShiftError::NegativeThreshold)
        );
        assert_eq!(
            select_shift(
                &vec![r(0, 1); 257],
                &[],
                r(1, 1),
                Boundary::Inclusive,
                Tie::First
            ),
            Err(ShiftError::TooManyItems)
        );
        assert_eq!(
            select_shift(
                &[],
                &vec![r(0, 1); 8195],
                r(1, 1),
                Boundary::Inclusive,
                Tie::First
            ),
            Err(ShiftError::TooManyItems)
        );
        assert_eq!(
            select_shift(&[], &[r(1, 1)], r(1, 1), Boundary::Inclusive, Tie::First),
            Ok(None)
        );
    }
    #[test]
    fn exact_end_shift_fraction_and_unrepresentable_winner() {
        let s = select_shift(
            &[r(1, 3), r(2, 3)],
            &[r(3, 4)],
            r(1, 6),
            Boundary::Exclusive,
            Tie::First,
        )
        .unwrap()
        .unwrap();
        assert_eq!((s.edge_index, s.shift), (1, r(1, 12)));
        let a = r(1, i64::MAX);
        let b = r(1, i64::MAX - 1);
        assert_eq!(
            select_shift(&[a], &[b], r(1, 1), Boundary::Inclusive, Tie::First),
            Err(ShiftError::UnrepresentableShift)
        );
        assert_eq!(
            select_shift(
                &[r(i64::MIN, 1)],
                &[r(i64::MAX, 1)],
                r(i64::MAX, 1),
                Boundary::Inclusive,
                Tie::First
            ),
            Ok(None)
        );
    }
    #[test]
    fn maximum_pair_counts_remain_bounded() {
        let s = select_shift(
            &vec![r(1, 1); 256],
            &vec![r(1, 1); 8194],
            r(1, 1),
            Boundary::Inclusive,
            Tie::Last,
        )
        .unwrap()
        .unwrap();
        assert_eq!((s.edge_index, s.target_index), (255, 8193));
    }
}
