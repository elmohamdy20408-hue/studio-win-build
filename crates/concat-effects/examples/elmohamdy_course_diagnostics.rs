//! Read-only entry point for course-derived native geometry/sampling helpers.
use std::io::{self, Read, Write};
use serde::Deserialize;
use concat_effects::{elmohamdy_composition_clearance as clearance,
    elmohamdy_focal_cut_continuity as cut, elmohamdy_motion_overlap as overlap,
    elmohamdy_time_hold_sampler as hold, elmohamdy_linear_path_clearance as path};
use concat_core::{Rational,elmohamdy_exact_snap as snap};
const LIMIT:usize=65536;
#[derive(Deserialize)]
#[serde(rename_all="lowercase")]
enum Boundary { Exclusive, Inclusive }
#[derive(Deserialize)]
#[serde(rename_all="lowercase")]
enum Tie { First, Last }
#[derive(Deserialize)]
#[serde(tag="tool",rename_all="kebab-case",deny_unknown_fields)]
enum Request {
    #[serde(alias="جذب-مجموعة-دقيق")]
    ExactGroupSnap { edges:Vec<[i64;2]>, targets:Vec<[i64;2]>, threshold:[i64;2], boundary:Boundary, tie:Tie },
    #[serde(alias="جذب-دقيق")]
    ExactSnap { time:[i64;2], targets:Vec<[i64;2]>, threshold:[i64;2], boundary:Boundary, tie:Tie },
    #[serde(alias="فحص-موضع-التركيز")]
    FocalCut { canvas:[i32;2], before:[i32;4], after:[i32;4] },
    #[serde(alias="تداخل-الحركة")]
    MotionOverlap { first:[i64;2], second:[i64;2] },
    #[serde(alias="تثبيت-عينات-الزمن")]
    TimeHold { frame:i64, source_rate:[u32;2], hold_rate:[u32;2] },
    #[serde(alias="خلو-المساحة")]
    CompositionClearance { canvas:[i32;2], focal:[i32;4], obstacles:Vec<[i32;4]>, padding:i32 },
    #[serde(alias="خلو-مسار-خطي")]
    LinearPathClearance { canvas:[i32;2], from:[i32;4], to:[i32;4], obstacles:Vec<[i32;4]> },
}
fn run(input:&str)->Result<String,String> {
    if input.len()>LIMIT {return Err("request exceeds 64KiB".into());}
    let req:Request=toml::from_str(input).map_err(|_|"invalid TOML request or schema".to_string())?;
    let error=|s:&'static str|s.to_string();
    match req {
        Request::ExactGroupSnap{edges,targets,threshold,boundary,tie}=>{
            if edges.len()>256||targets.len()>256 {return Err("too many edges or targets".into());}
            let rational=|v:[i64;2]|Rational::checked_new(v[0]as i128,v[1]as i128)
                .ok_or_else(||"invalid or unrepresentable rational".to_string());
            let threshold=rational(threshold)?;
            let edges:Vec<_>=edges.into_iter().map(rational).collect::<Result<_,_>>()?;
            let targets:Vec<_>=targets.into_iter().map(rational).collect::<Result<_,_>>()?;
            let boundary=match boundary {Boundary::Exclusive=>snap::Boundary::Exclusive,Boundary::Inclusive=>snap::Boundary::Inclusive};
            let tie=match tie {Tie::First=>snap::Tie::First,Tie::Last=>snap::Tie::Last};
            let selected=snap::select_shift(&edges,&targets,threshold,boundary,tie).map_err(|e|match e {
                snap::ShiftError::NegativeThreshold=>"negative threshold".to_string(),
                snap::ShiftError::TooManyItems=>"too many edges or targets".to_string(),
                snap::ShiftError::UnrepresentableShift=>"winning shift is not representable".to_string(),
            })?;
            Ok(match selected {None=>"matched = false\n".into(),Some(s)=>format!("matched = true\nedge_index = {}\ntarget_index = {}\nshift_num = {}\nshift_den = {}\n",s.edge_index,s.target_index,s.shift.numerator(),s.shift.denominator())})
        }
        Request::ExactSnap{time,targets,threshold,boundary,tie}=>{
            if targets.len()>256 {return Err("too many targets".into());}
            let rational=|v:[i64;2]|Rational::checked_new(v[0]as i128,v[1]as i128)
                .ok_or_else(||"invalid or unrepresentable rational".to_string());
            let time=rational(time)?;let threshold=rational(threshold)?;
            let values:Vec<_>=targets.into_iter().map(rational).collect::<Result<_,_>>()?;
            let boundary=match boundary {Boundary::Exclusive=>snap::Boundary::Exclusive,Boundary::Inclusive=>snap::Boundary::Inclusive};
            let tie=match tie {Tie::First=>snap::Tie::First,Tie::Last=>snap::Tie::Last};
            let selected=snap::select(time,&values,threshold,boundary,tie).map_err(|_|"negative threshold".to_string())?;
            let index=selected.index.map(|i|i.to_string()).unwrap_or_else(||"none".to_string());
            Ok(format!("selected_index = {}\ntime_num = {}\ntime_den = {}\n",index,selected.time.numerator(),selected.time.denominator()))
        }
        Request::LinearPathClearance{canvas,from,to,obstacles}=>{
            if obstacles.len()>256 {return Err("too many obstacles".into());}
            let rect=|v:[i32;4]|path::Rect{left:v[0],top:v[1],right:v[2],bottom:v[3]};
            let boxes:Vec<_>=obstacles.into_iter().map(rect).collect();
            let conflicts=path::inspect(canvas[0],canvas[1],rect(from),rect(to),&boxes).map_err(error)?;
            Ok(format!("conflicts = {:?}\n",conflicts))
        }
        Request::FocalCut{canvas,before,after}=>{
            let rect=|v:[i32;4]|cut::Rect{left:v[0],top:v[1],right:v[2],bottom:v[3]};
            let d=cut::compare(canvas[0],canvas[1],rect(before),rect(after)).map_err(error)?;
            Ok(format!("center_dx2 = {}\ncenter_dy2 = {}\nwidth_ratio = [{}, {}]\nheight_ratio = [{}, {}]\n",d.center_dx2,d.center_dy2,d.width.after,d.width.before,d.height.after,d.height.before))
        }
        Request::MotionOverlap{first,second}=>{
            let interval=|v:[i64;2]|overlap::Interval{start:v[0],end:v[1]};
            let d=overlap::compare(interval(first),interval(second)).map_err(error)?;
            Ok(format!("shared_frames = {}\ngap_frames = {}\nmeets_at_boundary = {}\n",d.shared_frames,d.gap_frames,d.meets_at_boundary))
        }
        Request::TimeHold{frame,source_rate,hold_rate}=>{
            let rate=|v:[u32;2]|hold::Rate{num:v[0],den:v[1]};
            let d=hold::sample(frame,rate(source_rate),rate(hold_rate)).map_err(error)?;
            Ok(format!("tick = {}\nseconds_num = {}\nseconds_den = {}\nsource_frame = {}\n",d.tick,d.seconds_num,d.seconds_den,d.source_frame))
        }
        Request::CompositionClearance{canvas,focal,obstacles,padding}=>{
            if obstacles.len()>256 {return Err("too many obstacles".into());}
            let rect=|v:[i32;4]|clearance::Rect{left:v[0],top:v[1],right:v[2],bottom:v[3]};
            let boxes:Vec<_>=obstacles.into_iter().map(rect).collect();
            let d=clearance::inspect(canvas[0],canvas[1],rect(focal),&boxes,padding).map_err(error)?;
            Ok(format!("protected = [{}, {}, {}, {}]\nedge_clipped = {}\nconflicts = {:?}\n",d.protected.left,d.protected.top,d.protected.right,d.protected.bottom,d.edge_clipped,d.conflicts))
        }
    }
}
fn main()->Result<(),String> {
    let mut bytes=Vec::new();io::stdin().take((LIMIT+1)as u64).read_to_end(&mut bytes).map_err(|_|"stdin read failed".to_string())?;
    if bytes.len()>LIMIT {return Err("request exceeds 64KiB".into());}
    let text=std::str::from_utf8(&bytes).map_err(|_|"request must be UTF-8".to_string())?;
    io::stdout().write_all(run(text)?.as_bytes()).map_err(|_|"stdout write failed".to_string())
}
#[cfg(test)]mod tests {
    use super::*;
    #[test]fn focal_cut_dispatch(){assert_eq!(run("tool='focal-cut'\ncanvas=[16,32]\nbefore=[2,4,6,8]\nafter=[7,5,15,7]").unwrap(),"center_dx2 = 14\ncenter_dy2 = 0\nwidth_ratio = [8, 4]\nheight_ratio = [2, 4]\n");}
    #[test]fn overlap_dispatch(){assert_eq!(run("tool='motion-overlap'\nfirst=[2,5]\nsecond=[5,9]").unwrap(),"shared_frames = 0\ngap_frames = 0\nmeets_at_boundary = true\n");}
    #[test]fn hold_dispatch(){assert_eq!(run("tool='time-hold'\nframe=7\nsource_rate=[30,1]\nhold_rate=[12,1]").unwrap(),"tick = 2\nseconds_num = 2\nseconds_den = 12\nsource_frame = 5\n");}
    #[test]fn clearance_dispatch(){assert_eq!(run("tool='composition-clearance'\ncanvas=[16,16]\nfocal=[4,4,8,8]\nobstacles=[[8,4,10,8],[7,4,10,8]]\npadding=0").unwrap(),"protected = [4, 4, 8, 8]\nedge_clipped = false\nconflicts = [1]\n");}
    #[test]fn linear_path_and_count_dispatch(){
        let request="tool='linear-path-clearance'\ncanvas=[5,5]\nfrom=[0,0,1,1]\nto=[4,0,5,1]\nobstacles=[[2,0,3,1],[2,1,3,2]]";
        assert_eq!(run(request).unwrap(),"conflicts = [0]\n");
        let oversized=format!("tool='linear-path-clearance'\ncanvas=[5,5]\nfrom=[0,0,1,1]\nto=[4,0,5,1]\nobstacles=[{}]",vec!["[2,0,3,1]";257].join(","));
        assert!(run(&oversized).is_err());
    }
    #[test]fn exact_arabic_aliases(){
        for (english,arabic,fields) in [
            ("focal-cut","فحص-موضع-التركيز","canvas=[3,3]\nbefore=[0,0,1,1]\nafter=[1,1,2,2]"),
            ("motion-overlap","تداخل-الحركة","first=[1,2]\nsecond=[2,3]"),
            ("time-hold","تثبيت-عينات-الزمن","frame=7\nsource_rate=[30,1]\nhold_rate=[12,1]"),
            ("composition-clearance","خلو-المساحة","canvas=[3,3]\nfocal=[0,0,1,1]\nobstacles=[]\npadding=0"),
            ("linear-path-clearance","خلو-مسار-خطي","canvas=[3,3]\nfrom=[0,0,1,1]\nto=[2,2,3,3]\nobstacles=[[1,1,2,2]]"),
        ] {assert_eq!(run(&format!("tool='{english}'\n{fields}")).unwrap(),run(&format!("tool='{arabic}'\n{fields}")).unwrap());}
        assert!(run("tool='مسار'\ncanvas=[3,3]").is_err());
    }
    #[test]fn exact_snap_dispatch_policies_and_alias(){
        let base="time=[0,1]\ntargets=[[-1,1],[1,1]]\nthreshold=[1,1]";
        for (boundary,tie,index,num) in [("exclusive","first","none",0),("inclusive","first","0",-1),("inclusive","last","1",1)] {
            let fields=format!("{base}\nboundary='{boundary}'\ntie='{tie}'");
            let english=run(&format!("tool='exact-snap'\n{fields}")).unwrap();
            assert_eq!(english,format!("selected_index = {index}\ntime_num = {num}\ntime_den = 1\n"));
            assert_eq!(english,run(&format!("tool='جذب-دقيق'\n{fields}")).unwrap());
        }
        assert_eq!(run("tool='exact-snap'\ntime=[2,-4]\ntargets=[]\nthreshold=[0,1]\nboundary='inclusive'\ntie='first'").unwrap(),"selected_index = none\ntime_num = -1\ntime_den = 2\n");
        assert_eq!(run("tool='exact-snap'\ntime=[0,1]\ntargets=[[0,1]]\nthreshold=[0,1]\nboundary='inclusive'\ntie='first'").unwrap(),"selected_index = 0\ntime_num = 0\ntime_den = 1\n");
    }
    #[test]fn exact_snap_schema_and_rational_errors(){
        for fields in [
            "time=[0,0]\ntargets=[]\nthreshold=[1,1]\nboundary='inclusive'\ntie='first'",
            "time=[-9223372036854775808,-1]\ntargets=[]\nthreshold=[1,1]\nboundary='inclusive'\ntie='first'",
            "time=[0,1]\ntargets=[[1,0]]\nthreshold=[1,1]\nboundary='inclusive'\ntie='first'",
            "time=[0,1]\ntargets=[]\nthreshold=[-1,1]\nboundary='inclusive'\ntie='first'",
            "time=[0,1]\ntargets=[]\nthreshold=[1,1]\ntie='first'",
            "time=[0,1]\ntargets=[]\nthreshold=[1,1]\nboundary='auto'\ntie='first'",
            "time=[0,1]\ntargets=[]\nthreshold=[1,1]\nboundary='inclusive'\ntie='auto'",
        ] {assert!(run(&format!("tool='exact-snap'\n{fields}")).is_err());}
        let oversized=format!("tool='exact-snap'\ntime=[0,1]\ntargets=[{}]\nthreshold=[1,1]\nboundary='inclusive'\ntie='first'",vec!["[0,1]";257].join(","));
        assert!(run(&oversized).is_err());
    }
    #[test]fn group_snap_dispatch_alias_and_identity(){
        let base="edges=[[1,1],[3,1]]\ntargets=[[0,1],[2,1],[4,1]]\nthreshold=[2,1]";
        for (tie,edge,target,shift)in [("first",0,0,-1),("last",1,2,1)]{
            let fields=format!("{base}\nboundary='exclusive'\ntie='{tie}'");
            let result=run(&format!("tool='exact-group-snap'\n{fields}")).unwrap();
            assert_eq!(result,format!("matched = true\nedge_index = {edge}\ntarget_index = {target}\nshift_num = {shift}\nshift_den = 1\n"));
            assert_eq!(result,run(&format!("tool='جذب-مجموعة-دقيق'\n{fields}")).unwrap());
        }
        let base="tool='exact-group-snap'\nedges=[[0,1]]\ntargets=[[0,1]]\nthreshold=[0,1]\nboundary='inclusive'\ntie='first'";
        assert!(run(base).unwrap().starts_with("matched = true\n"));
        assert_eq!(run(&base.replace("inclusive","exclusive")).unwrap(),"matched = false\n");
    }
    #[test]fn group_snap_refusals(){
        let base="tool='exact-group-snap'\nedges=[[1,9223372036854775807]]\ntargets=[[1,9223372036854775806]]\nthreshold=[1,1]\nboundary='inclusive'\ntie='first'";
        assert_eq!(run(base).unwrap_err(),"winning shift is not representable");
        assert!(run(&base.replace("threshold=[1,1]","threshold=[-1,1]")).is_err());
        assert!(run(&base.replace("edges=[[1,9223372036854775807]]","edges=[[1,0]]")).is_err());
        assert!(run(&base.replace("edges=[[1,9223372036854775807]]",&format!("edges=[{}]",vec!["[0,1]";257].join(",")))).is_err());
        assert!(run(&base.replace("targets=[[1,9223372036854775806]]",&format!("targets=[{}]",vec!["[0,1]";257].join(",")))).is_err());
    }
    #[test]fn schema_and_domain_errors(){
        for text in ["", "tool='unknown'", "tool='motion-overlap'\nfirst=[1,2]", "tool='motion-overlap'\nfirst=[1,2]\nsecond=[2,3]\nextra=true", "tool='motion-overlap'\nfirst=[1,1]\nsecond=[2,3]", "tool='time-hold'\nframe=-1\nsource_rate=[30,1]\nhold_rate=[12,1]", "tool='time-hold'\nframe=1\nsource_rate=[0,1]\nhold_rate=[12,1]", "tool='focal-cut'\ncanvas=[1,1]\nbefore=[0,0,2,2]\nafter=[0,0,1,1]"] {assert!(run(text).is_err(),"{text}");}
        assert!(run(&" ".repeat(LIMIT+1)).is_err());
    }
            }
