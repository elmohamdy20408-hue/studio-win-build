// SPDX-License-Identifier: AGPL-3.0-or-later
use concat_effects::Catalogue;
#[test] fn dedicated_lut_fields_are_packed_without_changing_old_curves() {
    let cat=Catalogue::builtin();
    let old=cat.packages().find(|p|p.id()=="concat.curves").unwrap();
    assert!(old.manifest.params.iter().all(|p|p.curve_lut.is_none()));
    let p=cat.packages().find(|p|p.id()=="elmohamdy.artcraft-curves").unwrap();
    let pass=p.pass(&Default::default(),None).unwrap();
    assert_eq!(pass.params.len(),12304);
    let f=|i:usize|f32::from_le_bytes(pass.params[i..i+4].try_into().unwrap());
    assert_eq!(f(0),0.0);assert_eq!(f(4092),1.0);
    assert_eq!(f(4096),0.5);assert_eq!(f(8192),0.5);assert_eq!(f(12288),0.0);
}
