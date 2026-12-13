// Rows lag behind one another, the way a cheap sensor reads a fast pan.
fn effect(uv: vec2<f32>) -> vec4<f32> {
    let lag = (uv.y - 0.5) * 0.035;
    let c = sample(uv + vec2<f32>(lag, 0.0));
    let t = texel();
    let smear = sample(uv + vec2<f32>(lag * 2.0, 0.0)).rgb;
    return vec4<f32>(clamp(mix(c.rgb, smear, 0.35), vec3<f32>(0.0), vec3<f32>(1.0)), c.a);
}
