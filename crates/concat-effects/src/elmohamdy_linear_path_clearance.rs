//! Positive-area clearance for one fixed-size box moving on a straight 2D path.
//! Not a camera, rotation, scale, easing, saliency or aesthetic diagnostic.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct Rect { pub left:i32,pub top:i32,pub right:i32,pub bottom:i32 }
#[derive(Clone,Copy)]
struct Fraction { n:i64,d:i64 }
fn less(a:Fraction,b:Fraction)->bool { a.n*b.d < b.n*a.d }
fn valid(r:Rect,w:i32,h:i32)->bool {
    0<=r.left && r.left<r.right && r.right<=w &&
        0<=r.top && r.top<r.bottom && r.bottom<=h
}
fn axis(a:i32,z:i32,b:i32,c:i32,delta:i32,lo:&mut Fraction,hi:&mut Fraction)->bool {
    if delta==0 {return a<c && b<z;}
    let (lower,upper)=if delta>0 {
        (Fraction{n:(b-z)as i64,d:delta as i64},Fraction{n:(c-a)as i64,d:delta as i64})
    } else {
        (Fraction{n:(a-c)as i64,d:-(delta as i64)},Fraction{n:(z-b)as i64,d:-(delta as i64)})
    };
    if less(*lo,lower) {*lo=lower;}
    if less(upper,*hi) {*hi=upper;}
    less(*lo,*hi)
}
/// All boxes nonempty/in-frame, axes 1..16384, up to256obstacles. Same-size
/// endpoints. Returns ordered conflict indices; duplicate obstacles stay distinct.
/// Positive-area overlap at any time in [0,1] counts, not edge-only contact.
pub fn inspect(w:i32,h:i32,from:Rect,to:Rect,obstacles:&[Rect])->Result<Vec<usize>,&'static str> {
    if !(1..=16384).contains(&w) || !(1..=16384).contains(&h) || obstacles.len()>256 {
        return Err("frame or obstacle count outside declared bounds");
    }
    if !valid(from,w,h)||!valid(to,w,h)||obstacles.iter().any(|r|!valid(*r,w,h)) {
        return Err("nonempty in-frame boxes required");
    }
    if from.right-from.left!=to.right-to.left || from.bottom-from.top!=to.bottom-to.top {
        return Err("fixed-size translation required");
    }
    let dx=to.left-from.left;let dy=to.top-from.top;
    let mut conflicts=Vec::new();
    for (index,b) in obstacles.iter().enumerate() {
        let mut lo=Fraction{n:0,d:1};let mut hi=Fraction{n:1,d:1};
        if axis(from.left,from.right,b.left,b.right,dx,&mut lo,&mut hi) &&
            axis(from.top,from.bottom,b.top,b.bottom,dy,&mut lo,&mut hi) {conflicts.push(index);}
    }
    Ok(conflicts)
}
#[cfg(test)]
mod tests {
    use super::*;
    fn r(l:i32,t:i32,rr:i32,b:i32)->Rect{Rect{left:l,top:t,right:rr,bottom:b}}
    #[test]fn interior_hits_touches_and_reverse(){
        let a=r(0,0,1,1);let b=r(4,0,5,1);let obstacles=[r(2,0,3,1),r(2,1,3,2),r(2,0,3,1)];
        assert_eq!(inspect(5,5,a,b,&obstacles).unwrap(),vec![0,2]);
        assert_eq!(inspect(5,5,b,a,&obstacles).unwrap(),vec![0,2]);
        assert!(inspect(3,3,a,r(2,2,3,3),&[r(0,2,1,3)]).unwrap().is_empty());
        assert_eq!(inspect(3,3,a,a,&[a,r(1,0,2,1)]).unwrap(),vec![0]);
        assert_eq!(inspect(3,3,a,r(2,2,3,3),&[r(1,1,2,2)]).unwrap(),vec![0]);
    }
    #[test]fn invalid_preflight(){
        let a=r(0,0,1,1);
        for (w,h) in [(0,3),(3,0),(16385,3),(3,16385),(i32::MIN,i32::MAX)]{assert!(inspect(w,h,a,a,&[]).is_err());}
        for bad in [r(-1,0,1,1),r(0,0,0,1),r(2,0,1,1),r(0,2,1,1),r(0,0,4,1),r(0,0,1,4),r(i32::MIN,0,i32::MAX,1)] {
            assert!(inspect(3,3,bad,a,&[]).is_err());assert!(inspect(3,3,a,bad,&[]).is_err());assert!(inspect(3,3,a,a,&[a,bad]).is_err());
        }
        assert!(inspect(3,3,a,r(0,0,2,1),&[]).is_err());assert!(inspect(3,3,a,a,&[a;257]).is_err());
    }
    #[test]fn maximum_canvas_count(){
        let a=r(0,0,1,1);let b=r(16383,16383,16384,16384);let c=r(8191,8191,8192,8192);
        assert_eq!(inspect(16384,16384,a,b,&[c;256]).unwrap(),(0..256).collect::<Vec<_>>());
    }
    #[test]fn exhaustive_small_paths_direct_rational_time_oracle(){
        let mut boxes=Vec::new();for l in 0..3{for rr in l+1..=3{for t in 0..3{for b in t+1..=3{boxes.push(r(l,t,rr,b));}}}}
        assert_eq!(boxes.len(),36);let mut count=0;
        for &a in &boxes {for &z in &boxes {
            if a.right-a.left!=z.right-z.left||a.bottom-a.top!=z.bottom-z.top{continue;}
            for &b in &boxes {
                let expected=(0..=24).any(|k|{
                    let l=a.left*24+(z.left-a.left)*k;let rr=a.right*24+(z.right-a.right)*k;
                    let t=a.top*24+(z.top-a.top)*k;let bottom=a.bottom*24+(z.bottom-a.bottom)*k;
                    l<b.right*24&&b.left*24<rr&&t<b.bottom*24&&b.top*24<bottom
                });
                assert_eq!(!inspect(3,3,a,z,&[b]).unwrap().is_empty(),expected,"{a:?} {z:?} {b:?}");count+=1;
            }
        }}assert_eq!(count,7056);
    }
}
