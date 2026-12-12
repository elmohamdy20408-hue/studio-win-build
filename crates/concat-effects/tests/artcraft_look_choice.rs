// SPDX-License-Identifier: AGPL-3.0-or-later
// Catalogue/schema test only. Does not exercise pixels or a native dropdown.
use concat_effects::catalogue::Catalogue;
use concat_effects::manifest::ParamType;
#[test]
fn artcraft_look_choice_keeps_legacy_numeric_wire_values() {
    let cat=Catalogue::builtin();
    let p=cat.packages().find(|p|p.id()=="elmohamdy.artcraft-looks").expect("compiled look package");
    let q=p.manifest.params.iter().find(|p|p.key=="look_index").unwrap();
    assert_eq!(q.kind,ParamType::Enum);
    assert_eq!(q.values,vec![0.,1.,2.,3.,4.,5.,6.,7.,8.]);
    assert_eq!(q.labels,vec!["None","Teal & Orange","Warm Film","Cool Blue","Bleach Bypass","Faded Matte","Monochrome","Golden Hour","Night"]);
    assert_eq!(q.default,1.0);assert!(!q.animate);
    let amount=p.manifest.params.iter().find(|p|p.key=="amount").unwrap();
    assert_eq!(amount.default,0.0);
    for v in 0..=8 {
        let values=std::collections::BTreeMap::from([("look_index".into(),v as f64)]);
        assert_eq!(p.pass(&values,None).unwrap().values.get("look_index"),Some(&(v as f64)));
    }
}
