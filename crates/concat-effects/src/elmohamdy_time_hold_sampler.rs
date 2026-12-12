//! Exact zero-origin time-hold sampling. Does not render or change duration.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rate { pub num:u32, pub den:u32 }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sample {
    pub tick:u128,
    /// Exact unreduced time in seconds.
    pub seconds_num:u128,
    pub seconds_den:u32,
    /// Source frame at or before the sampling tick, never nearest-frame rounding.
    pub source_frame:u32,
}
fn valid(r:Rate)->bool { (1..=1_000_000).contains(&r.num) && (1..=1_000_000).contains(&r.den) }
/// Positive rational rates, each component <=1000000; frame 0..=i32::MAX.
/// No phase, negative time, interpolation, motion or audio analysis.
pub fn sample(frame:i64, source:Rate, hold:Rate)->Result<Sample,&'static str> {
    if !(0..=i32::MAX as i64).contains(&frame) || !valid(source) || !valid(hold) {
        return Err("frame or positive rate outside declared bounds");
    }
    let tick=frame as u128 * source.den as u128 * hold.num as u128 /
        (source.num as u128 * hold.den as u128);
    let seconds_num=tick * hold.den as u128;
    let source_frame=seconds_num * source.num as u128 /
        (hold.num as u128 * source.den as u128);
    Ok(Sample{tick,seconds_num,seconds_den:hold.num,source_frame:source_frame as u32})
}
#[cfg(test)]
mod tests {
    use super::*;
    fn r(num:u32,den:u32)->Rate {Rate{num,den}}
    #[test] fn literal_integer_and_ntsc() {
        assert_eq!(sample(7,r(30,1),r(12,1)).unwrap(),Sample{tick:2,seconds_num:2,seconds_den:12,source_frame:5});
        assert_eq!(sample(30,r(30000,1001),r(24,1)).unwrap(),Sample{tick:24,seconds_num:24,seconds_den:24,source_frame:29});
        assert_eq!(sample(0,r(30,1),r(12,1)).unwrap().source_frame,0);
        assert_eq!(sample(7,r(30,1),r(60,1)).unwrap().source_frame,7);
    }
    #[test] fn invalid_preflight() {
        for f in [-1,i64::MIN,i64::MAX,i32::MAX as i64+1] {assert!(sample(f,r(1,1),r(1,1)).is_err());}
        for bad in [r(0,1),r(1,0),r(1_000_001,1),r(1,1_000_001),r(u32::MAX,u32::MAX)] {
            assert!(sample(0,bad,r(1,1)).is_err());assert!(sample(0,r(1,1),bad).is_err());
        }
    }
    #[test] fn maximum_bounds_and_equivalent_rates() {
        let m=i32::MAX as i64;
        for source in [r(1,1_000_000),r(1_000_000,1),r(1_000_000,1_000_000)] {
            for hold in [r(1,1_000_000),r(1_000_000,1),r(1_000_000,1_000_000)] {
                let s=sample(m,source,hold).unwrap();assert!(s.source_frame<=m as u32);
                let tnum=m as u128*source.den as u128;let tden=source.num as u128;
                assert!(s.seconds_num*tden<=tnum*s.seconds_den as u128);
                assert!((s.seconds_num+hold.den as u128)*tden>tnum*s.seconds_den as u128);
            }
        }
        for f in 0..100 {assert_eq!(sample(f,r(30,1),r(12,1)).unwrap(),sample(f,r(60,2),r(12,1)).unwrap());}
    }
    #[test] fn exhaustive_enumerated_tick_oracle() {
        let mut count=0;
        for sn in 1..=4 {for sd in 1..=3 {for hn in 1..=4 {for hd in 1..=3 {for frame in 0..=24 {
            // Enumerate every candidate tick by rational ordering, not floor division.
            let mut expected=0u128;
            for k in 0..=288u128 {if k*hd as u128*sn as u128<=frame as u128*sd as u128*hn as u128 {expected=k;} }
            let s=sample(frame,r(sn,sd),r(hn,hd)).unwrap();assert_eq!(s.tick,expected);
            assert_eq!((s.seconds_num,s.seconds_den),(expected*hd as u128,hn));
            // Enumerate source frame positions at/before the exact held time.
            let mut sf=0;
            for f in 0..=frame {if f as u128*sd as u128*hn as u128<=expected*hd as u128*sn as u128 {sf=f as u32;} }
            assert_eq!(s.source_frame,sf);count+=1;
        }}}}}
        assert_eq!(count,3600);
    }
}
