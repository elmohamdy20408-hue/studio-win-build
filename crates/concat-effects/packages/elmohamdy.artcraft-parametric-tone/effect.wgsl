// SPDX-License-Identifier: MIT
// Copyright (c) 2026 ArtCraft Team and the LightCraft contributors
// Elmohamdy Studio adapter: CPU ParametricCurve table, per-component display mapping.
struct Params {
    shadows:f32,darks:f32,lights:f32,highlights:f32,
    split_shadows:f32,split_mid:f32,split_highlights:f32,
    tone_lut:array<vec4<f32>,256>,
}
fn lc_read(i:u32)->f32{return params.tone_lut[i/4u][i%4u];}
fn lc_tone(x:f32)->f32 {
    let bounded=clamp(x,0.0,1.0);let p=bounded*1023.0;let i=u32(p);let j=min(i+1u,1023u);
    // Preserve Studio's out-of-range signal by linear extension. This is
    // an adapter policy, NOT a claimed LightCraft HDR pipeline match.
    return mix(lc_read(i),lc_read(j),p-f32(i))+(x-bounded);
}
fn effect(uv:vec2<f32>)->vec4<f32> {
    let c=sample(uv);
    // Guaranteed exact neutral bypass, including highlights and alpha.
    if(params.shadows==0.0&&params.darks==0.0&&params.lights==0.0&&params.highlights==0.0){return c;}
    return vec4<f32>(lc_tone(c.r),lc_tone(c.g),lc_tone(c.b),c.a);
}
