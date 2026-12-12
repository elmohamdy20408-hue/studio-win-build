struct Params { bloom: f32 }

fn transition(uv: vec2<f32>, progress: f32) -> vec4<f32> {
    let a = from_at(uv);
    let b = to_at(uv);
    let k = 1.0 - abs(progress * 2.0 - 1.0);
    let lift = params.bloom * 0.01 * k * k;
    let base = mix(a, b, progress);
    return vec4<f32>(base.rgb + (a.rgb * (1.0 - progress) + b.rgb * progress) * lift, base.a);
}
