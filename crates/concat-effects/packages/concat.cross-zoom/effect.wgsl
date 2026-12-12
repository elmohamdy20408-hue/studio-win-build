struct Params { strength: f32 }

fn transition(uv: vec2<f32>, progress: f32) -> vec4<f32> {
    let k = 1.0 - abs(progress * 2.0 - 1.0);
    let amt = params.strength * 0.01 * 0.25 * k;
    let d = uv - vec2<f32>(0.5);
    var a = vec4<f32>(0.0);
    var b = vec4<f32>(0.0);
    for (var i = 0; i < 10; i = i + 1) {
        let t = f32(i) / 9.0;
        let s = vec2<f32>(0.5) + d * (1.0 - amt * t);
        a = a + from_at(clamp(s, vec2<f32>(0.0), vec2<f32>(1.0)));
        b = b + to_at(clamp(s, vec2<f32>(0.0), vec2<f32>(1.0)));
    }
    return mix(a * 0.1, b * 0.1, smoothstep(0.35, 0.65, progress));
}
