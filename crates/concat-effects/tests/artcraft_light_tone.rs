// SPDX-License-Identifier: AGPL-3.0-or-later
use concat_effects::{Catalogue,Package};
#[test] fn seven_controls_and_dedicated_uniform() {
    let c=Catalogue::builtin();let p=c.packages().find(|p|p.id()=="elmohamdy.artcraft-parametric-tone").unwrap();assert_eq!(p.manifest.params.len(),7);
    let pass=p.pass(&Default::default(),None).unwrap();assert_eq!(pass.params.len(),4128);
    let f=|i:usize|f32::from_le_bytes(pass.params[i..i+4].try_into().unwrap());assert_eq!(f(32),0.0);assert_eq!(f(32+4092),1.0);
    let old=c.packages().find(|p|p.id()=="concat.curves").unwrap();assert!(old.manifest.wgsl.as_ref().unwrap().light_parametric_lut.is_none());
}
#[test] fn bad_hidden_lut_shape_is_rejected() {
    let manifest=include_str!("../packages/elmohamdy.artcraft-parametric-tone/effect.toml");let shader=include_str!("../packages/elmohamdy.artcraft-parametric-tone/effect.wgsl");
    let bad=shader.replace("array<vec4<f32>,256>","array<vec4<f32>,8>");assert!(Package::from_sources(manifest,None,Some(&bad)).is_err());
}
