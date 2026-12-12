struct Params { level: f32 }

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let c = sample(uv);
    let v = select(0.0, 1.0, luma(c.rgb) >= params.level * 0.01);
    return vec4<f32>(vec3<f32>(v), c.a);
}
