struct Params { direction: f32 }

fn transition(uv: vec2<f32>, progress: f32) -> vec4<f32> {
    let p = smoothstep(0.0, 1.0, progress);
    let horizontal = params.direction < 0.5;
    let c = select(uv.y, uv.x, horizontal);
    let moved = select(0.5, 0.5, true);
    let half_shift = p * 0.5;
    var src = c;
    if (c < moved) { src = c + half_shift; } else { src = c - half_shift; }
    let inside_from = (c < moved && src < moved) || (c >= moved && src >= moved);
    if (inside_from) {
        let q = select(vec2<f32>(uv.x, src), vec2<f32>(src, uv.y), horizontal);
        return from_at(q);
    }
    return to_at(uv);
}
