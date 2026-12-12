struct Params { rate: f32 }

fn transition(uv: vec2<f32>, progress: f32) -> vec4<f32> {
    if (progress <= 0.0) { return from_at(uv); }
    if (progress >= 1.0) { return to_at(uv); }
    let k = 1.0 - abs(progress * 2.0 - 1.0);
    let phase = floor(progress * params.rate * 2.0);
    let flip = hash(vec2<f32>(phase, 3.0), 1.0) < 0.5;
    let near_end = progress > 0.8;
    let near_start = progress < 0.2;
    if (near_end) { return to_at(uv); }
    if (near_start) { return from_at(uv); }
    let dim = 0.75 + 0.25 * k;
    if (flip) { return to_at(uv) * vec4<f32>(dim, dim, dim, 1.0); }
    return from_at(uv) * vec4<f32>(dim, dim, dim, 1.0);
}
