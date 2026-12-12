struct Params { amount: f32 }

fn transition(uv: vec2<f32>, progress: f32) -> vec4<f32> {
    let k = (1.0 - abs(progress * 2.0 - 1.0)) * params.amount * 0.01 * 0.25;
    let d = uv - vec2<f32>(0.5);
    var acc = vec4<f32>(0.0);
    for (var i = 0; i < 10; i = i + 1) {
        let t = (f32(i) / 9.0 - 0.5) * k;
        let c = cos(t);
        let s = sin(t);
        let r = vec2<f32>(d.x * c - d.y * s, d.x * s + d.y * c) + vec2<f32>(0.5);
        let q = clamp(r, vec2<f32>(0.0), vec2<f32>(1.0));
        acc = acc + mix(from_at(q), to_at(q), smoothstep(0.35, 0.65, progress));
    }
    return acc * 0.1;
}
