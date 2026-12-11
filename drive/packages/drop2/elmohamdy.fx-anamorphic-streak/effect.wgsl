// A horizontal streak bleeds out of the brightest points, the way a wide lens flares.
fn effect(uv: vec2<f32>) -> vec4<f32> {
    let c = sample(uv);
    let l = luma(c.rgb);
    let hot = smoothstep(0.60, 0.95, l);
    var sum = vec3<f32>(0.0);
    let t = texel();
    for (var i: i32 = -6; i <= 6; i++) {
        let o = f32(i) * t.x * 6.0;
        sum += sample(uv + vec2<f32>(o, 0.0)).rgb * (1.0 - abs(f32(i)) / 7.0);
    }
    sum = sum / 7.0;
    let streak = sum * hot * vec3<f32>(0.55, 0.42, 0.85);
    return vec4<f32>(clamp(c.rgb + streak * 0.9, vec3<f32>(0.0), vec3<f32>(1.0)), c.a);
}
