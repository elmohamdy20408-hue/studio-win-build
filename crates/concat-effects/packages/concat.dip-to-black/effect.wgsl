struct Params { hold: f32 }

fn transition(uv: vec2<f32>, progress: f32) -> vec4<f32> {
    let h = clamp(params.hold * 0.01, 0.0, 0.9) * 0.5;
    let out_k = 1.0 - smoothstep(0.0, 0.5 - h, progress);
    let in_k = smoothstep(0.5 + h, 1.0, progress);
    if (progress < 0.5) {
        return from_at(uv) * vec4<f32>(out_k, out_k, out_k, 1.0);
    }
    return to_at(uv) * vec4<f32>(in_k, in_k, in_k, 1.0);
}
