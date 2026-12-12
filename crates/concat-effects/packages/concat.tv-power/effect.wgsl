fn transition(uv: vec2<f32>, progress: f32) -> vec4<f32> {
    let p = progress;
    if (p < 0.5) {
        let k = smoothstep(0.0, 1.0, p * 2.0);
        let h = max(1.0 - k, 0.004);
        let y = (uv.y - 0.5) / h + 0.5;
        if (y < 0.0 || y > 1.0) { return vec4<f32>(0.0, 0.0, 0.0, 1.0); }
        let glow = 1.0 + 3.0 * k * k;
        return from_at(vec2<f32>(uv.x, y)) * vec4<f32>(glow, glow, glow, 1.0);
    }
    let k = smoothstep(0.0, 1.0, (p - 0.5) * 2.0);
    let h = max(k, 0.004);
    let y = (uv.y - 0.5) / h + 0.5;
    if (y < 0.0 || y > 1.0) { return vec4<f32>(0.0, 0.0, 0.0, 1.0); }
    let glow = 1.0 + 3.0 * (1.0 - k) * (1.0 - k);
    return to_at(vec2<f32>(uv.x, y)) * vec4<f32>(glow, glow, glow, 1.0);
}
