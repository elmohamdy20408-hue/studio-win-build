struct Params { amount: f32, width: f32 }

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let t = texel() * params.width;
    let c = sample(uv);
    let gx = luma(sample(uv + vec2<f32>(t.x, 0.0)).rgb) - luma(sample(uv - vec2<f32>(t.x, 0.0)).rgb);
    let gy = luma(sample(uv + vec2<f32>(0.0, t.y)).rgb) - luma(sample(uv - vec2<f32>(0.0, t.y)).rgb);
    let e = clamp(length(vec2<f32>(gx, gy)) * 4.0, 0.0, 1.0) * params.amount * 0.01;
    return vec4<f32>(c.rgb + c.rgb * e * 2.0 + vec3<f32>(e * 0.2), c.a);
}
