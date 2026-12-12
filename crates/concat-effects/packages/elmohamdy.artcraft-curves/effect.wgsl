// SPDX-License-Identifier: MIT
// Copyright (c) 2026 ArtCraft Team and the FilmCraft contributors
// Port of lumetri_advanced HSL/LUT sampling plus color RGB/HSL and sRGB formulas.
// Separate SDR adapter, not HDR/full Color Grading parity.
struct Params {
    tone: array<vec4<f32>,256>,
    hue_vs_hue: array<vec4<f32>,256>,
    hue_vs_sat: array<vec4<f32>,256>,
    amount:f32,
}
fn fc_read(t:array<vec4<f32>,256>,i:u32)->f32 { var data=t; return data[i/4u][i%4u]; }
fn fc_lut(t:array<vec4<f32>,256>,x:f32)->f32 {
    let p=clamp(x,0.0,1.0)*1023.0;let i=u32(p);let j=min(i+1u,1023u);
    return mix(fc_read(t,i),fc_read(t,j),p-f32(i));
}
fn fc_encode(v:f32)->f32 {if(v<=0.0031308){return v*12.92;}return 1.055*pow(v,1.0/2.4)-0.055;}
fn fc_decode(v:f32)->f32 {if(v<=0.04045){return v/12.92;}return pow((v+0.055)/1.055,2.4);}
fn fc_hsl(c:vec3<f32>)->vec3<f32> {
    let mx=max(c.r,max(c.g,c.b));let mn=min(c.r,min(c.g,c.b));let l=(mx+mn)*0.5;let d=mx-mn;
    if(abs(d)<1e-7){return vec3<f32>(0.0,0.0,l);}
    var s=d/(mx+mn);if(l>0.5){s=d/(2.0-mx-mn);}
    var h=(c.r-c.g)/d+4.0;
    if(mx==c.r){h=(c.g-c.b)/d;if(c.g<c.b){h+=6.0;}}
    else if(mx==c.g){h=(c.b-c.r)/d+2.0;}
    return vec3<f32>(h/6.0,s,l);
}
fn fc_hue(p:f32,q:f32,t0:f32)->f32 {
    let t=fract(t0);if(t<1.0/6.0){return p+(q-p)*6.0*t;}if(t<0.5){return q;}
    if(t<2.0/3.0){return p+(q-p)*(2.0/3.0-t)*6.0;}return p;
}
fn fc_rgb(h:vec3<f32>)->vec3<f32> {
    if(h.y<=0.0){return vec3<f32>(h.z);}
    var q=h.z+h.y-h.z*h.y;if(h.z<0.5){q=h.z*(1.0+h.y);}let p=2.0*h.z-q;
    return vec3<f32>(fc_hue(p,q,h.x+1.0/3.0),fc_hue(p,q,h.x),fc_hue(p,q,h.x-1.0/3.0));
}
fn effect(uv:vec2<f32>)->vec4<f32> {
    let original=sample(uv);let k=clamp(params.amount/100.0,0.0,1.0);
    if(k<=0.0){return original;}
    // Explicit SDR port: clamp display signal; HDR parity is not claimed.
    let e=clamp(vec3<f32>(fc_encode(max(original.r,0.0)),fc_encode(max(original.g,0.0)),fc_encode(max(original.b,0.0))),vec3<f32>(0.0),vec3<f32>(1.0));
    let t=clamp(vec3<f32>(fc_lut(params.tone,e.r),fc_lut(params.tone,e.g),fc_lut(params.tone,e.b)),vec3<f32>(0.0),vec3<f32>(1.0));
    var h=fc_hsl(t);let h0=h.x;
    h.x=fract(h.x+fc_lut(params.hue_vs_hue,h0)-0.5);
    h.y=clamp(h.y*2.0*fc_lut(params.hue_vs_sat,h0),0.0,1.0);
    let v=mix(e,fc_rgb(h),k);
    return vec4<f32>(fc_decode(v.r),fc_decode(v.g),fc_decode(v.b),original.a);
}
