// SPDX-License-Identifier: MIT
// Copyright (c) 2026 ArtCraft Team and the FilmCraft contributors
// Modified for Elmohamdy Studio: Rust apply_look and sRGB transfer functions
// translated to WGSL; parameter/alpha/neutral adapter added. See PROVENANCE.json.
struct Params { look_index: f32, amount: f32 }
fn fc_encode(v: f32) -> f32 {
    if (v <= 0.0031308) { return v * 12.92; }
    return 1.055 * pow(v, 1.0 / 2.4) - 0.055;
}
fn fc_decode(v: f32) -> f32 {
    if (v <= 0.04045) { return v / 12.92; }
    return pow((v + 0.055) / 1.055, 2.4);
}
fn fc_scurve(v: vec3<f32>, k: f32) -> vec3<f32> {
    let x = clamp(v, vec3<f32>(0.0), vec3<f32>(1.0));
    return x + (x*x*(vec3<f32>(3.0)-2.0*x)-x)*k;
}
fn fc_look(index: i32, c: vec3<f32>) -> vec3<f32> {
    let l = dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
    if (index == 1) {
        let v = c + vec3<f32>(0.0,0.08,0.1)*(1.0-l) + vec3<f32>(0.1,0.04,-0.06)*l;
        return fc_scurve(v,0.35);
    }
    if (index == 2) {
        let v = c*vec3<f32>(1.06,1.0,0.9)+vec3<f32>(0.02,0.01,0.0);
        return mix(v,vec3<f32>(l),0.15)*0.94+vec3<f32>(0.04);
    }
    if (index == 3) { return fc_scurve(c*vec3<f32>(0.9,0.98,1.1)+vec3<f32>(0.0,0.0,0.02),0.2); }
    if (index == 4) { return fc_scurve(mix(c,vec3<f32>(l),0.55),0.6); }
    if (index == 5) { return vec3<f32>(0.08)+mix(c,vec3<f32>(l),0.25)*0.84; }
    if (index == 6) { return fc_scurve(vec3<f32>(l),0.3); }
    if (index == 7) { return fc_scurve(c*vec3<f32>(1.1,1.02,0.82)+vec3<f32>(0.03,0.01,0.0),0.15); }
    if (index == 8) { return c*vec3<f32>(0.75,0.85,1.15)*0.8; }
    return c;
}
fn effect(uv: vec2<f32>) -> vec4<f32> {
    let original = sample(uv);
    let k = clamp(params.amount / 100.0,0.0,1.0);
    let index = i32(round(params.look_index));
    if (k <= 0.0 || index == 0) { return original; }
    let v = max(original.rgb,vec3<f32>(0.0));
    let encoded = vec3<f32>(fc_encode(v.r),fc_encode(v.g),fc_encode(v.b));
    let treated = clamp(mix(encoded,fc_look(index,encoded),k),vec3<f32>(0.0),vec3<f32>(1.0));
    return vec4<f32>(fc_decode(treated.r),fc_decode(treated.g),fc_decode(treated.b),original.a);
}
