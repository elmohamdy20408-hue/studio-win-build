struct Params { depth: f32, angle: f32 }

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let a = radians(params.angle);
    let d = vec2<f32>(cos(a), sin(a)) * texel() * 1.5;
    let c = sample(uv);
    let hi = luma(sample(uv + d).rgb);
    let lo = luma(sample(uv - d).rgb);
    let relief = 0.5 + (hi - lo) * params.depth * 0.04;
    return vec4<f32>(vec3<f32>(relief), c.a);
}
