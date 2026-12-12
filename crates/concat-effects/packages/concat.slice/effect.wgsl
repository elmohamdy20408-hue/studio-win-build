struct Params { slices: f32 }

fn transition(uv: vec2<f32>, progress: f32) -> vec4<f32> {
    let n = max(floor(params.slices), 2.0);
    let i = floor(uv.x * n);
    let delay = i / n * 0.5;
    let t = clamp((progress - delay) / 0.5, 0.0, 1.0);
    let s = smoothstep(0.0, 1.0, t);
    let dir = select(1.0, -1.0, (i - floor(i / 2.0) * 2.0) < 0.5);
    let y = uv.y + dir * s;
    if (y >= 0.0 && y <= 1.0) {
        return from_at(vec2<f32>(uv.x, y));
    }
    return to_at(uv);
}
