fn transition(uv: vec2<f32>, progress: f32) -> vec4<f32> {
    let p = smoothstep(0.0, 1.0, progress);
    let x = abs(uv.x - 0.5);
    let edge = mix(0.0, 0.5, p);
    if (x < edge) {
        return to_at(vec2<f32>(0.5 + (uv.x - 0.5) / max(p, 0.001) * 0.5, uv.y));
    }
    return from_at(vec2<f32>(0.5 + (uv.x - 0.5) * 1.0, uv.y));
}
