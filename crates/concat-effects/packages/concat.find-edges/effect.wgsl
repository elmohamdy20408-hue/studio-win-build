struct Params { strength: f32, invert: f32 }

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let t = texel();
    let c = sample(uv);
    let gx = luma(sample(uv + vec2<f32>(t.x, 0.0)).rgb) - luma(sample(uv - vec2<f32>(t.x, 0.0)).rgb);
    let gy = luma(sample(uv + vec2<f32>(0.0, t.y)).rgb) - luma(sample(uv - vec2<f32>(0.0, t.y)).rgb);
    let e = clamp(length(vec2<f32>(gx, gy)) * params.strength * 0.1, 0.0, 1.0);
    let v = select(1.0 - e, e, params.invert > 0.5);
    return vec4<f32>(vec3<f32>(v), c.a);
}
