struct Params { amount: f32 }
fn effect(uv: vec2<f32>) -> vec4<f32> {
    let c = sample(uv);
    return vec4<f32>(mix(c.rgb, vec3<f32>(1.0) - c.rgb, clamp(params.amount / 100.0, 0.0, 1.0)), c.a);
}
