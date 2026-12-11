// The frame drawn as a blueprint: dark ground, pale edges in blue.
fn effect(uv: vec2<f32>) -> vec4<f32> {
    let c = sample(uv);
    let t = texel();
    let l = luma(c.rgb);
    let dx = abs(luma(sample(uv + vec2<f32>(t.x * 2.0, 0.0)).rgb) - l);
    let dy = abs(luma(sample(uv + vec2<f32>(0.0, t.y * 2.0)).rgb) - l);
    let edge = smoothstep(0.02, 0.14, dx + dy);
    let ground = vec3<f32>(0.06, 0.12, 0.30);
    let line = vec3<f32>(0.55, 0.80, 1.0);
    return vec4<f32>(mix(ground, line, edge), c.a);
}
