struct Params { hold: f32 }

fn transition(uv: vec2<f32>, progress: f32) -> vec4<f32> {
    let h = clamp(params.hold * 0.01, 0.0, 0.9) * 0.5;
    let out_k = smoothstep(0.0, 0.5 - h, progress);
    let in_k = 1.0 - smoothstep(0.5 + h, 1.0, progress);
    let white = vec4<f32>(1.0, 1.0, 1.0, 1.0);
    if (progress < 0.5) {
        return mix(from_at(uv), white, out_k);
    }
    return mix(to_at(uv), white, in_k);
}
