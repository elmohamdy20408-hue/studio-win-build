// Flat colour bands with the edges inked in black, page-ready.
fn effect(uv: vec2<f32>) -> vec4<f32> {
    let c = sample(uv);
    let bands = floor(clamp(c.rgb, vec3<f32>(0.0), vec3<f32>(1.0)) * 5.0) / 5.0;
    let t = texel();
    let l = luma(c.rgb);
    let dx = abs(luma(sample(uv + vec2<f32>(t.x * 2.0, 0.0)).rgb) - l);
    let dy = abs(luma(sample(uv + vec2<f32>(0.0, t.y * 2.0)).rgb) - l);
    let ink = smoothstep(0.06, 0.18, dx + dy);
    return vec4<f32>(clamp(bands * (1.0 - ink), vec3<f32>(0.0), vec3<f32>(1.0)), c.a);
}
