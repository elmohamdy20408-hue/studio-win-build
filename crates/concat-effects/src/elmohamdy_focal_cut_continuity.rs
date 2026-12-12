//! Explicit same-canvas focal-box comparison across a cut, not saliency or a
//! continuity certificate. Pixel rectangles are half-open; no project changes.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct Rect { pub left:i32,pub top:i32,pub right:i32,pub bottom:i32 }
/// Positive exact ratio after/before, unreduced. No division or rounding.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct Ratio { pub after:u32,pub before:u32 }
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct Difference {
    /// Twice the signed pixel-center displacement, after minus before.
    pub center_dx2:i32,
    pub center_dy2:i32,
    pub width:Ratio,
    pub height:Ratio,
}
fn valid(r:Rect,w:i32,h:i32)->bool {
    0<=r.left && r.left<r.right && r.right<=w &&
        0<=r.top && r.top<r.bottom && r.bottom<=h
}
/// Same canvas only, axes1..=16384. Reports facts without a default acceptable
/// threshold. Explicit boxes need not contain what a viewer actually attends to.
pub fn compare(w:i32,h:i32,before:Rect,after:Rect)->Result<Difference,&'static str> {
    if !(1..=16384).contains(&w)||!(1..=16384).contains(&h) {
        return Err("canvas outside declared bounds");
    }
    if !valid(before,w,h)||!valid(after,w,h) {return Err("nonempty in-frame boxes required");}
    Ok(Difference{
        center_dx2:(after.left+after.right)-(before.left+before.right),
        center_dy2:(after.top+after.bottom)-(before.top+before.bottom),
        width:Ratio{after:(after.right-after.left)as u32,before:(before.right-before.left)as u32},
        height:Ratio{after:(after.bottom-after.top)as u32,before:(before.bottom-before.top)as u32},
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    fn r(l:i32,t:i32,rr:i32,b:i32)->Rect {Rect{left:l,top:t,right:rr,bottom:b}}
    #[test]fn identity_and_literal_translation_scale(){
        let a=r(2,4,6,8);let same=compare(16,32,a,a).unwrap();
        assert_eq!((same.center_dx2,same.center_dy2),(0,0));
        assert_eq!(same.width,Ratio{after:4,before:4});
        let got=compare(16,32,a,r(7,5,15,7)).unwrap();
        assert_eq!((got.center_dx2,got.center_dy2),(14,0));
        assert_eq!(got.width,Ratio{after:8,before:4});assert_eq!(got.height,Ratio{after:2,before:4});
    }
    #[test]fn preflight_invalid_before_arithmetic(){
        let a=r(0,0,1,1);
        for(w,h)in[(0,16),(16,0),(16385,16),(16,16385),(i32::MAX,i32::MIN)]{assert!(compare(w,h,a,a).is_err());}
        for b in[r(-1,0,1,1),r(0,-1,1,1),r(1,0,0,1),r(0,1,1,0),r(0,0,0,1),r(0,0,17,1),r(0,0,1,17),r(i32::MIN,0,i32::MAX,1)]{
            assert!(compare(16,16,b,a).is_err());assert!(compare(16,16,a,b).is_err());
        }
    }
    #[test]fn maximum_canvas_halved_pixels_and_edges(){
        let d=compare(16384,16384,r(0,0,1,1),r(16383,16383,16384,16384)).unwrap();
        assert_eq!((d.center_dx2,d.center_dy2),(32766,32766));
        let d=compare(16384,16384,r(0,0,16384,16384),r(0,0,1,1)).unwrap();
        assert_eq!(d.width,Ratio{after:1,before:16384});assert_eq!(d.center_dx2,-16383);
    }
    #[test]fn all_small_pairs_against_pixel_center_average_oracle(){
        use std::collections::BTreeSet;
        let mut boxes=Vec::new();
        for l in 0..4{for rr in l+1..=4{for t in 0..4{for b in t+1..=4{boxes.push(r(l,t,rr,b));}}}}
        assert_eq!(boxes.len(),100);
        let pixels=|r:Rect|->Vec<(i64,i64)>{(r.top..r.bottom).flat_map(|y|(r.left..r.right).map(move|x|(2*x as i64+1,2*y as i64+1))).collect()};
        for &a in &boxes{for &b in &boxes{
            let ap=pixels(a);let bp=pixels(b);let an=ap.len()as i64;let bn=bp.len()as i64;
            let d=compare(4,4,a,b).unwrap();
            for(axis,actual)in[(0,d.center_dx2),(1,d.center_dy2)]{
                let sum=|p:&Vec<(i64,i64)>|p.iter().map(|v|if axis==0{v.0}else{v.1}).sum::<i64>();
                assert_eq!(actual as i64*an*bn,sum(&bp)*an-sum(&ap)*bn);
            }
            let ax:BTreeSet<_>=ap.iter().map(|v|v.0).collect();let bx:BTreeSet<_>=bp.iter().map(|v|v.0).collect();
            let ay:BTreeSet<_>=ap.iter().map(|v|v.1).collect();let by:BTreeSet<_>=bp.iter().map(|v|v.1).collect();
            assert_eq!(d.width,Ratio{after:bx.len()as u32,before:ax.len()as u32});
            assert_eq!(d.height,Ratio{after:by.len()as u32,before:ay.len()as u32});
        }}
    }
}
