struct Params { red: f32, green: f32, blue: f32 }

fn transition(uv: vec2<f32>, progress: f32) -> vec4<f32> {
    let c = vec4<f32>(params.red * 0.01, params.green * 0.01, params.blue * 0.01, 1.0);
    let k = 1.0 - abs(progress * 2.0 - 1.0);
    let k2 = smoothstep(0.0, 1.0, k);
    if (progress < 0.5) {
        return mix(from_at(uv), c, k2);
    }
    return mix(to_at(uv), c, k2);
}
