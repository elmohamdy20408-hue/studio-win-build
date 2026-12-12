fn transition(uv: vec2<f32>, progress: f32) -> vec4<f32> {
    let a = from_at(uv);
    let b = to_at(uv);
    let p = smoothstep(0.0, 1.0, progress);
    let g = mix(sqrt(max(a.rgb, vec3<f32>(0.0))), sqrt(max(b.rgb, vec3<f32>(0.0))), p);
    return vec4<f32>(g * g, mix(a.a, b.a, p));
}
