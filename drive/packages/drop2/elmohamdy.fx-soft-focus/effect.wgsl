// A wide soft glow laid over the picture while the detail underneath stays sharp.
fn effect(uv: vec2<f32>) -> vec4<f32> {
    let c = sample(uv);
    var soft = vec3<f32>(0.0);
    let t = texel() * 3.0;
    for (var y: i32 = -2; y <= 2; y++) {
        for (var x: i32 = -2; x <= 2; x++) {
            soft += sample(uv + vec2<f32>(f32(x), f32(y)) * t).rgb;
        }
    }
    soft = soft / 25.0;
    let glow = screen(c.rgb, soft * 0.55);
    return vec4<f32>(clamp(mix(c.rgb, glow, 0.65), vec3<f32>(0.0), vec3<f32>(1.0)), c.a);
}
