struct Params { blocks: f32 }

fn transition(uv: vec2<f32>, progress: f32) -> vec4<f32> {
    let k = 1.0 - abs(progress * 2.0 - 1.0);
    let n = mix(frame.size.x, max(params.blocks, 2.0), smoothstep(0.0, 1.0, k));
    let cells = vec2<f32>(n, n * frame.size.y / frame.size.x);
    let q = (floor(uv * cells) + vec2<f32>(0.5)) / cells;
    let p = select(uv, q, k > 0.01);
    return mix(from_at(p), to_at(p), smoothstep(0.35, 0.65, progress));
}
