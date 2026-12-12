//! Declared focal-box clearance, not saliency or aesthetic scoring.
//! Integer half-open pixel boxes. This module does not change a project.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect { pub left: i32, pub top: i32, pub right: i32, pub bottom: i32 }
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Clearance {
    pub protected: Rect,
    /// True when requested padding cannot fit within the frame.
    pub edge_clipped: bool,
    /// Input-order indices whose boxes share positive area with protected.
    pub conflicts: Vec<usize>,
}
fn valid(r: Rect, w: i32, h: i32) -> bool {
    0 <= r.left && r.left < r.right && r.right <= w &&
    0 <= r.top && r.top < r.bottom && r.bottom <= h
}
/// Preflight before expanding or allocating. At most256otherboxes, frame and
/// padding at most16384pixels. Returns indices, never automatic edits.
/// Edge-only contact is allowed; a border pixel overlap is not.
pub fn inspect(w: i32, h: i32, focal: Rect, others: &[Rect], padding: i32)
    -> Result<Clearance, &'static str>
{
    if !(1..=16384).contains(&w) || !(1..=16384).contains(&h)
        || !(0..=16384).contains(&padding) || others.len()>256 {
        return Err("frame, padding or count outside declared bounds");
    }
    if !valid(focal,w,h) || others.iter().any(|r| !valid(*r,w,h)) {
        return Err("all boxes must be nonempty and inside the frame");
    }
    // Preflight bounds guarantee these integer operations cannot overflow.
    let expanded=Rect{left:focal.left-padding,top:focal.top-padding,
        right:focal.right+padding,bottom:focal.bottom+padding};
    let protected=Rect{left:expanded.left.max(0),top:expanded.top.max(0),
        right:expanded.right.min(w),bottom:expanded.bottom.min(h)};
    let mut conflicts=Vec::new();
    for (index,r) in others.iter().enumerate() {
        if r.left<protected.right && protected.left<r.right &&
            r.top<protected.bottom && protected.top<r.bottom { conflicts.push(index); }
    }
    Ok(Clearance{protected,edge_clipped:protected!=expanded,conflicts})
}
#[cfg(test)]
mod tests {
    use super::*;
    fn r(l:i32,t:i32,rr:i32,b:i32)->Rect {Rect{left:l,top:t,right:rr,bottom:b}}
    #[test] fn exact_edges_padding_duplicates() {
        let f=r(4,4,8,8);
        assert_eq!(inspect(16,16,f,&[r(8,4,10,8),r(7,4,10,8)],0).unwrap().conflicts,vec![1]);
        let got=inspect(16,16,f,&[r(9,3,12,5),r(10,3,12,5),r(9,3,12,5)],2).unwrap();
        assert_eq!(got.protected,r(2,2,10,10));assert_eq!(got.conflicts,vec![0,2]);assert!(!got.edge_clipped);
        assert!(inspect(16,16,r(0,0,1,1),&[],1).unwrap().edge_clipped);
        assert!(!inspect(16,16,r(0,0,1,1),&[],0).unwrap().edge_clipped);
    }
    #[test] fn all_preflight_invalids() {
        let f=r(1,1,2,2);
        for (w,h,p) in [(0,16,0),(16,0,0),(16385,16,0),(16,16385,0),(16,16,-1),(16,16,16385),(i32::MAX,16,0)] {
            assert!(inspect(w,h,f,&[],p).is_err());
        }
        for bad in [r(-1,0,2,2),r(0,-1,2,2),r(2,1,1,2),r(1,2,2,1),r(1,1,1,2),r(0,0,17,2),r(0,0,2,17),r(i32::MIN,0,i32::MAX,1)] {
            assert!(inspect(16,16,bad,&[],0).is_err());
            assert!(inspect(16,16,f,&[f,bad],0).is_err());
        }
        assert!(inspect(16,16,f,&[f;257],0).is_err());
    }
    #[test] fn maximum_bounds_allocation_and_edges() {
        let f=r(0,0,16384,16384);let got=inspect(16384,16384,f,&[f;256],16384).unwrap();
        assert_eq!(got.protected,f);assert!(got.edge_clipped);assert_eq!(got.conflicts,(0..256).collect::<Vec<_>>());
    }
    #[test] fn seeded_layouts_against_independent_pixel_sets() {
        use std::collections::BTreeSet;
        let mut state=371u64;
        let mut next=|n:i32| {state=state.wrapping_mul(6364136223846793005).wrapping_add(1);((state>>32)%n as u64) as i32};
        for _ in 0..256 {
            let l=next(16);let t=next(16);let f=r(l,t,l+1+next(16-l),t+1+next(16-t));let pad=next(17);
            let mut boxes=Vec::new();
            for _ in 0..16 {let l=next(16);let t=next(16);boxes.push(r(l,t,l+1+next(16-l),t+1+next(16-t)));}
            let got=inspect(16,16,f,&boxes,pad).unwrap();
            let mut protected=BTreeSet::new();
            for y in 0..16 {for x in 0..16 {if (f.left-pad..f.right+pad).contains(&x)&&(f.top-pad..f.bottom+pad).contains(&y){protected.insert((x,y));}}}
            let actual_region:BTreeSet<_>=(got.protected.top..got.protected.bottom)
                .flat_map(|y|(got.protected.left..got.protected.right).map(move|x|(x,y))).collect();
            assert_eq!(actual_region,protected);
            // Derive edge loss by enumerating the un-clipped expanded pixel set.
            let outside=(f.top-pad..f.bottom+pad).any(|y|
                (f.left-pad..f.right+pad).any(|x| !(0..16).contains(&x)||!(0..16).contains(&y)));
            assert_eq!(got.edge_clipped,outside);
            let want:Vec<usize>=boxes.iter().enumerate().filter_map(|(i,b)| {
                let points:BTreeSet<_>=(b.top..b.bottom).flat_map(|y|(b.left..b.right).map(move|x|(x,y))).collect();
                if points.intersection(&protected).next().is_some(){Some(i)}else{None}
            }).collect();
            assert_eq!(got.conflicts,want);
        }
    }
}
